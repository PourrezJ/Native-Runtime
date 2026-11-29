//! Windows' sound devices as code built for Windows reaches them: `CoCreateInstance` of the
//! endpoint enumerator (`MMDeviceEnumerator`), its endpoints (`IMMDevice`, with their property
//! stores), and on an endpoint the shared-mode client (`IAudioClient`) and the Spatial Audio
//! client (`ISpatialAudioClient`) with its object render streams and their audio objects.
//!
//! This machine's sound output is not written yet. What is here is one render endpoint that is
//! silent: it is listed, it is the default for every role, and it keeps a sound device's clock.
//! A started Spatial Audio stream has its event set once per pass, every 10 ms (480 frames at
//! 48 kHz), as Windows' audio engine does, and each pass's samples are taken and dropped. A
//! program built for Windows so finds what it needs to run its own mixer at the real rate; only
//! the sound is missing, and the run says so once, at the first stream.
//!
//! The endpoint presents itself as stereo speakers: a mix format of two float channels at
//! 48 kHz, form factor Speakers, native static objects FrontLeft and FrontRight, no dynamic
//! objects (as Windows answers when no spatial sound format is turned on).
//!
//! Not written (each answers as said where it is): IAudioClient::Initialize (so no
//! shared-mode stream exists), endpoint notifications (none is ever sent: the endpoint never
//! changes), other activations of an endpoint (volume, sessions, meters: E_NOINTERFACE).

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// A GUID as it lies in memory (Windows' layout: the first three fields little-endian).
pub type Guid = [u8; 16];

/// A GUID from its usual written form as one number (`0xd1d1d1d1_d2d2_d3d3_d4d4_d4d4d4d4d4d4`).
pub const fn guid(v: u128) -> Guid {
    let a = ((v >> 96) as u32).to_le_bytes();
    let b = ((v >> 80) as u16).to_le_bytes();
    let c = ((v >> 64) as u16).to_le_bytes();
    let d = (v as u64).to_be_bytes();
    [a[0], a[1], a[2], a[3], b[0], b[1], c[0], c[1], d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]]
}

pub const CLSID_MMDEVICE_ENUMERATOR: Guid = guid(0xbcde0395_e52f_467c_8e3d_c4579291692e);
pub const IID_IUNKNOWN: Guid = guid(0x00000000_0000_0000_c000_000000000046);
pub const IID_IMMDEVICE_ENUMERATOR: Guid = guid(0xa95664d2_9614_4f35_a746_de8db63617e6);
pub const IID_IMMDEVICE_COLLECTION: Guid = guid(0x0bd7a1be_7a1a_44db_8397_cc5392387b5e);
pub const IID_IMMDEVICE: Guid = guid(0xd666063f_1587_4e43_81f1_b948e807363f);
pub const IID_IPROPERTY_STORE: Guid = guid(0x886d8eeb_8cf2_4446_8d02_cdba1dbdcf99);
pub const IID_IAUDIO_CLIENT: Guid = guid(0x1cb9ad4c_dbfa_4c32_b178_c2f568a703b2);
pub const IID_ISPATIAL_AUDIO_CLIENT: Guid = guid(0xbbf8e066_aaaa_49be_9a4d_fd2a858ea27f);
pub const IID_IAUDIO_FORMAT_ENUMERATOR: Guid = guid(0xdcdaa858_895a_4a22_a5eb_67bda506096d);
pub const IID_ISPATIAL_AUDIO_OBJECT_RENDER_STREAM_BASE: Guid = guid(0xfeaaf403_c1d8_450d_aa05_e0ccee7502a8);
pub const IID_ISPATIAL_AUDIO_OBJECT_RENDER_STREAM: Guid = guid(0xbab5f473_b423_477b_85f5_b5a332a04153);
pub const IID_ISPATIAL_AUDIO_OBJECT_BASE: Guid = guid(0xcce0b8f2_8d4d_4efb_a8cf_3d6ecf1c30e0);
pub const IID_ISPATIAL_AUDIO_OBJECT: Guid = guid(0xdde28967_521b_46e5_8f00_bd6f2bc8ab1d);
/// KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: a WAVEFORMATEXTENSIBLE's sub-format for float samples.
const SUBTYPE_IEEE_FLOAT: Guid = guid(0x00000003_0000_0010_8000_00aa00389b71);

/// PKEY_AudioEndpoint_FormFactor (VT_UI4) and PKEY_Device_FriendlyName (VT_LPWSTR).
pub const PKEY_FORM_FACTOR: PropertyKey = PropertyKey { fmtid: guid(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e), pid: 0 };
pub const PKEY_FRIENDLY_NAME: PropertyKey = PropertyKey { fmtid: guid(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
/// EndpointFormFactor's Speakers.
pub const SPEAKERS: u32 = 1;

pub const S_OK: i32 = 0;
pub const S_FALSE: i32 = 1;
pub const E_NOTIMPL: i32 = 0x8000_4001u32 as i32;
pub const E_NOINTERFACE: i32 = 0x8000_4002u32 as i32;
pub const E_POINTER: i32 = 0x8000_4003u32 as i32;
pub const E_OUTOFMEMORY: i32 = 0x8007_000eu32 as i32;
pub const E_INVALIDARG: i32 = 0x8007_0057u32 as i32;
pub const E_ACCESSDENIED: i32 = 0x8007_0005u32 as i32;
/// HRESULT_FROM_WIN32(ERROR_NOT_FOUND): no such endpoint (or callback).
pub const E_NOTFOUND: i32 = 0x8007_0490u32 as i32;
pub const CLASS_E_NOAGGREGATION: i32 = 0x8004_0110u32 as i32;
pub const STG_E_ACCESSDENIED: i32 = 0x8003_0005u32 as i32;
pub const DISP_E_BADVARTYPE: i32 = 0x8002_0008u32 as i32;
pub const AUDCLNT_E_NOT_INITIALIZED: i32 = 0x8889_0001u32 as i32;
pub const AUDCLNT_E_NOT_STOPPED: i32 = 0x8889_0005u32 as i32;
pub const AUDCLNT_E_UNSUPPORTED_FORMAT: i32 = 0x8889_0008u32 as i32;
pub const SPTLAUDCLNT_E_OUT_OF_ORDER: i32 = 0x8889_0101u32 as i32;
pub const SPTLAUDCLNT_E_RESOURCES_INVALIDATED: i32 = 0x8889_0102u32 as i32;
pub const SPTLAUDCLNT_E_NO_MORE_OBJECTS: i32 = 0x8889_0103u32 as i32;
pub const SPTLAUDCLNT_E_PROPERTY_NOT_SUPPORTED: i32 = 0x8889_0104u32 as i32;
pub const SPTLAUDCLNT_E_STREAM_NOT_AVAILABLE: i32 = 0x8889_0107u32 as i32;
pub const SPTLAUDCLNT_E_STREAM_NOT_STOPPED: i32 = 0x8889_010au32 as i32;
pub const SPTLAUDCLNT_E_STATIC_OBJECT_NOT_AVAILABLE: i32 = 0x8889_010bu32 as i32;
pub const SPTLAUDCLNT_E_OBJECT_ALREADY_ACTIVE: i32 = 0x8889_010cu32 as i32;

/// EDataFlow and the DEVICE_STATE bit an active endpoint has.
pub const E_RENDER: u32 = 0;
pub const E_CAPTURE: u32 = 1;
pub const E_ALL: u32 = 2;
pub const DEVICE_STATE_ACTIVE: u32 = 1;
/// AudioObjectType: the dynamic kind, and the static kinds' bits (FrontLeft 0x2 up to
/// BackCenter 0x20000).
pub const OBJECT_DYNAMIC: u32 = 1;
pub const OBJECT_FRONT_LEFT: u32 = 2;
pub const OBJECT_FRONT_RIGHT: u32 = 4;
pub const OBJECT_FRONT_CENTER: u32 = 8;
const STATIC_KINDS: u32 = 0x3fffe;
/// PROPVARIANT kinds used here.
pub const VT_EMPTY: u16 = 0;
pub const VT_UI4: u16 = 19;
pub const VT_LPSTR: u16 = 30;
pub const VT_LPWSTR: u16 = 31;
pub const VT_BLOB: u16 = 65;
pub const VT_CLSID: u16 = 72;
pub const VT_UNKNOWN: u16 = 13;

/// The endpoint's sound: 48 kHz, two channels in the mix, 480 frames a pass (10 ms).
pub const RATE: u32 = 48_000;
pub const CHANNELS: u16 = 2;
pub const PASS_FRAMES: u32 = 480;
const PASS: Duration = Duration::from_millis(10);
/// The endpoint's native static objects: the stereo pair.
pub const NATIVE_STATIC: u32 = OBJECT_FRONT_LEFT | OBJECT_FRONT_RIGHT;
/// The endpoint's identifier, in the form Windows gives one.
pub const ENDPOINT_ID: &str = "{0.0.0.00000000}.{5a4d6b1e-0000-4000-8000-00000000000a}";
pub const FRIENDLY_NAME: &str = "Silent output (sound is not yet played on Linux)";

const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xfffe;

/// WAVEFORMATEX, and WAVEFORMATEXTENSIBLE (packed as Windows' headers have it: 18 + 22 bytes).
#[repr(C, packed)]
#[derive(Clone, Copy, Default)]
pub struct WaveFormat {
    pub tag: u16,
    pub channels: u16,
    pub rate: u32,
    pub bytes_per_sec: u32,
    pub block_align: u16,
    pub bits: u16,
    pub extra: u16,
}
#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct WaveFormatExtensible {
    pub format: WaveFormat,
    pub valid_bits: u16,
    pub channel_mask: u32,
    pub sub_format: Guid,
}

/// A property's key: its set and its number in the set.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PropertyKey {
    pub fmtid: Guid,
    pub pid: u32,
}

/// PROPVARIANT: the kind, three reserved words, then the value (a scalar, a pointer, or a
/// blob's size and pointer).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PropVariant {
    pub vt: u16,
    pub reserved: [u16; 3],
    pub value: [u64; 2],
}

