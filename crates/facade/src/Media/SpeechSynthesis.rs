//! `windows::Media::SpeechSynthesis`: Windows' speech synthesizer (WinRT).
//!
//! Speech synthesis is not yet written for Linux. The list of installed voices is empty, as on
//! a Windows with no voice installed, which is the answer the callers are written for ("this
//! PC has no voices"). Making a synthesizer has no such answer on Windows; it says E_NOTIMPL
//! with its name. A synthesizer, a voice or a stream is a name only: no object of it can exist.

use crate::core::{Error, Result, HSTRING};
use crate::object::absent_class;
use crate::Foundation::Collections::IVectorView;
use crate::Foundation::IAsyncOperation;
use crate::Storage::Streams::IInputStream;

newtypes! {
    /// A voice's gender, as Windows describes its voices.
    VoiceGender(i32);
}
impl VoiceGender {
    pub const Male: Self = Self(0);
    pub const Female: Self = Self(1);
}

absent_class! {
    /// The synthesizer. Not yet written for Linux: it cannot be made (`new` says so).
    SpeechSynthesizer;
    /// One installed voice. Not yet written for Linux: none is listed.
    VoiceInformation;
    /// Synthesized speech, as WAV bytes to read. Not yet written for Linux: nothing makes one.
    SpeechSynthesisStream;
}

impl SpeechSynthesizer {
    /// A synthesizer with the default voice. Not yet written for Linux: always E_NOTIMPL,
    /// named (there is no voice for it to speak with, see `AllVoices`).
    pub fn new() -> Result<Self> {
        Err(Error::not_for_linux("SpeechSynthesizer::new"))
    }

    /// The installed voices. Not yet written for Linux: no voice is installed here, and the
    /// list is always empty, as on a Windows with no voice.
    pub fn AllVoices() -> Result<IVectorView<VoiceInformation>> {
        Ok(IVectorView(Vec::new()))
    }

    pub fn SetVoice(&self, _value: &VoiceInformation) -> Result<()> {
        match self.0 {}
    }
    pub fn SynthesizeTextToStreamAsync(&self, _text: &HSTRING) -> Result<IAsyncOperation<SpeechSynthesisStream>> {
        match self.0 {}
    }
    pub fn SynthesizeSsmlToStreamAsync(&self, _ssml: &HSTRING) -> Result<IAsyncOperation<SpeechSynthesisStream>> {
        match self.0 {}
    }
}

impl VoiceInformation {
    pub fn DisplayName(&self) -> Result<HSTRING> {
        match self.0 {}
    }
    pub fn Id(&self) -> Result<HSTRING> {
        match self.0 {}
    }
    pub fn Language(&self) -> Result<HSTRING> {
        match self.0 {}
    }
    pub fn Description(&self) -> Result<HSTRING> {
        match self.0 {}
    }
    pub fn Gender(&self) -> Result<VoiceGender> {
        match self.0 {}
    }
}

impl SpeechSynthesisStream {
    pub fn Size(&self) -> Result<u64> {
        match self.0 {}
    }
    pub fn GetInputStreamAt(&self, _position: u64) -> Result<IInputStream> {
        match self.0 {}
    }
}
