//! Ray tracing with no builder (its programs or buffers refused, or `ONYX_RT_OFF=1`): every
//! structure the game builds, copies or rehydrates is answered with an empty one written at its
//! destination, so the game's own walks (which read the structure in title memory, the plain
//! form) find no hit, as Direct3D's tracing against an empty acceleration structure finds none.
//! Without it the destination keeps whatever bytes were there before, and a walk follows them.
//!
//! The image is `xlate::nativert::write_empty_image`'s; it is copied by the card on the game's
//! own list, in the call's place, from one upload buffer of ours (made once, never written again).

use std::ffi::c_void;
use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::*;
use xlate::nativert as img;

static ANSWERED: host::Counter = host::Counter::new("rt: structures answered empty (no builder: the game's walks find no hit there)");
static NO_HOME: host::Counter = host::Counter::new("rt: empty structures not written: the destination has no buffer home holding 256 bytes (named in the log)");

struct Upload(ID3D12Resource);
unsafe impl Send for Upload {}
unsafe impl Sync for Upload {}

static UPLOAD: OnceLock<Option<Upload>> = OnceLock::new();

/// The upload buffer holding the empty image, made on `dev` (once; None if the device refuses).
pub(crate) unsafe fn made(dev: &ID3D12Device5) {
    UPLOAD.get_or_init(|| unsafe {
        let mut r: Option<ID3D12Resource> = None;
        let desc = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: 256, Height: 1, DepthOrArraySize: 1, MipLevels: 1, SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default() };
        let hp = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() };
        if dev.CreateCommittedResource(&hp, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_GENERIC_READ, None, &mut r).is_err() {
            return host::stop!("rt: the empty structure's upload buffer was refused (structures keep their old bytes)", None);
        }
        let r = r?;
        let mut p: *mut c_void = std::ptr::null_mut();
        if r.Map(0, None, Some(&mut p)).is_err() || p.is_null() {
            return host::stop!("rt: the empty structure's upload buffer could not be mapped", None);
        }
        let out = std::slice::from_raw_parts_mut(p as *mut u8, 256);
        out.fill(0);
        img::write_empty_image(out);
        host::log!("rt: no builder: every structure is answered empty (rays find no hit)");
        Some(Upload(r))
    });
}

/// Whether the empty answer is ready (no builder was made, and the upload buffer was).
pub(crate) fn ready() -> bool {
    UPLOAD.get().is_some_and(|u| u.is_some())
}

/// The empty structure written at each of `dests` (game addresses) by `list`.
pub(crate) unsafe fn answer(list: &ID3D12GraphicsCommandList4, dests: impl Iterator<Item = u64>) {
    let Some(Some(up)) = UPLOAD.get() else { return };
    for d in dests.filter(|&d| d != 0) {
        match mem::home_covering(d, img::EMPTY_IMAGE_SIZE as u64, mem::Access::Write).filter(|h| h.is_buffer() && h.contiguous >= img::EMPTY_IMAGE_SIZE as u64) {
            Some(h) => {
                unsafe { list.CopyBufferRegion(&h.resource, h.offset, &up.0, 0, img::EMPTY_IMAGE_SIZE as u64) };
                ANSWERED.hit();
            }
            None => {
                if NO_HOME.hit() <= 16 {
                    host::log!("rt: no buffer home holds the empty structure at {d:#x}: it keeps its old bytes");
                }
            }
        }
    }
}
