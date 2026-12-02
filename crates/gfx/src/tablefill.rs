//! The game's routine that fills a draw's view table, answered whole (exe: X-241; the routine
//! around three of the six inlined copies, read 2026-12-02, ledger id proposed X-737).
//!
//! `fill(context, layout, table)`: the layout lists, in three groups, which bound object's
//! 32-byte record goes where in a table just taken; the routine looks each object up in the
//! context (two of the groups keep a dirty word a refresh routine of the game's answers), takes
//! a default record where nothing is bound, and copies the record. 97 % of the inlined copies
//! of a frame are made here (run k-c1), each through an inline call that keeps the processor's
//! whole state. Two sites, either or neither in `gfx.patches.txt`:
//! - `gfx_table_fill` (a `jmp` at the routine's entry): this module's `fill` is the routine. One
//!   call a table, the records copied in game memory and between host slots as the sites did.
//! - `gfx_table_check` (a `call-hook` at each call of the routine's thin entry): the game's routine fills the
//!   table, then the same walk fills a table of our own and every record is compared: a proof
//!   that the walk reads the layout as the game does, before `fill` replaces it.
//! The game's addresses the walk needs (the two refresh routines, the default records' tables)
//! come from `gfx.sites.txt`: `table_refresh_a`, `table_refresh_c`, `table_defaults_a`,
//! `table_defaults_b`, `table_default_c`.

use crate::views::RECORD;

static TABLES: host::Counter = host::Counter::new("gfx: view tables filled by our own walk (site gfx_table_fill)");
static FILLED: host::Counter = host::Counter::new("gfx: records copied by our own table walk (site gfx_table_fill)");
static REFRESHED: host::Counter = host::Counter::new("gfx: bound objects our table walk had the game's refresh routines answer (a dirty word set)");
static CHECKED: host::Counter = host::Counter::new("gfx table check: tables walked again after the game filled them (site gfx_table_check)");
static COMPARED: host::Counter = host::Counter::new("gfx table check: records compared");
static DIFFER: host::Counter = host::Counter::new("gfx table check: records our walk would have filled otherwise than the game did");
static SAME_PRESENT: host::Counter = host::Counter::new("gfx table check: tables whose layout and records were those of a table filled earlier in the same present");
static LAST_PRESENT: host::Counter = host::Counter::new("gfx table check: tables whose layout and records were last filled in the present before");
static RECENT: host::Counter = host::Counter::new("gfx table check: tables whose layout and records were last filled 2 to 60 presents before");
static FRESH: host::Counter = host::Counter::new("gfx table check: tables whose layout and records were not filled in the 60 presents before");
static REPEAT_RECORDS: host::Counter = host::Counter::new("gfx table check: records of tables filled before within 60 presents (the copies a kept table would spare)");
static DIRTY_AFTER: host::Counter = host::Counter::new("gfx table check: dirty words still set after the game's fill (our walk would refresh there)");

/// The context's fields, as offsets from the context the routine is given (exe: X-737).
const BOUND_A: isize = -0x12740;
const DIRTY_A: isize = -0xc580;
const BOUND_B: isize = -0xedc0;
const BOUND_C: isize = -0xd240;
const DIRTY_C: isize = -0xb6c0;
/// What the refresh routines take first: the context's base.
const BASE: isize = -0x12780;
/// The layout: the three groups' counts, then the entries.
const COUNT_A: usize = 0xb;
const COUNT_B: usize = 0xd;
const COUNT_C: usize = 0xf;
const ENTRIES: usize = 0x18;
/// Where an object keeps the address of its record, by group.
const RECORD_AT_AB: usize = 0x18;
const RECORD_AT_C: usize = 0x38;

/// An entry's slot in the context's array, and its record's byte offset in the table.
pub(crate) fn slot(entry: u32) -> usize {
    (entry & 0x7ff) as usize
}
pub(crate) fn offset(entry: u32) -> usize {
    (entry >> 11 & 0x7fe0) as usize
}
/// Which of a group's five default records an entry with nothing bound takes.
pub(crate) fn default_of(entry: u32) -> usize {
    if entry & 0x8000 != 0 {
        4
    } else {
        (entry >> 12 & 3) as usize
    }
}

