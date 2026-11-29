//! `printf`'s formatting to Microsoft's rules, with the arguments read as Windows passes
//! them: a `va_list` there is a pointer to 8-byte slots, one per argument, floats included.
//!
//! One engine for the narrow and the wide families. It works in 16-bit units: in a narrow
//! call each unit is one byte of the output. `%s` is the call's own kind of string, `%S` the
//! other kind; `%ls`/`%ws` are wide and `%hs` narrow in both.

extern "C" {
    fn snprintf(buf: *mut u8, n: usize, fmt: *const u8, ...) -> i32;
}

/// The arguments: the next slot at each read.
pub(super) struct Args(pub *const u64);
impl Args {
    pub(super) fn next(&mut self) -> u64 {
        let v = unsafe { *self.0 };
        self.0 = unsafe { self.0.add(1) };
        v
    }
}

unsafe fn narrow_units(p: *const u8, max: usize) -> Vec<u16> {
    (0..max).map(|i| unsafe { *p.add(i) }).take_while(|&b| b != 0).map(|b| b as u16).collect()
}
unsafe fn wide_units(p: *const u16, max: usize) -> Vec<u16> {
    (0..max).map(|i| unsafe { *p.add(i) }).take_while(|&c| c != 0).collect()
}
/// Wide text as a narrow call's bytes (UTF-8), a byte a unit.
fn to_bytes(w: &[u16]) -> Vec<u16> {
    String::from_utf16_lossy(w).bytes().map(|b| b as u16).collect()
}
/// A narrow string in a wide call: each byte a character (the "C" locale's conversion).
fn ascii(s: &str) -> Vec<u16> {
    s.bytes().map(|b| b as u16).collect()
}

/// A floating value by the C library's own conversion (`%e`, `%f`, `%g`, `%a` and their
/// flags mean the same to both libraries; the exponent has at least two digits in both).
fn float(flags: &str, width: Option<usize>, precision: Option<usize>, conv: char, v: f64) -> Vec<u16> {
    let mut f = format!("%{flags}");
    if let Some(w) = width { f += &w.to_string(); }
    if let Some(p) = precision { f += &format!(".{p}"); }
    f.push(conv);
    f.push('\0');
    let mut buf = vec![0u8; 512 + width.unwrap_or(0) + precision.unwrap_or(0)];
    let n = unsafe { snprintf(buf.as_mut_ptr(), buf.len(), f.as_ptr(), v) }.max(0) as usize;
    buf[..n.min(buf.len() - 1)].iter().map(|&b| b as u16).collect()
}

