//! The contract check (diag and test builds; `ONYX_CONTRACTS=0`, every crate's switch, or `ONYX_CONTRACT=0` off): at an engine draw,
//! dispatch or mesh dispatch, what each program's `.bind` says it reads against what gfx bound.
//! Run the first few times a pipeline meets a shape of bindings, cached after. Each failure is counted
//! by kind ("gfx: contract: ...") and logged once per pipeline, binding and kind; never a stop.
//! The first failure of each kind for a pipeline also writes the list's call trace (trace.rs).

use super::{get, Access, Bind, Entry, Form, Layout, ListState, UserKind};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Graphics::Direct3D12::*;

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| cfg!(debug_assertions) && ["ONYX_CONTRACTS", "ONYX_CONTRACT"].iter().all(|v| std::env::var(v).as_deref() != Ok("0")))
}

macro_rules! kinds {
    ($($name:ident: $text:literal,)*) => {
        $(pub(crate) static $name: host::Counter = host::Counter::new(concat!("gfx: contract: ", $text));)*
        /// Every kind (the verdict table names each: host verdict.rs).
        #[cfg(test)]
        pub(crate) static ALL: &[&host::Counter] = &[$(&$name),*];
    };
}
kinds! {
    ROOT_UNBOUND: "a root view the program reads at a place nothing on the list wrote (the sink buffer: reads give 0)",
    ROOT_NO_BYTES: "a root view with no home or under 16 bytes behind it (limit 0: reads give 0)",
    ROOT_SHORT: "a root view with fewer bytes behind it than the program reads",
    ROOT_TEXTURE: "a program reading a texture through a root view (a root view is a buffer)",
    ROOT_CBV_OFF256: "a root constant buffer off the 256-byte line (not set)",
    LIMIT_NO_VIEW: "a root-view limit word (Other(272)) for a parameter with no root view",
    TABLE_UNBOUND: "a descriptor table the program reads at a place nothing on the list wrote (0 given)",
    CONSTANTS_UNSET: "a constant the program reads at a place nothing on the list wrote (0 given)",
    OTHER_KIND: "a root argument the program reads at a place another kind of argument wrote (the console reads those dwords as it)",
    VIEW_ADDRESS_ZERO: "a view-address word with no buffer view's address behind it (0 given)",
    ENTRY_OUTSIDE: "a table entry the program reads outside the view table",
    ENTRY_UNWRITTEN: "a table entry the program reads that gfx never put a view in (a stale or never-made descriptor)",
    ENTRY_AT_ZERO: "a table entry the program reads holding a view made at address 0 (no texture placed: the console's descriptor names address 0 too)",
    ENTRY_ACCESS: "a table entry of another access than the program's (SRV, UAV, constant buffer)",
    ENTRY_KIND: "a table entry of another kind than the program's (buffer or texture)",
    ENTRY_FORM: "a buffer entry of another form than the program's (raw, typed, structured, element size)",
    ENTRY_DIMENSION: "a texture entry of another dimension than the program's",
    ENTRY_SHORT: "a buffer entry with fewer bytes than the program reads",
    ENTRY_LAYOUT: "a texture entry in a layout the program's access does not allow",
    SLOTS_UNSET: "a heap-indexing program with no slot table",
    REMAINDERS_UNSET: "a program reading the remainder table (t244) with none made",
    RT_UNSET: "a tracing program with no ray-tracing registry",
    MEMORY_UNMADE: "a title-memory program with no directory",
}

