//! The pool's card-written tiles on card memory (`shadow.rs`) is written over the Linux
//! facade's own calls (a hook before a submission, tiles mapped at once, a copy then a map).
//! Windows has none of them and the pool there is not lent to the card as PC memory, so the
//! switch is off: nothing moves, and what asks is answered so.

use windows::Win32::Graphics::Direct3D12::{ID3D12Device3, ID3D12Resource};

/// Why a range is wanted on the card (`shadow.rs`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Why {
    Args = 2,
    Written = 3,
}

pub(crate) fn on() -> bool {
    false
}

pub(crate) fn home(_base: usize, _size: usize, _dev: &ID3D12Device3) -> Option<ID3D12Resource> {
    None
}

pub fn want(_va: usize, _len: usize, _why: Why) {}

pub(crate) fn card_bytes() -> usize {
    0
}

/// No tile is ever on the card here: nothing comes back.
pub fn processor_reads(_va: usize, _len: usize) -> usize {
    0
}