/// The formatted text of `fmt` (already in units) with `args`; `wide`: a wide call.
pub(super) unsafe fn format(fmt: &[u16], args: &mut Args, wide: bool) -> Vec<u16> {
    let mut out = Vec::new();
    let mut i = 0;
    let at = |i: usize| fmt.get(i).copied().map(|c| c as u8 as char).filter(|&c| fmt[i] < 128 || c == '\0').unwrap_or('\0');
    while i < fmt.len() {
        if fmt[i] != b'%' as u16 {
            out.push(fmt[i]);
            i += 1;
            continue;
        }
        i += 1;
        if at(i) == '%' {
            out.push(b'%' as u16);
            i += 1;
            continue;
        }
        let mut flags = String::new();
        while "-+ #0".contains(at(i)) && i < fmt.len() {
            flags.push(at(i));
            i += 1;
        }
        let number = |i: &mut usize, args: &mut Args| -> Option<i64> {
            if at(*i) == '*' {
                *i += 1;
                return Some(args.next() as i32 as i64);
            }
            let start = *i;
            let mut v = 0i64;
            while at(*i).is_ascii_digit() {
                v = v * 10 + (at(*i) as u8 - b'0') as i64;
                *i += 1;
            }
            (*i > start).then_some(v)
        };
        let mut width = number(&mut i, args);
        // A negative width from an argument is the left flag and its size.
        if width.is_some_and(|w| w < 0) {
            flags.push('-');
            width = width.map(|w| -w);
        }
        let mut precision = None;
        if at(i) == '.' {
            i += 1;
            // A dot with nothing after is precision 0; a negative one from an argument is none.
            precision = Some(number(&mut i, args).unwrap_or(0)).filter(|&p| p >= 0).map(|p| p as usize);
        }
        // The size: how wide the argument is, and for strings which kind.
        let mut size = String::new();
        loop {
            let (c, c2, c3) = (at(i), at(i + 1), at(i + 2));
            let take = match c {
                'I' if c2 == '6' && c3 == '4' => 3,
                'I' if c2 == '3' && c3 == '2' => 3,
                'h' | 'l' | 'L' | 'j' | 'z' | 't' | 'w' | 'I' => 1,
                _ => break,
            };
            for k in 0..take { size.push(at(i + k)); }
            i += take;
        }
        let conv = at(i);
        i += 1;
        let width = width.map(|w| w as usize);
        let left = flags.contains('-');
        let pad = |body: Vec<u16>, zero: bool, sign_len: usize| -> Vec<u16> {
            let w = width.unwrap_or(0);
            if body.len() >= w { return body; }
            let fill = w - body.len();
            if left {
                body.into_iter().chain(std::iter::repeat_n(b' ' as u16, fill)).collect()
            } else if zero {
                // Zeros go between the sign or prefix and the digits.
                let (head, tail) = body.split_at(sign_len);
                head.iter().copied().chain(std::iter::repeat_n(b'0' as u16, fill)).chain(tail.iter().copied()).collect()
            } else {
                std::iter::repeat_n(b' ' as u16, fill).chain(body).collect()
            }
        };
        let long = size.contains("ll") || size == "I64" || size == "j" || size == "z" || size == "t" || size == "I";
        match conv {
            'd' | 'i' | 'u' | 'x' | 'X' | 'o' => {
                let raw = args.next();
                let signed = matches!(conv, 'd' | 'i');
                // `long` is 32 bits on Windows: only the 64-bit sizes read all of the slot.
                let (negative, magnitude) = match (signed, long, size.as_str()) {
                    (true, true, _) => ((raw as i64) < 0, (raw as i64).unsigned_abs()),
                    (true, _, "hh") => ((raw as i8) < 0, (raw as i8 as i64).unsigned_abs()),
                    (true, _, "h") => ((raw as i16) < 0, (raw as i16 as i64).unsigned_abs()),
                    (true, _, _) => ((raw as i32) < 0, (raw as i32 as i64).unsigned_abs()),
                    (false, true, _) => (false, raw),
                    (false, _, "hh") => (false, raw as u8 as u64),
                    (false, _, "h") => (false, raw as u16 as u64),
                    (false, _, _) => (false, raw as u32 as u64),
                };
                let mut digits = match conv {
                    'x' => format!("{magnitude:x}"),
                    'X' => format!("{magnitude:X}"),
                    'o' => format!("{magnitude:o}"),
                    _ => magnitude.to_string(),
                };
                // A precision is the least number of digits; 0 with value 0 prints nothing.
                if let Some(p) = precision {
                    if p == 0 && magnitude == 0 { digits.clear(); }
                    while digits.len() < p { digits.insert(0, '0'); }
                }
                let sign = match () {
                    _ if negative => "-",
                    _ if signed && flags.contains('+') => "+",
                    _ if signed && flags.contains(' ') => " ",
                    _ if flags.contains('#') && magnitude != 0 && conv == 'x' => "0x",
                    _ if flags.contains('#') && magnitude != 0 && conv == 'X' => "0X",
                    _ if flags.contains('#') && conv == 'o' && !digits.starts_with('0') => "0",
                    _ => "",
                };
                out.extend(pad(ascii(&format!("{sign}{digits}")), flags.contains('0') && precision.is_none(), sign.len()));
            }
            'p' => out.extend(pad(ascii(&format!("{:016X}", args.next())), false, 0)),
            'f' | 'F' | 'e' | 'E' | 'g' | 'G' | 'a' | 'A' => out.extend(float(&flags, width, precision, conv, f64::from_bits(args.next()))),
            'c' | 'C' => {
                let v = args.next();
                let is_wide = size == "l" || size == "w" || (size != "h" && (wide == (conv == 'c')));
                let unit = if is_wide { vec![v as u16] } else { vec![v as u8 as u16] };
                out.extend(pad(if is_wide && !wide { to_bytes(&unit) } else { unit }, false, 0));
            }
            's' | 'S' => {
                let p = args.next() as usize;
                let is_wide = size == "l" || size == "w" || (size != "h" && (wide == (conv == 's')));
                let max = precision.unwrap_or(usize::MAX);
                let mut text = match (p, is_wide) {
                    (0, _) => ascii("(null)"),
                    (_, true) => {
                        let w = unsafe { wide_units(p as *const u16, max) };
                        if wide { w } else { to_bytes(&w) }
                    }
                    (_, false) => unsafe { narrow_units(p as *const u8, max) },
                };
                text.truncate(max);
                out.extend(pad(text, false, 0));
            }
            // The count written so far is refused by Microsoft's library unless enabled; skipped.
            'n' => {
                args.next();
            }
            _ => {
                // Not a conversion: the characters stand as they are.
                out.push(b'%' as u16);
                out.extend(ascii(&flags));
                if conv != '\0' { out.push(conv as u16); }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn narrow(fmt: &str, args: &[u64]) -> String {
        let units: Vec<u16> = fmt.bytes().map(|b| b as u16).collect();
        let out = unsafe { format(&units, &mut Args(args.as_ptr()), false) };
        String::from_utf8(out.iter().map(|&u| u as u8).collect()).unwrap()
    }
    fn wide(fmt: &str, args: &[u64]) -> String {
        let units: Vec<u16> = fmt.encode_utf16().collect();
        String::from_utf16(&unsafe { format(&units, &mut Args(args.as_ptr()), true) }).unwrap()
    }

    #[test]
    fn printf_formats_to_microsofts_rules_from_8_byte_slots() {
        let neg = (-42i64) as u64;
        assert_eq!(narrow("%d|%5d|%-5d|%05d|%+d|% d", &[neg, 42, 42, neg, 42, 42]), "-42|   42|42   |-0042|+42| 42");
        assert_eq!(narrow("%u %x %X %#x %o %#o", &[0xffff_ffff_0000_00ff, 255, 255, 255, 8, 8]), "255 ff FF 0xff 10 010", "32 bits unless a 64-bit size");
        assert_eq!(narrow("%lld %I64d %llu %zu %ld", &[neg, neg, u64::MAX, 7, 0x1_0000_0001]), "-42 -42 18446744073709551615 7 1", "long is 32 bits");
        assert_eq!(narrow("%hd %hhu %.3d %.0d|%8.3d", &[0x1_ffff, 0x1ff, 5, 0, 7]), "-1 255 005 |     007");
        assert_eq!(narrow("%*d|%-*d|%.*f", &[4, 7, (-4i64) as u64, 7, 2, 3.14159f64.to_bits()]), "   7|7   |3.14");
        assert_eq!(narrow("%f %.2f %e %g %G %10.3f|", &[1.5f64.to_bits(), 2.345f64.to_bits(), 12345.678f64.to_bits(), 0.0001f64.to_bits(), 1e20f64.to_bits(), 3.14159f64.to_bits()]),
            "1.500000 2.35 1.234568e+04 0.0001 1E+20      3.142|");
        assert_eq!(narrow("%p", &[0x1234]), "0000000000001234");
        let (s, w): (&[u8], Vec<u16>) = (b"abc\0", "wïde\0".encode_utf16().collect());
        let (sp, wp) = (s.as_ptr() as u64, w.as_ptr() as u64);
        assert_eq!(narrow("%s|%5s|%-5s|%.2s|%s", &[sp, sp, sp, sp, 0]), "abc|  abc|abc  |ab|(null)");
        assert_eq!(narrow("%ls %S %ws %hs %c%C", &[wp, wp, wp, sp, 'x' as u64, 'y' as u64]), "wïde wïde wïde abc xy", "wide text in a narrow call is UTF-8");
        assert_eq!(wide("%s %ls %S %hs %c %d%%", &[wp, wp, sp, sp, 'é' as u64, 7]), "wïde wïde abc abc é 7%", "in a wide call %s is wide and %S narrow");
        assert_eq!(narrow("100%% %q", &[]), "100% %q");
    }
}
