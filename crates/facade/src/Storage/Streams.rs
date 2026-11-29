//! `windows::Storage::Streams`: WinRT's byte streams and their reader.
//!
//! WinRT is not yet written for Linux, and nothing here hands out a stream (the one maker the
//! runtime uses, the speech synthesizer, cannot be made). A stream or a reader is a name only:
//! no object of it can exist, and a reader can only be made from a stream.

use crate::core::Result;
use crate::object::absent_class;

absent_class! {
    /// Bytes to read in order. Not yet written for Linux: nothing gives one.
    IInputStream;
    /// Reads typed values and bytes from a stream. Not yet written for Linux: it is made from a
    /// stream, and there is none.
    DataReader;
    /// A load of a reader's buffer in progress. Not yet written for Linux: no reader starts one.
    DataReaderLoadOperation;
}

impl DataReader {
    /// A reader over `inputstream`, which cannot exist: this cannot be reached.
    pub fn CreateDataReader(inputstream: &IInputStream) -> Result<DataReader> {
        match inputstream.0 {}
    }
    pub fn LoadAsync(&self, _count: u32) -> Result<DataReaderLoadOperation> {
        match self.0 {}
    }
    pub fn ReadBytes(&self, _value: &mut [u8]) -> Result<()> {
        match self.0 {}
    }
}

impl DataReaderLoadOperation {
    /// Waits for the load's end and gives the bytes loaded.
    pub fn join(&self) -> Result<u32> {
        match self.0 {}
    }
}
