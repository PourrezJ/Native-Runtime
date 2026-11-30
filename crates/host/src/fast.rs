//! Maps keyed by addresses and numbers, read by every game thread at each descriptor or bind
//! call: a multiply-and-rotate hash of the key's words (the keys are the runtime's own handles
//! and addresses, never input an adversary chooses), where the standard library's SipHash took
//! a good part of each lookup.

use std::hash::{BuildHasherDefault, Hasher};

/// One word at a time: multiply by an odd constant, rotate.
#[derive(Default, Clone, Copy)]
pub struct WordHasher(u64);

const K: u64 = 0x517c_c1b7_2722_0a95;

impl Hasher for WordHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for c in bytes.chunks(8) {
            let mut w = [0u8; 8];
            w[..c.len()].copy_from_slice(c);
            self.write_u64(u64::from_le_bytes(w));
        }
    }
    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.write_u64(i as u64)
    }
    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.write_u64(i as u64)
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(K);
    }
    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64)
    }
    #[inline]
    fn finish(&self) -> u64 {
        // The high bits spread into the low ones the table indexes by.
        self.0 ^ self.0 >> 29
    }
}

pub type FastBuild = BuildHasherDefault<WordHasher>;
pub type FastMap<K, V> = std::collections::HashMap<K, V, FastBuild>;
pub type FastSet<K> = std::collections::HashSet<K, FastBuild>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbouring_handles_spread_over_the_table() {
        // 64-byte records: keys a step apart land in many buckets of a small table.
        let buckets: std::collections::HashSet<u64> = (0..1024u64)
            .map(|i| {
                let mut h = WordHasher::default();
                h.write_usize(0x7f00_0000_0000 + i as usize * 64);
                h.finish() & 1023
            })
            .collect();
        assert!(buckets.len() > 600, "{}", buckets.len());
        let mut m: FastMap<(usize, u32), u8> = FastMap::default();
        m.insert((5, 6), 1);
        assert_eq!(m.get(&(5, 6)), Some(&1));
    }
}
