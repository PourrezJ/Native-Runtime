//! Diag `ONYX_TEXTURE_CHECK=1`: does the card hold the bytes the game holds? Every conversion of
//! a texture's console bytes for the card (a streamed range's levels, a processor-written
//! texture at its view or its rewrite) leaves sums of the bytes it read, a sum per 4 KiB. The
//! flusher looks again a few seconds later, and every 20 s after, while the conversion still
//! stands (the range held and not sent again, the texture still there): bytes that changed since
//! were never converted, so the card shows the older ones. Each such texture is said with what
//! changed. Off unless set: then every conversion's bytes are read once more, and up to 32 MiB
//! a second again under the wire lock.
//!
//! A leaf lock: nothing is called under it.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

static NOTED: host::Counter = host::Counter::new("stream check: conversions whose console bytes were summed (ONYX_TEXTURE_CHECK)");
static LOOKED: host::Counter = host::Counter::new("stream check: conversions looked at again (their console bytes summed again)");
static CHANGED: host::Counter = host::Counter::new("stream check: conversions whose console bytes changed afterwards and were not converted again (the card shows the older bytes)");
static CHANGED_LIVE: host::Counter = host::Counter::new("stream check: of those, textures the game still holds with no other texture of ours over the bytes read (nothing explains the change)");
static GONE: host::Counter = host::Counter::new("stream check: conversions no longer standing when looked at (range freed or sent again, texture dropped, bytes not readable)");

/// What a conversion read: a pool range's bytes, or a processor-written texture's at its address.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Key {
    Range(u64),
    Written(u64),
}

struct Entry {
    ticket: u64,
    at: u64,
    len: u64,
    sums: Vec<u64>,
    since: Instant,
    looked: Option<Instant>,
    looks: u32,
    what: String,
}

static ROWS: Mutex<Option<HashMap<Key, Entry>>> = Mutex::new(None);

/// `ONYX_TEXTURE_CHECK=resend`: a streamed range found changed is converted again (a proof of
/// what the stale bytes cost the picture, by polling: looks after 1 s and every 5 s, 128 MiB a
/// second; not the way to learn of the game's writes).
pub(crate) fn resend() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ONYX_TEXTURE_CHECK").is_ok_and(|v| v == "resend"))
}

static RESENT: host::Counter = host::Counter::new("stream check: streamed ranges converted again because their console bytes had changed (ONYX_TEXTURE_CHECK=resend)");

pub(crate) fn resent() {
    RESENT.hit();
}

pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ONYX_TEXTURE_CHECK").is_ok_and(|v| v != "0"))
}

/// A sum of each 4 KiB of `src` (the last one shorter).
pub(crate) fn sums(src: &[u8]) -> Vec<u64> {
    src.chunks(4096)
        .map(|c| {
            let mut h = 0x9e37_79b9_7f4a_7c15u64 ^ c.len() as u64;
            let mut words = c.chunks_exact(8);
            for w in &mut words {
                h = (h ^ u64::from_le_bytes(w.try_into().unwrap())).wrapping_mul(0x2545_f491_4f6c_dd1d).rotate_left(29);
            }
            for &b in words.remainder() {
                h = (h ^ b as u64).wrapping_mul(0x2545_f491_4f6c_dd1d).rotate_left(29);
            }
            h
        })
        .collect()
}

/// A conversion that reached the copy queue: `len` console bytes read at `at` (a range's GPU
/// address, a written texture's processor address), summed as `sums`.
pub(crate) fn note(key: Key, ticket: u64, at: u64, len: u64, sums: Vec<u64>, what: String) {
    if sums.is_empty() {
        return;
    }
    NOTED.hit();
    ROWS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, Entry { ticket, at, len, sums, since: Instant::now(), looked: None, looks: 0, what });
}

pub(crate) fn forget(key: Key) {
    if !on() {
        return;
    }
    if let Some(rows) = ROWS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        rows.remove(&key);
    }
}

/// The conversions to look at now, oldest first, up to `budget` bytes: (key, ticket, address,
/// length).
pub(crate) fn due(budget: u64) -> Vec<(Key, u64, u64, u64)> {
    let g = ROWS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(rows) = g.as_ref() else { return Vec::new() };
    let mut v: Vec<(Instant, Key, u64, u64, u64)> = rows
        .iter()
        .filter(|(_, e)| match e.looked {
            None => e.since.elapsed().as_secs() >= if resend() { 1 } else { 3 },
            Some(t) => t.elapsed().as_secs() >= if resend() { 5 } else { 20 },
        })
        .map(|(&k, e)| (e.looked.unwrap_or(e.since), k, e.ticket, e.at, e.len))
        .collect();
    v.sort_by_key(|x| x.0);
    let mut left = budget;
    v.into_iter()
        .take_while(|x| {
            let fits = left > 0;
            left = left.saturating_sub(x.4);
            fits
        })
        .map(|(_, k, t, at, len)| (k, t, at, len))
        .collect()
}

/// The conversion `key` looked at again: `now` its console bytes as they are, or None when it
/// no longer stands. A change is said (the first 300) and the new sums kept.
pub(crate) fn looked(key: Key, ticket: u64, now: Option<&[u8]>, state: (bool, Option<u64>), tiles: &dyn Fn() -> String) -> bool {
    let mut g = ROWS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(rows) = g.as_mut() else { return false };
    let Some(e) = rows.get_mut(&key).filter(|e| e.ticket == ticket) else { return false };
    let Some(now) = now else {
        GONE.hit();
        rows.remove(&key);
        return false;
    };
    LOOKED.hit();
    let new = sums(now);
    let differ: Vec<usize> = new.iter().zip(&e.sums).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
    e.looks += 1;
    let line = (!differ.is_empty() || new.len() != e.sums.len()).then(|| {
        let zero = differ.iter().filter(|&&i| now[i * 4096..(i * 4096 + 4096).min(now.len())].iter().all(|&b| b == 0)).count();
        format!(
            "stream check: {}: {} of its {} 4 KiB blocks changed after the conversion (first at +{:#x}, last at +{:#x}; {} of them all zero now), read at {:#x}, converted {:.1} s before this look (look {}); the game {} the texture's object; {}",
            e.what,
            differ.len(),
            e.sums.len(),
            differ.first().map_or(0, |i| i * 4096),
            differ.last().map_or(0, |i| i * 4096),
            zero,
            e.at,
            e.since.elapsed().as_secs_f32(),
            e.looks,
            if state.0 { "still holds" } else { "let go of" },
            match state.1 {
                Some(o) => format!("another texture of ours at {o:#x} lies over the bytes read"),
                None => "no other texture of ours over the bytes read".into(),
            }
        )
    });
    e.sums = new;
    e.looked = Some(Instant::now());
    drop(g);
    if let Some(line) = line {
        let live = state.0 && state.1.is_none();
        if live {
            CHANGED_LIVE.hit();
        }
        if CHANGED.hit() <= 300 || (live && CHANGED_LIVE.get() <= 1500) {
            host::log!("{line}; {}", tiles());
        }
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_tell_one_changed_block() {
        let mut a = vec![7u8; 3 * 4096 + 100];
        let s = sums(&a);
        assert_eq!(s.len(), 4);
        a[2 * 4096 + 5] ^= 1;
        let t = sums(&a);
        assert_eq!(s.iter().zip(&t).filter(|(x, y)| x != y).count(), 1);
        assert_ne!(s[2], t[2]);
        a[3 * 4096 + 99] ^= 0x80;
        assert_ne!(sums(&a)[3], t[3], "the short last block is summed to its end");
    }
}
