//! (diag) One translated compute program replayed on the card outside the game, with the inputs it
//! had at one use in the game: what it costs (the card's timestamps around its dispatch, the
//! median of several runs) and what it writes. A measurement, not a test of this crate: it runs
//! only when asked.
//!
//! ```text
//! ONYX_REPLAY_KEY=<cache key> ONYX_REPLAY_DUMP=<dump folder> [switches] \
//!   cargo test -p xlate --offline --lib replay_a_program -- --ignored --nocapture
//! ```
//!
//! What it takes:
//! - the program: `<key>.spv` and `<key>.bind` of the engine cache `ONYX_REPLAY_CACHE` (default
//!   `~/.cache/onyx/spv-cache-w64`; its pack or loose files), or the files `ONYX_REPLAY_SPV` and
//!   `ONYX_REPLAY_BIND` (a translation made apart, `xlate one ... --spirv`);
//! - a dump of its inputs made in the game by gfx's `ONYX_WATCH_PROGRAM` with `ONYX_WATCH_DUMP`
//!   (debug-assertion builds): `uses.tsv` and the `.bin` files beside it. Each line of `uses.tsv`
//!   is one table entry at one use: present, key, instance, use number, pipeline, group counts,
//!   root constants, the entry's label (`table T entry K (... view kind K stride S format F)`),
//!   its title address, its bytes and the file of the card's bytes right before the use (at most
//!   1 MiB). `ONYX_REPLAY_USE=<use number>` picks the use (default: the key's first).
//!
//! How the use is rebuilt, as gfx and facade bind a program (`emit::spirv`'s module notes):
//! every entry's bytes are put at their title address in one buffer of title memory, made of the
//! 64 KiB pages the entries touch (zeros where the dump has no bytes); the directory of title
//! memory (`SLOT_MEMORY`) names that buffer, copy 1, for those pages; each entry is a view of
//! that buffer at its title slot (table T at title slot `4096 * (T + 1)`), raw (with the
//! remainder of its address below 16 bytes, `SLOT_REMAINDERS`) and, for a typed buffer, typed in
//! its format; the slot table (`SLOT_STRIDES`) gives each its stride, its integer-ness, its
//! title address and its host slot (and its raw twin's). User data: tables, root constants (the
//! dump's), title addresses of entries (`USER_VIEW_ADDRESS`), the memory base; group base 0.
//! Entries alias in title memory as in the game: a write through one view is seen through the
//! address. Not rebuilt: textures and samplers (the dump has none), root views of the title's own
//! (zeros, said), entries past a table's first 12 (the dump lists no more).
//!
//! Switches:
//! - `ONYX_REPLAY_POKE=e<i>+<byte>=<u32>[,...]`: sets a dword of entry `e<i>` (the dump's label
//!   column) before the runs (`e9+48=0`: a structure's root word to 0);
//! - `ONYX_REPLAY_EMPTY_STRUCTURES=t<T>e<K>[,...]`: those table entries as empty ray-tracing
//!   structures (`nativert::write_empty_image`) at addresses of their own;
//! - `ONYX_REPLAY_RUNS=<n>` (default 15, after 2 not counted);
//! - `ONYX_REPLAY_GROUPS=x,y,z`: the group counts (default: the dump's, an indirect dispatch's
//!   from its `indirect arguments` entry);
//! - `ONYX_REPLAY_WATCH=e<i>+<byte>[,...]`: those dwords after each run, with its time and the
//!   pages it reached with no copy;
//! - `ONYX_REPLAY_PLACE=system|card` (default `system`): where title memory lives (the game's
//!   is the processor's memory imported, `vk::Card::import_memfd`);
//! - `ONYX_REPLAY_TABLES=system|card` (default `system`): where the host's tables live (slot
//!   table, remainders, the directory of title memory, user data);
//! - `ONYX_REPLAY_OUT=<folder>`: the written entries' bytes after the last run, `<e<i>>.bin`;
//! - `ONYX_VK_CARD=<part of a name>` (default `6950`): the card, opened as the game opens it
//!   (`vk::Card`, its features and extensions).
//!
//! It prints the program's time (median, minimum, maximum), each entry the program writes (by
//! the bind file's `table_uav_write`) with the dwords that changed, the pages of title memory the
//! program reached without a copy (the fault notes), and the step-budget count where the program
//! has one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use vk::ash::vk as v;

use super::{binding, set};
use crate::emit::{
    MEMORY_PAGES, RT_DWORDS, SLOT_FAULTS, SLOT_MEMORY, SLOT_REMAINDERS, SLOT_REMAP, SLOT_REMAP_TWIN_BYTES, SLOT_STRIDES, SLOT_STRIDES_COUNT, USER_GROUP_BASE, USER_MEMORY_BASE,
    USER_VIEW_ADDRESS, VIEW_ADDRESSES, VIEW_INTEGER, VIEW_SIGNED, VIEW_STRIDE_BITS,
};

/// Bytes of a page of title memory (the directory's).
const PAGE: u64 = 1 << 16;
/// The title slot of table `t`'s first entry.
fn table_slot(t: u32) -> u32 {
    4096 * (t + 1)
}
/// The title slot of the memory copies' base (`USER_MEMORY_BASE` dword 0): copy 1 is the next.
const MEMORY_BASE_SLOT: u32 = 64;

/// A `.bind` file's lines the replay reads.
#[derive(Default, Debug)]
struct Bind {
    user_dwords: u32,
    /// (dword, root parameter, kind, dword in the parameter)
    user: Vec<(u32, u32, String, u32)>,
    root_cbv: Vec<u32>,
    root_srv: Vec<u32>,
    root_uav: Vec<u32>,
    /// (root parameter, dword; u32::MAX: any)
    writes: Vec<(u32, u32)>,
}

fn parse_bind(text: &str) -> Bind {
    let mut b = Bind::default();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let n = |i: usize| f.get(i).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
        match f[0] {
            "user_dwords" => b.user_dwords = n(1),
            "user" => b.user.push((n(1), n(2), f.get(3).copied().unwrap_or("").to_string(), n(4))),
            "root_cbv" => b.root_cbv.push(n(1)),
            "root_srv" => b.root_srv.push(n(1)),
            "root_uav" => b.root_uav.push(n(1)),
            "table_uav_write" => b.writes.push((n(1), n(2))),
            _ => {}
        }
    }
    b
}

/// One table entry at the use.
struct Entry {
    /// `e<i>`, the dump's.
    name: String,
    label: String,
    table: u32,
    index: u32,
    kind: u32,
    stride: u32,
    format: u32,
    va: u64,
    bytes: u64,
    data: Vec<u8>,
    /// Where its home was in the game (gfx's watch, `home card` / `home pc`): Some(true) card
    /// memory, Some(false) PC memory, None not said; and the region of title memory it lies in.
    home_card: Option<bool>,
    region: String,
}

/// The use replayed.
struct Use {
    present: String,
    number: String,
    groups: [u32; 3],
    consts: Vec<Vec<u32>>,
    entries: Vec<Entry>,
}

/// The number after `what` in `s` (decimal, or hex after `0x`).
fn number_after(s: &str, what: &str) -> Option<u64> {
    let rest = &s[s.find(what)? + what.len()..];
    let tok: String = rest.trim_start().chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    match tok.strip_prefix("0x") {
        Some(h) => u64::from_str_radix(h, 16).ok(),
        None => tok.parse().ok(),
    }
}

fn read_use(dir: &std::path::Path, key: &str, want: Option<&str>) -> Result<Use, String> {
    let text = std::fs::read_to_string(dir.join("uses.tsv")).map_err(|e| format!("{}: {e}", dir.join("uses.tsv").display()))?;
    let mut out: Option<Use> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 12 || !f[1].eq_ignore_ascii_case(key) {
            continue;
        }
        if want.is_some_and(|w| w != f[3]) {
            continue;
        }
        if let Some(u) = &out
            && u.number != f[3]
        {
            break;
        }
        let u = out.get_or_insert_with(|| {
            let groups: Vec<u32> = f[5].trim_start_matches("groups Some([").trim_end_matches("])").split(',').filter_map(|x| x.trim().parse().ok()).collect();
            // `constants [[a, b], [], [c]]`, hex
            let inner = f[6].trim_start_matches("constants ").trim();
            let inner = inner.strip_prefix('[').and_then(|x| x.strip_suffix(']')).unwrap_or("");
            let consts = inner
                .split(']')
                .map(|p| p.trim_start_matches([',', ' ', '[']))
                .map(|p| p.split(',').filter_map(|x| u32::from_str_radix(x.trim().trim_start_matches("0x"), 16).ok()).collect())
                .collect();
            Use { present: f[0].to_string(), number: f[3].to_string(), groups: [groups.first().copied().unwrap_or(1), groups.get(1).copied().unwrap_or(1), groups.get(2).copied().unwrap_or(1)], consts, entries: Vec::new() }
        });
        let label = f[8];
        let va = u64::from_str_radix(f[9].trim_start_matches("0x"), 16).map_err(|e| format!("{line}: {e}"))?;
        let bytes: u64 = f[10].parse().map_err(|e| format!("{line}: {e}"))?;
        let data = std::fs::read(dir.join(f[11])).unwrap_or_default();
        // An indirect dispatch's records (gfx's watch): the group counts the card read, the
        // first record's three dwords.
        if label.starts_with("indirect arguments") {
            let d: Vec<u32> = data.chunks_exact(4).take(3).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
            match d[..] {
                [x, y, z] => u.groups = [x, y, z],
                _ => println!("replay: {label}: not copied, the groups stay {:?}", u.groups),
            }
            continue;
        }
        u.entries.push(Entry {
            name: f[7].to_string(),
            label: label.to_string(),
            table: number_after(label, "table").ok_or(format!("no table in {label}"))? as u32,
            index: number_after(label, "entry").ok_or(format!("no entry in {label}"))? as u32,
            kind: number_after(label, "view kind").unwrap_or(0) as u32,
            stride: number_after(label, "stride").unwrap_or(0) as u32,
            format: number_after(label, "format").unwrap_or(0) as u32,
            va,
            bytes: bytes.max(data.len() as u64),
            data,
            home_card: f.get(12).and_then(|h| if h.starts_with("home card") { Some(true) } else if h.starts_with("home pc") { Some(false) } else { None }),
            region: f.get(12).and_then(|h| h.split("region ").nth(1)).and_then(|r| r.split(" at ").next()).unwrap_or("").to_string(),
        });
    }
    let mut u = out.ok_or(format!("no use of {key} in {}", dir.join("uses.tsv").display()))?;
    // `ONYX_REPLAY_GROUPS=x,y,z`: the group counts, whatever the dump says.
    if let Some(g) = std::env::var("ONYX_REPLAY_GROUPS").ok() {
        let g: Vec<u32> = g.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if let [x, y, z] = g[..] {
            u.groups = [x, y, z];
        }
    }
    Ok(u)
}

