//! Texture views the game makes at a GPU address before a texture is there (slots 70, 71).
//!
//! The console's view is the address: a texture descriptor names memory, and the program reads
//! whatever the pages there hold when it runs, so a view made before stream has the texture reads
//! it once its pages arrive. A Direct3D 12 descriptor names a resource when it is made; a null one
//! reads zeros until the slot is written again. So each such null view is kept here, with what
//! the game asked, and made again over the texture once one is at its address: checked where every
//! draw's table entries pass (engine.rs `fill_holes`), once a present per entry. Any later write of
//! the slot (a view made there, or a copy into it) replaces it; a copy carries it.
//!
//! The same holds for a view made over a texture that is later replaced at its address (stream
//! makes a texture anew when the game describes another format family or more levels there, and
//! drops the old one; run 26: 4,748). The descriptor names the old texture, which is released
//! once the lists recorded so far have run; a list recorded later that binds the slot would read
//! a released resource. So every texture view made at an address is noted by address (`made_over`),
//! and a change of the homes there (`homes_changed`, from mem) keeps it here as replaced: the next
//! draw that reads the slot makes it again over what lies there now, or null until a texture is
//! there. Copies of the slot (the view table's entries) are noted with it.
// exe: X-334, X-335, X-336

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering::{AcqRel, Acquire, Relaxed}};
use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DESC;

/// What the game asked at slot 70 or 71: the description of what lies at the address, its
/// 40-byte view description followed by the u64 address, and which slot.
#[derive(Clone, Copy)]
pub(crate) struct Pending {
    pub res: D3D12_RESOURCE_DESC,
    pub view: [u64; 6],
    pub uav: bool,
    /// The present it was last checked at (u64::MAX: not yet).
    checked: u64,
    /// Made over a texture whose home at the address changed since: made again (over what is
    /// there, or null) at the next check whatever lies there.
    pub replaced: bool,
}

impl Pending {
    pub fn addr(&self) -> u64 {
        self.view[5]
    }
}

static KEPT: Mutex<Option<HashMap<usize, Pending>>> = Mutex::new(None);
/// Entries kept now: the draws' walk skips the lock while it is 0.
static LIVE: AtomicUsize = AtomicUsize::new(0);
/// Per game handle (its 32-byte record, modulo the table's size), how many entries of the two
/// maps (`KEPT`, `OVER`) it has: the draws' walk, the view makers and the copies take a lock only
/// where it is not 0. Counted up before an entry is added and down after one is taken out, so a
/// handle with an entry never reads 0; 4M counts over the view table's 1.25M slots and the
/// CPU-only heaps' handles, so two handles may share one (a count for the other costs one
/// locked lookup). Bits never cleared were set, in time, for every ring slot a noted view was
/// ever copied to, and every copy of the game's threads took the one lock (runs t-samp1, t-cc2).
const MARKS: usize = 1 << 22;
static MARK: [AtomicU16; MARKS] = [const { AtomicU16::new(0) }; MARKS];
fn mark(game: usize) -> &'static AtomicU16 {
    &MARK[(game / 32) % MARKS]
}
fn marked(game: usize) -> bool {
    mark(game).load(Acquire) != 0
}
fn counted_up(game: usize) {
    mark(game).fetch_add(1, AcqRel);
}
fn counted_down(game: usize) {
    mark(game).fetch_sub(1, AcqRel);
}
/// `m`'s entry at `game` set, counted when new.
fn kept_insert(m: &mut HashMap<usize, Pending>, game: usize, p: Pending) {
    if !m.contains_key(&game) {
        counted_up(game);
    }
    m.insert(game, p);
}
/// `m`'s entry at `game` taken out, counted.
fn kept_remove(m: &mut HashMap<usize, Pending>, game: usize) {
    if m.remove(&game).is_some() {
        counted_down(game);
    }
}
pub(crate) static MADE_NULL: host::Counter = host::Counter::new("gfx: texture views made null at an address with no texture yet, kept to be made again (slots 70, 71)");
pub(crate) static REPLACED: host::Counter = host::Counter::new("gfx: texture views made over a texture whose home at their address changed since, kept to be made again before a draw reads them");
pub(crate) static REMADE: host::Counter = host::Counter::new("gfx: texture views made again over the texture now at their address (null until it was there)");

fn with<R>(f: impl FnOnce(&mut HashMap<usize, Pending>) -> R) -> R {
    let mut g = KEPT.lock().unwrap();
    let m = g.get_or_insert_with(Default::default);
    let r = f(m);
    LIVE.store(m.len(), Relaxed);
    r
}

/// The null view just made at game handle `game` waits for a texture at its address.
pub(crate) fn keep(game: usize, res: D3D12_RESOURCE_DESC, view: [u64; 6], uav: bool) {
    MADE_NULL.hit();
    with(|m| kept_insert(m, game, Pending { res, view, uav, checked: u64::MAX, replaced: false }));
}

/// Texture views made over a texture at their address: (address -> game handles, handle ->
/// (address, what the game asked)).
#[derive(Default)]
struct Over {
    at: BTreeMap<u64, HashSet<usize>>,
    by: HashMap<usize, Pending>,
}
/// In shards by game handle, each under a lock of its own (every copy of a noted view takes one;
/// a change of homes looks in all of them), with each shard's count of entries.
const OVER_SHARDS: usize = 16;
static OVER: [Mutex<Option<Over>>; OVER_SHARDS] = [const { Mutex::new(None) }; OVER_SHARDS];
static OVER_LIVE: [AtomicUsize; OVER_SHARDS] = [const { AtomicUsize::new(0) }; OVER_SHARDS];