pub(crate) static LAYOUT_NOT_KNOWN: host::Counter = host::Counter::new("gfx: contract: texture entries whose layout at the draw is not known (no barrier on them in their own list): not judged");
/// The short entries (`ENTRY_SHORT`) by the game's view's form: a structured view (the console
/// checks only the index: it reads the bytes after the view where ours reads 0), and a typed one
/// (the console's check for it not traced). The rest are raw or constant-buffer views.
pub(crate) static SHORT_STRUCTURED: host::Counter = host::Counter::new("gfx: contract: buffer entries with fewer bytes than the program reads whose view is structured (the console checks only the index there: it reads the bytes after the view, ours 0)");
pub(crate) static SHORT_TYPED: host::Counter = host::Counter::new("gfx: contract: buffer entries with fewer bytes than the program reads whose view is typed (the console's range check for it not traced)");
static CHECKS: host::Counter = host::Counter::new("gfx: contract: pipelines and binding sets checked");
static SEEN: Mutex<Option<HashMap<u64, u8>>> = Mutex::new(None);
static LOGGED: Mutex<Option<HashSet<u64>>> = Mutex::new(None);
/// The (pipeline, kind) pairs whose list trace was written, and how many were (at most 60 a run).
static TRACED: Mutex<Option<HashSet<u64>>> = Mutex::new(None);
const TRACES: usize = 60;

/// A draw's shape: the pipeline's layout, which tables, root views and title memory the title
/// bound (not their values: the ring hands out new tables every draw), and which are read through
/// an earlier signature's place or another kind's.
fn shape(st: &ListState, layout: &Layout) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (layout.id, st.tables.set, st.views.set, st.memory.is_some(), st.carried_bits(), st.other_bits()).hash(&mut h);
    h.finish()
}

/// The draws of each shape checked (the owner: the first few times, never every call).
const FEW: u8 = 4;

struct Ctx<'a> {
    program: u32,
    bind: &'a Bind,
    layout: usize,
    list: usize,
}

impl Ctx<'_> {
    fn fail(&self, kind: &'static host::Counter, binding: &str, expected: &str, found: &str) {
        kind.hit();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.layout, kind.name, binding).hash(&mut h);
        let first = LOGGED.lock().unwrap().get_or_insert_with(HashSet::new).insert(h.finish());
        if first && kind.get() <= 64 {
            host::log!("{}: pipeline {} program {} ({}): {binding}: expected {expected}, found {found}", kind.name, self.program, self.bind.key, self.bind.stage);
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.layout, kind.name).hash(&mut h);
        let trace = {
            let mut g = TRACED.lock().unwrap();
            let t = g.get_or_insert_with(HashSet::new);
            t.len() < TRACES && t.insert(h.finish())
        };
        if trace {
            crate::trace::dump(self.list as *mut std::ffi::c_void, &format!("{}: pipeline {}: {binding}", kind.name, self.program));
        }
    }
}

/// The check at one draw (before_draw's resolved root views: title parameter, our parameter,
/// kind, title address, card address, bytes behind it).
pub(crate) fn check(st: &ListState, layout: &Layout, views: &[(u8, u32, u8, u64, u64, u32)]) {
    tables_said(st, layout);
    watch(st, layout);
    truth(st, layout);
    if !on() {
        return;
    }
    {
        let mut g = SEEN.lock().unwrap();
        let n = g.get_or_insert_with(HashMap::new).entry(shape(st, layout)).or_insert(0);
        if *n >= FEW {
            return;
        }
        *n += 1;
    }
    CHECKS.hit();
    let lay = layout.id as usize;
    if layout.slots.is_some() && super::slot_table().is_none() {
        let c = Ctx { program: st.program, bind: &layout.binds[0], layout: lay, list: st.list };
        c.fail(&SLOTS_UNSET, "t255", "the slot table", "none");
    }
    if layout.remainders.is_some() && crate::views::remainders_va().is_none() {
        let c = Ctx { program: st.program, bind: &layout.binds[0], layout: lay, list: st.list };
        c.fail(&REMAINDERS_UNSET, "t244", "the remainder table", "none");
    }
    if layout.rt.is_some() && crate::memdir::rt_table() == 0 {
        let c = Ctx { program: st.program, bind: &layout.binds[0], layout: lay, list: st.list };
        c.fail(&RT_UNSET, "t249", "the ray-tracing registry", "none");
    }
    if layout.memory.is_some() && st.memory.is_none() {
        let c = Ctx { program: st.program, bind: &layout.binds[0], layout: lay, list: st.list };
        c.fail(&MEMORY_UNMADE, "title memory", "its directory", "none");
    }
    for b in &layout.binds {
        let c = Ctx { program: st.program, bind: b, layout: lay, list: st.list };
        users(&c, st, views);
        roots(&c, st, b, views);
        entries(&c, st, b);
    }
}