/// The mix format the endpoint gives (`GetMixFormat`): stereo float at 48 kHz, extensible, the
/// way Windows' shared-mode engine gives its own.
pub fn mix_format() -> WaveFormatExtensible {
    let block = CHANNELS * 4;
    WaveFormatExtensible {
        format: WaveFormat { tag: WAVE_FORMAT_EXTENSIBLE, channels: CHANNELS, rate: RATE, bytes_per_sec: RATE * block as u32, block_align: block, bits: 32, extra: 22 },
        valid_bits: 32,
        channel_mask: 3,
        sub_format: SUBTYPE_IEEE_FLOAT,
    }
}

/// The one audio object format of the Spatial Audio client: mono float at 48 kHz.
static OBJECT_FORMAT: WaveFormat = WaveFormat { tag: WAVE_FORMAT_IEEE_FLOAT, channels: 1, rate: RATE, bytes_per_sec: RATE * 4, block_align: 4, bits: 32, extra: 0 };

/// Whether `f` is float samples of `channels` channels at the endpoint's rate, in either form
/// (plain IEEE float, or extensible with the float sub-format).
unsafe fn is_float(f: *const WaveFormat, channels: u16) -> bool {
    let w = unsafe { std::ptr::read_unaligned(f) };
    let (tag, ch, rate, bits, align) = (w.tag, w.channels, w.rate, w.bits, w.block_align);
    let shape = ch == channels && rate == RATE && bits == 32 && align == 4 * channels;
    match tag {
        WAVE_FORMAT_IEEE_FLOAT => shape,
        WAVE_FORMAT_EXTENSIBLE if w.extra >= 22 => {
            let x = unsafe { std::ptr::read_unaligned(f as *const WaveFormatExtensible) };
            shape && x.sub_format == SUBTYPE_IEEE_FLOAT
        }
        _ => false,
    }
}

/// Said once on the error stream, by its text.
fn say_once(text: &str) {
    static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if !said.iter().any(|s| s == text) {
        said.push(text.to_string());
        eprintln!("{text}");
    }
}

// ---- The objects: a table of methods first (IUnknown's three, then the interface's), then
// the reference count, then what the object keeps.

#[repr(C)]
struct Unknown {
    query: unsafe extern "win64" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "win64" fn(*mut c_void) -> u32,
    release: unsafe extern "win64" fn(*mut c_void) -> u32,
}

trait Class: Sized + 'static {
    type Table: 'static;
    const TABLE: &'static Self::Table;
    /// The interfaces the object answers besides IUnknown.
    const IIDS: &'static [Guid];
}

#[repr(C)]
struct Obj<C: Class> {
    table: &'static C::Table,
    refs: AtomicU32,
    body: C,
}

const fn unknown<C: Class>() -> Unknown {
    Unknown { query: query::<C>, add_ref: add_ref::<C>, release: release::<C> }
}

unsafe extern "win64" fn query<C: Class>(this: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    if iid.is_null() {
        return E_POINTER;
    }
    let iid = unsafe { *iid };
    if iid == IID_IUNKNOWN || C::IIDS.contains(&iid) {
        unsafe { add_ref::<C>(this) };
        unsafe { *out = this };
        S_OK
    } else {
        E_NOINTERFACE
    }
}
unsafe extern "win64" fn add_ref<C: Class>(this: *mut c_void) -> u32 {
    unsafe { (*(this as *const Obj<C>)).refs.fetch_add(1, Ordering::AcqRel) + 1 }
}
unsafe extern "win64" fn release<C: Class>(this: *mut c_void) -> u32 {
    let left = unsafe { (*(this as *const Obj<C>)).refs.fetch_sub(1, Ordering::AcqRel) - 1 };
    if left == 0 {
        drop(unsafe { Box::from_raw(this as *mut Obj<C>) });
    }
    left
}

/// A new object holding `body`, one reference counted (the caller's).
fn make<C: Class>(body: C) -> *mut c_void {
    Box::into_raw(Box::new(Obj { table: C::TABLE, refs: AtomicU32::new(1), body })) as *mut c_void
}
unsafe fn body<'a, C: Class>(this: *mut c_void) -> &'a C {
    unsafe { &(*(this as *const Obj<C>)).body }
}

/// Another program's (or another layer's) COM object: AddRef and Release through its table.
unsafe fn unknown_add_ref(p: *mut c_void) {
    let t = unsafe { *(p as *const *const Unknown) };
    unsafe { ((*t).add_ref)(p) };
}
unsafe fn unknown_release(p: *mut c_void) {
    let t = unsafe { *(p as *const *const Unknown) };
    unsafe { ((*t).release)(p) };
}

/// Writes `v` through `out` unless it is null: S_OK, or E_POINTER.
unsafe fn put<T>(out: *mut T, v: T) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { out.write_unaligned(v) };
    S_OK
}

/// A NUL-ended UTF-16 copy of `s` in COM task memory (the caller frees it with CoTaskMemFree).
fn task_wide(s: &str) -> *mut u16 {
    let w: Vec<u16> = s.encode_utf16().chain([0]).collect();
    let p = unsafe { crate::com::CoTaskMemAlloc(w.len() * 2) } as *mut u16;
    if !p.is_null() {
        unsafe { std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len()) };
    }
    p
}

// ---- The endpoint enumerator.

/// The enumerator: the notification clients registered with it (each holding a reference).
pub struct Enumerator {
    clients: Mutex<Vec<usize>>,
}
impl Drop for Enumerator {
    fn drop(&mut self) {
        for c in self.clients.get_mut().unwrap_or_else(|e| e.into_inner()).drain(..) {
            unsafe { unknown_release(c as *mut c_void) };
        }
    }
}
#[repr(C)]
struct EnumeratorTable {
    base: Unknown,
    enum_endpoints: unsafe extern "win64" fn(*mut c_void, u32, u32, *mut *mut c_void) -> i32,
    default_endpoint: unsafe extern "win64" fn(*mut c_void, u32, u32, *mut *mut c_void) -> i32,
    device: unsafe extern "win64" fn(*mut c_void, *const u16, *mut *mut c_void) -> i32,
    register: unsafe extern "win64" fn(*mut c_void, *mut c_void) -> i32,
    unregister: unsafe extern "win64" fn(*mut c_void, *mut c_void) -> i32,
}
impl Class for Enumerator {
    type Table = EnumeratorTable;
    const TABLE: &'static EnumeratorTable = &EnumeratorTable { base: unknown::<Enumerator>(), enum_endpoints, default_endpoint, device, register, unregister };
    const IIDS: &'static [Guid] = &[IID_IMMDEVICE_ENUMERATOR];
}

/// CoCreateInstance's work for the enumerator's class: the object, asked through `iid`.
/// CLASS_E_NOAGGREGATION when it is to be part of another object; E_NOINTERFACE (and a null
/// out) for an interface it has not got.
pub unsafe fn create_enumerator(outer: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    if !outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    let e = make(Enumerator { clients: Mutex::new(Vec::new()) });
    let r = unsafe { query::<Enumerator>(e, iid, out) };
    unsafe { release::<Enumerator>(e) };
    r
}

/// The endpoints of a flow in the states asked: the one render endpoint when render (or all)
/// and active endpoints are asked; none for capture.
unsafe extern "win64" fn enum_endpoints(_this: *mut c_void, flow: u32, states: u32, out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    if flow > E_ALL || states == 0 || states & !0xf != 0 {
        return E_INVALIDARG;
    }
    let count = u32::from(flow != E_CAPTURE && states & DEVICE_STATE_ACTIVE != 0);
    unsafe { *out = make(Collection { count }) };
    S_OK
}

/// The default endpoint of a flow for a role (console, multimedia, communications): the render
/// endpoint for each role; E_NOTFOUND for capture, as on a Windows machine with no microphone.
unsafe extern "win64" fn default_endpoint(_this: *mut c_void, flow: u32, role: u32, out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    if flow > E_ALL || role > 2 {
        return E_INVALIDARG;
    }
    if flow != E_RENDER {
        return E_NOTFOUND;
    }
    unsafe { *out = make(Device) };
    S_OK
}

/// The endpoint with this identifier, or E_NOTFOUND.
unsafe extern "win64" fn device(_this: *mut c_void, id: *const u16, out: *mut *mut c_void) -> i32 {
    if out.is_null() || id.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    if unsafe { crate::wide(id) } != ENDPOINT_ID {
        return E_NOTFOUND;
    }
    unsafe { *out = make(Device) };
    S_OK
}

/// A client to be told of endpoint changes: kept (with a reference) until it is unregistered
/// or the enumerator goes. The endpoint never changes, so no call is ever made to it.
unsafe extern "win64" fn register(this: *mut c_void, client: *mut c_void) -> i32 {
    if client.is_null() {
        return E_POINTER;
    }
    unsafe { unknown_add_ref(client) };
    unsafe { body::<Enumerator>(this) }.clients.lock().unwrap_or_else(|e| e.into_inner()).push(client as usize);
    S_OK
}
unsafe extern "win64" fn unregister(this: *mut c_void, client: *mut c_void) -> i32 {
    if client.is_null() {
        return E_POINTER;
    }
    let mut clients = unsafe { body::<Enumerator>(this) }.clients.lock().unwrap_or_else(|e| e.into_inner());
    match clients.iter().position(|&c| c == client as usize) {
        Some(i) => {
            clients.remove(i);
            drop(clients);
            unsafe { unknown_release(client) };
            S_OK
        }
        None => E_NOTFOUND,
    }
}

// ---- A list of endpoints.

pub struct Collection {
    count: u32,
}
#[repr(C)]
struct CollectionTable {
    base: Unknown,
    count: unsafe extern "win64" fn(*mut c_void, *mut u32) -> i32,
    item: unsafe extern "win64" fn(*mut c_void, u32, *mut *mut c_void) -> i32,
}
impl Class for Collection {
    type Table = CollectionTable;
    const TABLE: &'static CollectionTable = &CollectionTable { base: unknown::<Collection>(), count: collection_count, item: collection_item };
    const IIDS: &'static [Guid] = &[IID_IMMDEVICE_COLLECTION];
}
unsafe extern "win64" fn collection_count(this: *mut c_void, out: *mut u32) -> i32 {
    unsafe { put(out, body::<Collection>(this).count) }
}
unsafe extern "win64" fn collection_item(this: *mut c_void, i: u32, out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    if i >= unsafe { body::<Collection>(this) }.count {
        return E_INVALIDARG;
    }
    unsafe { *out = make(Device) };
    S_OK
}

