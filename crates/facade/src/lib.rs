//! The `windows` crate's names on Linux: the runtime's crates are written against Microsoft's
//! bindings (`windows::Win32::...`), which do not build off Windows. Here those crates take this
//! one under that name (`extern crate facade as windows`), and find the same paths, types and
//! signatures, so their own code stays as it is.
//!
//! Eight kinds of answer, and each function says which it is:
//! - Win32 memory, handles and system figures: real, forwarded to `win` (Windows' functions
//!   written over Linux), with the typed arguments of the bindings turned into its plain ones.
//! - Data: structures with Windows' layouts and constants with their true values.
//! - Direct3D 12 and DXGI: the interfaces exist as references to objects of ours (`object.rs`),
//!   laid out as COM objects with Direct3D's tables. Written over Vulkan: the device and the
//!   adapter over the process's one card, the card's description and memory figures, the
//!   feature questions the runtime asks (`features.rs`); the card's memory: heaps, buffers and
//!   textures, their sizes, mappings and card addresses, processor memory given to the card
//!   (`card.rs`, with the table of formats in `formats.rs`); descriptor heaps and the views
//!   written into them (`descriptors.rs`), a shader-visible heap being a Vulkan descriptor
//!   set written as its slots are (`views.rs`); pipelines of SPIR-V programs over a root
//!   signature's Vulkan layout (`pipelines.rs`, with `spirv.rs` fitting the programs to the
//!   layout and to each other); fences, command queues, allocators and lists: barriers,
//!   copies, clears, the state a list's calls set, and draws, dispatches, mesh dispatches and
//!   indirect execution with that state given to Vulkan (`work.rs`, `work/draw.rs`);
//!   timestamp and occlusion queries over Vulkan query pools, and the card's clock read with
//!   the processor's (`queries.rs`); root signatures written down, read back and kept as
//!   Direct3D's own bytes say (`roots.rs`); command signatures checked and kept
//!   (`signatures.rs`); a swap chain on a window (`swap.rs`). Bookkeeping is written too
//!   (casts, counts, descriptions, names, private data, blobs). A pipeline of DXIL programs is
//!   refused with its reason (Vulkan runs SPIR-V; none is made from DXIL here). Every other
//!   call that needs the card (reserved resources, ray tracing, pipeline libraries, bundles)
//!   is "not yet written over Vulkan": E_NOTIMPL by name, or, where Direct3D gives no
//!   result, nothing done and said once on the error stream, by method and by table slot alike.
//! - Sound output (WASAPI), sound decoding (Media Foundation) and speech (WinRT): not yet
//!   written for Linux. Each answers what Windows itself answers where the device or the
//!   component is missing (no audio endpoint, no decoder, no voice, class not registered), so the
//!   callers' own "this PC has none" paths run; their interfaces exist as names only
//!   (`object::absent_interface`). The thread pool and a thread's COM apartment are real (`win`).
//! - Windows (`UI::WindowsAndMessaging`): real, over `win::window` (a Windows window is a
//!   top-level X11 window there), as far as the runtime's crates name them.
//! - Waitable timers and thread priorities: not yet written for Linux; each call answers as
//!   Windows does where the call fails.
//! - The shader tools (the DXC compiler and validator, Direct3D's debug layer): not written for
//!   Linux. Their libraries are files of Windows code, which `LoadLibraryW` does not find, as
//!   on a Windows machine without them; their interfaces exist as names only. (Direct3D's
//!   root-signature serializer and deserializers are written: `roots.rs`.)
//!
//! - Not Microsoft's bindings at all: `os_windows`, stand-ins for the standard library's
//!   `std::os::windows` extensions (a file read at an offset, Windows' record and handle of a
//!   file, UTF-16 names), real over this system, for the crates that call those on `std`'s types.
//!
//! Only what the runtime's crates name is here; a name is added when a crate needs it.
#![cfg(not(windows))]
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, clippy::missing_safety_doc, clippy::too_many_arguments)]