/// Diag `ONYX_TABLES_SAID=<key>[,<key>...]`: at every call of a named program, the first 12 entries
/// of each table it reads, each with its game slot, the view's facts kind there (0 null, 1 buffer,
/// 2 texture, 3 constant buffer; +0x100 unordered access), and the host slots the engine slot
/// table sends its own and its raw-twin reads to.
fn tables_said(st: &ListState, layout: &Layout) {
    static KEYS: OnceLock<Vec<String>> = OnceLock::new();
    let keys = KEYS.get_or_init(|| std::env::var("ONYX_TABLES_SAID").map(|v| v.split(',').map(|k| k.trim().to_ascii_lowercase()).filter(|k| !k.is_empty()).collect()).unwrap_or_default());
    if keys.is_empty() {
        return;
    }
    let Some(v) = crate::views::get() else { return };
    static SEEN_KEYS: Mutex<Option<HashSet<String>>> = Mutex::new(None);
    for b in &layout.binds {
        if SEEN_KEYS.lock().unwrap().get_or_insert_with(HashSet::new).insert(b.key.clone()) {
            host::log!("gfx: tables said: program {} first called (pipeline {})", b.key, st.program);
        }
    }
    // Said for a program's first 40 calls, then every 1,000th (the face network's operations run
    // thousands of times a frame).
    static CALLS: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);
    for b in layout.binds.iter().filter(|b| keys.iter().any(|k| *k == b.key)) {
        let n = {
            let mut g = CALLS.lock().unwrap();
            let c = g.get_or_insert_with(HashMap::new).entry(b.key.clone()).or_insert(0);
            *c += 1;
            *c
        };
        if n > 40 && n % 1000 != 0 {
            continue;
        }
        let mut line = format!("gfx: tables of {} (pipeline {}, list {:#x}, call {n}):", b.key, st.program, st.list);
        for u in b.user.iter().filter(|u| u.kind == UserKind::Table) {
            let Some(h) = get(&st.tables, u.param as u32) else {
                line += &format!(" param {} unbound;", u.param);
                continue;
            };
            line += &format!(" param {} at {h:#x}:", u.param);
            for i in 0..12usize {
                let game = h as usize + i * crate::views::RECORD;
                let f = crate::views::facts(game);
                let s = v.game_slot(game);
                let (own, twin) = s.and_then(super::slot_entries).unwrap_or((u32::MAX, u32::MAX));
                // A buffer's stride and DXGI format too (facts words 1 and 4).
                let more = if f[0] & 0xff == 1 { format!(" st{} f{}", f[1], f[4]) } else { String::new() };
                line += &format!(" [{i} s{} k{:#x}{more} h{own} t{twin}]", s.map_or(-1, |s| s as i64), f[0]);
            }
            line += ";";
        }
        host::log!("{line}");
    }
}

/// The entries of each table a watched program's bind-less use is looked at for (a program
/// reads its tables' descriptors at any byte: the ray binning program reads entries 14, 19, 28).
const WATCH_ENTRIES: usize = 32;

