//! `scanf`'s reading to Microsoft's rules, the counterpart of `format.rs`: one engine for the
//! narrow and the wide families, working in 16-bit units (a byte a unit in a narrow call), with
//! the destinations read as Windows passes them (a pointer in each 8-byte slot).
//!
//! `%s` and `%c` and `%[...]` store the call's own kind of character; `%ls`/`%ws` store wide
//! and `%hs` narrow in both. `long` is 32 bits; the 64-bit sizes are `ll`, `I64`, `j`, `z`, `t`.

use super::format::Args;

const EOF: i32 = -1;

fn is_space(u: u16) -> bool {
    u == 32 || (9..=13).contains(&u)
}

/// How wide an integer or a character destination is.
#[derive(Clone, Copy, PartialEq)]
enum Size {
    Byte,
    Short,
    Int,
    Long,
}

unsafe fn store_int(to: usize, v: u64, size: Size) {
    unsafe {
        match size {
            Size::Byte => *(to as *mut u8) = v as u8,
            Size::Short => (to as *mut u16).write_unaligned(v as u16),
            Size::Int => (to as *mut u32).write_unaligned(v as u32),
            Size::Long => (to as *mut u64).write_unaligned(v),
        }
    }
}

/// The fields of `input` read as `fmt` says, stored through `args`: the count stored, or EOF
/// when the input ended before the first field could be read.
/// The text a scan reads: its characters read from the caller's memory only as far as the scan
/// gets (up to its NUL or its count), not all of it first. A copy of the whole string at each
/// call made a parse of a large text, a call a field, take time by the square of its length (as
/// `strtoul` did, crt.rs).
pub(super) struct Input<'a> {
    next: std::cell::RefCell<Box<dyn FnMut(usize) -> Option<u16> + 'a>>,
    got: std::cell::RefCell<Vec<u16>>,
    ended: std::cell::Cell<bool>,
}

impl<'a> Input<'a> {
    /// Characters from `next(i)` for i = 0, 1, ..., to its first None.
    pub(super) fn new(next: impl FnMut(usize) -> Option<u16> + 'a) -> Self {
        Input { next: std::cell::RefCell::new(Box::new(next)), got: Default::default(), ended: Default::default() }
    }
    /// Whether the text has a character at `i` (read up to it).
    pub(super) fn has(&self, i: usize) -> bool {
        let mut got = self.got.borrow_mut();
        while got.len() <= i && !self.ended.get() {
            match (self.next.borrow_mut())(got.len()) {
                Some(u) => got.push(u),
                None => self.ended.set(true),
            }
        }
        i < got.len()
    }
    /// The character at `i`, which `has` found.
    pub(super) fn at(&self, i: usize) -> u16 {
        let _ = self.has(i);
        self.got.borrow()[i]
    }
    /// The characters at `a..b`, which `has` found.
    pub(super) fn range(&self, a: usize, b: usize) -> Vec<u16> {
        self.got.borrow()[a..b].to_vec()
    }
}

