//! `windows::core`: results and errors, GUIDs, strings, and the root of COM (`IUnknown`,
//! `Interface`), as far as the runtime's crates use them.

use crate::object::Object;
use std::ffi::c_void;
use std::ptr::NonNull;

pub type Result<T> = std::result::Result<T, Error>;

/// A COM result code: negative is a failure.
#[repr(transparent)]
#[derive(Clone, Copy, Default, Eq, PartialEq, Hash)]
#[must_use]
pub struct HRESULT(pub i32);

impl HRESULT {
    pub const fn is_ok(self) -> bool {
        self.0 >= 0
    }
    pub const fn is_err(self) -> bool {
        !self.is_ok()
    }
    /// Nothing for a success; a failure ends the caller's thread with the code (as `Result`'s
    /// `unwrap` does).
    #[track_caller]
    pub fn unwrap(self) {
        assert!(self.is_ok(), "HRESULT 0x{:X}", self.0);
    }
    /// The code as a result: a failure becomes its `Error`.
    pub fn ok(self) -> Result<()> {
        if self.is_ok() { Ok(()) } else { Err(Error::from_hresult(self)) }
    }
    /// A Win32 error code as an HRESULT (HRESULT_FROM_WIN32): facility 7 over its low 16 bits.
    pub const fn from_win32(error: u32) -> Self {
        Self(if error as i32 <= 0 { error } else { (error & 0x0000_FFFF) | (7 << 16) | 0x8000_0000 } as i32)
    }
    /// The code's text. Windows keeps a table for every code (FormatMessage); here only the
    /// ones this port itself produces are known, and any other reads as empty.
    pub fn message(self) -> String {
        let text = match self.0 as u32 {
            0x8000_4001 => "Not implemented",
            0x8000_4002 => "No such interface supported",
            0x8000_4005 => "Unspecified error",
            0x8001_0106 => "Cannot change thread mode after it is set.",
            0x8004_0110 => "Class does not support aggregation (or class object is remote)",
            0x8004_0154 => "Class not registered",
            0x8007_0005 => "Access is denied.",
            0x8007_0006 => "The handle is invalid.",
            0x8007_0008 => "Not enough memory resources are available to process this command.",
            0x8007_0032 => "The request is not supported.",
            0x8007_0057 => "The parameter is incorrect.",
            0x8007_0078 => "This function is not supported on this system.",
            0x8007_007E => "The specified module could not be found.",
            0x8007_007F => "The specified procedure could not be found.",
            0x8007_01E7 => "Attempt to access invalid address.",
            0x8007_046C => "The base address or the file offset specified does not have the proper alignment.",
            0x8007_0490 => "Element not found.",
            _ => "",
        };
        text.to_string()
    }
}
impl std::fmt::Display for HRESULT {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:#010X}", self.0)
    }
}
impl std::fmt::Debug for HRESULT {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HRESULT({self})")
    }
}

/// A failed call: its code, and either the text its maker gave it or, for a call this port has
/// not written yet, which call and over what it is owed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    code: HRESULT,
    owed: Option<(&'static str, &'static str)>,
    /// The maker's own text (`Error::new`); empty: none.
    said: String,
}

impl Error {
    pub const fn from_hresult(code: HRESULT) -> Self {
        Self { code, owed: None, said: String::new() }
    }
    /// An error with a text of the caller's own, which its message then is.
    pub fn new<T: AsRef<str>>(code: HRESULT, message: T) -> Self {
        Self { code, owed: None, said: message.as_ref().to_string() }
    }
    /// The calling thread's last error (GetLastError) as an error.
    pub fn from_thread() -> Self {
        Self::from_hresult(HRESULT::from_win32(unsafe { win::process::GetLastError() }))
    }
    /// E_NOTIMPL for `what`, a call not yet written over Vulkan: the error's text names it, so
    /// a log line that prints the error says what the port still owes.
    pub(crate) const fn not_yet(what: &'static str) -> Self {
        Self { code: HRESULT(0x8000_4001u32 as i32), owed: Some((what, "over Vulkan")), said: String::new() }
    }
    /// E_NOTIMPL for `what`, a call of a Windows subsystem this port has not written for Linux
    /// and for which Windows itself has no "it is missing" answer to give: the text names it.
    pub(crate) const fn not_for_linux(what: &'static str) -> Self {
        Self { code: HRESULT(0x8000_4001u32 as i32), owed: Some((what, "for Linux")), said: String::new() }
    }
    pub const fn code(&self) -> HRESULT {
        self.code
    }
    pub fn message(&self) -> String {
        match self.owed {
            Some((what, over)) => format!("{what} is not yet written {over}"),
            None if !self.said.is_empty() => self.said.clone(),
            None => self.code.message(),
        }
    }
}
impl From<HRESULT> for Error {
    fn from(code: HRESULT) -> Self {
        Self::from_hresult(code)
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = self.message();
        if message.is_empty() { write!(f, "{}", self.code) } else { write!(f, "{message} ({})", self.code) }
    }
}
impl std::error::Error for Error {}