/// The game's addresses the walk needs.
#[derive(Clone, Copy)]
pub(crate) struct Game {
    pub refresh_a: usize,
    pub refresh_c: usize,
    pub defaults_a: usize,
    pub defaults_b: usize,
    pub default_c: usize,
}

fn game() -> Option<&'static Game> {
    static G: std::sync::OnceLock<Option<Game>> = std::sync::OnceLock::new();
    G.get_or_init(|| {
        let s = crate::views::site;
        let g = (|| Some(Game { refresh_a: s("table_refresh_a")?, refresh_c: s("table_refresh_c")?, defaults_a: s("table_defaults_a")?, defaults_b: s("table_defaults_b")?, default_c: s("table_default_c")? }))();
        if g.is_none() {
            host::log!("gfx: the table routine's addresses are not all in sites gfx.sites.txt (table_refresh_a, table_refresh_c, table_defaults_a, table_defaults_b, table_default_c)");
        }
        g
    })
    .as_ref()
}

/// (the context's base, the slot, what the slot holds, the dirty word: the bytes waiting there)
type Refresh = unsafe extern "win64" fn(usize, u64, usize, u64) -> usize;

/// The routine's walk: for each entry of the layout, `put(source record, offset in the table)`.
/// `refresh(group, slot, object, dirty word)` answers a dirty object (the word is the count of
/// bytes waiting at what the slot holds: the routine hands it on; None: dirty words are left as they
/// are, and counted by the caller through the returned number).
///
/// # Safety
/// `ctx` and `layout` are the routine's own arguments, and `g` the game's addresses.
pub(crate) unsafe fn walk(ctx: usize, layout: usize, g: &Game, refresh: Option<&dyn Fn(u8, usize, usize, u16) -> usize>, put: &mut dyn FnMut(usize, usize)) -> usize {
    let at = |off: isize| ctx.wrapping_add_signed(off);
    let rd = |a: usize| unsafe { *(a as *const usize) };
    let count = |off: usize| unsafe { *((layout + off) as *const u8) } as usize;
    let mut entry = (layout + ENTRIES) as *const u32;
    let mut dirty_seen = 0;
    let mut next = || {
        let e = unsafe { *entry };
        entry = unsafe { entry.add(1) };
        e
    };
    // A dirty object is answered again (and kept) before its record is read.
    let mut bound = |group: u8, dirty: Option<isize>, objects: isize, s: usize| -> usize {
        let slot_at = at(objects) + s * 8;
        let mut object = rd(slot_at);
        if let Some(d) = dirty {
            let word = (at(d) + s * 2) as *mut u16;
            let waiting = unsafe { *word };
            if waiting != 0 {
                match refresh {
                    Some(f) => {
                        unsafe { *word = 0 };
                        object = f(group, s, object, waiting);
                        unsafe { *(slot_at as *mut usize) = object };
                    }
                    None => dirty_seen += 1,
                }
            }
        }
        object
    };
    for _ in 0..count(COUNT_A) {
        let e = next();
        let object = bound(0, Some(DIRTY_A), BOUND_A, slot(e));
        let record = if object != 0 { rd(object + RECORD_AT_AB) } else { rd(g.defaults_a + default_of(e) * 8) };
        put(record, offset(e));
    }
    for _ in 0..count(COUNT_B) {
        let e = next();
        let object = bound(1, None, BOUND_B, slot(e));
        let record = if object != 0 { rd(object + RECORD_AT_AB) } else { rd(g.defaults_b + default_of(e) * 8) };
        put(record, offset(e));
    }
    for _ in 0..count(COUNT_C) {
        let e = next();
        let object = bound(2, Some(DIRTY_C), BOUND_C, slot(e));
        let record = if object != 0 { rd(object + RECORD_AT_C) } else { rd(g.default_c) };
        put(record, offset(e));
    }
    dirty_seen
}