/// Windows' enumerations and handles of one integer, as the bindings write them: a newtype
/// whose value is its field `0`.
macro_rules! newtypes {
    ($($(#[$m:meta])* $name:ident($t:ty);)*) => {
        $($(#[$m])* #[repr(transparent)] #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)] pub struct $name(pub $t);)*
    };
}

/// Windows' flag sets: a newtype that can also be joined and masked (`|`, `&`, `!`, `contains`).
macro_rules! flags {
    ($($(#[$m:meta])* $name:ident($t:ty);)*) => {
        $(
            newtypes! { $(#[$m])* $name($t); }
            impl $name {
                pub const fn contains(&self, other: Self) -> bool {
                    self.0 & other.0 == other.0
                }
            }
            impl std::ops::BitOr for $name {
                type Output = Self;
                fn bitor(self, other: Self) -> Self {
                    Self(self.0 | other.0)
                }
            }
            impl std::ops::BitAnd for $name {
                type Output = Self;
                fn bitand(self, other: Self) -> Self {
                    Self(self.0 & other.0)
                }
            }
            impl std::ops::BitOrAssign for $name {
                fn bitor_assign(&mut self, other: Self) {
                    self.0 |= other.0;
                }
            }
            impl std::ops::BitAndAssign for $name {
                fn bitand_assign(&mut self, other: Self) {
                    self.0 &= other.0;
                }
            }
            impl std::ops::Not for $name {
                type Output = Self;
                fn not(self) -> Self {
                    Self(!self.0)
                }
            }
        )*
    };
}

/// Named values of one newtype.
macro_rules! values {
    ($t:ident: $($name:ident = $v:expr),* $(,)?) => {
        $(pub const $name: $t = $t($v);)*
    };
}

mod card;
mod census;
pub mod core;
mod crumbs;
mod descriptors;
mod features;
mod formats;
mod hud;
mod object;
mod pipelines;
pub mod os_windows;
mod passdump;
mod queries;
mod roots;
mod signatures;
mod spirv;
mod swap;
mod tiles;
mod views;
mod work;

/// What Linux gives the runtime beyond Windows' names (no Windows call says it).
pub mod onyx {
    /// The next heap of the calling thread that is mapped for the processor, of exactly `len`
    /// bytes, is mapped over `[at, at+len)` of private memory of ours, its pages replaced for the
    /// processor by the card's memory (`win::memory::overlay_next`, which says when it refuses).
    pub fn overlay_next(at: usize, len: usize) -> bool {
        win::memory::overlay_next(at, len)
    }
    /// The next heap of the calling thread mapped for the processor, of exactly `len` bytes, is
    /// mapped at `at` when that range is free then (`win::memory::place_next`).
    pub fn place_next(at: usize, len: usize) -> bool {
        win::memory::place_next(at, len)
    }
    /// Whether `[at, at+len)` meets such a mapping.
    pub fn overlaid(at: usize, len: usize) -> bool {
        win::memory::overlaid(at, len)
    }
    /// `f` is called before every submission to the card from now on (every queue's work, ours
    /// and the game's), each call and its submission one step: no other submission comes between
    /// them. What `f` makes current for the card (bytes it carries, tiles it maps) is so for that
    /// submission and all after it. `f` may map tiles (`map_tiles_now`) and wait for the card
    /// (`drain`), never submit through a queue.
    pub fn before_submission(f: fn()) {
        crate::work::before_submission(f)
    }
    /// Runs of a reserved buffer's tiles mapped now (first tile, count, heap, heap's first tile):
    /// after all work given to the card before, before any given after.
    pub fn map_tiles_now(resource: &crate::Win32::Graphics::Direct3D12::ID3D12Resource, runs: &[(u32, u32, &crate::Win32::Graphics::Direct3D12::ID3D12Heap, u32)]) -> Result<(), String> {
        crate::Win32::Graphics::Direct3D12::map_tiles_now(resource, runs)
    }
    /// The bytes behind an address of ours, through the memory file holding them, whatever the
    /// pages' protections (`win::memory::read_behind`).
    pub fn read_behind(at: usize, out: &mut [u8]) -> Result<(), String> {
        win::memory::read_behind(at, out)
    }
    /// Faults caught on every thread (the run's report, and the access hook vectored handlers
    /// hang on): what the program does at its start.
    pub fn catch_faults() {
        win::fault::install()
    }
    /// `bytes` of buffer `from` at `from_at` copied into buffer `to` at `to_at` by the card after
    /// all work given before, then tile `tile` of reserved buffer `resource` mapped to tile `at`
    /// of `heap`, nothing of others' between them; returns once both are done.
    #[allow(clippy::too_many_arguments)]
    pub fn copy_then_map_tile(resource: &crate::Win32::Graphics::Direct3D12::ID3D12Resource, tile: u32, heap: &crate::Win32::Graphics::Direct3D12::ID3D12Heap, at: u32, from: &crate::Win32::Graphics::Direct3D12::ID3D12Resource, from_at: u64, to: &crate::Win32::Graphics::Direct3D12::ID3D12Resource, to_at: u64, bytes: u64) -> Result<(), String> {
        crate::Win32::Graphics::Direct3D12::copy_then_map_tile(resource, tile, heap, at, from, from_at, to, to_at, bytes)
    }
    /// Returns once the card has done all work given to it before the call.
    pub fn drain() -> Result<(), String> {
        crate::card::shared()?.run(|_| {})
    }
}

pub mod Foundation;
pub mod Media {
    pub mod SpeechSynthesis;
}
pub mod Storage {
    pub mod Streams;
}

pub mod Win32 {
    pub mod Foundation;
    pub mod Media {
        pub mod Audio;
        pub mod MediaFoundation;
    }
    pub mod Security;
    pub mod System {
        pub mod Com;
        pub mod Diagnostics {
            pub mod Debug;
        }
        pub mod LibraryLoader;
        pub mod Memory;
        pub mod SystemInformation;
        pub mod Threading;
    }
    pub mod Graphics {
        pub mod Direct3D;
        pub mod Direct3D12;
        pub mod Dxgi;
        pub mod Gdi;
    }
    pub mod UI {
        pub mod WindowsAndMessaging;
    }
}

#[cfg(test)]
mod tests;
