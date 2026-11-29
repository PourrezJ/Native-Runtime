//! The `windows` crate's names on Linux: the runtime's crates are written against Microsoft's
//! bindings (`windows::Win32::...`), which do not build off Windows. Here those crates take this
//! one under that name (`extern crate facade as windows`), and find the same paths, types and
//! signatures, so their own code stays as it is.
//!
//! Six kinds of answer, and each function says which it is:
//! - Win32 memory, handles and system figures: real, forwarded to `win` (Windows' functions
//!   written over Linux), with the typed arguments of the bindings turned into its plain ones.
//! - Data: structures with Windows' layouts and constants with their true values.
//! - Direct3D 12 and DXGI: the interfaces exist as references to objects of ours (`object.rs`),
//!   laid out as COM objects with Direct3D's tables, with what is bookkeeping written (casts,
//!   counts, descriptions, names, private data) and every call that needs the card answered
//!   E_NOTIMPL, "not yet written over Vulkan", by method and by table slot alike. No device can
//!   be made yet (`D3D12CreateDevice` says so), so none of those calls is reached by a run.
//! - Sound output (WASAPI), sound decoding (Media Foundation) and speech (WinRT): not yet
//!   written for Linux. Each answers what Windows itself answers where the device or the
//!   component is missing (no audio endpoint, no decoder, no voice, class not registered), so the
//!   callers' own "this PC has none" paths run; their interfaces exist as names only
//!   (`object::absent_interface`). The thread pool and a thread's COM apartment are real (`win`).
//! - Windows (`UI::WindowsAndMessaging`), waitable timers and thread priorities: not yet written
//!   for Linux. No window exists in a run, and each call answers as Windows does where there
//!   is none or where the call fails.
//! - The shader tools (the DXC compiler and validator, Direct3D's root-signature serializer and
//!   debug layer): not written for Linux. Their libraries are files of Windows code, which
//!   `LoadLibraryW` does not find, as on a Windows machine without them; their interfaces
//!   exist as names only.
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

pub mod core;
mod object;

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