/// (lane I2) `ONYX_WATCH_PROGRAM` (watch.rs): a watched program's table entries (title address
/// and bytes of each view its bind file says it reads) and root constants, kept at every use.
fn watch(st: &ListState, layout: &Layout) {
    watch_entry(st, layout);
    if crate::watch::keys().is_empty() {
        return;
    }
    for b in layout.binds.iter().filter(|b| crate::watch::watched(&b.key)) {
        let mut entries: Vec<crate::watch::Seen> = b
            .expects
            .iter()
            .filter_map(|e| {
                let Entry::Table(i) = e.entry else { return None };
                let game = get(&st.tables, e.param as u32)? as usize + i as usize * crate::views::RECORD;
                let f = crate::views::facts(game);
                Some(crate::watch::Seen { at: format!("table {} entry {i} ({:?} {:?} of {}; view kind {:#x} stride {} format {})", e.param, e.access, e.form, e.elem, f[0], f[1], f[4]), va: crate::views::address(game), bytes: f[3] as u64 })
            })
            .collect();
        // A bind file with no `view` lines (the engine's own `.bind`s): the buffer views and
        // constant buffers (facts kinds 1 and 3; a constant buffer's byte size is word 3 too)
        // among the first `WATCH_ENTRIES` entries of each table it reads.
        if b.expects.is_empty() {
            for u in b.user.iter().filter(|u| u.kind == UserKind::Table) {
                let Some(h) = get(&st.tables, u.param as u32) else { continue };
                for i in 0..WATCH_ENTRIES {
                    let game = h as usize + i * crate::views::RECORD;
                    let f = crate::views::facts(game);
                    if matches!(f[0] & 0xff, 1 | 3) {
                        entries.push(crate::watch::Seen { at: format!("table {} entry {i} (view kind {:#x} stride {} format {})", u.param, f[0], f[1], f[4]), va: crate::views::address(game), bytes: f[3] as u64 });
                    } else if f[0] == 0 && crate::views::address(game) != 0 {
                        // A view with an address and no facts (a ray-tracing structure's): its
                        // first 4 KiB (an empty structure is 256 bytes, `xlate::nativert`).
                        entries.push(crate::watch::Seen { at: format!("table {} entry {i} (no view facts)", u.param), va: crate::views::address(game), bytes: 4096 });
                    }
                }
            }
        }
        crate::watch::keep(&b.key, st.program, entries, st.consts.clone(), st.list);
    }
}

/// Diag `ONYX_WATCH_ENTRY=<program key>:<title parameter>:<entry's byte offset>:<byte read>`
/// (diag builds): at every draw or dispatch of the program, the word a raw read of that table
/// entry finds at that byte as the processor sees the title's memory, with the entry's slot-table
/// entries (its host slot and the raw-read one) and facts; said for the first draws that find 0
/// and every 2,000th draw. A program whose loop runs to a count it reads there runs 2^32 times
/// when it reads 0.
fn watch_entry(st: &ListState, layout: &Layout) {
    static W: OnceLock<Option<(String, u32, usize, usize)>> = OnceLock::new();
    let Some((key, param, entry, byte)) = W.get_or_init(|| {
        let v = std::env::var("ONYX_WATCH_ENTRY").ok()?;
        let p: Vec<&str> = v.split(':').collect();
        Some((p.first()?.to_ascii_lowercase(), p.get(1)?.parse().ok()?, p.get(2)?.parse().ok()?, p.get(3)?.parse().ok()?))
    }) else { return };
    if !layout.binds.iter().any(|b| &b.key == key) {
        return;
    }
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static ZEROS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let Some(t) = get(&st.tables, *param) else {
        return host::log!("gfx: watched entry: pipeline {}: table {param} unbound", st.program);
    };
    let game = t as usize + entry;
    let va = crate::views::address(game);
    let f = crate::views::facts(game);
    let slot = crate::views::get().and_then(|v| v.game_slot(game));
    let entries = slot.and_then(super::slot_entries);
    let word = (va != 0 && crate::readable(va as usize + byte, 4)).then(|| unsafe { std::ptr::read_unaligned((va as usize + byte) as *const u32) });
    let zero = word.is_none_or(|w| w == 0);
    let z = if zero { ZEROS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1 } else { ZEROS.load(std::sync::atomic::Ordering::Relaxed) };
    if (zero && z <= 40) || n % 2000 == 0 {
        host::log!("gfx: watched entry: draw {n} (zeros so far {z}), pipeline {}, list {:#x}: table {param} at {t:#x}, entry +{entry} = game {game:#x} (slot {slot:?}, host and raw-read slots {entries:?}), title address {va:#x}, facts {f:?}, word at +{byte}: {word:?}; gfx wrote a view there: {:?}, made over {:#x}, view dimension {:?}", st.program, st.list, crate::views::written(game), crate::views::owner(game), crate::views::dim(game));
    }
}

