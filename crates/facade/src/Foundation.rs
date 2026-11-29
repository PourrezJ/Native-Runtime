//! WinRT's own shapes (`Windows.Foundation`): an operation that finishes later, and a
//! read-only list. In Microsoft's bindings they live in crates of their own
//! (`windows_future`, `windows_collections`) and are named only through what returns them.
//!
//! WinRT is not yet written for Linux: no operation can be started, so `IAsyncOperation` is a
//! name only. The list is real, as far as a list that nothing fills can be: it is what "there
//! are none" is answered with (the installed voices).

use crate::core::Result;
use crate::object::Never;
use std::marker::PhantomData;

/// An operation in progress that ends with a `T`. Not yet written for Linux: none can exist.
pub struct IAsyncOperation<T>(Never, PhantomData<T>);

impl<T> IAsyncOperation<T> {
    /// Waits for the operation's end and gives its result.
    pub fn join(&self) -> Result<T> {
        match self.0 {}
    }
}

pub mod Collections {
    use crate::core::{Error, Result, HRESULT};

    /// An index past a list's end.
    pub const E_BOUNDS: HRESULT = HRESULT(0x8000_000Bu32 as i32);

    /// A read-only list of `T`: its items, counted and given by index (E_BOUNDS past the end).
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct IVectorView<T>(pub(crate) Vec<T>);

    impl<T: Clone> IVectorView<T> {
        pub fn Size(&self) -> Result<u32> {
            Ok(self.0.len() as u32)
        }
        pub fn GetAt(&self, index: u32) -> Result<T> {
            self.0.get(index as usize).cloned().ok_or(Error::from_hresult(E_BOUNDS))
        }
    }
}