/// A Win32 truth value: 0 is false.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BOOL(pub i32);

impl BOOL {
    pub const fn as_bool(self) -> bool {
        self.0 != 0
    }
    /// True, or the thread's last error.
    pub fn ok(self) -> Result<()> {
        if self.as_bool() { Ok(()) } else { Err(Error::from_thread()) }
    }
}
impl From<bool> for BOOL {
    fn from(b: bool) -> Self {
        Self(b as i32)
    }
}
impl From<BOOL> for bool {
    fn from(b: BOOL) -> Self {
        b.as_bool()
    }
}

/// A globally unique identifier, in Windows' layout.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct GUID {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

impl GUID {
    /// From the 128 bits as they are written, `0xdddddddd_dddd_dddd_dddd_dddddddddddd`.
    pub const fn from_u128(uuid: u128) -> Self {
        Self { data1: (uuid >> 96) as u32, data2: (uuid >> 80 & 0xffff) as u16, data3: (uuid >> 64 & 0xffff) as u16, data4: (uuid as u64).to_be_bytes() }
    }
    /// From its four fields as they lie in memory.
    pub const fn from_values(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Self {
        Self { data1, data2, data3, data4 }
    }
    /// The identifier of all zeros.
    pub const fn zeroed() -> Self {
        Self { data1: 0, data2: 0, data3: 0, data4: [0; 8] }
    }
    pub const fn to_u128(&self) -> u128 {
        ((self.data1 as u128) << 96) + ((self.data2 as u128) << 80) + ((self.data3 as u128) << 64) + u64::from_be_bytes(self.data4) as u128
    }
}
impl std::fmt::Debug for GUID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let d = self.data4;
        write!(f, "{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}", self.data1, self.data2, self.data3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7])
    }
}

/// A pointer to a constant NUL-ended UTF-16 string; null is "no string".
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PCWSTR(pub *const u16);

impl PCWSTR {
    pub const fn from_raw(ptr: *const u16) -> Self {
        Self(ptr)
    }
    pub const fn null() -> Self {
        Self(std::ptr::null())
    }
    pub const fn as_ptr(&self) -> *const u16 {
        self.0
    }
    pub fn is_null(&self) -> bool {
        self.0.is_null()
    }
    /// The text up to its NUL, the NUL not counted.
    ///
    /// # Safety
    /// The pointer must be to a NUL-ended UTF-16 string that lives as long as the slice is used.
    pub unsafe fn as_wide(&self) -> &[u16] {
        let mut n = 0;
        while unsafe { *self.0.add(n) } != 0 {
            n += 1;
        }
        unsafe { std::slice::from_raw_parts(self.0, n) }
    }
    /// The text as a `String`, or what in it is not UTF-16.
    ///
    /// # Safety
    /// As `as_wide`.
    pub unsafe fn to_string(&self) -> std::result::Result<String, std::string::FromUtf16Error> {
        String::from_utf16(unsafe { self.as_wide() })
    }
}

impl Default for PCWSTR {
    fn default() -> Self {
        Self::null()
    }
}

/// A pointer to a constant NUL-ended string of bytes (ANSI or UTF-8); null is "no string".
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PCSTR(pub *const u8);