/// (lane I1, r3k) `ONYX_SLOT_TRUTH` (views/truth.rs): each table entry a checked program's bind
/// file names, the game's record against the host slot behind it, at the call.
fn truth(st: &ListState, layout: &Layout) {
    if !crate::views::truth::on() {
        return;
    }
    crate::views::truth::call_begins(st.list as usize);
    for b in layout.binds.iter().filter(|b| crate::views::truth::watched(&b.key)) {
        for e in &b.expects {
            let Entry::Table(i) = e.entry else { continue };
            let Some(t) = get(&st.tables, e.param as u32) else { continue };
            let game = t as usize + i as usize * crate::views::RECORD;
            crate::views::truth::check(st.list as usize, &b.key, e.param, i, game, e.form == Form::Raw && e.access != Access::Cbv);
        }
    }
}

/// Whether title parameter `p` is read at a place another kind of argument wrote.
fn other(st: &ListState, p: u8) -> bool {
    p < 64 && st.other_bits() >> p & 1 != 0
}

fn users(c: &Ctx, st: &ListState, views: &[(u8, u32, u8, u64, u64, u32)]) {
    for u in &c.bind.user {
        let at = || format!("user dword {} (parameter {})", u.dword, u.param);
        match u.kind {
            // A table anywhere in the view table is right in the engine path: it reaches the
            // program as its byte offset there and each entry through the slot table
            // (table_value); the ring rule is the other path's (views.rs host_table).
            UserKind::Table | UserKind::ViewAddress { .. } => match get(&st.tables, u.param as u32) {
                None => c.fail(&TABLE_UNBOUND, &at(), "a descriptor table", "none bound"),
                Some(h) => {
                    if other(st, u.param) {
                        c.fail(&OTHER_KIND, &at(), "a table at its place", &format!("{h:#x} made of another argument's dwords"));
                    }
                    if matches!(u.kind, UserKind::ViewAddress { high: false }) && crate::views::address(h as usize + u.in_param as usize * 4) == 0 {
                        let a = h as usize + u.in_param as usize * 4;
                        c.fail(&VIEW_ADDRESS_ZERO, &at(), "a buffer view's address", &format!("none at {a:#x} (gfx wrote a view there: {:?}; made over {:#x}, view dimension {:?})", crate::views::written(a), crate::views::owner(a), crate::views::dim(a)));
                    }
                }
            },
            UserKind::Constants => {
                if st.consts.get(u.param as usize).is_none_or(|v| v.len() <= u.in_param as usize) {
                    c.fail(&CONSTANTS_UNSET, &at(), &format!("constant {}", u.in_param), "not set");
                } else if other(st, u.param) {
                    c.fail(&OTHER_KIND, &at(), &format!("constant {} at its place", u.in_param), "another argument's dwords");
                }
            }
            UserKind::RootLimit => {
                if !views.iter().any(|v| v.0 == u.param) {
                    c.fail(&LIMIT_NO_VIEW, &at(), "a root view at that parameter", "none declared");
                }
            }
            _ => {}
        }
    }
}