/// Site `gfx_table_fill`: the routine itself.
///
/// # Safety
/// Called by the game in the routine's place, with its arguments.
pub(crate) unsafe extern "win64" fn fill(ctx: usize, layout: usize, table: usize) {
    let Some(g) = game() else { return host::stop!("gfx: site gfx_table_fill is on and gfx.sites.txt lacks the table routine's addresses", ()) };
    crate::soon(&TABLES);
    let refresh = |group: u8, s: usize, object: usize, waiting: u16| -> usize {
        crate::soon(&REFRESHED);
        let f: Refresh = unsafe { std::mem::transmute(if group == 0 { g.refresh_a } else { g.refresh_c }) };
        unsafe { f(ctx.wrapping_add_signed(BASE), s as u64, object, waiting as u64) }
    };
    unsafe {
        walk(ctx, layout, g, Some(&refresh), &mut |src, off| {
            let dst = table + off;
            crate::soon(&FILLED);
            std::ptr::copy_nonoverlapping(src as *const u8, dst as *mut u8, RECORD);
            crate::views::copy_descriptor(dst, src);
        });
    }
}

/// Site `gfx_table_check`: after the game's own fill of `table`, the same walk into a table of
/// ours, compared record by record (the first 20 differences said).
///
/// # Safety
/// Called by the hook after the routine's one call, with the routine's arguments.
pub(crate) unsafe extern "win64" fn check(_returned: usize, ctx: usize, layout: usize, table: usize, _: usize) {
    let Some(g) = game() else { return };
    // The hooked calls are of the routine's thin entry, which moves the context on to the one
    // the routine itself reads from (the offsets above are from that one) and jumps to it.
    let ctx = ctx.wrapping_add_signed(-BASE);
    crate::soon(&CHECKED);
    let mut n = 0u64;
    let mut differ = 0u64;
    // What a kept table would be known by: the layout, and each record's place and bytes.
    let mut key = 0x9e37_79b9_7f4a_7c15u64 ^ layout as u64;
    let dirty = unsafe {
        walk(ctx, layout, g, None, &mut |src, off| {
            n += 1;
            key = (key ^ off as u64).wrapping_mul(0x2545_f491_4f6c_dd1d).rotate_left(29);
            for w in 0..RECORD / 8 {
                key = (key ^ *((src + w * 8) as *const u64)).wrapping_mul(0x2545_f491_4f6c_dd1d).rotate_left(29);
            }
            let (ours, theirs) = (std::slice::from_raw_parts(src as *const u8, RECORD), std::slice::from_raw_parts((table + off) as *const u8, RECORD));
            if ours != theirs {
                differ += 1;
                if DIFFER.hit() <= 20 {
                    host::log!("gfx table check: at +{off:#x} of table {table:#x} (layout {layout:#x}) the game put {theirs:02x?} and our walk reads {ours:02x?} at {src:#x}");
                }
            }
        })
    };
    COMPARED.add(n);
    seen(key, n);
    if dirty > 0 {
        DIRTY_AFTER.add(dirty as u64);
    }
    let _ = differ;
}