/// Gfx's integer kind of a DXGI format (`engine::format_kind`): (integer, signed).
fn format_kind(f: u32) -> (bool, bool) {
    match f {
        3 | 7 | 12 | 17 | 22 | 25 | 30 | 36 | 42 | 47 | 50 | 57 | 62 => (true, false),
        4 | 8 | 14 | 18 | 32 | 38 | 43 | 52 | 59 | 64 => (true, true),
        _ => (false, false),
    }
}

/// The Vulkan format of a typed buffer view of DXGI format `f` (the common ones).
fn vk_format(f: u32) -> Option<v::Format> {
    use v::Format as F;
    Some(match f {
        2 => F::R32G32B32A32_SFLOAT,
        3 => F::R32G32B32A32_UINT,
        4 => F::R32G32B32A32_SINT,
        10 => F::R16G16B16A16_SFLOAT,
        11 => F::R16G16B16A16_UNORM,
        12 => F::R16G16B16A16_UINT,
        13 => F::R16G16B16A16_SNORM,
        14 => F::R16G16B16A16_SINT,
        16 => F::R32G32_SFLOAT,
        17 => F::R32G32_UINT,
        18 => F::R32G32_SINT,
        24 => F::A2B10G10R10_UNORM_PACK32,
        25 => F::A2B10G10R10_UINT_PACK32,
        26 => F::B10G11R11_UFLOAT_PACK32,
        28 => F::R8G8B8A8_UNORM,
        30 => F::R8G8B8A8_UINT,
        31 => F::R8G8B8A8_SNORM,
        32 => F::R8G8B8A8_SINT,
        34 => F::R16G16_SFLOAT,
        35 => F::R16G16_UNORM,
        36 => F::R16G16_UINT,
        37 => F::R16G16_SNORM,
        38 => F::R16G16_SINT,
        39 | 42 => F::R32_UINT,
        41 => F::R32_SFLOAT,
        43 => F::R32_SINT,
        49 => F::R8G8_UNORM,
        50 => F::R8G8_UINT,
        51 => F::R8G8_SNORM,
        52 => F::R8G8_SINT,
        54 => F::R16_SFLOAT,
        56 => F::R16_UNORM,
        57 => F::R16_UINT,
        58 => F::R16_SNORM,
        59 => F::R16_SINT,
        61 => F::R8_UNORM,
        62 => F::R8_UINT,
        63 => F::R8_SNORM,
        64 => F::R8_SINT,
        87 => F::B8G8R8A8_UNORM,
        _ => return None,
    })
}

fn texel_bytes(f: v::Format) -> u64 {
    use v::Format as F;
    match f {
        F::R32G32B32A32_SFLOAT | F::R32G32B32A32_UINT | F::R32G32B32A32_SINT => 16,
        F::R16G16B16A16_SFLOAT | F::R16G16B16A16_UNORM | F::R16G16B16A16_UINT | F::R16G16B16A16_SNORM | F::R16G16B16A16_SINT | F::R32G32_SFLOAT | F::R32G32_UINT | F::R32G32_SINT => 8,
        F::R8G8_UNORM | F::R8G8_UINT | F::R8G8_SNORM | F::R8G8_SINT | F::R16_SFLOAT | F::R16_UNORM | F::R16_UINT | F::R16_SNORM | F::R16_SINT => 2,
        F::R8_UNORM | F::R8_UINT | F::R8_SNORM | F::R8_SINT => 1,
        _ => 4,
    }
}

/// The descriptors a module declares: (set, binding) -> (type, whether a runtime array).
fn reflect(w: &[u32]) -> BTreeMap<(u32, u32), (v::DescriptorType, bool)> {
    let (mut sets, mut bindings, mut pointers, mut runtime, mut images, mut samplers, mut vars) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new(), BTreeMap::new(), BTreeMap::new(), Vec::new(), Vec::new());
    let mut i = 5;
    while i < w.len() {
        let (n, op) = ((w[i] >> 16) as usize, w[i] & 0xFFFF);
        if n == 0 {
            break;
        }
        let o = &w[i + 1..i + n];
        match op {
            71 if o[1] == 34 => {
                sets.insert(o[0], o[2]);
            }
            71 if o[1] == 33 => {
                bindings.insert(o[0], o[2]);
            }
            32 => {
                pointers.insert(o[0], (o[1], o[2]));
            }
            29 => {
                runtime.insert(o[0], o[1]);
            }
            25 => {
                images.insert(o[0], (o[2], o[6]));
            }
            26 => samplers.push(o[0]),
            59 => vars.push((o[1], o[0])),
            _ => {}
        }
        i += n;
    }
    let mut out = BTreeMap::new();
    for (var, ptr) in vars {
        let (Some(&s), Some(&b)) = (sets.get(&var), bindings.get(&var)) else { continue };
        let (class, mut pointee) = pointers[&ptr];
        let array = if let Some(&e) = runtime.get(&pointee) {
            pointee = e;
            true
        } else {
            false
        };
        let ty = match class {
            2 => v::DescriptorType::UNIFORM_BUFFER,
            12 => v::DescriptorType::STORAGE_BUFFER,
            _ if samplers.contains(&pointee) => v::DescriptorType::SAMPLER,
            _ => match images.get(&pointee) {
                Some(&(5, 1)) => v::DescriptorType::UNIFORM_TEXEL_BUFFER,
                Some(&(5, _)) => v::DescriptorType::STORAGE_TEXEL_BUFFER,
                Some(&(_, 1)) => v::DescriptorType::SAMPLED_IMAGE,
                _ => v::DescriptorType::STORAGE_IMAGE,
            },
        };
        out.insert((s, b), (ty, array));
    }
    out
}

/// The wave size a module says it requires (`onyx wave N`).
fn wave_said(w: &[u32]) -> Option<u32> {
    let mut i = 5;
    while i < w.len() {
        let (n, op) = ((w[i] >> 16) as usize, w[i] & 0xffff);
        if n == 0 || op == 54 {
            return None;
        }
        if op == 330 {
            let text: Vec<u8> = w.get(i + 1..i + n)?.iter().flat_map(|x| x.to_le_bytes()).take_while(|&b| b != 0).collect();
            if let Some(l) = std::str::from_utf8(&text).ok().and_then(|t| t.strip_prefix("onyx wave ")).and_then(|t| t.parse().ok()) {
                return Some(l);
            }
        }
        i += n;
    }
    None
}

/// A buffer of the card and its memory, mapped where the processor reaches it.
struct Buf {
    buffer: v::Buffer,
    memory: v::DeviceMemory,
    ptr: *mut u8,
    size: u64,
}

fn make(card: &vk::Card, size: u64, place: vk::Place) -> Buf {
    let size = size.max(256).next_multiple_of(256);
    let (buffer, req) = card.buffer(size, vk::Import::No).unwrap();
    let ty = card.memory_type_for(place).filter(|t| req.memory_type_bits & (1 << t) != 0).expect("a memory type");
    let memory = card.allocate_type(ty, req.size).unwrap();
    unsafe { card.device.bind_buffer_memory(buffer, memory, 0).unwrap() };
    let ptr = if matches!(place, vk::Place::Card) { std::ptr::null_mut() } else { card.map(memory).unwrap() as *mut u8 };
    if !ptr.is_null() {
        unsafe { std::ptr::write_bytes(ptr, 0, size as usize) };
    }
    Buf { buffer, memory, ptr, size }
}

impl Buf {
    fn words(&mut self) -> &mut [u32] {
        assert!(!self.ptr.is_null());
        unsafe { std::slice::from_raw_parts_mut(self.ptr as *mut u32, self.size as usize / 4) }
    }
    fn bytes(&mut self) -> &mut [u8] {
        assert!(!self.ptr.is_null());
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.size as usize) }
    }
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.is_empty())
}