// ---- The endpoint.

pub struct Device;
#[repr(C)]
struct DeviceTable {
    base: Unknown,
    activate: unsafe extern "win64" fn(*mut c_void, *const Guid, u32, *const c_void, *mut *mut c_void) -> i32,
    open_property_store: unsafe extern "win64" fn(*mut c_void, u32, *mut *mut c_void) -> i32,
    id: unsafe extern "win64" fn(*mut c_void, *mut *mut u16) -> i32,
    state: unsafe extern "win64" fn(*mut c_void, *mut u32) -> i32,
}
impl Class for Device {
    type Table = DeviceTable;
    const TABLE: &'static DeviceTable = &DeviceTable { base: unknown::<Device>(), activate, open_property_store, id: device_id, state: device_state };
    const IIDS: &'static [Guid] = &[IID_IMMDEVICE];
}

/// An interface on the endpoint: its shared-mode client or its Spatial Audio client. Every
/// other one (volume, sessions, meters) is not written here: E_NOINTERFACE.
unsafe extern "win64" fn activate(_this: *mut c_void, iid: *const Guid, _context: u32, _params: *const c_void, out: *mut *mut c_void) -> i32 {
    if out.is_null() || iid.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    let iid = unsafe { *iid };
    if iid == IID_IAUDIO_CLIENT {
        unsafe { *out = make(Client) };
    } else if iid == IID_ISPATIAL_AUDIO_CLIENT {
        unsafe { *out = make(Spatial) };
    } else {
        return E_NOINTERFACE;
    }
    S_OK
}

/// STGM_READ: the only access given (an endpoint's store is the system's to write).
unsafe extern "win64" fn open_property_store(_this: *mut c_void, access: u32, out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    if access != 0 {
        return E_ACCESSDENIED;
    }
    unsafe { *out = make(Store) };
    S_OK
}
/// The endpoint's identifier, in COM task memory.
unsafe extern "win64" fn device_id(_this: *mut c_void, out: *mut *mut u16) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    let p = task_wide(ENDPOINT_ID);
    unsafe { *out = p };
    if p.is_null() {
        E_OUTOFMEMORY
    } else {
        S_OK
    }
}
unsafe extern "win64" fn device_state(_this: *mut c_void, out: *mut u32) -> i32 {
    unsafe { put(out, DEVICE_STATE_ACTIVE) }
}

// ---- The endpoint's properties (read only).

pub struct Store;
#[repr(C)]
struct StoreTable {
    base: Unknown,
    count: unsafe extern "win64" fn(*mut c_void, *mut u32) -> i32,
    at: unsafe extern "win64" fn(*mut c_void, u32, *mut PropertyKey) -> i32,
    value: unsafe extern "win64" fn(*mut c_void, *const PropertyKey, *mut PropVariant) -> i32,
    set_value: unsafe extern "win64" fn(*mut c_void, *const PropertyKey, *const PropVariant) -> i32,
    commit: unsafe extern "win64" fn(*mut c_void) -> i32,
}
impl Class for Store {
    type Table = StoreTable;
    const TABLE: &'static StoreTable = &StoreTable { base: unknown::<Store>(), count: store_count, at: store_at, value: store_value, set_value: store_set, commit: store_commit };
    const IIDS: &'static [Guid] = &[IID_IPROPERTY_STORE];
}
const KEYS: [PropertyKey; 2] = [PKEY_FORM_FACTOR, PKEY_FRIENDLY_NAME];
unsafe extern "win64" fn store_count(_this: *mut c_void, out: *mut u32) -> i32 {
    unsafe { put(out, KEYS.len() as u32) }
}
unsafe extern "win64" fn store_at(_this: *mut c_void, i: u32, out: *mut PropertyKey) -> i32 {
    match KEYS.get(i as usize) {
        Some(k) => unsafe { put(out, *k) },
        None => E_INVALIDARG,
    }
}
/// The form factor (Speakers) and the friendly name; any other key has no value here, which
/// a store answers with an empty value and S_OK.
unsafe extern "win64" fn store_value(_this: *mut c_void, key: *const PropertyKey, out: *mut PropVariant) -> i32 {
    if key.is_null() || out.is_null() {
        return E_POINTER;
    }
    let key = unsafe { *key };
    let mut v = PropVariant::default();
    if key == PKEY_FORM_FACTOR {
        v.vt = VT_UI4;
        v.value[0] = SPEAKERS as u64;
    } else if key == PKEY_FRIENDLY_NAME {
        let p = task_wide(FRIENDLY_NAME);
        if p.is_null() {
            return E_OUTOFMEMORY;
        }
        v.vt = VT_LPWSTR;
        v.value[0] = p as u64;
    }
    unsafe { out.write_unaligned(v) };
    S_OK
}
unsafe extern "win64" fn store_set(_this: *mut c_void, _key: *const PropertyKey, _value: *const PropVariant) -> i32 {
    STG_E_ACCESSDENIED
}
unsafe extern "win64" fn store_commit(_this: *mut c_void) -> i32 {
    STG_E_ACCESSDENIED
}

/// PropVariantClear: what the value owns freed, and the value left empty. Scalars own nothing;
/// strings, blobs and class identifiers are COM task memory; an interface is released. Kinds
/// that own something else (BSTRs, arrays, vectors, streams) are not written here: they are
/// refused with DISP_E_BADVARTYPE and left as they are, and the run says so once.
#[no_mangle]
pub unsafe extern "win64" fn PropVariantClear(v: *mut PropVariant) -> i32 {
    if v.is_null() {
        return S_OK;
    }
    let p = unsafe { v.read_unaligned() };
    // VT_EMPTY, VT_NULL, I2, I4, R4, R8, CY, DATE, ERROR, BOOL, I1, UI1, UI2, UI4, I8, UI8, INT,
    // UINT, HRESULT, FILETIME.
    const SCALARS: [u16; 20] = [0, 1, 2, 3, 4, 5, 6, 7, 10, 11, 16, 17, 18, 19, 20, 21, 22, 23, 25, 64];
    match p.vt {
        vt if SCALARS.contains(&vt) => {}
        VT_LPSTR | VT_LPWSTR | VT_CLSID => unsafe { crate::com::CoTaskMemFree(p.value[0] as *mut c_void) },
        VT_BLOB => unsafe { crate::com::CoTaskMemFree(p.value[1] as *mut c_void) },
        VT_UNKNOWN => {
            if p.value[0] != 0 {
                unsafe { unknown_release(p.value[0] as *mut c_void) };
            }
        }
        vt => {
            say_once(&format!("win: PropVariantClear of a value of kind {vt:#x}: not written for that kind (DISP_E_BADVARTYPE)"));
            return DISP_E_BADVARTYPE;
        }
    }
    unsafe { v.write_unaligned(PropVariant::default()) };
    S_OK
}

// ---- The shared-mode client: its formats and periods. No shared-mode stream is written.

pub struct Client;
#[repr(C)]
struct ClientTable {
    base: Unknown,
    initialize: unsafe extern "win64" fn(*mut c_void, u32, u32, i64, i64, *const WaveFormat, *const Guid) -> i32,
    buffer_size: unsafe extern "win64" fn(*mut c_void, *mut u32) -> i32,
    latency: unsafe extern "win64" fn(*mut c_void, *mut i64) -> i32,
    padding: unsafe extern "win64" fn(*mut c_void, *mut u32) -> i32,
    is_format_supported: unsafe extern "win64" fn(*mut c_void, u32, *const WaveFormat, *mut *mut WaveFormat) -> i32,
    mix_format: unsafe extern "win64" fn(*mut c_void, *mut *mut WaveFormat) -> i32,
    device_period: unsafe extern "win64" fn(*mut c_void, *mut i64, *mut i64) -> i32,
    start: unsafe extern "win64" fn(*mut c_void) -> i32,
    stop: unsafe extern "win64" fn(*mut c_void) -> i32,
    reset: unsafe extern "win64" fn(*mut c_void) -> i32,
    set_event_handle: unsafe extern "win64" fn(*mut c_void, isize) -> i32,
    service: unsafe extern "win64" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
}
impl Class for Client {
    type Table = ClientTable;
    const TABLE: &'static ClientTable = &ClientTable {
        base: unknown::<Client>(),
        initialize: client_initialize,
        buffer_size: client_not_initialized_u32,
        latency: client_latency,
        padding: client_not_initialized_u32,
        is_format_supported: client_is_format_supported,
        mix_format: client_mix_format,
        device_period: client_device_period,
        start: client_not_initialized,
        stop: client_not_initialized,
        reset: client_not_initialized,
        set_event_handle: client_set_event_handle,
        service: client_service,
    };
    const IIDS: &'static [Guid] = &[IID_IAUDIO_CLIENT];
}
/// A shared-mode stream is not written for Linux: E_NOTIMPL, said once. (The client so stays
/// uninitialized, and the calls that need a stream answer AUDCLNT_E_NOT_INITIALIZED, which is
/// Windows' own answer for a client not initialized.)
unsafe extern "win64" fn client_initialize(_this: *mut c_void, _mode: u32, _flags: u32, _duration: i64, _period: i64, _format: *const WaveFormat, _session: *const Guid) -> i32 {
    say_once("win: IAudioClient::Initialize: a shared-mode sound stream is not written for Linux (E_NOTIMPL)");
    E_NOTIMPL
}
unsafe extern "win64" fn client_not_initialized(_this: *mut c_void) -> i32 {
    AUDCLNT_E_NOT_INITIALIZED
}
unsafe extern "win64" fn client_not_initialized_u32(_this: *mut c_void, _out: *mut u32) -> i32 {
    AUDCLNT_E_NOT_INITIALIZED
}
unsafe extern "win64" fn client_latency(_this: *mut c_void, _out: *mut i64) -> i32 {
    AUDCLNT_E_NOT_INITIALIZED
}
unsafe extern "win64" fn client_set_event_handle(_this: *mut c_void, _event: isize) -> i32 {
    AUDCLNT_E_NOT_INITIALIZED
}
unsafe extern "win64" fn client_service(_this: *mut c_void, _iid: *const Guid, out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    AUDCLNT_E_NOT_INITIALIZED
}
/// Shared mode (0): the mix format itself is supported (S_OK); any other is not, and the mix
/// format is offered as the closest (S_FALSE), a copy in COM task memory. Exclusive mode (1):
/// the mix format only, else AUDCLNT_E_UNSUPPORTED_FORMAT.
unsafe extern "win64" fn client_is_format_supported(_this: *mut c_void, mode: u32, format: *const WaveFormat, closest: *mut *mut WaveFormat) -> i32 {
    if format.is_null() {
        return E_POINTER;
    }
    if !closest.is_null() {
        unsafe { *closest = std::ptr::null_mut() };
    }
    let mix = unsafe { is_float(format, CHANNELS) } && (unsafe { std::ptr::read_unaligned(format) }.tag != WAVE_FORMAT_EXTENSIBLE || unsafe { std::ptr::read_unaligned(format as *const WaveFormatExtensible) }.channel_mask == 3);
    match mode {
        0 if mix => S_OK,
        0 if closest.is_null() => E_POINTER,
        0 => {
            let p = unsafe { new_mix_format() };
            if p.is_null() {
                return E_OUTOFMEMORY;
            }
            unsafe { *closest = p };
            S_FALSE
        }
        1 if mix => S_OK,
        1 => AUDCLNT_E_UNSUPPORTED_FORMAT,
        _ => E_INVALIDARG,
    }
}
/// The mix format in COM task memory (null when it cannot be had).
unsafe fn new_mix_format() -> *mut WaveFormat {
    let p = unsafe { crate::com::CoTaskMemAlloc(std::mem::size_of::<WaveFormatExtensible>()) } as *mut WaveFormatExtensible;
    if !p.is_null() {
        unsafe { p.write_unaligned(mix_format()) };
    }
    p as *mut WaveFormat
}
unsafe extern "win64" fn client_mix_format(_this: *mut c_void, out: *mut *mut WaveFormat) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    let p = unsafe { new_mix_format() };
    unsafe { *out = p };
    if p.is_null() {
        E_OUTOFMEMORY
    } else {
        S_OK
    }
}
/// The engine's period (10 ms, the pass) and the smallest one (3 ms), in 100 ns units.
unsafe extern "win64" fn client_device_period(_this: *mut c_void, default: *mut i64, minimum: *mut i64) -> i32 {
    if default.is_null() && minimum.is_null() {
        return E_POINTER;
    }
    if !default.is_null() {
        unsafe { *default = PASS.as_nanos() as i64 / 100 };
    }
    if !minimum.is_null() {
        unsafe { *minimum = 30_000 };
    }
    S_OK
}

