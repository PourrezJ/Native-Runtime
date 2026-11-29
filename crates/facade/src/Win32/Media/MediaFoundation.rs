//! `windows::Win32::Media::MediaFoundation`: Windows' media decoders, as far as the runtime's
//! sound decode names them.
//!
//! Media Foundation is not yet written for Linux. The honest empty answer is given where
//! Windows has one: the platform starts (there is nothing to start) and the list of transforms
//! is empty, as on a Windows that has no decoder for the format asked, so the caller's own
//! "no decoder on this system" path runs. The makers of media types, buffers and samples have
//! no such answer on Windows; they say E_NOTIMPL with their name. A transform, a type, a
//! buffer or a sample is a name only: no object of it can exist.

use crate::core::{Error, Interface, Param, Result, GUID, HRESULT};
use crate::object::absent_interface;

/// The version MFStartup is asked for: the SDK's (2) over the API's (0x70).
pub const MF_VERSION: u32 = 131184;
pub const MFSTARTUP_NOSOCKET: u32 = 1;
pub const MFSTARTUP_LITE: u32 = 1;
pub const MFSTARTUP_FULL: u32 = 0;

values! { HRESULT:
    MF_E_PLATFORM_NOT_INITIALIZED = 0xC00D_36B0u32 as i32,
    MF_E_BAD_STARTUP_VERSION = 0xC00D_36E3u32 as i32,
    MF_E_TRANSFORM_NEED_MORE_INPUT = 0xC00D_6D72u32 as i32,
}

flags! {
    /// Which transforms an enumeration lists (synchronous, asynchronous, hardware...).
    MFT_ENUM_FLAG(i32);
}
values! { MFT_ENUM_FLAG:
    MFT_ENUM_FLAG_SYNCMFT = 1,
    MFT_ENUM_FLAG_ASYNCMFT = 2,
    MFT_ENUM_FLAG_HARDWARE = 4,
    MFT_ENUM_FLAG_ALL = 63,
}
newtypes! {
    /// What a transform says of one of its output streams.
    _MFT_OUTPUT_STREAM_INFO_FLAGS(i32);
}
values! { _MFT_OUTPUT_STREAM_INFO_FLAGS:
    MFT_OUTPUT_STREAM_PROVIDES_SAMPLES = 256,
}

pub const MFT_CATEGORY_AUDIO_DECODER: GUID = GUID::from_u128(0x9ea73fb4_ef7a_4559_8d5d_719d8f0426c7);
pub const MFMediaType_Audio: GUID = GUID::from_u128(0x73647561_0000_0010_8000_00aa00389b71);
pub const MFAudioFormat_Float: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
pub const MF_MT_MAJOR_TYPE: GUID = GUID::from_u128(0x48eba18e_f8c9_4687_bf11_0a74c9f96a8f);
pub const MF_MT_SUBTYPE: GUID = GUID::from_u128(0xf7e34c9a_42e8_4714_b74b_cb29d72c35e5);
pub const MF_MT_AUDIO_NUM_CHANNELS: GUID = GUID::from_u128(0x37e48bf5_645e_4c5b_89de_ada9e29b696a);
pub const MF_MT_AUDIO_SAMPLES_PER_SECOND: GUID = GUID::from_u128(0x5faeeae7_0290_4c31_9e8a_c534f68d9dba);

/// A media format a transform is registered for: its major type and its subtype.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MFT_REGISTER_TYPE_INFO {
    pub guidMajorType: GUID,
    pub guidSubtype: GUID,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MFT_OUTPUT_STREAM_INFO {
    pub dwFlags: u32,
    pub cbSize: u32,
    pub cbAlignment: u32,
}

/// One output of a ProcessOutput call: the sample (the caller's, or the transform's) and the
/// events that came with it. The caller releases both.
#[repr(C)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MFT_OUTPUT_DATA_BUFFER {
    pub dwStreamID: u32,
    pub pSample: std::mem::ManuallyDrop<Option<IMFSample>>,
    pub dwStatus: u32,
    pub pEvents: std::mem::ManuallyDrop<Option<IMFCollection>>,
}

/// Media Foundation started for this process. Not yet written for Linux: there is nothing to
/// start. A version other than `MF_VERSION` is refused as Windows refuses it
/// (MF_E_BAD_STARTUP_VERSION); otherwise the answer is S_OK, so that what follows can say what
/// is missing in Windows' own terms: the enumeration lists no transform.
pub unsafe fn MFStartup(version: u32, _dwflags: u32) -> Result<()> {
    if version != MF_VERSION {
        return Err(Error::from_hresult(MF_E_BAD_STARTUP_VERSION));
    }
    Ok(())
}

/// The transforms of a category for an input and an output format. Not yet written for Linux:
/// no transform is registered here, and the list is always empty (a null array, a count of 0,
/// S_OK), which is what Windows answers when nothing installed matches.
pub unsafe fn MFTEnumEx(_guidcategory: GUID, _flags: MFT_ENUM_FLAG, _pinputtype: Option<*const MFT_REGISTER_TYPE_INFO>, _poutputtype: Option<*const MFT_REGISTER_TYPE_INFO>, pppmftactivate: *mut *mut Option<IMFActivate>, pnummftactivate: *mut u32) -> Result<()> {
    if pppmftactivate.is_null() || pnummftactivate.is_null() {
        return Err(Error::from_hresult(HRESULT(0x8000_4003u32 as i32))); // E_POINTER
    }
    unsafe { (*pppmftactivate, *pnummftactivate) = (std::ptr::null_mut(), 0) };
    Ok(())
}