#[test]
#[ignore = "a measurement on the card with a dump from the game: ONYX_REPLAY_KEY, ONYX_REPLAY_DUMP"]
fn replay_a_program() {
    let key = env("ONYX_REPLAY_KEY").expect("ONYX_REPLAY_KEY=<the program's cache key>").to_ascii_lowercase();
    let dump = PathBuf::from(env("ONYX_REPLAY_DUMP").expect("ONYX_REPLAY_DUMP=<folder with uses.tsv>"));
    let home = env("HOME").unwrap_or_default();
    let (words, bind_text) = match (env("ONYX_REPLAY_SPV"), env("ONYX_REPLAY_BIND")) {
        (Some(s), Some(b)) => (std::fs::read(&s).unwrap_or_else(|e| panic!("{s}: {e}")), std::fs::read_to_string(&b).unwrap_or_else(|e| panic!("{b}: {e}"))),
        _ => {
            let cache = PathBuf::from(env("ONYX_REPLAY_CACHE").unwrap_or(format!("{home}/.cache/onyx/spv-cache-w64"))).join("shader");
            let spv = crate::cachepack::read(&cache, &format!("dxil/{key}.spv")).unwrap_or_else(|| panic!("no dxil/{key}.spv in {}", cache.display()));
            let bind = crate::cachepack::read(&cache, &format!("dxil/{key}.bind")).unwrap_or_else(|| panic!("no dxil/{key}.bind in {}", cache.display()));
            (spv, String::from_utf8_lossy(&bind).into_owned())
        }
    };
    let words: Vec<u32> = words.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    let bind = parse_bind(&bind_text);
    let mut u = read_use(&dump, &key, env("ONYX_REPLAY_USE").as_deref()).unwrap();
    println!("replay: {key}: use {} of present {} ({} entries), groups {:?}, root constants {:x?}", u.number, u.present, u.entries.len(), u.groups, u.consts);
    // `ONYX_REPLAY_EMPTY_STRUCTURES=t<T>e<K>[,...]`: those table entries (ray-tracing structure
    // views, which the dump does not have) as structures no ray hits, each at an address of its
    // own: `nativert::write_empty_image`, what the game's structures hold with ray tracing off.
    if let Some(list) = env("ONYX_REPLAY_EMPTY_STRUCTURES") {
        for (n, t) in list.split(',').enumerate() {
            let (table, index) = t.trim().trim_start_matches('t').split_once('e').expect("t<T>e<K>");
            let mut data = vec![0u8; crate::nativert::EMPTY_IMAGE_SIZE];
            crate::nativert::write_empty_image(&mut data);
            let va = 0x1f_0000_0000 + n as u64 * PAGE;
            println!("replay: table {table} entry {index}: an empty structure at {va:#x}");
            u.entries.push(Entry {
                name: format!("s{n}"),
                label: format!("table {table} entry {index} (an empty structure)"),
                table: table.parse().unwrap(),
                index: index.parse().unwrap(),
                kind: 0,
                stride: 0,
                format: 0,
                va,
                bytes: data.len() as u64,
                data,
                home_card: None,
                region: String::new(),
            });
        }
    }
    if let Some(pokes) = env("ONYX_REPLAY_POKE") {
        for p in pokes.split(',') {
            let (at, value) = p.split_once('=').expect("e<i>+<byte>=<value>");
            let (name, byte) = at.split_once('+').expect("e<i>+<byte>=<value>");
            let value = match value.trim().strip_prefix("0x") {
                Some(h) => u32::from_str_radix(h, 16).unwrap(),
                None => value.trim().parse().unwrap(),
            };
            let byte: usize = byte.trim().parse().unwrap();
            let e = u.entries.iter_mut().find(|e| e.name == name.trim()).unwrap_or_else(|| panic!("no entry {name}"));
            if e.data.len() < byte + 4 {
                e.data.resize(byte + 4, 0);
            }
            println!("replay: poke {name} +{byte}: {:#x} -> {value:#x}", u32::from_le_bytes(e.data[byte..byte + 4].try_into().unwrap()));
            e.data[byte..byte + 4].copy_from_slice(&value.to_le_bytes());
        }
    }

    // Title memory: the pages the entries touch, in order; an entry is contiguous in it.
    let mut pages = BTreeSet::new();
    for e in &u.entries {
        if e.va != 0 {
            for p in e.va / PAGE..=(e.va + e.bytes.max(4) - 1) / PAGE {
                pages.insert(p);
            }
        }
    }
    let pages: Vec<u64> = pages.into_iter().collect();
    let place_of = |va: u64| pages.binary_search(&(va / PAGE)).ok().map(|i| i as u64 * PAGE + va % PAGE);
    let pool_bytes = pages.len() as u64 * PAGE;
    assert!(pool_bytes <= 1 << 30, "title memory of {pool_bytes} bytes");

    let card = vk::Card::open_named(Some(env("ONYX_VK_CARD").as_deref().unwrap_or("6950"))).unwrap();
    let facts = card.facts().clone();
    println!("replay: on {}; title memory {} pages ({} KiB)", card.name(), pages.len(), pool_bytes >> 10);
    let place = match env("ONYX_REPLAY_PLACE").as_deref() {
        Some("card") => vk::Place::Card,
        _ => vk::Place::System,
    };
    let d = &card.device;

    // The title memory as the dump has it (staging), the one the program reads (`place`).
    let mut initial = make(&card, pool_bytes, vk::Place::System);
    for e in &u.entries {
        if let Some(at) = place_of(e.va) {
            let n = e.data.len().min(e.bytes as usize);
            initial.bytes()[at as usize..at as usize + n].copy_from_slice(&e.data[..n]);
        }
    }
    let memory = make(&card, pool_bytes, place);
    let mut readback = make(&card, pool_bytes, vk::Place::SystemCached);

    // Host slots: 0 the null view, 1 title memory's copy 1, then one per entry.
    let host_of_entry = |i: usize| 2 + i as u32;
    let host_slots = 2 + u.entries.len() as u32;
    // `ONYX_REPLAY_TABLES=card`: the host's tables (slot table, remainders, directory of title
    // memory, user data) in the card's own memory the processor writes (else system memory).
    let tables = if env("ONYX_REPLAY_TABLES").as_deref() == Some("card") { vk::Place::CardWritable } else { vk::Place::System };
    let mut slots = make(&card, SLOT_REMAP_TWIN_BYTES as u64, tables);
    let mut remainders = make(&card, 4 * host_slots as u64, tables);
    {
        let w = slots.words();
        let (remap, twin) = ((SLOT_REMAP / 4) as usize, (SLOT_REMAP / 4 + SLOT_STRIDES_COUNT) as usize);
        w[(SLOT_REMAP / 4) as usize..].fill(0);
        w[remap + MEMORY_BASE_SLOT as usize + 1] = 1;
        w[twin + MEMORY_BASE_SLOT as usize + 1] = 1;
        for (i, e) in u.entries.iter().enumerate() {
            let title = (table_slot(e.table) + e.index) as usize;
            let host = host_of_entry(i);
            w[remap + title] = host;
            w[twin + title] = host;
            if e.kind & 0xff == 1 {
                let (int, signed) = format_kind(e.format);
                w[title] = (e.stride & VIEW_STRIDE_BITS) | if int { VIEW_INTEGER } else { 0 } | if signed { VIEW_SIGNED } else { 0 };
            }
            let a = (VIEW_ADDRESSES / 4) as usize + 2 * title;
            (w[a], w[a + 1]) = (e.va as u32, (e.va >> 32) as u32);
            remainders.words()[host as usize] = (e.va & 15) as u32;
        }
    }
    let mut directory = make(&card, 8 * MEMORY_PAGES as u64, tables);
    for (i, &p) in pages.iter().enumerate() {
        if p < MEMORY_PAGES as u64 {
            directory.words()[2 * p as usize] = 1;
            directory.words()[2 * p as usize + 1] = i as u32 * PAGE as u32;
        }
    }
    let faults = make(&card, 4 * RT_DWORDS as u64, vk::Place::SystemCached);
    let mut budget = make(&card, 256, vk::Place::SystemCached);
    // `ONYX_BVH_CENSUS=1` translations: the node tests by what they found (`SLOT_BVH_CENSUS`).
    let census = make(&card, 256, vk::Place::SystemCached);
    let null = make(&card, 1 << 16, vk::Place::System);

    // User data.
    let entry_at = |table: u32, dword: u32| u.entries.iter().find(|e| e.table == table && e.index == dword / 8);
    let mut user = make(&card, 4 * (bind.user_dwords.max(0x120) as u64).next_multiple_of(4), tables);
    for (index, slot, kind, dword) in &bind.user {
        let value = match kind.as_str() {
            "Table" => table_slot(*slot) * 32,
            "Constants" => u.consts.get(*slot as usize).and_then(|c| c.get(*dword as usize)).copied().unwrap_or_else(|| {
                println!("replay: user dword {index}: root constant {slot}.{dword} not in the dump: 0");
                0
            }),
            k => match k.strip_prefix("Other(").and_then(|x| x.strip_suffix(')')).and_then(|x| x.parse::<u32>().ok()) {
                Some(USER_MEMORY_BASE) => [MEMORY_BASE_SLOT, 1, 0][*dword as usize % 3],
                Some(c) if c == USER_VIEW_ADDRESS || c == USER_VIEW_ADDRESS + 1 => {
                    let va = entry_at(*slot, *dword).map_or_else(
                        || {
                            println!("replay: user dword {index}: the address of table {slot} dword {dword} is not in the dump: 0");
                            0
                        },
                        |e| e.va,
                    );
                    if c == USER_VIEW_ADDRESS { va as u32 } else { (va >> 32) as u32 }
                }
                Some(USER_GROUP_BASE) => 0,
                _ => {
                    println!("replay: user dword {index}: {kind} (parameter {slot}, dword {dword}) not rebuilt: 0");
                    0
                }
            },
        };
        user.words()[*index as usize] = value;
    }

    // Descriptor sets from the module.
    let kinds = reflect(&words);
    let mut layouts = Vec::new();
    let mut counts = BTreeMap::new();
    unsafe {
        for s in 0..4u32 {
            let list: Vec<v::DescriptorSetLayoutBinding> = kinds
                .iter()
                .filter(|((x, _), _)| *x == s)
                .map(|(&(_, b), &(ty, array))| {
                    let n = if array { host_slots } else { 1 };
                    counts.insert((s, b), n);
                    v::DescriptorSetLayoutBinding::default().binding(b).descriptor_type(ty).descriptor_count(n).stage_flags(v::ShaderStageFlags::COMPUTE)
                })
                .collect();
            let flags: Vec<v::DescriptorBindingFlags> = list.iter().map(|_| v::DescriptorBindingFlags::PARTIALLY_BOUND).collect();
            let mut bf = v::DescriptorSetLayoutBindingFlagsCreateInfo::default().binding_flags(&flags);
            layouts.push(d.create_descriptor_set_layout(&v::DescriptorSetLayoutCreateInfo::default().bindings(&list).push_next(&mut bf), None).unwrap());
        }
    }
    let sizes: Vec<v::DescriptorPoolSize> = [
        v::DescriptorType::UNIFORM_BUFFER,
        v::DescriptorType::STORAGE_BUFFER,
        v::DescriptorType::SAMPLER,
        v::DescriptorType::SAMPLED_IMAGE,
        v::DescriptorType::STORAGE_IMAGE,
        v::DescriptorType::UNIFORM_TEXEL_BUFFER,
        v::DescriptorType::STORAGE_TEXEL_BUFFER,
    ]
    .into_iter()
    .map(|ty| v::DescriptorPoolSize { ty, descriptor_count: 64 + 8 * host_slots })
    .collect();
    let pool = unsafe { d.create_descriptor_pool(&v::DescriptorPoolCreateInfo::default().max_sets(4).pool_sizes(&sizes), None).unwrap() };
    let sets = unsafe { d.allocate_descriptor_sets(&v::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&layouts)).unwrap() };
    let write_buffer = |s: u32, b: u32, element: u32, buffer: v::Buffer, offset: u64, range: u64| {
        let (ty, _) = kinds[&(s, b)];
        let info = [v::DescriptorBufferInfo { buffer, offset, range }];
        let w = v::WriteDescriptorSet::default().dst_set(sets[s as usize]).dst_binding(b).dst_array_element(element).descriptor_type(ty).buffer_info(&info);
        unsafe { d.update_descriptor_sets(&[w], &[]) };
    };
    let mut views = Vec::new();
    let mut write_texel = |s: u32, b: u32, element: u32, buffer: v::Buffer, offset: u64, range: u64, format: v::Format| {
        let (ty, _) = kinds[&(s, b)];
        let view = unsafe { d.create_buffer_view(&v::BufferViewCreateInfo::default().buffer(buffer).format(format).offset(offset).range(range), None).unwrap() };
        views.push(view);
        let vs = [view];
        let w = v::WriteDescriptorSet::default().dst_set(sets[s as usize]).dst_binding(b).dst_array_element(element).descriptor_type(ty).texel_buffer_view(&vs);
        unsafe { d.update_descriptor_sets(&[w], &[]) };
    };
    let mut unbuilt = Vec::new();
    for (&(s, b), &(ty, _)) in &kinds {
        match (s, ty) {
            (set::FIXED, _) if b == binding::USER_DATA => write_buffer(s, b, 0, user.buffer, 0, v::WHOLE_SIZE),
            (set::ROOT, _) => {
                let buf = match b as u8 {
                    SLOT_STRIDES => &slots,
                    SLOT_REMAINDERS => &remainders,
                    SLOT_MEMORY => &directory,
                    SLOT_FAULTS => &faults,
                    x if x == super::super::shader::SLOT_STEP_BUDGET => &budget,
                    x if x == super::super::shader::SLOT_BVH_CENSUS => &census,
                    _ => {
                        unbuilt.push(format!("root view {b} (zeros)"));
                        &null
                    }
                };
                let range = if ty == v::DescriptorType::UNIFORM_BUFFER { buf.size.min(1 << 16) } else { v::WHOLE_SIZE };
                write_buffer(s, b, 0, buf.buffer, 0, range);
            }
            (set::VIEWS, v::DescriptorType::STORAGE_BUFFER | v::DescriptorType::UNIFORM_BUFFER) => {
                let cap = if ty == v::DescriptorType::UNIFORM_BUFFER { 1 << 16 } else { u64::MAX };
                write_buffer(s, b, 0, null.buffer, 0, null.size.min(cap));
                write_buffer(s, b, 1, memory.buffer, 0, memory.size.min(cap));
                for (i, e) in u.entries.iter().enumerate() {
                    let Some(at) = place_of(e.va) else { continue };
                    let rem = e.va & 15;
                    write_buffer(s, b, host_of_entry(i), memory.buffer, at - rem, (e.bytes + rem).min(cap));
                }
            }
            (set::VIEWS, v::DescriptorType::UNIFORM_TEXEL_BUFFER | v::DescriptorType::STORAGE_TEXEL_BUFFER) => {
                let feature = if ty == v::DescriptorType::UNIFORM_TEXEL_BUFFER { v::FormatFeatureFlags::UNIFORM_TEXEL_BUFFER } else { v::FormatFeatureFlags::STORAGE_TEXEL_BUFFER };
                write_texel(s, b, 0, null.buffer, 0, null.size, v::Format::R32_UINT);
                for (i, e) in u.entries.iter().enumerate() {
                    let (Some(at), Some(f)) = (place_of(e.va), vk_format(e.format)) else { continue };
                    if e.kind & 0xff != 1 || !card.format_properties(f).buffer_features.contains(feature) {
                        continue;
                    }
                    let t = texel_bytes(f);
                    let n = (e.bytes / t).min(1 << 27);
                    if n == 0 || at % t != 0 {
                        unbuilt.push(format!("{}: a typed view of format {} at {:#x}", e.name, e.format, e.va));
                        continue;
                    }
                    write_texel(s, b, host_of_entry(i), memory.buffer, at, n * t, f);
                }
            }
            _ => unbuilt.push(format!("set {s} binding {b} ({ty:?}): not bound")),
        }
    }
    for x in &unbuilt {
        println!("replay: not rebuilt: {x}");
    }

    // The pipeline, at the wave size the module says.
    let layout = unsafe { d.create_pipeline_layout(&v::PipelineLayoutCreateInfo::default().set_layouts(&layouts), None).unwrap() };
    let module = unsafe { d.create_shader_module(&v::ShaderModuleCreateInfo::default().code(&words), None).unwrap() };
    let said = wave_said(&words);
    let wanted = said.unwrap_or(32);
    let mut wave = v::PipelineShaderStageRequiredSubgroupSizeCreateInfo::default().required_subgroup_size(wanted);
    let mut stage = v::PipelineShaderStageCreateInfo::default().stage(v::ShaderStageFlags::COMPUTE).module(module).name(c"main");
    if facts.min_subgroup_size <= wanted && wanted <= facts.max_subgroup_size {
        stage = stage.push_next(&mut wave);
    }
    let pipeline = unsafe { d.create_compute_pipelines(v::PipelineCache::null(), &[v::ComputePipelineCreateInfo::default().stage(stage).layout(layout)], None).map_err(|e| e.1).unwrap()[0] };
    println!("replay: pipeline made, waves of {wanted} lanes ({})", if said.is_some() { "the module says" } else { "the module says none" });

    // Runs: title memory back as dumped, the notes cleared, the dispatch between two timestamps.
    let queries = unsafe { d.create_query_pool(&v::QueryPoolCreateInfo::default().query_type(v::QueryType::TIMESTAMP).query_count(2), None).unwrap() };
    let runs: usize = env("ONYX_REPLAY_RUNS").and_then(|x| x.parse().ok()).unwrap_or(15);
    // `ONYX_REPLAY_WATCH=e<i>+<byte>[,...]`: those dwords after each run, with the run's time and
    // the pages it reached with no copy.
    let watch: Vec<(String, u64)> = env("ONYX_REPLAY_WATCH")
        .map(|w| {
            w.split(',')
                .filter_map(|x| {
                    let (name, byte) = x.split_once('+')?;
                    let e = u.entries.iter().find(|e| e.name == name.trim())?;
                    Some((x.trim().to_string(), place_of(e.va)? + byte.trim().parse::<u64>().ok()?))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut times = Vec::new();
    for run in 0..runs + 2 {
        card.run(|cb| unsafe {
            d.cmd_reset_query_pool(cb, queries, 0, 2);
            d.cmd_copy_buffer(cb, initial.buffer, memory.buffer, &[v::BufferCopy { src_offset: 0, dst_offset: 0, size: pool_bytes }]);
            d.cmd_fill_buffer(cb, faults.buffer, 0, v::WHOLE_SIZE, 0);
            d.cmd_fill_buffer(cb, budget.buffer, 0, v::WHOLE_SIZE, 0);
            d.cmd_fill_buffer(cb, census.buffer, 0, v::WHOLE_SIZE, 0);
            let to = v::MemoryBarrier::default().src_access_mask(v::AccessFlags::TRANSFER_WRITE).dst_access_mask(v::AccessFlags::SHADER_READ | v::AccessFlags::SHADER_WRITE);
            d.cmd_pipeline_barrier(cb, v::PipelineStageFlags::TRANSFER, v::PipelineStageFlags::COMPUTE_SHADER, v::DependencyFlags::empty(), &[to], &[], &[]);
            d.cmd_bind_pipeline(cb, v::PipelineBindPoint::COMPUTE, pipeline);
            d.cmd_bind_descriptor_sets(cb, v::PipelineBindPoint::COMPUTE, layout, 0, &sets, &[]);
            // (after the copy and fills are done: a stamp at the top of the pipe may be written
            // while they still run)
            d.cmd_write_timestamp(cb, v::PipelineStageFlags::BOTTOM_OF_PIPE, queries, 0);
            d.cmd_dispatch(cb, u.groups[0], u.groups[1], u.groups[2]);
            d.cmd_write_timestamp(cb, v::PipelineStageFlags::BOTTOM_OF_PIPE, queries, 1);
            {
                let back = v::MemoryBarrier::default().src_access_mask(v::AccessFlags::SHADER_WRITE).dst_access_mask(v::AccessFlags::TRANSFER_READ | v::AccessFlags::HOST_READ);
                d.cmd_pipeline_barrier(cb, v::PipelineStageFlags::COMPUTE_SHADER, v::PipelineStageFlags::TRANSFER | v::PipelineStageFlags::HOST, v::DependencyFlags::empty(), &[back], &[], &[]);
                d.cmd_copy_buffer(cb, memory.buffer, readback.buffer, &[v::BufferCopy { src_offset: 0, dst_offset: 0, size: pool_bytes }]);
                let host = v::MemoryBarrier::default().src_access_mask(v::AccessFlags::TRANSFER_WRITE).dst_access_mask(v::AccessFlags::HOST_READ);
                d.cmd_pipeline_barrier(cb, v::PipelineStageFlags::TRANSFER, v::PipelineStageFlags::HOST, v::DependencyFlags::empty(), &[host], &[], &[]);
            }
        })
        .unwrap();
        let mut t = [0u64; 2];
        unsafe { d.get_query_pool_results(queries, 0, &mut t, v::QueryResultFlags::TYPE_64 | v::QueryResultFlags::WAIT).unwrap() };
        let ms = t[1].wrapping_sub(t[0]) as f64 * facts.timestamp_period as f64 / 1e6;
        if run >= 2 {
            times.push(ms);
        }
        if !watch.is_empty() {
            let b = readback.bytes();
            let seen: Vec<String> = watch.iter().map(|(n, at)| format!("{n} = {:#010x}", u32::from_le_bytes(b[*at as usize..*at as usize + 4].try_into().unwrap()))).collect();
            let f = unsafe { std::slice::from_raw_parts(faults.ptr as *const u32, crate::emit::MEMORY_FAULTS as usize) };
            println!("replay: run {run}: {ms:.4} ms; {}; {} pages with no copy", seen.join(", "), f[1..].iter().filter(|&&x| x != 0).count());
        }
    }
    println!("replay: each run (ms): {times:.4?}");
    times.sort_by(|a, b| a.total_cmp(b));
    println!(
        "replay: {key}: {} runs: median {:.4} ms (mean {:.4}, min {:.4}, max {:.4})",
        times.len(),
        times[times.len() / 2],
        times.iter().sum::<f64>() / times.len() as f64,
        times[0],
        times[times.len() - 1]
    );

    // What it wrote.
    let out_dir = env("ONYX_REPLAY_OUT").map(PathBuf::from);
    if let Some(o) = &out_dir {
        std::fs::create_dir_all(o).unwrap();
    }
    let after = readback.bytes().to_vec();
    for e in &u.entries {
        let written = bind.writes.iter().any(|&(p, dw)| p == e.table && (dw == u32::MAX || dw / 8 == e.index));
        let Some(at) = place_of(e.va).filter(|_| written) else { continue };
        let at = at as usize;
        let n = e.bytes as usize;
        let now = &after[at..at + n];
        let was = &initial.bytes()[at..at + n];
        let changed: Vec<(usize, u32, u32)> = (0..n / 4)
            .filter_map(|k| {
                let (a, b) = (u32::from_le_bytes(was[4 * k..4 * k + 4].try_into().unwrap()), u32::from_le_bytes(now[4 * k..4 * k + 4].try_into().unwrap()));
                (a != b).then_some((4 * k, a, b))
            })
            .collect();
        println!("replay: written {} ({}): {} dwords changed{}", e.name, e.label, changed.len(), if changed.is_empty() { "" } else { ":" });
        for (b, a, z) in changed.iter().take(32) {
            println!("replay:   +{b:#x}: {a:#010x} -> {z:#010x}");
        }
        if let Some(o) = &out_dir {
            std::fs::write(o.join(format!("{}.bin", e.name)), now).unwrap();
        }
    }
    let f = unsafe { std::slice::from_raw_parts(faults.ptr as *const u32, RT_DWORDS as usize) };
    let m = crate::emit::MEMORY_FAULTS as usize;
    let noted: Vec<String> = (1..m).filter(|&k| f[k] != 0).take(16).map(|k| format!("page {:#x} (title {:#x}; tag {:#x}, site {:#x})", f[k], (f[k] as u64) << 16, f[m + k], f[2 * m + k])).collect();
    println!("replay: pages reached with no copy: {}", if noted.is_empty() { "none".to_string() } else { noted.join(", ") });
    if kinds.contains_key(&(set::ROOT, super::super::shader::SLOT_STEP_BUDGET as u32)) {
        println!("replay: threads stopped by the step budget: {}", budget.words()[0]);
    }
    if kinds.contains_key(&(set::ROOT, super::super::shader::SLOT_BVH_CENSUS as u32)) {
        let w = unsafe { std::slice::from_raw_parts(census.ptr as *const u32, crate::emit::CENSUS_DWORDS as usize) };
        let said: Vec<String> = crate::emit::CENSUS_WHAT.iter().zip(w).map(|(what, n)| format!("{what} {n}")).collect();
        println!("replay: node tests in the last run (ONYX_BVH_CENSUS): {}", said.join(", "));
    }
    println!("replay: {key}: median {:.4} ms", times[times.len() / 2]);

    unsafe {
        d.device_wait_idle().unwrap();
        d.destroy_query_pool(queries, None);
        d.destroy_pipeline(pipeline, None);
        d.destroy_shader_module(module, None);
        d.destroy_pipeline_layout(layout, None);
        for view in views {
            d.destroy_buffer_view(view, None);
        }
        d.destroy_descriptor_pool(pool, None);
        for l in layouts {
            d.destroy_descriptor_set_layout(l, None);
        }
        for b in [initial, memory, readback, slots, remainders, directory, faults, budget, census, null, user] {
            // (vk::Card's count of memory in use is not given back: the card is dropped next)
            d.destroy_buffer(b.buffer, None);
            d.free_memory(b.memory, None);
        }
    }
}

/// (diag) The census of lane arrays and other reads of other lanes where not every lane runs
/// (`lane_mirror`), over a folder of the game's containers (`dump.tsv`: n, digest, bytes,
/// source, name; `<n>.dxbc`), translated as for a host of `ONYX_LANE_CENSUS_WAVE` lanes (64, the
/// engine cache's). One line per container to `ONYX_LANE_CENSUS_OUT`: n, digest, name, stage, the
/// lane arrays, why they keep the translation without the copy (`-`: kept in LDS or none), the
/// counts of `ds_bpermute`, `ds_swizzle`, DPP and `v_permlane` reads in such blocks and of lane
/// reads there of the first running lane (not lane arrays), and the
/// translation's error if it failed.
///
/// `ONYX_LANE_CENSUS_DUMP=~/.cache/onyx/xdump ONYX_LANE_CENSUS_OUT=<file> cargo test -p xlate --offline --lib lane_census -- --ignored --nocapture`
#[test]
#[ignore = "a census over the game's containers: ONYX_LANE_CENSUS_DUMP, ONYX_LANE_CENSUS_OUT"]
fn lane_census() {
    let dir = PathBuf::from(env("ONYX_LANE_CENSUS_DUMP").expect("ONYX_LANE_CENSUS_DUMP=<folder with dump.tsv>"));
    let out = PathBuf::from(env("ONYX_LANE_CENSUS_OUT").expect("ONYX_LANE_CENSUS_OUT=<file>"));
    let wave: u32 = env("ONYX_LANE_CENSUS_WAVE").and_then(|w| w.parse().ok()).unwrap_or(64);
    let list = std::fs::read_to_string(dir.join("dump.tsv")).unwrap();
    let rows: Vec<(String, String, String)> = list
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Some((f.first()?.to_string(), f.get(1)?.to_string(), f.get(4).copied().unwrap_or("").to_string()))
        })
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let lines = std::sync::Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..threads {
            std::thread::Builder::new()
                .stack_size(256 << 20)
                .spawn_scoped(s, || {
                    super::super::set_thread_max_wave(Some(wave));
                    loop {
                        let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some((n, digest, name)) = rows.get(k) else { break };
                        let Ok(c) = std::fs::read(dir.join(format!("{n}.dxbc"))) else { continue };
                        let _ = super::super::take_lane_census();
                        let r = std::panic::catch_unwind(|| crate::emit::translate(&c).map(|_| ()).map_err(|e| e.to_string()));
                        let census = super::super::take_lane_census();
                        let error = match r {
                            Ok(Ok(())) => "-".to_string(),
                            Ok(Err(e)) => e.replace(['\t', '\n'], " "),
                            Err(_) => "panic".to_string(),
                        };
                        let line = match census {
                            Some(c) => format!(
                                "{n}\t{digest}\t{name}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{error}",
                                c.stage,
                                c.regs,
                                c.refused.unwrap_or("-"),
                                c.bpermute,
                                c.swizzle,
                                c.dpp,
                                c.permlane,
                                c.first_lane
                            ),
                            None => format!("{n}\t{digest}\t{name}\t-\t-\t-\t0\t0\t0\t0\t0\t{error}"),
                        };
                        lines.lock().unwrap().push((n.parse::<u64>().unwrap_or(0), line));
                    }
                })
                .unwrap();
        }
    });
    let mut lines = lines.into_inner().unwrap();
    lines.sort();
    let mut text = "n\tdigest\tname\tstage\tlane arrays\trefused\tbpermute\tswizzle\tdpp\tpermlane\tfirst-lane reads\terror\n".to_string();
    for (_, l) in &lines {
        text += l;
        text += "\n";
    }
    std::fs::write(&out, text).unwrap();
    println!("lane census: {} containers to {}", lines.len(), out.display());
}

