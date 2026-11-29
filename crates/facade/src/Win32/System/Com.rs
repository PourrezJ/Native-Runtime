//! `windows::Win32::System::Com`: a thread's COM apartment and COM's task memory, real, over
//! `win::com`; and CoCreateInstance, which on Linux has no class store to make objects from.

use crate::core::{Error, Interface, Param, Result, GUID, HRESULT, IUnknown};
use crate::object::{unknown, Kind, Object};
use crate::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_NOINTERFACE, REGDB_E_CLASSNOTREG};
use crate::Win32::Media::Audio::MMDeviceEnumerator;
use std::ffi::c_void;

flags! {
    /// How a thread wants COM: its apartment model, and options this port has no use for.
    COINIT(i32);
    /// Where a class's code may run (in this process, in another, on another machine).
    CLSCTX(u32);
}
values! { COINIT:
    COINIT_MULTITHREADED = 0,
    COINIT_APARTMENTTHREADED = 2,
    COINIT_DISABLE_OLE1DDE = 4,
    COINIT_SPEED_OVER_MEMORY = 8,
}
values! { CLSCTX:
    CLSCTX_INPROC_SERVER = 1,
    CLSCTX_ALL = 23,
}

pub mod StructuredStorage {
    /// A tagged value COM passes around. Nothing here builds or reads one: the name exists for
    /// the calls that take a pointer to one (and are handed none).
    #[repr(C)]
    pub struct PROPVARIANT {
        _not_written: [u64; 3],
    }
}

/// COM initialized on the calling thread: real bookkeeping (`win::com`). S_OK the first time,
/// S_FALSE again in the same model, RPC_E_CHANGED_MODE for the other model. It makes no COM
/// object available: see CoCreateInstance.
pub unsafe fn CoInitializeEx(pvreserved: Option<*const c_void>, dwcoinit: COINIT) -> HRESULT {
    HRESULT(unsafe { win::com::CoInitializeEx(pvreserved.unwrap_or(std::ptr::null()) as usize, dwcoinit.0 as u32) })
}

/// One CoInitializeEx of the calling thread given back.
pub unsafe fn CoUninitialize() {
    unsafe { win::com::CoUninitialize() }
}

/// A block of COM task memory freed (`win::com`: the C allocator's); none or null: nothing.
pub unsafe fn CoTaskMemFree(pv: Option<*const c_void>) {
    unsafe { win::com::CoTaskMemFree(pv.unwrap_or(std::ptr::null()) as *mut c_void) }
}

/// An object of a registered class. Not yet written for Linux: there is no class store here,
/// and every class but one answers REGDB_E_CLASSNOTREG, "class not registered", as Windows
/// answers for a component that is not installed.
///
/// The one class known is the audio endpoint enumerator (`MMDeviceEnumerator`): its object is
/// made, and lists no endpoint (see `IMMDeviceEnumerator`), which is how Windows itself says
/// "this machine has no sound device". Asked for through an interface it has not got:
/// E_NOINTERFACE; asked to be part of another object: CLASS_E_NOAGGREGATION.
pub unsafe fn CoCreateInstance<P1, T>(rclsid: *const GUID, punkouter: P1, _dwclscontext: CLSCTX) -> Result<T>
where
    P1: Param<IUnknown>,
    T: Interface,
{
    if rclsid.is_null() || unsafe { *rclsid } != MMDeviceEnumerator {
        return Err(Error::from_hresult(REGDB_E_CLASSNOTREG));
    }
    if punkouter.param().is_some() {
        return Err(Error::from_hresult(CLASS_E_NOAGGREGATION));
    }
    T::from_unknown(unknown(&Object::new(Kind::AudioEndpoints))).ok_or(Error::from_hresult(E_NOINTERFACE))
}
