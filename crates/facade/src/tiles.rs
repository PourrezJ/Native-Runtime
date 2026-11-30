//! Reserved resources' tiles: how Direct3D numbers the 64 KiB tiles of a reserved buffer or
//! texture, and where each lies in the Vulkan sparse resource made for it.
//!
//! Direct3D counts a reserved resource's tiles in one run: a buffer's from its first byte; a
//! texture's level by level from the most detailed (each level's tiles row by row, then slice
//! by slice), then the packed levels (the mip tail) as one run of whole tiles. Vulkan binds a
//! level's tile as a block of the picture (its offset and extent in texels, the sparse block
//! shape, which for a card with the standard shapes is Direct3D's own) and the mip tail and a
//! buffer as byte ranges of the resource ("opaque" binds). So tile `t` is a block of one
//! level, or a 64 KiB range of the tail or of the buffer (`Tiling::place`).
//!
//! What is written: buffers, and textures of one array slice (1D, 2D or 3D) whose sparse
//! block is one 64 KiB tile and whose card layout has no metadata plane. Arrays (a tail per
//! slice) are refused by name.

/// Direct3D's tile: 64 KiB.
pub(crate) const TILE: u64 = 0x1_0000;

/// One standard (unpacked) level: its size in tiles, its first tile, its size in texels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Level {
    pub tiles: (u32, u32, u32),
    pub start: u32,
    pub extent: (u32, u32, u32),
}

/// Where a reserved resource's tiles are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tiling {
    /// A tile's shape in texels (a buffer's: 65,536 x 1 x 1, in bytes).
    pub shape: (u32, u32, u32),
    /// The standard levels, most detailed first (none for a buffer).
    pub levels: Vec<Level>,
    /// The levels in the mip tail.
    pub packed_levels: u32,
    /// The mip tail: its byte offset and size in the resource, its first tile and tile count.
    pub tail: Option<Tail>,
    /// A buffer: its bound size in bytes (whole lines of its memory).
    pub buffer: Option<u64>,
    /// All its tiles.
    pub total: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tail {
    pub offset: u64,
    pub size: u64,
    pub start: u32,
    pub tiles: u32,
}

/// Where one tile is bound in Vulkan's terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// A block of a level: its offset and extent in texels.
    Block { level: u32, offset: (u32, u32, u32), extent: (u32, u32, u32) },
    /// A byte range of the resource (a buffer's, or the mip tail's).
    Bytes { offset: u64, size: u64 },
}

impl Tiling {
    /// A buffer of `size` bytes (its memory's whole size, whole lines): its tiles from byte 0,
    /// the last one short where the size is not whole tiles.
    pub(crate) fn of_buffer(size: u64) -> Tiling {
        let total = size.div_ceil(TILE) as u32;
        Tiling { shape: (TILE as u32, 1, 1), levels: Vec::new(), packed_levels: 0, tail: None, buffer: Some(size), total }
    }

    /// A texture of `extent` texels and `mips` levels, one slice, whose sparse block is
    /// `block` texels (`texel_block`: the format's block in texels, `block_bytes` its bytes),
    /// with its mip tail from level `tail_first` (`mips` or more: none), `tail_size` bytes at
    /// `tail_offset`. None, with the reason, for a block that is not one 64 KiB tile.
    pub(crate) fn of_texture(extent: (u32, u32, u32), mips: u32, block: (u32, u32, u32), texel_block: (u32, u32), block_bytes: u32, tail_first: u32, tail_size: u64, tail_offset: u64) -> Result<Tiling, String> {
        let (bw, bh) = texel_block;
        if block.0 == 0 || block.1 == 0 || block.2 == 0 || block.0 % bw != 0 || block.1 % bh != 0 || (block.0 / bw) as u64 * (block.1 / bh) as u64 * block.2 as u64 * block_bytes as u64 != TILE {
            return Err(format!("the card's sparse block of {}x{}x{} texels is not one 64 KiB tile of this format ({block_bytes} bytes a {bw}x{bh} block)", block.0, block.1, block.2));
        }
        let standard = tail_first.min(mips);
        let mut levels = Vec::new();
        let mut start = 0u32;
        for l in 0..standard {
            let e = ((extent.0 >> l).max(1), (extent.1 >> l).max(1), (extent.2 >> l).max(1));
            let tiles = (e.0.div_ceil(block.0), e.1.div_ceil(block.1), e.2.div_ceil(block.2));
            levels.push(Level { tiles, start, extent: e });
            start += tiles.0 * tiles.1 * tiles.2;
        }
        let tail = (standard < mips).then(|| {
            let tiles = tail_size.div_ceil(TILE) as u32;
            let t = Tail { offset: tail_offset, size: tail_size, start, tiles };
            start += tiles;
            t
        });
        Ok(Tiling { shape: block, levels, packed_levels: mips - standard, tail, buffer: None, total: start })
    }

    /// Where tile `t` is bound; None past the last tile.
    pub(crate) fn place(&self, t: u32) -> Option<Place> {
        if t >= self.total {
            return None;
        }
        if let Some(size) = self.buffer {
            let offset = t as u64 * TILE;
            return Some(Place::Bytes { offset, size: TILE.min(size - offset) });
        }
        if let Some(tail) = self.tail.filter(|tail| t >= tail.start) {
            let offset = (t - tail.start) as u64 * TILE;
            return Some(Place::Bytes { offset: tail.offset + offset, size: TILE.min(tail.size - offset) });
        }
        let (i, l) = self.levels.iter().enumerate().rev().find(|(_, l)| l.start <= t)?;
        let local = t - l.start;
        let (x, y, z) = (local % l.tiles.0, (local / l.tiles.0) % l.tiles.1, local / (l.tiles.0 * l.tiles.1));
        let offset = (x * self.shape.0, y * self.shape.1, z * self.shape.2);
        let extent = (self.shape.0.min(l.extent.0 - offset.0), self.shape.1.min(l.extent.1 - offset.1), self.shape.2.min(l.extent.2 - offset.2));
        Some(Place::Block { level: i as u32, offset, extent })
    }