/// The use numbers of program `key` in a dump's `uses.tsv`, in order.
fn uses_of(dir: &std::path::Path, key: &str) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join("uses.tsv")).unwrap_or_default();
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 12 && f[1].eq_ignore_ascii_case(key) && !out.iter().any(|u| u == f[3]) {
            out.push(f[3].to_string());
        }
    }
    out
}

/// Placements of a use's memory ([`replay_placements`]): which classes are moved to the card's
/// own memory, on top of where the game had each (`real`).
const PLACEMENTS: [(&str, &str); 7] = [("real", ""), ("a", "a"), ("b", "b"), ("c", "c"), ("d", "d"), ("ab", "ab"), ("card", "abcdt")];

/// (diag) Where a program's GPU time goes by where its memory lives: each use of program
/// `ONYX_REPLAY_KEY` in the dump `ONYX_REPLAY_DUMP` (all, or `ONYX_REPLAY_USES=<n>[,...]`),
/// replayed as [`replay_a_program`] rebuilds it, under [`PLACEMENTS`]. Title memory is two
/// pools holding every page the dump has, one in system memory (as the game's PC memory, a
/// home `mem` has over the bus) and one in the card's own; each group of entries that share
/// pages reads and writes one of them, and the directory of title memory names that one for
/// the group's pages. The classes of a group: (a) its pages are read by address (through the
/// directory: found by replaying with pages unnamed until no named page faults), (d) it holds
/// an unordered view (an output), (c) a constant buffer, (b) any other buffer view; and `t`,
/// the host's tables (slot table, remainders, directory, user data). `real`: a group on the
/// card where every entry's home was card memory in the game (the dump's `home` column, gfx's
/// watch), else in system memory; tables in system memory (the runtime's are upload or
/// write-back custom heaps). Textures are not rebuilt (null descriptors: reads give 0).
/// `ONYX_REPLAY_REPEAT=<n>`: the dispatch n times back to back (a barrier between) in one
/// submission, the time per dispatch. Prints a line per use and placement; with
/// `ONYX_PLACEMENT_OUT=<file>` appends them (tab-separated: key, use, placement, median ms,
/// groups, pages by class, pages read by address with no copy).
#[test]
#[ignore = "a measurement on the card with a dump from the game: ONYX_REPLAY_KEY, ONYX_REPLAY_DUMP"]
fn replay_placements() {
    let key = env("ONYX_REPLAY_KEY").expect("ONYX_REPLAY_KEY").to_ascii_lowercase();
    let dump = PathBuf::from(env("ONYX_REPLAY_DUMP").expect("ONYX_REPLAY_DUMP"));
    let home = env("HOME").unwrap_or_default();
    let cache = PathBuf::from(env("ONYX_REPLAY_CACHE").unwrap_or(format!("{home}/.cache/onyx/spv-cache-lane"))).join("shader");
    let spv = crate::cachepack::read(&cache, &format!("dxil/{key}.spv")).unwrap_or_else(|| panic!("no dxil/{key}.spv in {}", cache.display()));
    let bind_text = String::from_utf8_lossy(&crate::cachepack::read(&cache, &format!("dxil/{key}.bind")).unwrap()).into_owned();
    let words: Vec<u32> = spv.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    let bind = parse_bind(&bind_text);
    let runs: usize = env("ONYX_REPLAY_RUNS").and_then(|x| x.parse().ok()).unwrap_or(7);
    let repeat: u32 = env("ONYX_REPLAY_REPEAT").and_then(|x| x.parse().ok()).unwrap_or(1).max(1);
    let card = vk::Card::open_named(Some(env("ONYX_VK_CARD").as_deref().unwrap_or("6950"))).unwrap();
    let wanted_uses: Option<Vec<String>> = env("ONYX_REPLAY_USES").map(|l| l.split(',').map(|x| x.trim().to_string()).collect());
    let mut out = String::new();
    for number in uses_of(&dump, &key) {
        if wanted_uses.as_ref().is_some_and(|w| !w.contains(&number)) {
            continue;
        }
        let u = read_use(&dump, &key, Some(&number)).unwrap();
        for line in placement_use(&card, &words, &bind, &key, &u, runs, repeat) {
            println!("placement: {line}");
            out += &line;
            out.push('\n');
        }
    }
    if let Some(f) = env("ONYX_PLACEMENT_OUT") {
        use std::io::Write;
        std::fs::OpenOptions::new().create(true).append(true).open(f).unwrap().write_all(out.as_bytes()).unwrap();
    }
}