impl PCSTR {
    pub const fn from_raw(ptr: *const u8) -> Self {
        Self(ptr)
    }
    pub const fn null() -> Self {
        Self(std::ptr::null())
    }
    pub const fn as_ptr(&self) -> *const u8 {
        self.0
    }
    pub fn is_null(&self) -> bool {
        self.0.is_null()
    }
    /// The bytes up to the NUL, the NUL not counted.
    ///
    /// # Safety
    /// The pointer must be to a NUL-ended string that lives as long as the slice is used.
    pub unsafe fn as_bytes(&self) -> &[u8] {
        unsafe { std::ffi::CStr::from_ptr(self.0 as *const std::ffi::c_char) }.to_bytes()
    }
    /// The text for printing, bytes that are not UTF-8 shown as the replacement character.
    ///
    /// # Safety
    /// As `as_bytes`.
    pub unsafe fn display(&self) -> impl std::fmt::Display + '_ {
        String::from_utf8_lossy(unsafe { self.as_bytes() })
    }
    /// The text as a `String`, or what in it is not UTF-8.
    ///
    /// # Safety
    /// As `as_bytes`.
    pub unsafe fn to_string(&self) -> std::result::Result<String, std::string::FromUtf8Error> {
        String::from_utf8(unsafe { self.as_bytes() }.to_vec())
    }
}
impl Default for PCSTR {
    fn default() -> Self {
        Self::null()
    }
}

/// A literal as a NUL-ended byte string (`windows::core::s!`): the literal with a NUL after it,
/// in the program's constant data.
#[macro_export]
macro_rules! s {
    ($s:literal) => {
        $crate::core::PCSTR::from_raw(::core::concat!($s, '\0').as_ptr())
    };
}
pub use crate::s;

/// The UTF-16 units of `s` with a NUL after them, made while the program is compiled: `N` is
/// their count with the NUL (`utf16_len(s) + 1`).
#[doc(hidden)]
pub const fn utf16<const N: usize>(s: &str) -> [u16; N] {
    let b = s.as_bytes();
    let (mut out, mut i, mut o) = ([0u16; N], 0, 0);
    while i < b.len() {
        // One code point from its UTF-8 bytes (a `str` is always well formed).
        let (c, n) = match b[i] {
            x if x < 0x80 => (x as u32, 1),
            x if x < 0xE0 => ((x as u32 & 0x1F) << 6 | (b[i + 1] as u32 & 0x3F), 2),
            x if x < 0xF0 => ((x as u32 & 0x0F) << 12 | (b[i + 1] as u32 & 0x3F) << 6 | (b[i + 2] as u32 & 0x3F), 3),
            x => ((x as u32 & 0x07) << 18 | (b[i + 1] as u32 & 0x3F) << 12 | (b[i + 2] as u32 & 0x3F) << 6 | (b[i + 3] as u32 & 0x3F), 4),
        };
        i += n;
        if c < 0x1_0000 {
            out[o] = c as u16;
            o += 1;
        } else {
            out[o] = (0xD800 + ((c - 0x1_0000) >> 10)) as u16;
            out[o + 1] = (0xDC00 + ((c - 0x1_0000) & 0x3FF)) as u16;
            o += 2;
        }
    }
    out
}
/// How many UTF-16 units `s` is.
#[doc(hidden)]
pub const fn utf16_len(s: &str) -> usize {
    let b = s.as_bytes();
    let (mut i, mut n) = (0, 0);
    while i < b.len() {
        // A unit for each code point's first byte, and one more for a code point of four bytes.
        if b[i] & 0xC0 != 0x80 {
            n += if b[i] >= 0xF0 { 2 } else { 1 };
        }
        i += 1;
    }
    n
}

/// A literal as a NUL-ended UTF-16 string (`windows::core::w!`), in the program's constant data.
#[macro_export]
macro_rules! w {
    ($s:literal) => {{
        const N: usize = $crate::core::utf16_len($s) + 1;
        static W: [u16; N] = $crate::core::utf16::<N>($s);
        $crate::core::PCWSTR::from_raw(W.as_ptr())
    }};
}
pub use crate::w;

/// A WinRT string: UTF-16 text of a known length, immutable once made. On Windows it is a
/// counted block the system shares between holders; here it is the text itself, since nothing
/// on Linux takes one across a boundary. As on Windows a NUL follows the text in memory
/// (`as_ptr` is read as a NUL-ended string): the vector is the text and that NUL, or, for the
/// empty string, nothing at all.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct HSTRING(Vec<u16>);