pub(super) unsafe fn scan(input: &Input, fmt: &[u16], args: &mut Args, wide_call: bool) -> i32 {
    let (mut at, mut f, mut stored, mut tried) = (0usize, 0usize, 0i32, false);
    let ch = |i: usize| fmt.get(i).copied().filter(|&c| c < 128).map_or('\0', |c| c as u8 as char);
    macro_rules! fail {
        () => {
            return if stored == 0 && !tried && !input.has(at) { EOF } else { stored }
        };
    }
    while f < fmt.len() {
        let c = fmt[f];
        if is_space(c) {
            // White space in the format skips any amount of it in the input.
            while input.has(at) && is_space(input.at(at)) { at += 1; }
            f += 1;
            continue;
        }
        if c != b'%' as u16 {
            if !input.has(at) || input.at(at) != c { fail!(); }
            (at, f) = (at + 1, f + 1);
            continue;
        }
        f += 1;
        if ch(f) == '%' {
            while input.has(at) && is_space(input.at(at)) { at += 1; }
            if !input.has(at) || input.at(at) != b'%' as u16 { fail!(); }
            (at, f) = (at + 1, f + 1);
            continue;
        }
        let skip = ch(f) == '*';
        if skip { f += 1; }
        let mut width = 0usize;
        while ch(f).is_ascii_digit() {
            width = width * 10 + (ch(f) as u8 - b'0') as usize;
            f += 1;
        }
        let width = if width == 0 { usize::MAX } else { width };
        // The size: an integer's width, and for characters which kind is stored.
        let (mut size, mut kind): (Size, Option<bool>) = (Size::Int, None);
        loop {
            match (ch(f), ch(f + 1), ch(f + 2)) {
                ('h', 'h', _) => { size = Size::Byte; f += 2; }
                ('h', ..) => { size = Size::Short; kind = Some(false); f += 1; }
                ('l', 'l', _) => { size = Size::Long; f += 2; }
                ('l', ..) | ('w', ..) => { kind = Some(true); f += 1; }
                ('I', '6', '4') => { size = Size::Long; f += 3; }
                ('I', '3', '2') => f += 3,
                ('j', ..) | ('z', ..) | ('t', ..) | ('I', ..) => { size = Size::Long; f += 1; }
                ('L', ..) => f += 1,
                _ => break,
            }
        }
        // (`l` on a floating conversion means double; kept in `kind` as "long".)
        let long_float = kind == Some(true);
        let conv = ch(f);
        f += 1;
        let wide_store = match conv {
            'S' | 'C' => kind.unwrap_or(!wide_call),
            _ => kind.unwrap_or(wide_call),
        };
        if !matches!(conv, 'c' | 'C' | '[' | 'n') {
            while input.has(at) && is_space(input.at(at)) { at += 1; }
        }
        if conv != 'n' && !input.has(at) { fail!(); }
        tried = true;
        let end = at.saturating_add(width);
        // One character of the call's kind stored at `to` + its index.
        let put = |to: usize, i: usize, u: u16| unsafe {
            if wide_store { ((to + 2 * i) as *mut u16).write_unaligned(u) } else { *((to + i) as *mut u8) = u as u8 }
        };
        match conv {
            'd' | 'i' | 'u' | 'x' | 'X' | 'o' | 'p' => {
                let start = at;
                let negative = (at < end && input.has(at)) && input.at(at) == b'-' as u16;
                if (at < end && input.has(at)) && (input.at(at) == b'-' as u16 || input.at(at) == b'+' as u16) { at += 1; }
                let mut base = match conv { 'x' | 'X' | 'p' => 16, 'o' => 8, 'i' => 0, _ => 10 };
                let is = |i: usize, c: u8| (i < end && input.has(i)) && (input.at(i) == c as u16 || input.at(i) == c.to_ascii_uppercase() as u16);
                if (base == 16 || base == 0) && is(at, b'0') && is(at + 1, b'x') && (at + 2 < end && input.has(at + 2)) && (input.at(at + 2) as u8 as char).is_ascii_hexdigit() && input.at(at + 2) < 128 {
                    (at, base) = (at + 2, 16);
                } else if base == 0 {
                    base = if is(at, b'0') { 8 } else { 10 };
                }
                let digits = at;
                let mut v = 0u64;
                while (at < end && input.has(at)) && input.at(at) < 128 {
                    let Some(d) = (input.at(at) as u8 as char).to_digit(base) else { break };
                    v = v.wrapping_mul(base as u64).wrapping_add(d as u64);
                    at += 1;
                }
                if at == digits {
                    at = start;
                    fail!();
                }
                if !skip {
                    let v = if negative { v.wrapping_neg() } else { v };
                    unsafe { store_int(args.next() as usize, v, if conv == 'p' { Size::Long } else { size }) };
                    stored += 1;
                }
            }
            'f' | 'F' | 'e' | 'E' | 'g' | 'G' | 'a' | 'A' => {
                // The longest prefix that is a number: sign, digits, a point, an exponent.
                let start = at;
                let mut text = String::new();
                let take = |at: &mut usize, text: &mut String, ok: &dyn Fn(char) -> bool| {
                    let mut n = 0;
                    while (*at < end && input.has(*at)) && input.at(*at) < 128 && ok(input.at(*at) as u8 as char) { text.push(input.at(*at) as u8 as char); *at += 1; n += 1; }
                    n
                };
                if (at < end && input.has(at)) && (input.at(at) == b'-' as u16 || input.at(at) == b'+' as u16) { text.push(input.at(at) as u8 as char); at += 1; }
                let whole = take(&mut at, &mut text, &|c| c.is_ascii_digit());
                let mut part = 0;
                if (at < end && input.has(at)) && input.at(at) == b'.' as u16 { text.push('.'); at += 1; part = take(&mut at, &mut text, &|c| c.is_ascii_digit()); }
                if whole + part == 0 {
                    at = start;
                    fail!();
                }
                if (at < end && input.has(at)) && (input.at(at) == b'e' as u16 || input.at(at) == b'E' as u16) {
                    let (mark, len) = (at, text.len());
                    text.push('e');
                    at += 1;
                    if (at < end && input.has(at)) && (input.at(at) == b'-' as u16 || input.at(at) == b'+' as u16) { text.push(input.at(at) as u8 as char); at += 1; }
                    if take(&mut at, &mut text, &|c| c.is_ascii_digit()) == 0 {
                        // Not an exponent after all: the number ends before the letter.
                        at = mark;
                        text.truncate(len);
                    }
                }
                if !skip {
                    let v: f64 = text.parse().unwrap_or(0.0);
                    let to = args.next() as usize;
                    unsafe { if long_float { (to as *mut f64).write_unaligned(v) } else { (to as *mut f32).write_unaligned(v as f32) } };
                    stored += 1;
                }
            }
            's' | 'S' => {
                let start = at;
                while (at < end && input.has(at)) && !is_space(input.at(at)) { at += 1; }
                if !skip {
                    let to = args.next() as usize;
                    for (i, u) in input.range(start, at).into_iter().enumerate() { put(to, i, u); }
                    put(to, at - start, 0);
                    stored += 1;
                }
            }
            'c' | 'C' => {
                // Exactly the width (1 unless said), white space included, no end mark.
                let n = if width == usize::MAX { 1 } else { width };
                if !input.has(at + n - 1) { fail!(); }
                if !skip {
                    let to = args.next() as usize;
                    for i in 0..n { put(to, i, input.at(at + i)); }
                    stored += 1;
                }
                at += n;
            }
            '[' => {
                // A set of characters: `^` first negates it, `]` first is a member, `a-z` a range.
                let negate = ch(f) == '^';
                if negate { f += 1; }
                let set_start = f;
                if ch(f) == ']' { f += 1; }
                while f < fmt.len() && fmt[f] != b']' as u16 { f += 1; }
                let set = &fmt[set_start..f.min(fmt.len())];
                f += 1;
                let has = |u: u16| {
                    let mut i = 0;
                    let mut found = false;
                    while i < set.len() {
                        if i + 2 < set.len() && set[i + 1] == b'-' as u16 {
                            found |= (set[i]..=set[i + 2]).contains(&u);
                            i += 3;
                        } else {
                            found |= set[i] == u;
                            i += 1;
                        }
                    }
                    found != negate
                };
                let start = at;
                while (at < end && input.has(at)) && has(input.at(at)) { at += 1; }
                if at == start { fail!(); }
                if !skip {
                    let to = args.next() as usize;
                    for (i, u) in input.range(start, at).into_iter().enumerate() { put(to, i, u); }
                    put(to, at - start, 0);
                    stored += 1;
                }
            }
            'n' => {
                if !skip { unsafe { store_int(args.next() as usize, at as u64, size) }; }
            }
            _ => fail!(),
        }
    }
    stored
}

