//! Where things outside the tree live. Nothing game-derived is ever in this repository
//! (PLAN rule 3): patch sites, hashes, addresses and constant tables carried over as data
//! are files under the sites folder, loaded at run time.

use std::env;
use std::path::PathBuf;

const PROJECT: &str = r"C:\Onyx";

fn from_env(var: &str, default: &str) -> PathBuf {
    env::var_os(var).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(PROJECT).join(default))
}

/// The owner's dump: the exe, its DLLs and packs. `ONYX_GAME` overrides.
pub fn game_dir() -> PathBuf {
    from_env("ONYX_GAME", "My Xbox Build (Extracted)")
}

/// The game's exe. `ONYX_EXE` overrides (the tests map an exe of their own).
pub fn exe() -> PathBuf {
    env::var_os("ONYX_EXE").map(PathBuf::from).unwrap_or_else(|| game_dir().join("game_scarlett_master.exe"))
}

/// Game-derived data our code loads at run time: one file per crate, named
/// `<crate>.<what>.txt` or `.bin`. `ONYX_SITES` overrides.
pub fn sites_dir() -> PathBuf {
    from_env("ONYX_SITES", r"scratch\port\sites")
}

/// Run logs and scorecards. `ONYX_LOGS` overrides.
pub fn logs_dir() -> PathBuf {
    from_env("ONYX_LOGS", r"logs\native")
}

/// Storage the game writes as its own: the console's persistent local storage and saves.
/// `ONYX_STORAGE` overrides.
pub fn storage_dir() -> PathBuf {
    from_env("ONYX_STORAGE", r"run\native-storage")
}

/// The owner's changes to the game for PC: `mods\shaders\<key>.dxil` / `.hlsl` replace a
/// converted program (shader::overrides). `ONYX_MODS` overrides.
pub fn mods_dir() -> PathBuf {
    from_env("ONYX_MODS", "mods")
}

/// Disk caches (converted shaders, pipeline library). `ONYX_CACHE` overrides.
pub fn cache_dir() -> PathBuf {
    from_env("ONYX_CACHE", r"run\native-cache")
}