impl HSTRING {
    pub const fn new() -> Self {
        Self(Vec::new())
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Its length in UTF-16 units, the NUL after it not counted.
    pub fn len(&self) -> usize {
        self.0.len().saturating_sub(1)
    }
    pub fn as_wide(&self) -> &[u16] {
        &self.0[..self.len()]
    }
    /// The text as a NUL-ended string, good while the string lives; the empty string is a
    /// pointer to a NUL of the program's own.
    pub fn as_ptr(&self) -> *const u16 {
        static EMPTY: u16 = 0;
        if self.0.is_empty() { &EMPTY } else { self.0.as_ptr() }
    }
    pub fn to_string_lossy(&self) -> String {
        String::from_utf16_lossy(self.as_wide())
    }
}
impl From<&str> for HSTRING {
    fn from(s: &str) -> Self {
        if s.is_empty() { Self::new() } else { Self(s.encode_utf16().chain([0]).collect()) }
    }
}
impl From<String> for HSTRING {
    fn from(s: String) -> Self {
        Self::from(s.as_str())
    }
}
impl From<&String> for HSTRING {
    fn from(s: &String) -> Self {
        Self::from(s.as_str())
    }
}
impl std::fmt::Display for HSTRING {
    /// The text, with what is not valid UTF-16 shown as the replacement character.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_string_lossy())
    }
}
impl std::fmt::Debug for HSTRING {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.to_string_lossy())
    }
}

/// The three functions every COM object starts with, in the layout a COM pointer points at.
#[repr(C)]
pub struct IUnknown_Vtbl {
    pub QueryInterface: unsafe extern "system" fn(this: *mut c_void, iid: *const GUID, interface: *mut *mut c_void) -> HRESULT,
    pub AddRef: unsafe extern "system" fn(this: *mut c_void) -> u32,
    pub Release: unsafe extern "system" fn(this: *mut c_void) -> u32,
}

/// A reference to any COM object: cloning takes one more (AddRef), dropping gives one back
/// (Release), both through the object's own table, as COM does it. The object is either one
/// of this crate's own (a Direct3D 12 or DXGI object, `object.rs`, laid out as a COM object:
/// its first word its table's address) or one a crate of the runtime wrote by hand (the
/// ledger's tag), given with `IUnknown::from_raw`.
#[repr(transparent)]
#[derive(Debug)]
pub struct IUnknown(NonNull<c_void>);

// A COM object of the kinds held here is free-threaded, as Direct3D's are: its count is atomic
// and its methods may be called from any thread (the bindings say the same of theirs).
unsafe impl Send for IUnknown {}
unsafe impl Sync for IUnknown {}

impl IUnknown {
    /// The table of the COM object at `p`.
    unsafe fn table<'a>(p: NonNull<c_void>) -> &'a IUnknown_Vtbl {
        unsafe { &**(p.as_ptr() as *const *const IUnknown_Vtbl) }
    }

    /// Takes over one reference to the COM object at `raw`: no AddRef is made, and the drop
    /// releases it.
    ///
    /// # Safety
    /// `raw` must point at a live COM object (its first word its table's address) whose
    /// reference the caller owns.
    pub unsafe fn from_raw(raw: *mut c_void) -> Self {
        Self(NonNull::new(raw).expect("IUnknown::from_raw: a null COM pointer"))
    }

    /// The COM pointer.
    pub fn as_raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }

    /// This crate's object behind the reference, when it is one.
    pub(crate) fn ours(&self) -> Option<&Object> {
        unsafe { Object::at(self.0.as_ptr()) }
    }
}

impl Clone for IUnknown {
    /// One more reference: for one of this crate's objects straight to its count (some of its
    /// tables are in Windows' calling convention, `object::IUnknown_Vtbl_Windows`), else
    /// through the object's own table.
    fn clone(&self) -> Self {
        if self.ours().is_some() {
            unsafe { crate::object::add_ref(self.0.as_ptr()) };
        } else {
            unsafe { (Self::table(self.0).AddRef)(self.0.as_ptr()) };
        }
        Self(self.0)
    }
}
impl Drop for IUnknown {
    /// The reference given back, as `clone` takes one.
    fn drop(&mut self) {
        if self.ours().is_some() {
            unsafe { crate::object::release(self.0.as_ptr()) };
        } else {
            unsafe { (Self::table(self.0).Release)(self.0.as_ptr()) };
        }
    }
}
impl PartialEq for IUnknown {
    /// The same object, as COM compares identities.
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl Eq for IUnknown {}

/// A COM interface: a typed reference to an object, with the identifier it is asked by.
pub trait Interface: Sized + Clone {
    const IID: GUID;

    /// The interface's table of functions, in COM's layout: what a COM pointer's first word
    /// points at. Of this crate's interfaces, the ones the runtime calls through their tables
    /// have theirs laid out in Direct3D's own slot order; the others have the root's three.
    #[doc(hidden)]
    type Vtable;