fn roots(c: &Ctx, st: &ListState, b: &Bind, views: &[(u8, u32, u8, u64, u64, u32)]) {
    let mine = |kind: u8, i: u8| match kind {
        0 => b.root_cbv.contains(&i),
        1 => b.root_srv.contains(&i),
        _ => b.root_uav.contains(&i),
    };
    for &(gp, _, kind, addr, gpu, limit) in views.iter().filter(|v| mine(v.2, v.0)) {
        let at = format!("root {} {gp}", ["CBV", "SRV", "UAV"][kind as usize]);
        if addr == 0 {
            c.fail(&ROOT_UNBOUND, &at, "a bound view", "none");
            continue;
        }
        if other(st, gp) {
            c.fail(&OTHER_KIND, &at, "a view at its place", &format!("{addr:#x} made of another argument's dwords"));
        }
        if limit == 0 {
            c.fail(&ROOT_NO_BYTES, &at, "bytes behind it", &format!("none at {addr:#x}"));
        }
        if kind == 0 && gpu % 256 != 0 {
            c.fail(&ROOT_CBV_OFF256, &at, "a 256-byte line", &format!("card address {gpu:#x}"));
        }
        for e in b.expects.iter().filter(|e| e.param == gp && e.entry == Entry::Root) {
            if e.form == Form::Texture {
                c.fail(&ROOT_TEXTURE, &at, "a buffer", &format!("the program reads view dimension {}", e.dim));
            }
            if limit != 0 && e.reach > limit {
                c.fail(&ROOT_SHORT, &at, &format!("{} bytes", e.reach), &format!("{limit} at {addr:#x}"));
            }
        }
    }
}

fn entries(c: &Ctx, st: &ListState, b: &Bind) {
    for e in &b.expects {
        let Entry::Table(i) = e.entry else { continue };
        let Some(h) = get(&st.tables, e.param as u32) else { continue }; // counted at its user word
        let n = b.tables.iter().find(|t| t.0 == e.param).map_or(i + 1, |t| t.1);
        entry(c, (h as usize, n), i, &format!("table {} entry {i}", e.param), Some(e));
    }
    for &(param, n) in &b.tables {
        let Some(h) = get(&st.tables, param as u32) else { continue };
        // ponytail: the first 4,096 entries of a table (bindless ranges are heap-indexed).
        for i in 0..n.min(4096) {
            if b.expects.iter().any(|e| e.param == param && e.entry == Entry::Table(i)) {
                continue;
            }
            entry(c, (h as usize, n), i, &format!("table {param} entry {i}"), None);
        }
    }
}