/// An empty media type. Not yet written for Linux: E_NOTIMPL, named.
pub unsafe fn MFCreateMediaType() -> Result<IMFMediaType> {
    Err(Error::not_for_linux("MFCreateMediaType"))
}

/// A buffer of memory for media data. Not yet written for Linux: E_NOTIMPL, named.
pub unsafe fn MFCreateMemoryBuffer(_cbmaxlength: u32) -> Result<IMFMediaBuffer> {
    Err(Error::not_for_linux("MFCreateMemoryBuffer"))
}

/// An empty sample. Not yet written for Linux: E_NOTIMPL, named.
pub unsafe fn MFCreateSample() -> Result<IMFSample> {
    Err(Error::not_for_linux("MFCreateSample"))
}

absent_interface!(
    /// A registered transform, not yet made. Not yet written for Linux: the enumeration lists none.
    IMFActivate, 0x7fee9e9a_4a89_47a6_899c_b6a53a70fb67, bases: [IMFAttributes]
);
impl IMFActivate {
    pub unsafe fn ActivateObject<T: Interface>(&self) -> Result<T> {
        match self.0 {}
    }
    pub unsafe fn ShutdownObject(&self) -> Result<()> {
        match self.0 {}
    }
}

absent_interface!(
    /// A set of values by key. Not yet written for Linux: nothing makes one.
    IMFAttributes, 0x2cd2d921_c447_44a7_a13c_4adabfc247e3, bases: []
);
absent_interface!(
    /// A media format, as a set of values by key. Not yet written for Linux: nothing makes one.
    IMFMediaType, 0x44ae0fa8_ea31_4109_8d2e_4cae4997c555, bases: [IMFAttributes]
);
impl IMFMediaType {
    pub unsafe fn GetGUID(&self, _guidkey: *const GUID) -> Result<GUID> {
        match self.0 {}
    }
    pub unsafe fn SetGUID(&self, _guidkey: *const GUID, _guidvalue: *const GUID) -> Result<()> {
        match self.0 {}
    }
    pub unsafe fn SetUINT32(&self, _guidkey: *const GUID, _unvalue: u32) -> Result<()> {
        match self.0 {}
    }
}

absent_interface!(
    /// A decoder or other transform. Not yet written for Linux: none is registered.
    IMFTransform, 0xbf94c121_5b05_4e6f_8000_ba598961414d, bases: []
);
impl IMFTransform {
    pub unsafe fn GetOutputStreamInfo(&self, _dwoutputstreamid: u32) -> Result<MFT_OUTPUT_STREAM_INFO> {
        match self.0 {}
    }
    pub unsafe fn GetOutputAvailableType(&self, _dwoutputstreamid: u32, _dwtypeindex: u32) -> Result<IMFMediaType> {
        match self.0 {}
    }
    pub unsafe fn SetInputType<P1: Param<IMFMediaType>>(&self, _dwinputstreamid: u32, _ptype: P1, _dwflags: u32) -> Result<()> {
        match self.0 {}
    }
    pub unsafe fn SetOutputType<P1: Param<IMFMediaType>>(&self, _dwoutputstreamid: u32, _ptype: P1, _dwflags: u32) -> Result<()> {
        match self.0 {}
    }
    pub unsafe fn ProcessInput<P1: Param<IMFSample>>(&self, _dwinputstreamid: u32, _psample: P1, _dwflags: u32) -> Result<()> {
        match self.0 {}
    }
    pub unsafe fn ProcessOutput(&self, _dwflags: u32, _poutputsamples: &mut [MFT_OUTPUT_DATA_BUFFER], _pdwstatus: *mut u32) -> Result<()> {
        match self.0 {}
    }
}

absent_interface!(
    /// A block of media data. Not yet written for Linux: nothing makes one.
    IMFMediaBuffer, 0x045fa593_8799_42b8_bc8d_8968c6453507, bases: []
);
impl IMFMediaBuffer {
    pub unsafe fn Lock(&self, _ppbbuffer: *mut *mut u8, _pcbmaxlength: Option<*mut u32>, _pcbcurrentlength: Option<*mut u32>) -> Result<()> {
        match self.0 {}
    }
    pub unsafe fn Unlock(&self) -> Result<()> {
        match self.0 {}
    }
    pub unsafe fn SetCurrentLength(&self, _cbcurrentlength: u32) -> Result<()> {
        match self.0 {}
    }
}

absent_interface!(
    /// Media data with its time: buffers in order. Not yet written for Linux: nothing makes one.
    IMFSample, 0xc40a00f2_b93a_4d80_ae8c_5a1c634f58e4, bases: [IMFAttributes]
);
impl IMFSample {
    pub unsafe fn AddBuffer<P0: Param<IMFMediaBuffer>>(&self, _pbuffer: P0) -> Result<()> {
        match self.0 {}
    }
    pub unsafe fn ConvertToContiguousBuffer(&self) -> Result<IMFMediaBuffer> {
        match self.0 {}
    }
}

absent_interface!(
    /// A list of objects (a transform's events). Not yet written for Linux: nothing makes one.
    IMFCollection, 0x5bc8a76b_869a_46a3_9b03_fa218a66aebe, bases: []
);