fn over_shard(game: usize) -> usize {
    (game >> 5) % OVER_SHARDS
}

/// Whether any view is noted (any shard has an entry).
fn any_over() -> bool {
    OVER_LIVE.iter().any(|n| n.load(Relaxed) != 0)
}

/// `f` on shard `i` of the noted views.
fn over_in<R>(i: usize, f: impl FnOnce(&mut Over) -> R) -> R {
    let mut g = OVER[i].lock().unwrap();
    let o = g.get_or_insert_with(Default::default);
    let r = f(o);
    OVER_LIVE[i].store(o.by.len(), Relaxed);
    r
}

/// `f` on the shard of game handle `game`.
fn over<R>(game: usize, f: impl FnOnce(&mut Over) -> R) -> R {
    over_in(over_shard(game), f)
}

impl Over {
    fn get(&self, game: usize) -> Option<Pending> {
        self.by.get(&game).copied()
    }
    fn remove(&mut self, game: usize) {
        if let Some(p) = self.by.remove(&game) {
            counted_down(game);
            if let Some(s) = self.at.get_mut(&p.addr()) {
                s.remove(&game);
                if s.is_empty() {
                    self.at.remove(&p.addr());
                }
            }
        }
    }
    fn insert(&mut self, game: usize, p: Pending) {
        // Counted up before the old entry is counted down: the count never reads 0 between.
        counted_up(game);
        self.remove(game);
        self.at.entry(p.addr()).or_default().insert(game);
        self.by.insert(game, p);
    }
}

/// The view just made at game handle `game` is over the texture at its address.
pub(crate) fn made_over(game: usize, res: D3D12_RESOURCE_DESC, view: [u64; 6], uav: bool) {
    static LISTEN: std::sync::Once = std::sync::Once::new();
    LISTEN.call_once(|| mem::on_homes_changed(homes_changed));
    over(game, |o| o.insert(game, Pending { res, view, uav, checked: u64::MAX, replaced: false }));
}

/// mem: the homes over `[va, va+len)` changed (any thread, some holding stream's lock): the
/// texture views made at those addresses are kept to be made again.
fn homes_changed(va: usize, len: usize) {
    if !any_over() {
        return;
    }
    let (lo, hi) = (va as u64, va.saturating_add(len) as u64);
    for i in 0..OVER_SHARDS {
        if OVER_LIVE[i].load(Relaxed) == 0 {
            continue;
        }
        // Kept first and taken out of the noted after: the handles' counts never read 0 between.
        let moved: Vec<(usize, Pending)> = over_in(i, |o| {
            let games: Vec<usize> = o.at.range(lo..hi).flat_map(|(_, s)| s.iter().copied()).collect();
            games.into_iter().filter_map(|g| o.get(g).map(|p| (g, p))).collect()
        });
        if moved.is_empty() {
            continue;
        }
        REPLACED.add(moved.len() as u64);
        with(|m| {
            for &(g, p) in &moved {
                kept_insert(m, g, Pending { checked: u64::MAX, replaced: true, ..p });
            }
        });
        over_in(i, |o| {
            for (g, p) in moved {
                // Unless the handle was noted anew meanwhile (another address).
                if o.get(g).is_some_and(|q| q.view == p.view) {
                    o.remove(g);
                }
            }
        });
    }
}

/// A fresh write at `game` (a view made there): what was kept there is gone.
pub(crate) fn forget(game: usize) {
    if !marked(game) {
        return;
    }
    if LIVE.load(Relaxed) != 0 {
        with(|m| kept_remove(m, game));
    }
    if OVER_LIVE[over_shard(game)].load(Relaxed) != 0 {
        over(game, |o| o.remove(game));
    }
}

/// A descriptor copy `src` -> `dst`: the kept view goes with it, or `dst`'s is gone.
pub(crate) fn carry(dst: usize, src: usize) {
    if !(marked(src) || marked(dst)) {
        return;
    }
    if any_over() {
        // The source's shard, then the destination's (never both locks at once).
        let p = if OVER_LIVE[over_shard(src)].load(Relaxed) != 0 { over(src, |o| o.get(src)) } else { None };
        match p {
            Some(p) => over(dst, |o| o.insert(dst, p)),
            None if OVER_LIVE[over_shard(dst)].load(Relaxed) != 0 => over(dst, |o| o.remove(dst)),
            None => {}
        }
    }
    if LIVE.load(Relaxed) != 0 {
        with(|m| match m.get(&src).copied() {
            Some(p) => kept_insert(m, dst, p),
            None => kept_remove(m, dst),
        });
    }
}

/// The view kept at `game`, if it was not checked at present `now` (marked checked).
pub(crate) fn due(game: usize, now: u64) -> Option<Pending> {
    if LIVE.load(Relaxed) == 0 || !marked(game) {
        return None;
    }
    with(|m| {
        let p = m.get_mut(&game)?;
        (p.checked != now).then(|| {
            p.checked = now;
            *p
        })
    })
}

/// Whether a view at `game` is noted as made over the texture at its address.
#[cfg(test)]
pub(crate) fn noted(game: usize) -> bool {
    any_over() && over(game, |o| o.by.contains_key(&game))
}

/// Whether a view is kept at `game`.
#[cfg(test)]
pub(crate) fn kept(game: usize) -> bool {
    LIVE.load(Relaxed) != 0 && with(|m| m.contains_key(&game))
}