/// One use under every placement ([`replay_placements`]): its lines.
fn placement_use(card: &vk::Card, words: &[u32], bind: &Bind, key: &str, u: &Use, runs: usize, repeat: u32) -> Vec<String> {
    let d = &card.device;
    let facts = card.facts().clone();
    // Pages, in order; each page at the same offset in both pools.
    let mut pages = BTreeSet::new();
    for e in &u.entries {
        if e.va != 0 {
            for p in e.va / PAGE..=(e.va + e.bytes.max(4) - 1) / PAGE {
                pages.insert(p);
            }
        }
    }
    let pages: Vec<u64> = pages.into_iter().filter(|&p| p < MEMORY_PAGES as u64).collect();
    let index_of = |p: u64| pages.binary_search(&p).ok();
    let place_of = |va: u64| index_of(va / PAGE).map(|i| i as u64 * PAGE + va % PAGE);
    let pool_bytes = (pages.len() as u64 * PAGE).max(PAGE);
    // Groups: entries that share a page, one union.
    let mut parent: Vec<usize> = (0..pages.len()).collect();
    fn find(p: &mut [usize], x: usize) -> usize {
        let mut r = x;
        while p[r] != r {
            r = p[r];
        }
        p[x] = r;
        r
    }
    for e in &u.entries {
        if e.va == 0 {
            continue;
        }
        let (Some(a), Some(b)) = (index_of(e.va / PAGE), index_of((e.va + e.bytes.max(4) - 1) / PAGE)) else { continue };
        for i in a + 1..=b {
            let (x, y) = (find(&mut parent, a), find(&mut parent, i));
            parent[y] = x;
        }
    }
    let group: Vec<usize> = (0..pages.len()).map(|i| find(&mut parent, i)).collect();
    let group_of_entry = |e: &Entry| index_of(e.va / PAGE).map(|i| group[i]);
    // Per group: on the card in the game (every entry's home card memory), an output, a
    // constant buffer.
    let mut real_card: BTreeMap<usize, bool> = BTreeMap::new();
    let mut output: BTreeSet<usize> = BTreeSet::new();
    let mut constant: BTreeSet<usize> = BTreeSet::new();
    for e in &u.entries {
        let Some(g) = group_of_entry(e) else { continue };
        let c = real_card.entry(g).or_insert(true);
        *c &= e.home_card == Some(true);
        if e.kind & 0x100 != 0 {
            output.insert(g);
        }
        if e.kind & 0xff == 3 {
            constant.insert(g);
        }
    }

    let make_both = |size: u64| [make(card, size, vk::Place::System), make(card, size, vk::Place::CardWritable)];
    let mut initial = make(card, pool_bytes, vk::Place::System);
    for e in &u.entries {
        if let Some(at) = place_of(e.va) {
            let n = e.data.len().min(e.bytes as usize).min((pool_bytes - at) as usize);
            initial.bytes()[at as usize..at as usize + n].copy_from_slice(&e.data[..n]);
        }
    }
    let memory = [make(card, pool_bytes, vk::Place::System), make(card, pool_bytes, vk::Place::Card)];
    // Host slots: 0 null, 1 the system pool, 2 the card pool, then one per entry.
    let host_of_entry = |i: usize| 3 + i as u32;
    let host_slots = 3 + u.entries.len() as u32;
    let mut slots = make_both(SLOT_REMAP_TWIN_BYTES as u64);
    let mut remainders = make_both(4 * host_slots as u64);
    for t in 0..2 {
        let w = slots[t].words();
        let (remap, twin) = ((SLOT_REMAP / 4) as usize, (SLOT_REMAP / 4 + SLOT_STRIDES_COUNT) as usize);
        w[(SLOT_REMAP / 4) as usize..].fill(0);
        for c in 1..=2u32 {
            w[remap + (MEMORY_BASE_SLOT + c) as usize] = c;
            w[twin + (MEMORY_BASE_SLOT + c) as usize] = c;
        }
        for (i, e) in u.entries.iter().enumerate() {
            let title = (table_slot(e.table) + e.index) as usize;
            let host = host_of_entry(i);
            w[remap + title] = host;
            w[twin + title] = host;
            if e.kind & 0xff == 1 {
                let (int, signed) = format_kind(e.format);
                w[title] = (e.stride & VIEW_STRIDE_BITS) | if int { VIEW_INTEGER } else { 0 } | if signed { VIEW_SIGNED } else { 0 };
            }
            let a = (VIEW_ADDRESSES / 4) as usize + 2 * title;
            (w[a], w[a + 1]) = (e.va as u32, (e.va >> 32) as u32);
        }
        for (i, e) in u.entries.iter().enumerate() {
            remainders[t].words()[host_of_entry(i) as usize] = (e.va & 15) as u32;
        }
    }
    let mut directory = make_both(8 * MEMORY_PAGES as u64);
    let faults = make(card, 4 * RT_DWORDS as u64, vk::Place::SystemCached);
    let budget = make(card, 256, vk::Place::SystemCached);
    let census = make(card, 256, vk::Place::SystemCached);
    let null = make(card, 1 << 16, vk::Place::System);
    let entry_at = |table: u32, dword: u32| u.entries.iter().find(|e| e.table == table && e.index == dword / 8);
    let mut user = make_both(4 * (bind.user_dwords.max(0x120) as u64).next_multiple_of(4));
    for t in 0..2 {
        for (index, slot, kind, dword) in &bind.user {
            let value = match kind.as_str() {
                "Table" => table_slot(*slot) * 32,
                "Constants" => u.consts.get(*slot as usize).and_then(|c| c.get(*dword as usize)).copied().unwrap_or(0),
                k => match k.strip_prefix("Other(").and_then(|x| x.strip_suffix(')')).and_then(|x| x.parse::<u32>().ok()) {
                    Some(USER_MEMORY_BASE) => [MEMORY_BASE_SLOT, 2, 0][*dword as usize % 3],
                    Some(c) if c == USER_VIEW_ADDRESS || c == USER_VIEW_ADDRESS + 1 => {
                        let va = entry_at(*slot, *dword).map_or(0, |e| e.va);
                        if c == USER_VIEW_ADDRESS { va as u32 } else { (va >> 32) as u32 }
                    }
                    _ => 0,
                },
            };
            user[t].words()[*index as usize] = value;
        }
    }

    // Descriptor sets from the module.
    let kinds = reflect(words);
    let mut layouts = Vec::new();
    unsafe {
        for s in 0..4u32 {
            let list: Vec<v::DescriptorSetLayoutBinding> = kinds
                .iter()
                .filter(|((x, _), _)| *x == s)
                .map(|(&(_, b), &(ty, array))| v::DescriptorSetLayoutBinding::default().binding(b).descriptor_type(ty).descriptor_count(if array { host_slots } else { 1 }).stage_flags(v::ShaderStageFlags::COMPUTE))
                .collect();
            let flags: Vec<v::DescriptorBindingFlags> = list.iter().map(|_| v::DescriptorBindingFlags::PARTIALLY_BOUND).collect();
            let mut bf = v::DescriptorSetLayoutBindingFlagsCreateInfo::default().binding_flags(&flags);
            layouts.push(d.create_descriptor_set_layout(&v::DescriptorSetLayoutCreateInfo::default().bindings(&list).push_next(&mut bf), None).unwrap());
        }
    }
    let sizes: Vec<v::DescriptorPoolSize> = [
        v::DescriptorType::UNIFORM_BUFFER,
        v::DescriptorType::STORAGE_BUFFER,
        v::DescriptorType::SAMPLER,
        v::DescriptorType::SAMPLED_IMAGE,
        v::DescriptorType::STORAGE_IMAGE,
        v::DescriptorType::UNIFORM_TEXEL_BUFFER,
        v::DescriptorType::STORAGE_TEXEL_BUFFER,
    ]
    .into_iter()
    .map(|ty| v::DescriptorPoolSize { ty, descriptor_count: 64 + 8 * host_slots })
    .collect();
    let pool = unsafe { d.create_descriptor_pool(&v::DescriptorPoolCreateInfo::default().max_sets(4).pool_sizes(&sizes), None).unwrap() };
    let sets = unsafe { d.allocate_descriptor_sets(&v::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&layouts)).unwrap() };
    let sampler = unsafe { d.create_sampler(&v::SamplerCreateInfo::default(), None).unwrap() };
    let textures = kinds.values().any(|&(ty, _)| matches!(ty, v::DescriptorType::SAMPLED_IMAGE | v::DescriptorType::STORAGE_IMAGE));
    let layout = unsafe { d.create_pipeline_layout(&v::PipelineLayoutCreateInfo::default().set_layouts(&layouts), None).unwrap() };
    let module = unsafe { d.create_shader_module(&v::ShaderModuleCreateInfo::default().code(words), None).unwrap() };
    let wanted = wave_said(words).unwrap_or(32);
    let mut wave = v::PipelineShaderStageRequiredSubgroupSizeCreateInfo::default().required_subgroup_size(wanted);
    let mut stage = v::PipelineShaderStageCreateInfo::default().stage(v::ShaderStageFlags::COMPUTE).module(module).name(c"main");
    if facts.min_subgroup_size <= wanted && wanted <= facts.max_subgroup_size {
        stage = stage.push_next(&mut wave);
    }
    let pipeline = unsafe { d.create_compute_pipelines(v::PipelineCache::null(), &[v::ComputePipelineCreateInfo::default().stage(stage).layout(layout)], None).map_err(|e| e.1).unwrap()[0] };
    let queries = unsafe { d.create_query_pool(&v::QueryPoolCreateInfo::default().query_type(v::QueryType::TIMESTAMP).query_count(2), None).unwrap() };

    // Binds the sets for `card_group` (a group's pool: true the card's) and tables `t` (0 system,
    // 1 card); the directory names `named` pages only (the rest read as no copy).
    let mut views: Vec<v::BufferView> = Vec::new();
    let mut bind_sets = |card_group: &dyn Fn(usize) -> bool, t: usize, named: &dyn Fn(usize) -> bool, directory: &mut [Buf; 2]| {
        let w = directory[t].words();
        w.fill(0);
        for (i, &p) in pages.iter().enumerate() {
            if named(i) {
                w[2 * p as usize] = if card_group(group[i]) { 2 } else { 1 };
                w[2 * p as usize + 1] = i as u32 * PAGE as u32;
            }
        }
        let write_buffer = |s: u32, b: u32, element: u32, buffer: v::Buffer, offset: u64, range: u64| {
            let (ty, _) = kinds[&(s, b)];
            let info = [v::DescriptorBufferInfo { buffer, offset, range }];
            let w = v::WriteDescriptorSet::default().dst_set(sets[s as usize]).dst_binding(b).dst_array_element(element).descriptor_type(ty).buffer_info(&info);
            unsafe { d.update_descriptor_sets(&[w], &[]) };
        };
        for view in views.drain(..) {
            unsafe { d.destroy_buffer_view(view, None) };
        }
        for (&(s, b), &(ty, array)) in &kinds {
            let n = if array { host_slots } else { 1 };
            match (s, ty) {
                (set::FIXED, v::DescriptorType::SAMPLER) | (_, v::DescriptorType::SAMPLER) => {
                    for k in 0..n {
                        let info = [v::DescriptorImageInfo { sampler, ..Default::default() }];
                        let w = v::WriteDescriptorSet::default().dst_set(sets[s as usize]).dst_binding(b).dst_array_element(k).descriptor_type(ty).image_info(&info);
                        unsafe { d.update_descriptor_sets(&[w], &[]) };
                    }
                }
                (_, v::DescriptorType::SAMPLED_IMAGE | v::DescriptorType::STORAGE_IMAGE) => {
                    for k in 0..n {
                        let info = [v::DescriptorImageInfo { image_layout: v::ImageLayout::GENERAL, ..Default::default() }];
                        let w = v::WriteDescriptorSet::default().dst_set(sets[s as usize]).dst_binding(b).dst_array_element(k).descriptor_type(ty).image_info(&info);
                        unsafe { d.update_descriptor_sets(&[w], &[]) };
                    }
                }
                (set::FIXED, _) if b == binding::USER_DATA => write_buffer(s, b, 0, user[t].buffer, 0, v::WHOLE_SIZE),
                (set::ROOT, _) => {
                    let buf = match b as u8 {
                        SLOT_STRIDES => &slots[t],
                        SLOT_REMAINDERS => &remainders[t],
                        SLOT_MEMORY => &directory[t],
                        SLOT_FAULTS => &faults,
                        x if x == super::super::shader::SLOT_STEP_BUDGET => &budget,
                        x if x == super::super::shader::SLOT_BVH_CENSUS => &census,
                        _ => &null,
                    };
                    let range = if ty == v::DescriptorType::UNIFORM_BUFFER { buf.size.min(1 << 16) } else { v::WHOLE_SIZE };
                    write_buffer(s, b, 0, buf.buffer, 0, range);
                }
                (set::VIEWS, v::DescriptorType::STORAGE_BUFFER | v::DescriptorType::UNIFORM_BUFFER) => {
                    let cap = if ty == v::DescriptorType::UNIFORM_BUFFER { 1 << 16 } else { u64::MAX };
                    write_buffer(s, b, 0, null.buffer, 0, null.size.min(cap));
                    write_buffer(s, b, 1, memory[0].buffer, 0, memory[0].size.min(cap));
                    write_buffer(s, b, 2, memory[1].buffer, 0, memory[1].size.min(cap));
                    for (i, e) in u.entries.iter().enumerate() {
                        let (Some(at), Some(g)) = (place_of(e.va), group_of_entry(e)) else { continue };
                        let rem = e.va & 15;
                        let m = &memory[usize::from(card_group(g))];
                        write_buffer(s, b, host_of_entry(i), m.buffer, at - rem, (e.bytes + rem).min(pool_bytes - (at - rem)).min(cap));
                    }
                }
                (set::VIEWS, v::DescriptorType::UNIFORM_TEXEL_BUFFER | v::DescriptorType::STORAGE_TEXEL_BUFFER) => {
                    let feature = if ty == v::DescriptorType::UNIFORM_TEXEL_BUFFER { v::FormatFeatureFlags::UNIFORM_TEXEL_BUFFER } else { v::FormatFeatureFlags::STORAGE_TEXEL_BUFFER };
                    let mut texel = |element: u32, buffer: v::Buffer, offset: u64, range: u64, format: v::Format| {
                        let view = unsafe { d.create_buffer_view(&v::BufferViewCreateInfo::default().buffer(buffer).format(format).offset(offset).range(range), None).unwrap() };
                        views.push(view);
                        let vs = [view];
                        let w = v::WriteDescriptorSet::default().dst_set(sets[s as usize]).dst_binding(b).dst_array_element(element).descriptor_type(ty).texel_buffer_view(&vs);
                        unsafe { d.update_descriptor_sets(&[w], &[]) };
                    };
                    texel(0, null.buffer, 0, null.size, v::Format::R32_UINT);
                    for (i, e) in u.entries.iter().enumerate() {
                        let (Some(at), Some(f), Some(g)) = (place_of(e.va), vk_format(e.format), group_of_entry(e)) else { continue };
                        if e.kind & 0xff != 1 || !card.format_properties(f).buffer_features.contains(feature) {
                            continue;
                        }
                        let t = texel_bytes(f);
                        let n = (e.bytes.min(pool_bytes - at) / t).min(1 << 27);
                        if n == 0 || at % t != 0 {
                            continue;
                        }
                        texel(host_of_entry(i), memory[usize::from(card_group(g))].buffer, at, n * t, f);
                    }
                }
                _ => {}
            }
        }
    };
    // One timed run (title memory back as dumped, the notes cleared): its ms per dispatch.
    let run = || -> f64 {
        card.run(|cb| unsafe {
            d.cmd_reset_query_pool(cb, queries, 0, 2);
            for m in &memory {
                d.cmd_copy_buffer(cb, initial.buffer, m.buffer, &[v::BufferCopy { src_offset: 0, dst_offset: 0, size: pool_bytes }]);
            }
            for b in [&faults, &budget, &census] {
                d.cmd_fill_buffer(cb, b.buffer, 0, v::WHOLE_SIZE, 0);
            }
            let to = v::MemoryBarrier::default().src_access_mask(v::AccessFlags::TRANSFER_WRITE).dst_access_mask(v::AccessFlags::SHADER_READ | v::AccessFlags::SHADER_WRITE);
            d.cmd_pipeline_barrier(cb, v::PipelineStageFlags::TRANSFER, v::PipelineStageFlags::COMPUTE_SHADER, v::DependencyFlags::empty(), &[to], &[], &[]);
            d.cmd_bind_pipeline(cb, v::PipelineBindPoint::COMPUTE, pipeline);
            d.cmd_bind_descriptor_sets(cb, v::PipelineBindPoint::COMPUTE, layout, 0, &sets, &[]);
            d.cmd_write_timestamp(cb, v::PipelineStageFlags::BOTTOM_OF_PIPE, queries, 0);
            for k in 0..repeat {
                if k > 0 {
                    let between = v::MemoryBarrier::default().src_access_mask(v::AccessFlags::SHADER_WRITE).dst_access_mask(v::AccessFlags::SHADER_READ | v::AccessFlags::SHADER_WRITE);
                    d.cmd_pipeline_barrier(cb, v::PipelineStageFlags::COMPUTE_SHADER, v::PipelineStageFlags::COMPUTE_SHADER, v::DependencyFlags::empty(), &[between], &[], &[]);
                }
                d.cmd_dispatch(cb, u.groups[0], u.groups[1], u.groups[2]);
            }
            d.cmd_write_timestamp(cb, v::PipelineStageFlags::BOTTOM_OF_PIPE, queries, 1);
        })
        .unwrap();
        let mut t = [0u64; 2];
        unsafe { d.get_query_pool_results(queries, 0, &mut t, v::QueryResultFlags::TYPE_64 | v::QueryResultFlags::WAIT).unwrap() };
        t[1].wrapping_sub(t[0]) as f64 * facts.timestamp_period as f64 / 1e6 / f64::from(repeat)
    };
    let noted = || -> Vec<u64> {
        let f = unsafe { std::slice::from_raw_parts(faults.ptr as *const u32, crate::emit::MEMORY_FAULTS as usize) };
        f[1..].iter().filter(|&&x| x != 0).map(|&x| u64::from(x)).collect()
    };

    // The pages read by address: named one round after another as the program faults on them.
    let real = |g: usize| real_card.get(&g).copied().unwrap_or(false);
    let mut read = vec![false; pages.len()];
    let mut missing = BTreeSet::new();
    for _ in 0..12 {
        let named = |i: usize| read[i];
        bind_sets(&real, 0, &named, &mut directory);
        run();
        let mut new = false;
        for p in noted() {
            match index_of(p) {
                Some(i) if !read[i] => {
                    read[i] = true;
                    new = true;
                }
                Some(_) => {}
                None => {
                    missing.insert(p);
                }
            }
        }
        if !new {
            break;
        }
    }
    let by_address: BTreeSet<usize> = (0..pages.len()).filter(|&i| read[i]).map(|i| group[i]).collect();
    let class = |g: usize| -> char {
        if by_address.contains(&g) {
            'a'
        } else if output.contains(&g) {
            'd'
        } else if constant.contains(&g) {
            'c'
        } else {
            'b'
        }
    };
    let mut counts = BTreeMap::new();
    for i in 0..pages.len() {
        *counts.entry((class(group[i]), real(group[i]))).or_insert(0usize) += 1;
    }
    let said: Vec<String> = counts.iter().map(|((c, on), n)| format!("{c}{}={n}", if *on { "card" } else { "pc" })).collect();
    // Regions of the pages read by address.
    let mut regions = BTreeMap::new();
    for e in &u.entries {
        if let Some(i) = index_of(e.va / PAGE) {
            if by_address.contains(&group[i]) {
                *regions.entry(if e.region.is_empty() { "?".to_string() } else { e.region.clone() }).or_insert(0usize) += 1;
            }
        }
    }
    let read_pages: Vec<String> = (0..pages.len()).filter(|&i| read[i]).map(|i| format!("{:x}", pages[i])).collect();
    let mut lines = Vec::new();
    for (name, moved) in PLACEMENTS {
        let on_card = |g: usize| real(g) || moved.contains(class(g));
        let t = usize::from(moved.contains('t'));
        let all = |_: usize| true;
        bind_sets(&on_card, t, &all, &mut directory);
        let mut times: Vec<f64> = (0..runs + 2).map(|_| run()).skip(2).collect();
        times.sort_by(|a, b| a.total_cmp(b));
        lines.push(format!(
            "{key}\t{}\t{name}\t{:.4}\t{:?}\t{}\t{}\t{}\t{}\t{}",
            u.number,
            times[times.len() / 2],
            u.groups,
            said.join(","),
            missing.len(),
            if textures { "textures zero" } else { "" },
            regions.iter().map(|(r, n)| format!("{r}:{n}")).collect::<Vec<_>>().join(","),
            read_pages.join(",")
        ));
    }
    unsafe {
        d.device_wait_idle().unwrap();
        for view in views {
            d.destroy_buffer_view(view, None);
        }
        d.destroy_query_pool(queries, None);
        d.destroy_pipeline(pipeline, None);
        d.destroy_shader_module(module, None);
        d.destroy_pipeline_layout(layout, None);
        d.destroy_sampler(sampler, None);
        d.destroy_descriptor_pool(pool, None);
        for l in layouts {
            d.destroy_descriptor_set_layout(l, None);
        }
        let [m0, m1] = memory;
        let [s0, s1] = slots;
        let [r0, r1] = remainders;
        let [d0, d1] = directory;
        let [u0, u1] = user;
        for b in [initial, m0, m1, s0, s1, r0, r1, d0, d1, u0, u1, faults, budget, census, null] {
            d.destroy_buffer(b.buffer, None);
            d.free_memory(b.memory, None);
        }
    }
    lines
}