/// Entry `i` of the table at game handle `table.0` (`table.1` entries the program reads) against
/// what the program reads there.
fn entry(c: &Ctx, table: (usize, u32), i: u32, at: &str, e: Option<&super::Expect>) {
    let game = table.0 + i as usize * crate::views::RECORD;
    match crate::views::written(game) {
        None => return c.fail(&ENTRY_OUTSIDE, at, "a slot of the view table", &format!("{game:#x}")),
        Some(false) => {
            // The game's own bytes there: words written by a path gfx does not see (a copy site
            // not patched) read non-zero; a table filled after the call is recorded reads zero or
            // an older lap's. Only while lines are still logged (64 a kind): the address check is a
            // VirtualQuery, milliseconds in the game's large heaps.
            let words: Option<[u32; 8]> = (ENTRY_UNWRITTEN.get() < 64 && crate::readable(game, 32)).then(|| unsafe { std::ptr::read_unaligned(game as *const [u32; 8]) });
            // The table's written extent and laps (logged lines only): a short run written this
            // present is a table the game laid out shorter than the program reads.
            let laps = words.map(|_| crate::views::table_laps(table.0, table.1)).unwrap_or_default();
            return c.fail(&ENTRY_UNWRITTEN, at, "a view (real or null)", &format!("nothing made at {game:#x}, the game's words there {words:x?}; {laps}"));
        }
        Some(true) => {}
    }
    // The folded ring: facts are the host slot's, so a host slot another game slot wrote since
    // holds that slot's view and facts, not this entry's (R9 fills it null after this check).
    if crate::views::holds_own(game) == Some(false) {
        return c.fail(&ENTRY_UNWRITTEN, at, "a view (real or null)", &format!("its host slot another game slot's since (the folded ring) at {game:#x}"));
    }
    // exe: X-335. A view the game made at address 0 (slots 70, 71): its texture object had no
    // placement yet (the view maker takes the address from the object, 0 before it is placed).
    // Whether a program reads one is the question; gfx's view there is null.
    if crate::views::owner(game) == crate::OWNER_AT {
        c.fail(&ENTRY_AT_ZERO, at, "a view over a resource", "a view made at address 0");
    }
    let Some(e) = e else { return };
    // A buffer read as raw bytes (not as a constant buffer) reads the raw twin of its slot where
    // the slot's view has one (engine.rs `raw_twins`).
    let twin = (e.form == Form::Raw && e.access != Access::Cbv).then(|| crate::views::twin_facts(game)).flatten();
    let f = twin.unwrap_or_else(|| crate::views::facts(game));
    let kind = f[0] & 0xff;
    if kind == 0 {
        return; // a null view: reads give 0, which is legal
    }
    let uav = f[0] & 0x100 != 0;
    let found_access = if kind == 3 { "a constant buffer" } else if uav { "a UAV" } else { "an SRV" };
    let want_access = match e.access {
        Access::Srv => "an SRV",
        Access::Uav => "a UAV",
        Access::Cbv => "a constant buffer",
    };
    // A constant buffer is a raw buffer view the program reads as one (port 5's twins too).
    let access_ok = match e.access {
        Access::Uav => uav,
        Access::Srv => !uav,
        Access::Cbv => !uav && kind != 2,
    };
    if !access_ok {
        c.fail(&ENTRY_ACCESS, at, want_access, found_access);
    }
    let texture = kind == 2;
    if texture != (e.form == Form::Texture) {
        return c.fail(&ENTRY_KIND, at, if texture { "a buffer" } else { "a texture" }, if texture { "a texture" } else { "a buffer" });
    }
    if texture {
        if let Some(d) = crate::views::dim(game).filter(|&d| d != 0 && d != e.dim) {
            c.fail(&ENTRY_DIMENSION, at, &format!("view dimension {}", e.dim), &format!("{d}"));
        }
        layout_ok(c, game, at, e.access == Access::Uav);
        return;
    }
    let (elem, bytes, flags) = (f[1], f[3], f[6]);
    // (lane I2) Raw and structured readers read bytes (xlate's `buffer`): a title structured view
    // is raw in its own host slot (lib.rs `structured_on_host_raw`), and a typed one of the
    // program's element size is read through its raw twin.
    let form_ok = match e.form {
        Form::Raw => flags & 1 != 0 || kind == 3 || flags & 2 != 0,
        // (lane I1, run 19) A structured reader of a structured view steps by the view's own
        // stride (xlate `view_stride`, from the slot table), as the console's buffer instructions
        // take it from the descriptor: the program's element size need not match.
        Form::Structured => flags & 2 != 0 || (flags & 3 == 0 && (e.elem == 0 || elem == e.elem)),
        Form::Typed => flags & 3 == 0 && (e.elem == 0 || elem == e.elem),
        Form::Texture => true,
    };
    let form_of = |kind: u32, elem: u32, flags: u32| if kind == 3 { "constant buffer".to_string() } else if flags & 1 != 0 { "raw".to_string() } else if flags & 2 != 0 { format!("structured of {elem} bytes") } else { format!("typed of {elem} bytes") };
    if !form_ok && e.access != Access::Cbv {
        let found = form_of(kind, elem, flags);
        // Where the view starts (its element line decides whether the program's form can be made
        // over the same bytes) and whether its slot has a raw twin's source and a twin (lane S).
        let found = format!("{found} (view at {:#x}, twin source {}, twin {})", crate::views::address(game), crate::views::twin_src(game), twin.is_some());
        c.fail(&ENTRY_FORM, at, &format!("{:?} of {} bytes", e.form, e.elem), &found);
    }
    if e.reach != 0 && bytes < e.reach {
        // (lane I1, row C2) The game's own view's form (not its raw twin's): the console checks
        // a raw view per dword (0 past its end, as the card does) but a structured one by index
        // only, so a read past its last element reads the bytes after it there, and 0 here. A
        // typed view's range check was not traced: counted apart.
        let g = crate::views::facts(game);
        let (gkind, gflags) = (g[0] & 0xff, g[6]);
        if gkind != 3 && gflags & 1 == 0 {
            (if gflags & 2 != 0 { &SHORT_STRUCTURED } else { &SHORT_TYPED }).hit();
        }
        let found = format!("{bytes} ({} view{})", form_of(gkind, g[1], gflags), if twin.is_some() { ", read through its raw twin" } else { "" });
        c.fail(&ENTRY_SHORT, at, &format!("{} bytes", e.reach), &found);
    }
}