    /// The tiles a region of UpdateTileMappings names, in Direct3D's order: `count` tiles in
    /// the resource's one run from the tile at (x, y, z) of subresource `sub` (the tail's
    /// tile x for a packed level). None, with the reason, for a subresource the resource has
    /// not or a run past its last tile.
    pub(crate) fn run(&self, sub: u32, (x, y, z): (u32, u32, u32), count: u32) -> Result<std::ops::Range<u32>, String> {
        let first = if self.buffer.is_some() {
            if sub != 0 || y != 0 || z != 0 {
                return Err(format!("a buffer's tile coordinate ({x}, {y}, {z}, subresource {sub}) is no buffer's"));
            }
            x as u64
        } else if (sub as usize) < self.levels.len() {
            // Counted in the run's order from the level's first tile: a coordinate past the
            // level's row (or rows) names a tile further on, as Direct3D's runtime counts it
            // (stream names a run's first tile as X of subresource 0).
            let l = &self.levels[sub as usize];
            l.start as u64 + x as u64 + l.tiles.0 as u64 * (y as u64 + l.tiles.1 as u64 * z as u64)
        } else {
            match self.tail {
                Some(t) if sub < self.levels.len() as u32 + self.packed_levels && y == 0 && z == 0 => t.start as u64 + x as u64,
                _ => return Err(format!("subresource {sub} is none of the resource's")),
            }
        };
        if first + count as u64 > self.total as u64 {
            return Err(format!("tiles {first}..{} run past the resource's {} tiles", first + count as u64, self.total));
        }
        Ok(first as u32..first as u32 + count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_buffers_tiles_run_from_its_first_byte_the_last_one_short() {
        let t = Tiling::of_buffer(3 * TILE + 0x4000);
        assert_eq!((t.total, t.shape), (4, (0x1_0000, 1, 1)));
        assert_eq!(t.place(0), Some(Place::Bytes { offset: 0, size: TILE }));
        assert_eq!(t.place(3), Some(Place::Bytes { offset: 3 * TILE, size: 0x4000 }));
        assert_eq!(t.place(4), None);
        assert_eq!(t.run(0, (1, 0, 0), 3), Ok(1..4));
        assert!(t.run(0, (1, 0, 0), 4).is_err() && t.run(1, (0, 0, 0), 1).is_err() && t.run(0, (0, 1, 0), 1).is_err());
    }

    #[test]
    fn a_textures_tiles_go_level_by_level_row_by_row_then_the_tail() {
        // 512x300 RGBA8 (4 bytes, 128x128 texels a 64 KiB tile), 10 levels, the tail from level 3.
        let t = Tiling::of_texture((512, 300, 1), 10, (128, 128, 1), (1, 1), 4, 3, 0x2_0000, 0x40_0000).unwrap();
        assert_eq!(t.levels, vec![
            Level { tiles: (4, 3, 1), start: 0, extent: (512, 300, 1) },
            Level { tiles: (2, 2, 1), start: 12, extent: (256, 150, 1) },
            Level { tiles: (1, 1, 1), start: 16, extent: (128, 75, 1) },
        ]);
        assert_eq!((t.packed_levels, t.tail, t.total), (7, Some(Tail { offset: 0x40_0000, size: 0x2_0000, start: 17, tiles: 2 }), 19));
        // Level 0's tile 6 is its third row's... (x 2, y 1); the bottom row is short (300 = 2 x 128 + 44).
        assert_eq!(t.place(6), Some(Place::Block { level: 0, offset: (256, 128, 0), extent: (128, 128, 1) }));
        assert_eq!(t.place(11), Some(Place::Block { level: 0, offset: (384, 256, 0), extent: (128, 44, 1) }));
        assert_eq!(t.place(15), Some(Place::Block { level: 1, offset: (128, 128, 0), extent: (128, 22, 1) }));
        assert_eq!(t.place(18), Some(Place::Bytes { offset: 0x41_0000, size: TILE }));
        // Coordinates: a level's tile, a packed level's tail tile; past either is refused.
        assert_eq!(t.run(1, (1, 1, 0), 2), Ok(15..17));
        assert_eq!(t.run(5, (1, 0, 0), 1), Ok(18..19));
        // A coordinate past a level's row names a tile further on in the run's order.
        assert_eq!((t.run(0, (13, 0, 0), 2), t.run(0, (0, 4, 0), 1)), (Ok(13..15), Ok(16..17)));
        assert!(t.run(0, (19, 0, 0), 1).is_err() && t.run(10, (0, 0, 0), 1).is_err() && t.run(2, (0, 0, 0), 4).is_err());
        // Block-compressed: BC1 (8 bytes a 4x4 block) is 512x256 texels a tile; no tail.
        let bc = Tiling::of_texture((1024, 1024, 1), 2, (512, 256, 1), (4, 4), 8, 2, 0, 0).unwrap();
        assert_eq!((bc.total, bc.tail, bc.levels[1].tiles), (8 + 2, None, (1, 2, 1)));
        // A sparse block that is not one tile is refused.
        assert!(Tiling::of_texture((256, 256, 1), 1, (64, 64, 1), (1, 1), 4, 1, 0, 0).unwrap_err().contains("not one 64 KiB tile"));
    }
}
