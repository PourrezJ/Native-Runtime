//! `ONYX_PROBE_CACHE=0`: the game's light-probe cache (its `indirect_light_probes` pass, the
//! "Primary" virtual table of probes) never allocates a probe. Default on Linux: this (the owner's decision, 2026-12-01; `ONYX_PROBE_CACHE=1` runs the cache). Default on Windows: the cache runs.
//!
//! This exists ONLY because ray-tracing structures are answered empty on Linux (`rt`): the
//! cache traces each probe it allocates against them, every probe comes out black, and the
//! indoor world is far darker than the console's. Once the structures are real this switch goes
//! (or stays off); it is no model of anything the console does.
//!
//! What it does: the cache's allocator program, `CS_Primary_UpdateVirtualTable` (named by the
//! engine cache's index), is never dispatched, directly or indirectly. It is the one program
//! that allocates: for each request below the frame's budget it writes a probe into the virtual
//! table and counts it for the scheduler (`CS_Primary_GenerateSchedulerDispatchArgs` reads those
//! counts, so `CS_Primary_Schedule` runs no group and nothing is traced or sampled from a probe).
//! The virtual table stays as `CS_Primary_FirstFrameClear` and `CS_Primary_ResetVirtualTable`
//! leave it, empty. This is the state the launches that came up lit were in by accident (their
//! constants read through a texture's home, the budget as 0: the allocator wrote nothing and
//! exited at its first test), now in every launch and every layout of the game's buffers.
//!
//! Why here: the decision is made once per pipeline where every pipeline's programs become known
//! (`pipeline_made`), and the two calls that run a compute program, Dispatch and
//! ExecuteIndirect, ask the pipeline's mark. No byte of the game's memory and no other program's
//! constants change: the budget word lives in a constants block the processor writes every frame
//! at an address that moves between launches, read through views the game makes once, so
//! answering it as 0 would mean a copy of the block per frame or a view rewritten under the game.

use std::collections::HashSet;
use std::sync::OnceLock;

/// The program's name in the engine cache's index (its `name` column), up to its hash suffix.
const ALLOCATOR: &str = "indirect_light_probes:CS_Primary_UpdateVirtualTable_";

static WITHHELD: host::Counter = host::Counter::new("gfx: dispatches of the light-probe cache's allocator withheld (ONYX_PROBE_CACHE=0: no probe is ever allocated)");

/// Whether the switch is on (`ONYX_PROBE_CACHE=0`), said once in the log.
fn off() -> bool {
    static OFF: OnceLock<bool> = OnceLock::new();
    *OFF.get_or_init(|| {
        // Off unless asked for where the structures are empty (not Windows); on Windows the
        // cache runs unless ONYX_PROBE_CACHE=0.
        let off = match std::env::var("ONYX_PROBE_CACHE").as_deref() {
            Ok("0") => true,
            Ok(_) => false,
            Err(_) => cfg!(not(windows)),
        };
        if off {
            host::log!("gfx: the light-probe cache is off (ONYX_PROBE_CACHE=1 runs it): the light-probe cache allocates no probe (its allocator, {ALLOCATOR}*, is never dispatched; programs {:?}) - only while ray-tracing structures are answered empty on Linux", keys());
        }
        off
    })
}

/// The allocator's program keys, from the engine cache's index (none: no engine cache).
fn keys() -> &'static HashSet<String> {
    static K: OnceLock<HashSet<String>> = OnceLock::new();
    K.get_or_init(|| {
        let text = std::fs::read_to_string(crate::engine::dir().join("index.tsv")).unwrap_or_default();
        keys_in(&text)
    })
}

/// The keys of the rows of an engine cache index (key, layout hash, stage, kind, name, ...)
/// whose name is the allocator's.
fn keys_in(index: &str) -> HashSet<String> {
    index.lines().filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        (f.len() > 4 && f[4].starts_with(ALLOCATOR)).then(|| f[0].to_string())
    }).collect()
}

/// A pipeline whose programs are `programs` (the census's "CS <key> (n bytes)") is never run.
pub(crate) fn withheld(programs: &str) -> bool {
    off() && is_allocator(programs, keys())
}

fn is_allocator(programs: &str, keys: &HashSet<String>) -> bool {
    programs.split([' ', ',']).any(|w| keys.contains(w))
}

/// A dispatch of a withheld pipeline is left out here (counted).
pub(crate) fn left_out() {
    WITHHELD.hit();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the allocator's row is taken, by its name in the index; a pipeline is withheld when
    /// one of its programs is that key.
    #[test]
    fn only_the_allocator_is_withheld() {
        let index = "engine=container\nkey\tlayout_hash\tstage\tkind\tname\tsource\tresult\n\
            bc21ae7f4a95f52224b61c5ed8db1d91\th\t7\tcs\tindirect_light_probes:CS_Primary_UpdateVirtualTable_aa3c5065_Wrapped\ts\tok\n\
            11e810ae4ef8b1aaf0aca3ec57a41f07\th\t7\tcs\tindirect_light_probes:CS_Primary_GenerateAllocatorDispatchArgs_15cdeb77_Wrapped\ts\tok\n\
            0123456789abcdef0123456789abcdef\th\t7\tcs\tindirect_light_probes:CS_IrradianceCache_UpdateVirtualTable_1234_Wrapped\ts\tok\n";
        let k = keys_in(index);
        assert_eq!(k.len(), 1);
        assert!(is_allocator("CS bc21ae7f4a95f52224b61c5ed8db1d91 (3968 bytes)", &k));
        assert!(!is_allocator("CS 11e810ae4ef8b1aaf0aca3ec57a41f07 (320 bytes)", &k));
        assert!(!is_allocator("CS 0123456789abcdef0123456789abcdef (99 bytes)", &k));
        assert!(!is_allocator("VS bc21ae7f, PS x", &k));
    }
}