    /// The COM pointer: the object's address, whose first word is its table's.
    fn as_raw(&self) -> *mut c_void;

    /// The COM pointer, the reference going with it: its taker gives it back (`from_raw`).
    fn into_raw(self) -> *mut c_void {
        let raw = self.as_raw();
        std::mem::forget(self);
        raw
    }

    /// The object's table.
    #[doc(hidden)]
    fn vtable(&self) -> &Self::Vtable {
        unsafe { &**(self.as_raw() as *const *const Self::Vtable) }
    }

    /// One more reference to the object, with no type.
    #[doc(hidden)]
    fn unknown(&self) -> IUnknown;

    /// The reference typed as this interface, when the object behind it answers it.
    #[doc(hidden)]
    fn from_unknown(unknown: IUnknown) -> Option<Self>;

    /// Takes over one reference to the COM object at `raw`, typed as this interface. An
    /// interface of this crate is either one of its own objects' or the name of something not
    /// yet written for Linux: an object in memory that is not this crate's, or not of a kind
    /// that has the interface, cannot be held as one. Nothing on Linux gives such a pointer
    /// (the libraries that would make the object do not load), so then the call cannot be
    /// answered and ends the run saying so, after giving the reference back.
    ///
    /// # Safety
    /// `raw` must point at a live COM object whose reference the caller owns.
    unsafe fn from_raw(raw: *mut c_void) -> Self {
        Self::from_unknown(unsafe { IUnknown::from_raw(raw) }).unwrap_or_else(|| panic!("Interface::from_raw: a COM object in memory cannot be held as {} on Linux", std::any::type_name::<Self>()))
    }

    /// The COM pointer at `raw` read as this interface, no reference taken: None for null, and
    /// for an interface that is a name only (no object can be one).
    ///
    /// # Safety
    /// `*raw` must be null or point at a live COM object that has this interface, and stay so
    /// for as long as the borrow is used.
    unsafe fn from_raw_borrowed(raw: &*mut c_void) -> Option<&Self>;

    /// The same object through another interface (QueryInterface), or E_NOINTERFACE. One of
    /// this crate's objects answers the interfaces of its kind. A COM object given with
    /// `IUnknown::from_raw` answers only `IUnknown` here: its own QueryInterface is not asked,
    /// since no typed interface of this crate could hold what it would give back.
    fn cast<T: Interface>(&self) -> Result<T> {
        T::from_unknown(self.unknown()).ok_or(Error::from_hresult(HRESULT(0x8000_4002u32 as i32)))
    }
}

impl Interface for IUnknown {
    const IID: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
    type Vtable = IUnknown_Vtbl;
    fn as_raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }
    fn unknown(&self) -> IUnknown {
        self.clone()
    }
    fn from_unknown(unknown: IUnknown) -> Option<Self> {
        Some(unknown)
    }
    unsafe fn from_raw_borrowed(raw: &*mut c_void) -> Option<&Self> {
        // An `IUnknown` is one non-null pointer under a transparent wrapper.
        if raw.is_null() { None } else { Some(unsafe { &*(raw as *const *mut c_void as *const Self) }) }
    }
}

/// `Self` is `T` or derives from it: a reference to one can be given where the other is asked.
pub trait CanInto<T: Interface>: Interface {}
impl<T: Interface> CanInto<T> for T {}

/// What a call takes for a parameter of type `T`: a reference to it or to an interface
/// derived from it, or `None` (and, for a string, the string itself).
pub trait Param<T> {
    #[doc(hidden)]
    fn param(self) -> Option<T>;
}
impl<T: Clone> Param<T> for Option<&T> {
    fn param(self) -> Option<T> {
        self.cloned()
    }
}
impl<T: Interface, U: CanInto<T>> Param<T> for &U {
    fn param(self) -> Option<T> {
        self.cast().ok()
    }
}
impl Param<PCWSTR> for PCWSTR {
    fn param(self) -> Option<PCWSTR> {
        Some(self)
    }
}
impl Param<PCWSTR> for &HSTRING {
    /// The string's own NUL-ended text, good while the string lives.
    fn param(self) -> Option<PCWSTR> {
        Some(PCWSTR(self.as_ptr()))
    }
}
impl Param<PCSTR> for PCSTR {
    fn param(self) -> Option<PCSTR> {
        Some(self)
    }
}