// ---- The Spatial Audio client.

pub struct Spatial;
#[repr(C)]
struct SpatialTable {
    base: Unknown,
    static_object_position: unsafe extern "win64" fn(*mut c_void, u32, *mut f32, *mut f32, *mut f32) -> i32,
    native_static_mask: unsafe extern "win64" fn(*mut c_void, *mut u32) -> i32,
    max_dynamic_objects: unsafe extern "win64" fn(*mut c_void, *mut u32) -> i32,
    format_enumerator: unsafe extern "win64" fn(*mut c_void, *mut *mut c_void) -> i32,
    max_frame_count: unsafe extern "win64" fn(*mut c_void, *const WaveFormat, *mut u32) -> i32,
    is_object_format_supported: unsafe extern "win64" fn(*mut c_void, *const WaveFormat) -> i32,
    is_stream_available: unsafe extern "win64" fn(*mut c_void, *const Guid, *const PropVariant) -> i32,
    activate_stream: unsafe extern "win64" fn(*mut c_void, *const PropVariant, *const Guid, *mut *mut c_void) -> i32,
}
impl Class for Spatial {
    type Table = SpatialTable;
    const TABLE: &'static SpatialTable = &SpatialTable {
        base: unknown::<Spatial>(),
        static_object_position,
        native_static_mask,
        max_dynamic_objects,
        format_enumerator,
        max_frame_count,
        is_object_format_supported,
        is_stream_available,
        activate_stream,
    };
    const IIDS: &'static [Guid] = &[IID_ISPATIAL_AUDIO_CLIENT];
}

/// Where a static object's speaker stands, as Spatial Audio gives it: x to the right, y up, z
/// behind the listener (front is -z), at unit distance, in the standard layout's directions
/// (ITU-R BS.775 for the bed: front pair at 30 degrees, side 90, back 150; heights at 45
/// degrees up or down). The low-frequency channel has no direction: it stands at the listener.
pub fn object_position(kind: u32) -> Option<[f32; 3]> {
    let at = |azimuth: f32, elevation: f32| {
        let (a, e) = (azimuth.to_radians(), elevation.to_radians());
        [a.sin() * e.cos(), e.sin(), -a.cos() * e.cos()]
    };
    Some(match kind {
        0x2 => at(-30.0, 0.0),
        0x4 => at(30.0, 0.0),
        0x8 => at(0.0, 0.0),
        0x10 => [0.0, 0.0, 0.0],
        0x20 => at(-90.0, 0.0),
        0x40 => at(90.0, 0.0),
        0x80 => at(-150.0, 0.0),
        0x100 => at(150.0, 0.0),
        0x200 => at(-45.0, 45.0),
        0x400 => at(45.0, 45.0),
        0x800 => at(-135.0, 45.0),
        0x1000 => at(135.0, 45.0),
        0x2000 => at(-45.0, -45.0),
        0x4000 => at(45.0, -45.0),
        0x8000 => at(-135.0, -45.0),
        0x10000 => at(135.0, -45.0),
        0x20000 => at(180.0, 0.0),
        _ => return None,
    })
}
unsafe extern "win64" fn static_object_position(_this: *mut c_void, kind: u32, x: *mut f32, y: *mut f32, z: *mut f32) -> i32 {
    if x.is_null() || y.is_null() || z.is_null() {
        return E_POINTER;
    }
    let Some(p) = object_position(kind) else { return E_INVALIDARG };
    unsafe { (*x, *y, *z) = (p[0], p[1], p[2]) };
    S_OK
}
unsafe extern "win64" fn native_static_mask(_this: *mut c_void, out: *mut u32) -> i32 {
    unsafe { put(out, NATIVE_STATIC) }
}
/// No dynamic objects: no spatial sound format is turned on for this endpoint.
unsafe extern "win64" fn max_dynamic_objects(_this: *mut c_void, out: *mut u32) -> i32 {
    unsafe { put(out, 0) }
}
unsafe extern "win64" fn format_enumerator(_this: *mut c_void, out: *mut *mut c_void) -> i32 {
    unsafe { put(out, make(Formats)) }
}
unsafe extern "win64" fn max_frame_count(_this: *mut c_void, format: *const WaveFormat, out: *mut u32) -> i32 {
    if format.is_null() || out.is_null() {
        return E_POINTER;
    }
    if !unsafe { is_float(format, 1) } {
        return AUDCLNT_E_UNSUPPORTED_FORMAT;
    }
    unsafe { *out = PASS_FRAMES };
    S_OK
}
unsafe extern "win64" fn is_object_format_supported(_this: *mut c_void, format: *const WaveFormat) -> i32 {
    if format.is_null() {
        return E_POINTER;
    }
    if unsafe { is_float(format, 1) } {
        S_OK
    } else {
        AUDCLNT_E_UNSUPPORTED_FORMAT
    }
}
unsafe extern "win64" fn is_stream_available(_this: *mut c_void, iid: *const Guid, _params: *const PropVariant) -> i32 {
    if iid.is_null() {
        return E_POINTER;
    }
    if unsafe { *iid } == IID_ISPATIAL_AUDIO_OBJECT_RENDER_STREAM {
        S_OK
    } else {
        SPTLAUDCLNT_E_STREAM_NOT_AVAILABLE
    }
}

/// SpatialAudioObjectRenderStreamActivationParams, as the blob of the activation's PROPVARIANT.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StreamParams {
    pub format: *const WaveFormat,
    pub static_mask: u32,
    pub min_dynamic: u32,
    pub max_dynamic: u32,
    pub category: u32,
    pub event: isize,
    pub notify: *mut c_void,
}

/// A render stream of audio objects, from its parameters (a VT_BLOB of StreamParams): the
/// object format must be the client's, the static mask static kinds only, no dynamic object
/// asked (none can be had: SPTLAUDCLNT_E_NO_MORE_OBJECTS), and an event given (E_INVALIDARG
/// without one). The notification object, when given, is kept; nothing invalidates a stream
/// here, so it is never called.
unsafe extern "win64" fn activate_stream(_this: *mut c_void, params: *const PropVariant, iid: *const Guid, out: *mut *mut c_void) -> i32 {
    if out.is_null() || iid.is_null() || params.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    let v = unsafe { params.read_unaligned() };
    if v.vt != VT_BLOB || (v.value[0] as u32 as usize) < std::mem::size_of::<StreamParams>() || v.value[1] == 0 {
        return E_INVALIDARG;
    }
    let p = unsafe { (v.value[1] as *const StreamParams).read_unaligned() };
    let wanted = unsafe { *iid };
    if wanted != IID_ISPATIAL_AUDIO_OBJECT_RENDER_STREAM && wanted != IID_ISPATIAL_AUDIO_OBJECT_RENDER_STREAM_BASE && wanted != IID_IUNKNOWN {
        return E_NOINTERFACE;
    }
    if p.format.is_null() || !unsafe { is_float(p.format, 1) } {
        return AUDCLNT_E_UNSUPPORTED_FORMAT;
    }
    if p.static_mask & !STATIC_KINDS != 0 || p.min_dynamic > p.max_dynamic || p.event == 0 {
        return E_INVALIDARG;
    }
    if p.max_dynamic > 0 {
        return SPTLAUDCLNT_E_NO_MORE_OBJECTS;
    }
    if !p.notify.is_null() {
        unsafe { unknown_add_ref(p.notify) };
    }
    let engine = Arc::new(Engine { state: Mutex::new(State { running: false, closed: false, updating: false, active: 0, passes: 0, signals: 0 }), wake: Condvar::new(), event: p.event, mask: p.static_mask, clock: AtomicBool::new(false) });
    unsafe { *out = make(Stream { engine, notify: p.notify as usize }) };
    S_OK
}