/// A table of this key (layout and records) filled now: counted by how long ago one of the same
/// key was filled. Keys of the last 60 presents are kept.
fn seen(key: u64, records: u64) {
    static KEPT: std::sync::Mutex<Option<(std::collections::HashMap<u64, u64>, u64)>> = std::sync::Mutex::new(None);
    let now = host::meter::presents();
    let mut g = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let (kept, pruned) = g.get_or_insert_with(|| (Default::default(), 0));
    match kept.insert(key, now) {
        Some(at) if at == now => {
            crate::soon(&SAME_PRESENT);
            REPEAT_RECORDS.add(records);
        }
        Some(at) if at + 1 == now => {
            crate::soon(&LAST_PRESENT);
            REPEAT_RECORDS.add(records);
        }
        Some(at) if at + 60 >= now => {
            crate::soon(&RECENT);
            REPEAT_RECORDS.add(records);
        }
        _ => crate::soon(&FRESH),
    }
    if now >= *pruned + 120 {
        *pruned = now;
        kept.retain(|_, at| *at + 60 >= now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_gives_its_slot_its_offset_and_its_default() {
        // slot 5, record 3 (offset 0x60), default 2.
        let e = 5 | 3 << 16 | 2 << 12;
        assert_eq!((slot(e), offset(e), default_of(e)), (5, 0x60, 2));
        // Bit 15 takes the fifth default whatever bits 12 and 13 say.
        let e = 0x7ff | 0x8000 | 1 << 12;
        assert_eq!((slot(e), default_of(e)), (0x7ff, 4));
        assert_eq!(offset(0xffff_ffff), 0x7fe0);
    }

    /// A context, a layout of one entry a group, objects and defaults in plain memory: the walk
    /// puts each group's record at its place, refreshes the dirty one, and takes a default where
    /// nothing is bound.
    #[test]
    fn the_walk_fills_a_table_as_the_routine_does() {
        let mut mem = vec![0u64; 0x14000 / 8];
        let base = mem.as_mut_ptr() as usize;
        let ctx = base + 0x12780;
        let wr = |a: usize, v: usize| unsafe { *(a as *mut usize) = v };
        // Records: four distinct ones.
        let mut records = vec![[0u8; RECORD]; 5];
        for (i, r) in records.iter_mut().enumerate() {
            r.fill(i as u8 + 1);
        }
        let rec = |i: usize| records[i].as_ptr() as usize;
        // Objects: +0x18 (groups a, b) or +0x38 (group c) the record's address.
        let mut objects = vec![[0usize; 8]; 4];
        objects[0][3] = rec(0);
        objects[1][3] = rec(1);
        objects[2][7] = rec(2);
        objects[3][3] = rec(3);
        let obj = |i: usize| objects[i].as_ptr() as usize;
        // Group a: slot 7 bound to object 0, dirty: the refresh answers object 3. Slot 9 unbound.
        wr(ctx.wrapping_add_signed(BOUND_A) + 7 * 8, obj(0));
        unsafe { *((ctx.wrapping_add_signed(DIRTY_A) + 7 * 2) as *mut u16) = 0x80 };
        // Group b: slot 2 bound to object 1. Group c: slot 4 bound to object 2.
        wr(ctx.wrapping_add_signed(BOUND_B) + 2 * 8, obj(1));
        wr(ctx.wrapping_add_signed(BOUND_C) + 4 * 8, obj(2));
        // Defaults: group a's third is record 4.
        let defaults_a = [0usize, 0, rec(4), 0, 0];
        let g = Game { refresh_a: 0, refresh_c: 0, defaults_a: defaults_a.as_ptr() as usize, defaults_b: 0, default_c: 0 };
        // The layout: 2 entries in a, 1 in b, 1 in c.
        let mut layout = vec![0u32; 16];
        let lb = layout.as_mut_ptr() as *mut u8;
        unsafe {
            *lb.add(COUNT_A) = 2;
            *lb.add(COUNT_B) = 1;
            *lb.add(COUNT_C) = 1;
        }
        let entry = |slot: u32, record: u32, default: u32| slot | record << 16 | default << 12;
        layout[ENTRIES / 4] = entry(7, 0, 0);
        layout[ENTRIES / 4 + 1] = entry(9, 1, 2);
        layout[ENTRIES / 4 + 2] = entry(2, 2, 0);
        layout[ENTRIES / 4 + 3] = entry(4, 3, 0);
        let mut put: Vec<(usize, usize)> = Vec::new();
        let refreshed = std::cell::Cell::new((9u8, 0usize, 0usize, 0u16));
        let refresh = |group: u8, s: usize, o: usize, waiting: u16| {
            refreshed.set((group, s, o, waiting));
            obj(3)
        };
        let dirty = unsafe { walk(ctx, layout.as_ptr() as usize, &g, Some(&refresh), &mut |src, off| put.push((src, off))) };
        assert_eq!(dirty, 0);
        assert_eq!(refreshed.get(), (0, 7, obj(0), 0x80), "what the slot held and its dirty word were given to the refresh");
        assert_eq!(put, vec![(rec(3), 0), (rec(4), 0x20), (rec(1), 0x40), (rec(2), 0x60)]);
        assert_eq!(unsafe { *((ctx.wrapping_add_signed(BOUND_A) + 7 * 8) as *const usize) }, obj(3), "the refreshed object is kept");
        assert_eq!(unsafe { *((ctx.wrapping_add_signed(DIRTY_A) + 7 * 2) as *const u16) }, 0, "its dirty word is cleared");
        // With no refresh given (the check), a dirty word is counted and left.
        unsafe { *((ctx.wrapping_add_signed(DIRTY_A) + 7 * 2) as *mut u16) = 1 };
        let dirty = unsafe { walk(ctx, layout.as_ptr() as usize, &g, None, &mut |_, _| ()) };
        assert_eq!(dirty, 1);
        let _ = base;
    }
}