#[cfg(test)]
mod tests {
    use super::*;

    fn narrow(input: &str, fmt: &str, args: &[u64]) -> i32 {
        let (i, f): (Vec<u16>, Vec<u16>) = (input.bytes().map(|b| b as u16).collect(), fmt.bytes().map(|b| b as u16).collect());
        let input = Input::new(|k| i.get(k).copied());
        unsafe { scan(&input, &f, &mut Args(args.as_ptr()), false) }
    }
    fn p<T>(v: &mut T) -> u64 {
        v as *mut T as u64
    }

    #[test]
    fn scanf_reads_fields_to_microsofts_rules_through_8_byte_slots() {
        let (mut a, mut b, mut c) = (0i32, 0u32, 0i64);
        assert_eq!(narrow("  -12 0x1F 9000000000", "%d %x %lld", &[p(&mut a), p(&mut b), p(&mut c)]), 3);
        assert_eq!((a, b, c), (-12, 0x1f, 9_000_000_000));
        // `%i` reads the base from the text; a width cuts a field; `*` reads and stores nothing.
        let (mut x, mut y, mut z) = (0i32, 0i32, 0i32);
        assert_eq!(narrow("0x10 010 12345", "%i %i %*2d%3d", &[p(&mut x), p(&mut y), p(&mut z)]), 3);
        assert_eq!((x, y, z), (16, 8, 345));
        let (mut h, mut s) = (0xffu8, 0xffffu16);
        let mut long = 0xdead_beef_0000_0000u64;
        assert_eq!(narrow("300 70000 7", "%hhu %hu %lu", &[p(&mut h), p(&mut s), p(&mut long)]), 3);
        assert_eq!((h, s, long), (44, 4464, 0xdead_beef_0000_0007), "each stored at its own width; long is 32 bits");
        let (mut f, mut d) = (0f32, 0f64);
        assert_eq!(narrow("1.5 -2.25e2x", "%f %lf", &[p(&mut f), p(&mut d)]), 2);
        assert_eq!((f, d), (1.5, -225.0));
        let (mut word, mut rest, mut ch) = ([0x7fu8; 8], [0x7fu8; 8], [0x7fu8; 2]);
        let mut n = 0i32;
        assert_eq!(narrow("key=va lue;Z", "%[^=]=%[a-z ]%n;%c", &[word.as_mut_ptr() as u64, rest.as_mut_ptr() as u64, p(&mut n), ch.as_mut_ptr() as u64]), 3);
        assert_eq!((&word[..4], &rest[..7], n, ch), (&b"key\0"[..], &b"va lue\0"[..], 10, [b'Z', 0x7f]), "%n counts and is not counted; %c adds no end mark");
        let mut t = [0u8; 8];
        assert_eq!(narrow("  hello world", "%3s", &[t.as_mut_ptr() as u64]), 1);
        assert_eq!(&t[..4], b"hel\0");
        // A mismatch stops with what was stored; an empty input before any field is EOF.
        assert_eq!(narrow("12 abc", "%d %d", &[p(&mut a), p(&mut x)]), 1);
        assert_eq!(narrow("v2.x", "v%d.%d", &[p(&mut a), p(&mut x)]), 1);
        assert_eq!((narrow("", "%d", &[p(&mut a)]), narrow("   ", "%d", &[p(&mut a)]), narrow("x", "%d", &[p(&mut a)])), (EOF, EOF, 0));
        // A wide call stores 16-bit characters for %s; %hs stores bytes.
        let (wi, wf): (Vec<u16>, Vec<u16>) = ("été 42".encode_utf16().collect(), "%s %d".encode_utf16().collect());
        let mut ws = [0xffffu16; 6];
        let wi = Input::new(|k| wi.get(k).copied());
        assert_eq!(unsafe { scan(&wi, &wf, &mut Args([ws.as_mut_ptr() as u64, p(&mut a)].as_ptr()), true) }, 2);
        assert_eq!((String::from_utf16_lossy(&ws[..3]), ws[3], a), ("été".to_string(), 0, 42));
    }
}