// ---- The client's object formats: one.

pub struct Formats;
#[repr(C)]
struct FormatsTable {
    base: Unknown,
    count: unsafe extern "win64" fn(*mut c_void, *mut u32) -> i32,
    format: unsafe extern "win64" fn(*mut c_void, u32, *mut *const WaveFormat) -> i32,
}
impl Class for Formats {
    type Table = FormatsTable;
    const TABLE: &'static FormatsTable = &FormatsTable { base: unknown::<Formats>(), count: formats_count, format: formats_format };
    const IIDS: &'static [Guid] = &[IID_IAUDIO_FORMAT_ENUMERATOR];
}
unsafe extern "win64" fn formats_count(_this: *mut c_void, out: *mut u32) -> i32 {
    unsafe { put(out, 1) }
}
/// The format itself (the enumerator's to keep: the caller does not free it).
unsafe extern "win64" fn formats_format(_this: *mut c_void, i: u32, out: *mut *const WaveFormat) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    if i != 0 {
        unsafe { *out = std::ptr::null() };
        return E_INVALIDARG;
    }
    unsafe { *out = &OBJECT_FORMAT };
    S_OK
}

// ---- A render stream and its clock.

/// What a stream and its objects share: whether it runs (its clock then sets the event each
/// pass), whether a pass is being written (between Begin and EndUpdatingAudioObjects), the
/// static kinds that have a live object, and counts of passes written and events set.
pub struct Engine {
    state: Mutex<State>,
    wake: Condvar,
    event: isize,
    mask: u32,
    /// Whether the clock thread was started (it is started at the first Start).
    clock: AtomicBool,
}
struct State {
    running: bool,
    /// The stream is gone: the clock thread ends.
    closed: bool,
    updating: bool,
    active: u32,
    passes: u64,
    signals: u64,
}
impl Engine {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The device's clock: while the stream runs, its event is set once every pass, on a fixed
/// schedule from its start (a late pass does not make later ones come early in a burst).
fn clock(engine: Arc<Engine>) {
    let mut next = Instant::now() + PASS;
    loop {
        let mut s = engine.lock();
        while !s.running && !s.closed {
            s = engine.wake.wait(s).unwrap_or_else(|e| e.into_inner());
            next = Instant::now() + PASS;
        }
        if s.closed {
            return;
        }
        let now = Instant::now();
        if next > now {
            s = engine.wake.wait_timeout(s, next - now).unwrap_or_else(|e| e.into_inner()).0;
            if s.closed {
                return;
            }
            if !s.running || Instant::now() < next {
                continue;
            }
        }
        s.signals += 1;
        drop(s);
        unsafe { crate::files::SetEvent(engine.event) };
        next += PASS;
        let now = Instant::now();
        if next <= now {
            next = now + PASS;
        }
    }
}

pub struct Stream {
    engine: Arc<Engine>,
    notify: usize,
}
impl Drop for Stream {
    fn drop(&mut self) {
        let mut s = self.engine.lock();
        s.closed = true;
        s.running = false;
        drop(s);
        self.engine.wake.notify_all();
        if self.notify != 0 {
            unsafe { unknown_release(self.notify as *mut c_void) };
        }
    }
}
#[repr(C)]
struct StreamTable {
    base: Unknown,
    available_dynamic: unsafe extern "win64" fn(*mut c_void, *mut u32) -> i32,
    service: unsafe extern "win64" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
    start: unsafe extern "win64" fn(*mut c_void) -> i32,
    stop: unsafe extern "win64" fn(*mut c_void) -> i32,
    reset: unsafe extern "win64" fn(*mut c_void) -> i32,
    begin: unsafe extern "win64" fn(*mut c_void, *mut u32, *mut u32) -> i32,
    end: unsafe extern "win64" fn(*mut c_void) -> i32,
    activate_object: unsafe extern "win64" fn(*mut c_void, u32, *mut *mut c_void) -> i32,
}
impl Class for Stream {
    type Table = StreamTable;
    const TABLE: &'static StreamTable = &StreamTable {
        base: unknown::<Stream>(),
        available_dynamic: stream_available_dynamic,
        service: stream_service,
        start: stream_start,
        stop: stream_stop,
        reset: stream_reset,
        begin: stream_begin,
        end: stream_end,
        activate_object: stream_activate_object,
    };
    const IIDS: &'static [Guid] = &[IID_ISPATIAL_AUDIO_OBJECT_RENDER_STREAM_BASE, IID_ISPATIAL_AUDIO_OBJECT_RENDER_STREAM];
}
unsafe extern "win64" fn stream_available_dynamic(_this: *mut c_void, out: *mut u32) -> i32 {
    unsafe { put(out, 0) }
}
/// No service of the stream is written here (it would be the metadata or clock interfaces).
unsafe extern "win64" fn stream_service(_this: *mut c_void, _iid: *const Guid, out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    E_NOINTERFACE
}
/// The stream runs: its event is set at the end of every pass from now on. Started already:
/// AUDCLNT_E_NOT_STOPPED.
unsafe extern "win64" fn stream_start(this: *mut c_void) -> i32 {
    let engine = unsafe { body::<Stream>(this) }.engine.clone();
    let mut s = engine.lock();
    if s.running {
        return AUDCLNT_E_NOT_STOPPED;
    }
    s.running = true;
    drop(s);
    engine.wake.notify_all();
    say_once(&format!("win: audio: the game's sound stream runs on a silent endpoint ({RATE} Hz, {PASS_FRAMES} frames a pass): its samples are taken at the real rate and dropped, since sound output is not written for Linux yet"));
    if !engine.clock.swap(true, Ordering::AcqRel) {
        let e = engine.clone();
        std::thread::Builder::new().name("audio clock".into()).spawn(move || clock(e)).expect("a thread for the audio clock");
    }
    S_OK
}
/// The stream stops: no more events. Stopped already: S_FALSE.
unsafe extern "win64" fn stream_stop(this: *mut c_void) -> i32 {
    let engine = &unsafe { body::<Stream>(this) }.engine;
    let mut s = engine.lock();
    if !s.running {
        return S_FALSE;
    }
    s.running = false;
    drop(s);
    engine.wake.notify_all();
    S_OK
}
/// A stopped stream's pending pass dropped; a running one cannot be: SPTLAUDCLNT_E_STREAM_NOT_STOPPED.
unsafe extern "win64" fn stream_reset(this: *mut c_void) -> i32 {
    let mut s = unsafe { body::<Stream>(this) }.engine.lock();
    if s.running {
        return SPTLAUDCLNT_E_STREAM_NOT_STOPPED;
    }
    s.updating = false;
    S_OK
}
/// A pass begins: no dynamic object is available, and the pass is PASS_FRAMES frames. A pass
/// already begun: SPTLAUDCLNT_E_OUT_OF_ORDER.
unsafe extern "win64" fn stream_begin(this: *mut c_void, dynamic: *mut u32, frames: *mut u32) -> i32 {
    if dynamic.is_null() || frames.is_null() {
        return E_POINTER;
    }
    let mut s = unsafe { body::<Stream>(this) }.engine.lock();
    if s.updating {
        return SPTLAUDCLNT_E_OUT_OF_ORDER;
    }
    s.updating = true;
    unsafe { (*dynamic, *frames) = (0, PASS_FRAMES) };
    S_OK
}
/// The pass is done: what the objects were given is taken (and, with no sound output, dropped).
unsafe extern "win64" fn stream_end(this: *mut c_void) -> i32 {
    let mut s = unsafe { body::<Stream>(this) }.engine.lock();
    if !s.updating {
        return SPTLAUDCLNT_E_OUT_OF_ORDER;
    }
    s.updating = false;
    s.passes += 1;
    S_OK
}
/// An object for one static kind of the stream's mask, once at a time
/// (SPTLAUDCLNT_E_OBJECT_ALREADY_ACTIVE while one lives); a kind outside the mask:
/// SPTLAUDCLNT_E_STATIC_OBJECT_NOT_AVAILABLE; a dynamic one: SPTLAUDCLNT_E_NO_MORE_OBJECTS.
unsafe extern "win64" fn stream_activate_object(this: *mut c_void, kind: u32, out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    let engine = unsafe { body::<Stream>(this) }.engine.clone();
    if kind == OBJECT_DYNAMIC {
        return SPTLAUDCLNT_E_NO_MORE_OBJECTS;
    }
    if kind == 0 || kind & !STATIC_KINDS != 0 || !kind.is_power_of_two() {
        return E_INVALIDARG;
    }
    if engine.mask & kind == 0 {
        return SPTLAUDCLNT_E_STATIC_OBJECT_NOT_AVAILABLE;
    }
    let mut s = engine.lock();
    if s.active & kind != 0 {
        return SPTLAUDCLNT_E_OBJECT_ALREADY_ACTIVE;
    }
    s.active |= kind;
    drop(s);
    let buffer = Box::into_raw(vec![0f32; PASS_FRAMES as usize].into_boxed_slice()) as *mut f32;
    unsafe { *out = make(AudioObject { engine, kind, buffer, ended: AtomicBool::new(false), volume: AtomicU32::new(1f32.to_bits()) }) };
    S_OK
}

// ---- An audio object of a stream.