/// A texture entry's layout (the one gfx last recorded it in) against the program's access.
fn layout_ok(c: &Ctx, game: usize, at: &str, uav: bool) {
    let owner = crate::views::owner(game);
    if owner == 0 || owner & crate::OWNER_AT != 0 {
        return;
    }
    // The layout at the draw's place: the list's own last barrier on it (the layout model's
    // record of the list, else gfx's own). Nothing else is evidence, with the model on or off:
    // the submitted layout is the one after the lists submitted when this one is *recorded*,
    // and lists submitted between that and this list's submission move it too (run 25: 7,517
    // judged with the model on that way against 267 off). So such an entry is counted as not
    // known and not judged (run 16: 9 of the 33 traced lines had no barrier of their own list).
    let here = crate::layouts::own_at(c.list as *mut _, crate::real_of(owner as *mut _)).filter(|&l| l != u32::MAX);
    let Some(l) = here.or_else(|| crate::own_layout(c.list as *mut _, owner as *mut _).filter(|&l| l != u32::MAX)) else {
        LAYOUT_NOT_KNOWN.hit();
        return;
    };
    let l = D3D12_BARRIER_LAYOUT(l as i32);
    let ok = if uav {
        [D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS, D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_UNORDERED_ACCESS, D3D12_BARRIER_LAYOUT_COMPUTE_QUEUE_UNORDERED_ACCESS].contains(&l)
    } else {
        [
            D3D12_BARRIER_LAYOUT_COMMON,
            D3D12_BARRIER_LAYOUT_GENERIC_READ,
            D3D12_BARRIER_LAYOUT_SHADER_RESOURCE,
            D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_READ,
            D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_COMMON,
            D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_GENERIC_READ,
            D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_SHADER_RESOURCE,
            D3D12_BARRIER_LAYOUT_COMPUTE_QUEUE_COMMON,
            D3D12_BARRIER_LAYOUT_COMPUTE_QUEUE_GENERIC_READ,
            D3D12_BARRIER_LAYOUT_COMPUTE_QUEUE_SHADER_RESOURCE,
        ]
        .contains(&l)
    };
    if !ok {
        c.fail(&ENTRY_LAYOUT, at, if uav { "the unordered-access layout" } else { "a readable layout" }, &format!("layout {}", l.0));
    }
}

#[cfg(test)]
#[test]
fn every_contract_kind_is_a_verdict_row() {
    for k in ALL {
        assert!(host::verdict::has_row(k.name), "host verdict.rs has no row {:?}", k.name);
    }
}

/// (lane I2, F31) A layout made where a freed one lived is a new shape: its checks run (the key was
/// the layout's address once; `tests::buffer_views_in_the_programs_form` lost its counts when its
/// layouts, made and freed in turn, landed on one address).
#[cfg(test)]
#[test]
fn a_layout_at_a_freed_layouts_address_is_a_new_shape() {
    let st = ListState::default();
    let mut l = Box::new(Layout { id: 1, ..Layout::default() });
    let first = shape(&st, &l);
    *l = Layout { id: 2, ..Layout::default() };
    assert_ne!(first, shape(&st, &l), "the same address, another layout");
}
