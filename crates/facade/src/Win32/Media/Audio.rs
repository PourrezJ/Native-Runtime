//! `windows::Win32::Media::Audio`: Windows' sound devices (WASAPI), as far as the runtime's
//! crates name them.
//!
//! Sound output is not yet written for Linux. What is here is the honest empty answer: the
//! endpoint enumerator can be made (`CoCreateInstance`) and knows no endpoint, so asking it for
//! the default one answers E_NOTFOUND, exactly as on a Windows machine with no sound device.
//! Everything past an endpoint (sessions, meters) is a name only: no object of it can exist
//! until an endpoint does.

use crate::core::{Error, Interface, Result, GUID, HRESULT};
use crate::object::{absent_interface, interface};
use crate::Win32::System::Com::StructuredStorage::PROPVARIANT;
use crate::Win32::System::Com::CLSCTX;

newtypes! {
    /// Which way sound flows at an endpoint.
    EDataFlow(i32);
    /// What an endpoint is the default for.
    ERole(i32);
}
values! { EDataFlow:
    eRender = 0,
    eCapture = 1,
    eAll = 2,
}
values! { ERole:
    eConsole = 0,
    eMultimedia = 1,
    eCommunications = 2,
}

/// The class of the endpoint enumerator.
pub const MMDeviceEnumerator: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);

/// HRESULT_FROM_WIN32(ERROR_NOT_FOUND): what the enumerator answers when no device is available.
pub const E_NOTFOUND: HRESULT = HRESULT(0x8007_0490u32 as i32);

interface!(
    /// The list of this machine's sound endpoints. Not yet written for Linux: it knows none.
    IMMDeviceEnumerator, 0xa95664d2_9614_4f35_a746_de8db63617e6, kinds: [AudioEndpoints], bases: [], vtable: crate::core::IUnknown_Vtbl
);

/// The interfaces above that objects answer, for QueryInterface through an object's table.
pub(crate) const ANSWERS: &[(GUID, fn(&crate::object::Kind) -> bool)] = &[(<IMMDeviceEnumerator as crate::core::Interface>::IID, IMMDeviceEnumerator::answered_by)];

impl IMMDeviceEnumerator {
    /// The default endpoint for a flow and a role. Not yet written for Linux: no endpoint is
    /// known, and the answer is always E_NOTFOUND, Windows' "no device is available".
    pub unsafe fn GetDefaultAudioEndpoint(&self, _dataflow: EDataFlow, _role: ERole) -> Result<IMMDevice> {
        Err(Error::from_hresult(E_NOTFOUND))
    }
}

absent_interface!(
    /// One sound endpoint. Not yet written for Linux: none exists (the enumerator gives none).
    IMMDevice, 0xd666063f_1587_4e43_81f1_b948e807363f, bases: []
);
impl IMMDevice {
    pub unsafe fn Activate<T: Interface>(&self, _dwclsctx: CLSCTX, _pactivationparams: Option<*const PROPVARIANT>) -> Result<T> {
        match self.0 {}
    }
}

absent_interface!(
    /// An endpoint's sessions. Not yet written for Linux: none exists without an endpoint.
    IAudioSessionManager, 0xbfa971f1_4d5e_40bb_935e_967039bfbee4, bases: []
);
absent_interface!(
    /// An endpoint's sessions, listed. Not yet written for Linux: none exists without an endpoint.
    IAudioSessionManager2, 0x77aa99a0_1bd6_484f_8bc7_2c654c9a9b6f, bases: [IAudioSessionManager]
);
impl IAudioSessionManager2 {
    pub unsafe fn GetSessionEnumerator(&self) -> Result<IAudioSessionEnumerator> {
        match self.0 {}
    }
}

absent_interface!(
    /// The sessions of an endpoint. Not yet written for Linux: none exists without an endpoint.
    IAudioSessionEnumerator, 0xe2f5bb11_0570_40ca_acdd_3aa01277dee8, bases: []
);
impl IAudioSessionEnumerator {
    pub unsafe fn GetCount(&self) -> Result<i32> {
        match self.0 {}
    }
    pub unsafe fn GetSession(&self, _sessioncount: i32) -> Result<IAudioSessionControl> {
        match self.0 {}
    }
}

absent_interface!(
    /// One program's sound on an endpoint. Not yet written for Linux: none exists without an endpoint.
    IAudioSessionControl, 0xf4b1a599_7266_4319_a8ca_e70acb11e8cd, bases: []
);
absent_interface!(
    /// A session, with the process it belongs to. Not yet written for Linux: none exists without an endpoint.
    IAudioSessionControl2, 0xbfb7ff88_7239_4fc9_8fa2_07c950be9c6d, bases: [IAudioSessionControl]
);
impl IAudioSessionControl2 {
    pub unsafe fn GetProcessId(&self) -> Result<u32> {
        match self.0 {}
    }
}

pub mod Endpoints {
    use crate::core::Result;
    use crate::object::absent_interface;

    absent_interface!(
        /// A session's peak meter. Not yet written for Linux: none exists without an endpoint.
        IAudioMeterInformation, 0xc02216f6_8c67_4b5b_9d00_d008e73e0064, bases: []
    );
    impl IAudioMeterInformation {
        pub unsafe fn GetPeakValue(&self) -> Result<f32> {
            match self.0 {}
        }
    }
}