pub struct AudioObject {
    engine: Arc<Engine>,
    kind: u32,
    /// One pass of mono samples, written by the program between Begin and End.
    buffer: *mut f32,
    ended: AtomicBool,
    volume: AtomicU32,
}
impl Drop for AudioObject {
    fn drop(&mut self) {
        self.engine.lock().active &= !self.kind;
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(self.buffer, PASS_FRAMES as usize)) });
    }
}
#[repr(C)]
struct ObjectTable {
    base: Unknown,
    buffer: unsafe extern "win64" fn(*mut c_void, *mut *mut u8, *mut u32) -> i32,
    end_of_stream: unsafe extern "win64" fn(*mut c_void, u32) -> i32,
    is_active: unsafe extern "win64" fn(*mut c_void, *mut i32) -> i32,
    kind: unsafe extern "win64" fn(*mut c_void, *mut u32) -> i32,
    set_position: unsafe extern "win64" fn(*mut c_void, f32, f32, f32) -> i32,
    set_volume: unsafe extern "win64" fn(*mut c_void, f32) -> i32,
}
impl Class for AudioObject {
    type Table = ObjectTable;
    const TABLE: &'static ObjectTable = &ObjectTable { base: unknown::<AudioObject>(), buffer: object_buffer, end_of_stream: object_end_of_stream, is_active: object_is_active, kind: object_kind, set_position: object_set_position, set_volume: object_set_volume };
    const IIDS: &'static [Guid] = &[IID_ISPATIAL_AUDIO_OBJECT_BASE, IID_ISPATIAL_AUDIO_OBJECT];
}
/// The pass's buffer (PASS_FRAMES mono float samples), only between Begin and End
/// (SPTLAUDCLNT_E_OUT_OF_ORDER outside); none once the object has ended
/// (SPTLAUDCLNT_E_RESOURCES_INVALIDATED).
unsafe extern "win64" fn object_buffer(this: *mut c_void, out: *mut *mut u8, bytes: *mut u32) -> i32 {
    if out.is_null() || bytes.is_null() {
        return E_POINTER;
    }
    let o = unsafe { body::<AudioObject>(this) };
    if !o.engine.lock().updating {
        return SPTLAUDCLNT_E_OUT_OF_ORDER;
    }
    if o.ended.load(Ordering::Acquire) {
        return SPTLAUDCLNT_E_RESOURCES_INVALIDATED;
    }
    unsafe { (*out, *bytes) = (o.buffer as *mut u8, PASS_FRAMES * 4) };
    S_OK
}
/// The object's last samples are in this pass: it is inactive from now on.
unsafe extern "win64" fn object_end_of_stream(this: *mut c_void, frames: u32) -> i32 {
    let o = unsafe { body::<AudioObject>(this) };
    if !o.engine.lock().updating {
        return SPTLAUDCLNT_E_OUT_OF_ORDER;
    }
    if frames > PASS_FRAMES {
        return E_INVALIDARG;
    }
    o.ended.store(true, Ordering::Release);
    S_OK
}
unsafe extern "win64" fn object_is_active(this: *mut c_void, out: *mut i32) -> i32 {
    unsafe { put(out, !body::<AudioObject>(this).ended.load(Ordering::Acquire) as i32) }
}
unsafe extern "win64" fn object_kind(this: *mut c_void, out: *mut u32) -> i32 {
    unsafe { put(out, body::<AudioObject>(this).kind) }
}
/// A static object stands where its speaker is: it cannot be moved.
unsafe extern "win64" fn object_set_position(_this: *mut c_void, _x: f32, _y: f32, _z: f32) -> i32 {
    SPTLAUDCLNT_E_PROPERTY_NOT_SUPPORTED
}
/// The object's volume, from 0 to 1 (kept; with no sound output it changes nothing heard).
unsafe extern "win64" fn object_set_volume(this: *mut c_void, volume: f32) -> i32 {
    if !(0.0..=1.0).contains(&volume) {
        return E_INVALIDARG;
    }
    unsafe { body::<AudioObject>(this) }.volume.store(volume.to_bits(), Ordering::Release);
    S_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Method `slot` of the COM object `o` (its table's entry), called with `args`.
    macro_rules! call {
        ($o:expr, $slot:expr, fn($($t:ty),*) -> $r:ty $(, $a:expr)*) => {{
            let o: *mut c_void = $o;
            let table = unsafe { *(o as *const *const usize) };
            let f: unsafe extern "win64" fn(*mut c_void $(, $t)*) -> $r = unsafe { std::mem::transmute(*table.add($slot)) };
            unsafe { f(o $(, $a)*) }
        }};
    }
    fn release_all(objects: &[*mut c_void]) {
        for &o in objects {
            call!(o, 2, fn() -> u32);
        }
    }
    fn refs(o: *mut c_void) -> u32 {
        call!(o, 1, fn() -> u32);
        call!(o, 2, fn() -> u32)
    }
    fn enumerator() -> *mut c_void {
        let mut e = std::ptr::null_mut();
        assert_eq!(unsafe { crate::com::CoCreateInstance(&CLSID_MMDEVICE_ENUMERATOR, std::ptr::null_mut(), 0x17, &IID_IMMDEVICE_ENUMERATOR, &mut e) }, S_OK);
        assert!(!e.is_null());
        e
    }
    fn endpoint() -> *mut c_void {
        let e = enumerator();
        let mut d = std::ptr::null_mut();
        assert_eq!(call!(e, 4, fn(u32, u32, *mut *mut c_void) -> i32, E_RENDER, 0, &mut d), S_OK);
        release_all(&[e]);
        d
    }
    fn activate_on(d: *mut c_void, iid: &Guid) -> (i32, *mut c_void) {
        let mut o = std::ptr::null_mut();
        let r = call!(d, 3, fn(*const Guid, u32, *const c_void, *mut *mut c_void) -> i32, iid, 1, std::ptr::null(), &mut o);
        (r, o)
    }

    #[test]
    fn guids_lie_in_memory_as_windows_lays_them() {
        // IID_IUnknown {00000000-0000-0000-C000-000000000046}.
        assert_eq!(IID_IUNKNOWN, [0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
        assert_eq!(&CLSID_MMDEVICE_ENUMERATOR[..8], &[0x95, 0x03, 0xde, 0xbc, 0x2f, 0xe5, 0x7c, 0x46]);
        assert_eq!((std::mem::size_of::<WaveFormat>(), std::mem::size_of::<WaveFormatExtensible>(), std::mem::size_of::<PropVariant>(), std::mem::size_of::<StreamParams>()), (18, 40, 24, 0x28));
    }

    #[test]
    fn the_enumerator_is_made_by_its_class_and_lists_one_render_endpoint() {
        let e = enumerator();
        let mut other = 7usize as *mut c_void;
        assert_eq!(unsafe { create_enumerator(e, &IID_IMMDEVICE_ENUMERATOR, &mut other) }, CLASS_E_NOAGGREGATION);
        assert!(other.is_null());
        assert_eq!(unsafe { create_enumerator(std::ptr::null_mut(), &IID_IMMDEVICE, &mut other) }, E_NOINTERFACE, "the enumerator is not an endpoint");
        // QueryInterface: itself and IUnknown, nothing else.
        let mut q = std::ptr::null_mut();
        assert_eq!(call!(e, 0, fn(*const Guid, *mut *mut c_void) -> i32, &IID_IUNKNOWN, &mut q), S_OK);
        assert_eq!(q, e);
        assert_eq!(refs(e), 2);
        release_all(&[q]);
        assert_eq!(call!(e, 0, fn(*const Guid, *mut *mut c_void) -> i32, &IID_IAUDIO_CLIENT, &mut q), E_NOINTERFACE);
        assert!(q.is_null());
        // Render and active: one endpoint; capture: none; no state asked: an error.
        for (flow, states, count) in [(E_RENDER, DEVICE_STATE_ACTIVE, 1), (E_ALL, 0xf, 1), (E_CAPTURE, DEVICE_STATE_ACTIVE, 0), (E_RENDER, 8, 0)] {
            let mut c = std::ptr::null_mut();
            assert_eq!(call!(e, 3, fn(u32, u32, *mut *mut c_void) -> i32, flow, states, &mut c), S_OK);
            let mut n = 9;
            assert_eq!(call!(c, 3, fn(*mut u32) -> i32, &mut n), S_OK);
            assert_eq!(n, count, "flow {flow} states {states}");
            let mut d = std::ptr::null_mut();
            assert_eq!(call!(c, 4, fn(u32, *mut *mut c_void) -> i32, 0, &mut d), if count == 1 { S_OK } else { E_INVALIDARG });
            if count == 1 {
                release_all(&[d]);
            }
            release_all(&[c]);
        }
        let mut c = std::ptr::null_mut();
        assert_eq!(call!(e, 3, fn(u32, u32, *mut *mut c_void) -> i32, E_RENDER, 0, &mut c), E_INVALIDARG);
        // The default endpoint, for each role; none for capture; an unknown role is an error.
        let mut d = std::ptr::null_mut();
        for role in 0..3 {
            assert_eq!(call!(e, 4, fn(u32, u32, *mut *mut c_void) -> i32, E_RENDER, role, &mut d), S_OK);
            release_all(&[d]);
        }
        assert_eq!(call!(e, 4, fn(u32, u32, *mut *mut c_void) -> i32, E_CAPTURE, 0, &mut d), E_NOTFOUND);
        assert!(d.is_null());
        assert_eq!(call!(e, 4, fn(u32, u32, *mut *mut c_void) -> i32, E_RENDER, 3, &mut d), E_INVALIDARG);
        // By identifier.
        let id: Vec<u16> = ENDPOINT_ID.encode_utf16().chain([0]).collect();
        assert_eq!(call!(e, 5, fn(*const u16, *mut *mut c_void) -> i32, id.as_ptr(), &mut d), S_OK);
        release_all(&[d]);
        let wrong: Vec<u16> = "{0.0.1.00000000}".encode_utf16().chain([0]).collect();
        assert_eq!(call!(e, 5, fn(*const u16, *mut *mut c_void) -> i32, wrong.as_ptr(), &mut d), E_NOTFOUND);
        release_all(&[e]);
    }

    #[test]
    fn a_notification_client_is_held_until_unregistered() {
        let e = enumerator();
        // Any COM object serves as the client: its count shows the enumerator's hold on it.
        let client = endpoint();
        assert_eq!(call!(e, 6, fn(*mut c_void) -> i32, client), S_OK);
        assert_eq!(refs(client), 2);
        assert_eq!(call!(e, 7, fn(*mut c_void) -> i32, client), S_OK);
        assert_eq!(refs(client), 1);
        assert_eq!(call!(e, 7, fn(*mut c_void) -> i32, client), E_NOTFOUND, "not registered now");
        assert_eq!(call!(e, 6, fn(*mut c_void) -> i32, client), S_OK);
        release_all(&[e]);
        assert_eq!(refs(client), 1, "the enumerator gave its hold back when it went");
        release_all(&[client]);
    }

    #[test]
    fn the_endpoint_names_itself_and_says_it_is_speakers() {
        let d = endpoint();
        let mut id = std::ptr::null_mut();
        assert_eq!(call!(d, 5, fn(*mut *mut u16) -> i32, &mut id), S_OK);
        assert_eq!(unsafe { crate::wide(id) }, ENDPOINT_ID);
        unsafe { crate::com::CoTaskMemFree(id as *mut c_void) };
        let mut state = 0;
        assert_eq!(call!(d, 6, fn(*mut u32) -> i32, &mut state), S_OK);
        assert_eq!(state, DEVICE_STATE_ACTIVE);
        let mut store = std::ptr::null_mut();
        assert_eq!(call!(d, 4, fn(u32, *mut *mut c_void) -> i32, 1, &mut store), E_ACCESSDENIED, "the store is not the program's to write");
        assert_eq!(call!(d, 4, fn(u32, *mut *mut c_void) -> i32, 0, &mut store), S_OK);
        let mut n = 0;
        assert_eq!(call!(store, 3, fn(*mut u32) -> i32, &mut n), S_OK);
        let mut key = PKEY_FRIENDLY_NAME;
        assert_eq!(call!(store, 4, fn(u32, *mut PropertyKey) -> i32, 0, &mut key), S_OK);
        assert_eq!((n, key), (2, PKEY_FORM_FACTOR));
        assert_eq!(call!(store, 4, fn(u32, *mut PropertyKey) -> i32, 2, &mut key), E_INVALIDARG);
        let mut v = PropVariant::default();
        assert_eq!(call!(store, 5, fn(*const PropertyKey, *mut PropVariant) -> i32, &PKEY_FORM_FACTOR, &mut v), S_OK);
        assert_eq!((v.vt, v.value[0]), (VT_UI4, SPEAKERS as u64));
        assert_eq!(unsafe { PropVariantClear(&mut v) }, S_OK);
        assert_eq!(call!(store, 5, fn(*const PropertyKey, *mut PropVariant) -> i32, &PKEY_FRIENDLY_NAME, &mut v), S_OK);
        assert_eq!((v.vt, unsafe { crate::wide(v.value[0] as *const u16) }), (VT_LPWSTR, FRIENDLY_NAME.to_string()));
        assert_eq!(unsafe { PropVariantClear(&mut v) }, S_OK);
        assert_eq!((v.vt, v.value), (VT_EMPTY, [0, 0]), "the string freed, the value empty");
        let other = PropertyKey { fmtid: PKEY_FORM_FACTOR.fmtid, pid: 9 };
        assert_eq!(call!(store, 5, fn(*const PropertyKey, *mut PropVariant) -> i32, &other, &mut v), S_OK);
        assert_eq!(v.vt, VT_EMPTY, "a key with no value: empty");
        assert_eq!(call!(store, 6, fn(*const PropertyKey, *const PropVariant) -> i32, &PKEY_FORM_FACTOR, &v), STG_E_ACCESSDENIED);
        // Other activations are not written.
        let (r, o) = activate_on(d, &IID_IMMDEVICE);
        assert_eq!((r, o.is_null()), (E_NOINTERFACE, true));
        release_all(&[store, d]);
    }

    #[test]
    fn prop_variant_clear_frees_what_the_value_owns() {
        let mut v = PropVariant { vt: VT_BLOB, reserved: [0; 3], value: [16, unsafe { crate::com::CoTaskMemAlloc(16) } as u64] };
        assert_eq!(unsafe { PropVariantClear(&mut v) }, S_OK);
        assert_eq!((v.vt, v.value), (VT_EMPTY, [0, 0]));
        let d = endpoint();
        let mut v = PropVariant { vt: VT_UNKNOWN, reserved: [0; 3], value: [d as u64, 0] };
        call!(d, 1, fn() -> u32);
        assert_eq!(unsafe { PropVariantClear(&mut v) }, S_OK);
        assert_eq!(refs(d), 1, "the interface was released once");
        release_all(&[d]);
        // A safe array (VT_ARRAY | VT_I4): not written, left alone.
        let mut v = PropVariant { vt: 0x2003, reserved: [0; 3], value: [5, 6] };
        assert_eq!(unsafe { PropVariantClear(&mut v) }, DISP_E_BADVARTYPE);
        assert_eq!((v.vt, v.value), (0x2003, [5, 6]));
        assert_eq!(unsafe { PropVariantClear(std::ptr::null_mut()) }, S_OK);
    }

    #[test]
    fn the_shared_mode_client_gives_its_formats_and_period() {
        let d = endpoint();
        let (r, c) = activate_on(d, &IID_IAUDIO_CLIENT);
        assert_eq!(r, S_OK);
        let mut f: *mut WaveFormat = std::ptr::null_mut();
        assert_eq!(call!(c, 8, fn(*mut *mut WaveFormat) -> i32, &mut f), S_OK);
        let x = unsafe { std::ptr::read_unaligned(f as *const WaveFormatExtensible) };
        let w = x.format;
        assert_eq!((w.tag, w.channels, w.rate, w.bits, w.block_align, w.bytes_per_sec, w.extra), (0xfffe, 2, 48_000, 32, 8, 384_000, 22));
        assert_eq!((x.valid_bits, x.channel_mask, x.sub_format), (32, 3, SUBTYPE_IEEE_FLOAT));
        // The mix format is supported as it is; another one has the mix format as its closest.
        let mut closest: *mut WaveFormat = 7usize as *mut WaveFormat;
        assert_eq!(call!(c, 7, fn(u32, *const WaveFormat, *mut *mut WaveFormat) -> i32, 0, f, &mut closest), S_OK);
        assert!(closest.is_null());
        let pcm = WaveFormat { tag: 1, channels: 2, rate: 44_100, bytes_per_sec: 176_400, block_align: 4, bits: 16, extra: 0 };
        assert_eq!(call!(c, 7, fn(u32, *const WaveFormat, *mut *mut WaveFormat) -> i32, 0, &pcm, &mut closest), S_FALSE);
        assert!(unsafe { is_float(closest, 2) });
        unsafe { crate::com::CoTaskMemFree(closest as *mut c_void) };
        assert_eq!(call!(c, 7, fn(u32, *const WaveFormat, *mut *mut WaveFormat) -> i32, 1, &pcm, std::ptr::null_mut()), AUDCLNT_E_UNSUPPORTED_FORMAT);
        unsafe { crate::com::CoTaskMemFree(f as *mut c_void) };
        let (mut period, mut least) = (0i64, 0i64);
        assert_eq!(call!(c, 9, fn(*mut i64, *mut i64) -> i32, &mut period, &mut least), S_OK);
        assert_eq!((period, least), (100_000, 30_000));
        // No shared-mode stream: Initialize is not written, and the rest say "not initialized".
        assert_eq!(call!(c, 3, fn(u32, u32, i64, i64, *const WaveFormat, *const Guid) -> i32, 0, 0, 100_000, 0, &pcm, std::ptr::null()), E_NOTIMPL);
        assert_eq!(call!(c, 10, fn() -> i32), AUDCLNT_E_NOT_INITIALIZED);
        let mut n = 0u32;
        assert_eq!(call!(c, 4, fn(*mut u32) -> i32, &mut n), AUDCLNT_E_NOT_INITIALIZED);
        release_all(&[c, d]);
    }

    #[test]
    fn the_spatial_client_offers_a_stereo_bed_of_mono_float_objects() {
        let d = endpoint();
        let (r, s) = activate_on(d, &IID_ISPATIAL_AUDIO_CLIENT);
        assert_eq!(r, S_OK);
        let mut mask = 0;
        assert_eq!(call!(s, 4, fn(*mut u32) -> i32, &mut mask), S_OK);
        assert_eq!(mask, OBJECT_FRONT_LEFT | OBJECT_FRONT_RIGHT);
        let mut n = 9;
        assert_eq!(call!(s, 5, fn(*mut u32) -> i32, &mut n), S_OK);
        assert_eq!(n, 0, "no dynamic objects");
        let mut formats = std::ptr::null_mut();
        assert_eq!(call!(s, 6, fn(*mut *mut c_void) -> i32, &mut formats), S_OK);
        assert_eq!(call!(formats, 3, fn(*mut u32) -> i32, &mut n), S_OK);
        let mut f: *const WaveFormat = std::ptr::null();
        assert_eq!(call!(formats, 4, fn(u32, *mut *const WaveFormat) -> i32, 0, &mut f), S_OK);
        assert_eq!(call!(formats, 4, fn(u32, *mut *const WaveFormat) -> i32, 1, &mut f), E_INVALIDARG);
        assert_eq!(call!(formats, 4, fn(u32, *mut *const WaveFormat) -> i32, 0, &mut f), S_OK);
        let w = unsafe { std::ptr::read_unaligned(f) };
        assert_eq!((n, w.tag, w.channels, w.rate, w.bits, w.block_align), (1, 3, 1, 48_000, 32, 4));
        assert_eq!(call!(s, 8, fn(*const WaveFormat) -> i32, f), S_OK);
        let mut frames = 0;
        assert_eq!(call!(s, 7, fn(*const WaveFormat, *mut u32) -> i32, f, &mut frames), S_OK);
        assert_eq!(frames, PASS_FRAMES);
        let stereo = mix_format();
        assert_eq!(call!(s, 8, fn(*const WaveFormat) -> i32, &stereo as *const _ as *const WaveFormat), AUDCLNT_E_UNSUPPORTED_FORMAT);
        // Speaker directions: unit length, front left to the left and ahead.
        let (mut x, mut y, mut z) = (0f32, 0f32, 0f32);
        assert_eq!(call!(s, 3, fn(u32, *mut f32, *mut f32, *mut f32) -> i32, OBJECT_FRONT_LEFT, &mut x, &mut y, &mut z), S_OK);
        assert!(x < 0.0 && y == 0.0 && z < 0.0 && ((x * x + z * z).sqrt() - 1.0).abs() < 1e-6, "{x} {y} {z}");
        assert_eq!(call!(s, 3, fn(u32, *mut f32, *mut f32, *mut f32) -> i32, OBJECT_FRONT_RIGHT | OBJECT_FRONT_LEFT, &mut x, &mut y, &mut z), E_INVALIDARG);
        for k in 1..18 {
            let p = object_position(1 << k).unwrap();
            let len = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            assert!(if 1 << k == 0x10 { len == 0.0 } else { (len - 1.0).abs() < 1e-5 }, "kind {:#x}: {p:?}", 1 << k);
        }
        assert_eq!(call!(s, 9, fn(*const Guid, *const PropVariant) -> i32, &IID_ISPATIAL_AUDIO_OBJECT_RENDER_STREAM, std::ptr::null()), S_OK);
        assert_eq!(call!(s, 9, fn(*const Guid, *const PropVariant) -> i32, &IID_IAUDIO_CLIENT, std::ptr::null()), SPTLAUDCLNT_E_STREAM_NOT_AVAILABLE);
        release_all(&[formats, s, d]);
    }

    /// A Spatial Audio client and the activation of a stream with `p`.
    fn stream_with(p: &StreamParams) -> (i32, *mut c_void, *mut c_void, *mut c_void) {
        let d = endpoint();
        let (_, s) = activate_on(d, &IID_ISPATIAL_AUDIO_CLIENT);
        let v = PropVariant { vt: VT_BLOB, reserved: [0; 3], value: [std::mem::size_of::<StreamParams>() as u64, p as *const StreamParams as u64] };
        let mut st = std::ptr::null_mut();
        let r = call!(s, 10, fn(*const PropVariant, *const Guid, *mut *mut c_void) -> i32, &v, &IID_ISPATIAL_AUDIO_OBJECT_RENDER_STREAM, &mut st);
        (r, d, s, st)
    }

    #[test]
    fn a_stream_is_activated_only_with_what_the_endpoint_can_give() {
        let event = unsafe { crate::files::CreateEventW(0, 0, 0, std::ptr::null()) };
        let good = StreamParams { format: &OBJECT_FORMAT, static_mask: NATIVE_STATIC, min_dynamic: 0, max_dynamic: 0, category: 6, event, notify: std::ptr::null_mut() };
        let stereo = mix_format();
        for (p, want) in [
            (StreamParams { event: 0, ..good }, E_INVALIDARG),
            (StreamParams { max_dynamic: 4, ..good }, SPTLAUDCLNT_E_NO_MORE_OBJECTS),
            (StreamParams { static_mask: NATIVE_STATIC | OBJECT_DYNAMIC, ..good }, E_INVALIDARG),
            (StreamParams { format: &stereo as *const _ as *const WaveFormat, ..good }, AUDCLNT_E_UNSUPPORTED_FORMAT),
            (good, S_OK),
        ] {
            let (r, d, s, st) = stream_with(&p);
            assert_eq!(r, want);
            assert_eq!(st.is_null(), want != S_OK);
            if !st.is_null() {
                release_all(&[st]);
            }
            release_all(&[s, d]);
        }
        // Not a blob: refused.
        let d = endpoint();
        let (_, s) = activate_on(d, &IID_ISPATIAL_AUDIO_CLIENT);
        let v = PropVariant { vt: VT_UI4, reserved: [0; 3], value: [1, 0] };
        let mut st = std::ptr::null_mut();
        assert_eq!(call!(s, 10, fn(*const PropVariant, *const Guid, *mut *mut c_void) -> i32, &v, &IID_ISPATIAL_AUDIO_OBJECT_RENDER_STREAM, &mut st), E_INVALIDARG);
        release_all(&[s, d]);
        unsafe { crate::files::CloseHandle(event) };
    }

    #[test]
    fn a_started_stream_sets_its_event_each_pass_and_takes_each_pass_written() {
        let event = unsafe { crate::files::CreateEventW(0, 0, 0, std::ptr::null()) };
        // The notification object is held while the stream lives (any COM object serves).
        let notify = endpoint();
        let p = StreamParams { format: &OBJECT_FORMAT, static_mask: NATIVE_STATIC | OBJECT_FRONT_CENTER, min_dynamic: 0, max_dynamic: 0, category: 6, event, notify };
        let (r, d, s, st) = stream_with(&p);
        assert_eq!(r, S_OK);
        assert_eq!(refs(notify), 2);
        // Objects: one per static kind of the mask at a time.
        let mut fl = std::ptr::null_mut();
        assert_eq!(call!(st, 10, fn(u32, *mut *mut c_void) -> i32, OBJECT_FRONT_LEFT, &mut fl), S_OK);
        let mut again = std::ptr::null_mut();
        assert_eq!(call!(st, 10, fn(u32, *mut *mut c_void) -> i32, OBJECT_FRONT_LEFT, &mut again), SPTLAUDCLNT_E_OBJECT_ALREADY_ACTIVE);
        assert_eq!(call!(st, 10, fn(u32, *mut *mut c_void) -> i32, 0x20, &mut again), SPTLAUDCLNT_E_STATIC_OBJECT_NOT_AVAILABLE, "side left is not in the mask");
        assert_eq!(call!(st, 10, fn(u32, *mut *mut c_void) -> i32, OBJECT_DYNAMIC, &mut again), SPTLAUDCLNT_E_NO_MORE_OBJECTS);
        let mut kind = 0;
        assert_eq!(call!(fl, 6, fn(*mut u32) -> i32, &mut kind), S_OK);
        assert_eq!(kind, OBJECT_FRONT_LEFT);
        assert_eq!(call!(fl, 7, fn(f32, f32, f32) -> i32, 1.0, 0.0, 0.0), SPTLAUDCLNT_E_PROPERTY_NOT_SUPPORTED);
        assert_eq!(call!(fl, 8, fn(f32) -> i32, 0.5), S_OK);
        assert_eq!(call!(fl, 8, fn(f32) -> i32, 1.5), E_INVALIDARG);
        // A pass: the buffer only between Begin and End.
        let (mut buf, mut bytes) = (std::ptr::null_mut::<u8>(), 0u32);
        assert_eq!(call!(fl, 3, fn(*mut *mut u8, *mut u32) -> i32, &mut buf, &mut bytes), SPTLAUDCLNT_E_OUT_OF_ORDER);
        assert_eq!(call!(st, 9, fn() -> i32), SPTLAUDCLNT_E_OUT_OF_ORDER, "no pass begun");
        let (mut dynamic, mut frames) = (9u32, 0u32);
        assert_eq!(call!(st, 8, fn(*mut u32, *mut u32) -> i32, &mut dynamic, &mut frames), S_OK);
        assert_eq!((dynamic, frames), (0, PASS_FRAMES));
        assert_eq!(call!(st, 8, fn(*mut u32, *mut u32) -> i32, &mut dynamic, &mut frames), SPTLAUDCLNT_E_OUT_OF_ORDER);
        assert_eq!(call!(fl, 3, fn(*mut *mut u8, *mut u32) -> i32, &mut buf, &mut bytes), S_OK);
        assert_eq!(bytes, PASS_FRAMES * 4);
        unsafe { std::slice::from_raw_parts_mut(buf as *mut f32, PASS_FRAMES as usize) }.fill(0.25);
        assert_eq!(call!(st, 9, fn() -> i32), S_OK);
        // Released, the object's kind can be had again.
        release_all(&[fl]);
        assert_eq!(call!(st, 10, fn(u32, *mut *mut c_void) -> i32, OBJECT_FRONT_LEFT, &mut fl), S_OK);
        // Ended, an object gives no more buffers and is inactive.
        assert_eq!(call!(st, 8, fn(*mut u32, *mut u32) -> i32, &mut dynamic, &mut frames), S_OK);
        assert_eq!(call!(fl, 4, fn(u32) -> i32, 100), S_OK);
        let mut active = 1;
        assert_eq!(call!(fl, 5, fn(*mut i32) -> i32, &mut active), S_OK);
        assert_eq!(active, 0);
        assert_eq!(call!(fl, 3, fn(*mut *mut u8, *mut u32) -> i32, &mut buf, &mut bytes), SPTLAUDCLNT_E_RESOURCES_INVALIDATED);
        assert_eq!(call!(st, 9, fn() -> i32), S_OK);
        release_all(&[fl]);

        // Not started: no event.
        assert_eq!(unsafe { crate::files::WaitForSingleObject(event, 50) }, crate::files::WAIT_TIMEOUT);
        assert_eq!(call!(st, 7, fn() -> i32), S_OK, "a stopped stream is reset");
        assert_eq!(call!(st, 6, fn() -> i32), S_FALSE, "stopped already");
        assert_eq!(call!(st, 5, fn() -> i32), S_OK);
        assert_eq!(call!(st, 5, fn() -> i32), AUDCLNT_E_NOT_STOPPED);
        assert_eq!(call!(st, 7, fn() -> i32), SPTLAUDCLNT_E_STREAM_NOT_STOPPED);
        // Started: an event each pass of 10 ms. Over 300 ms about 30 come (counted loosely: a
        // busy machine delays some, and a late pass is not made up for in a burst).
        let t = Instant::now();
        let mut n = 0;
        while t.elapsed() < Duration::from_millis(300) {
            if unsafe { crate::files::WaitForSingleObject(event, 100) } == crate::files::WAIT_OBJECT_0 {
                n += 1;
            }
        }
        assert!((10..=32).contains(&n), "{n} events in 300 ms");
        assert_eq!(call!(st, 6, fn() -> i32), S_OK);
        std::thread::sleep(Duration::from_millis(30));
        unsafe { crate::files::ResetEvent(event) };
        assert_eq!(unsafe { crate::files::WaitForSingleObject(event, 60) }, crate::files::WAIT_TIMEOUT, "stopped: no more events");
        // Gone: the clock ends with the stream and the notification object is given back.
        let engine = Arc::downgrade(&unsafe { body::<Stream>(st) }.engine);
        assert_eq!(call!(st, 5, fn() -> i32), S_OK);
        release_all(&[st]);
        let t = Instant::now();
        while engine.strong_count() > 0 && t.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(engine.strong_count(), 0, "the clock thread let go of the stream");
        assert_eq!(refs(notify), 1);
        release_all(&[notify, s, d]);
        unsafe { crate::files::CloseHandle(event) };
    }
}
