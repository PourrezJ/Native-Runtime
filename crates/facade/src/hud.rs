//! The performance band: one line at the top left of every picture handed to the window, for the
//! owner watching (frames a second, the mean and the worst frame time of the last second, the
//! size the game's picture has and the size it is shown at). On unless `ONYX_HUD=0`.
//!
//! The line is drawn by the processor into a small buffer once a second (a 5 by 7 face, each dot
//! two pixels) and copied onto the window's picture after the game's, in the present's own
//! command buffer: no pipeline, no pass, 75 KB a frame. The game's own buffers never hold it, so
//! stills taken from them leave it out.

use std::sync::Arc;
use std::time::Instant;

use crate::card::Buffer;

/// The band's size in pixels: 66 letters of 12 by 14 with a margin.
pub(crate) const WIDTH: u32 = 800;
pub(crate) const HEIGHT: u32 = 24;
const DOT: usize = 2;
const CELL: usize = 6 * DOT;

pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var_os("ONYX_HUD").is_some_and(|v| v == "0"))
}

/// A letter's seven rows, five dots each (the high bit is the left dot); unknown ones are blank.
fn face(c: char) -> [u8; 7] {
    match c {
        '0' => [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e],
        '1' => [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e],
        '2' => [0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f],
        '3' => [0x1e, 0x01, 0x01, 0x0e, 0x01, 0x01, 0x1e],
        '4' => [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02],
        '5' => [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e],
        '6' => [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e],
        '7' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e],
        '9' => [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c],
        'A' => [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'E' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f],
        'F' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10],
        'I' => [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e],
        'M' => [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'P' => [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10],
        'R' => [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11],
        'S' => [0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e],
        'X' => [0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04],
        '.' => [0, 0, 0, 0, 0, 0x0c, 0x0c],
        '>' => [0x08, 0x04, 0x02, 0x01, 0x02, 0x04, 0x08],
        '|' => [0x04; 7],
        _ => [0; 7],
    }
}

/// `text` drawn into a band of `WIDTH` by `HEIGHT` pixels of four bytes: `ink` on `ground`.
pub(crate) fn draw(text: &str, ink: u32, ground: u32) -> Vec<u32> {
    let (w, h) = (WIDTH as usize, HEIGHT as usize);
    let mut px = vec![ground; w * h];
    let top = (h - 7 * DOT) / 2;
    for (k, c) in text.chars().enumerate() {
        let left = 8 + k * CELL;
        if left + CELL > w {
            break;
        }
        for (row, bits) in face(c).iter().enumerate() {
            for col in 0..5 {
                if bits >> (4 - col) & 1 != 0 {
                    for y in 0..DOT {
                        for x in 0..DOT {
                            px[(top + row * DOT + y) * w + left + col * DOT + x] = ink;
                        }
                    }
                }
            }
        }
    }
    px
}

/// The line for a second of `frames` presents whose intervals sum to `sum_ms`, the longest
/// `worst_ms`, the game's picture `source` shown at `shown`.
pub(crate) fn line(frames: u32, sum_ms: f32, worst_ms: f32, source: (u32, u32), shown: (u32, u32)) -> String {
    let mean = if frames > 0 { sum_ms / frames as f32 } else { 0.0 };
    let fps = if mean > 0.0 { 1000.0 / mean } else { 0.0 };
    format!("ONYX | {fps:.1} FPS | {mean:.1} MS | PIRE {worst_ms:.1} MS | {}X{} > {}X{}", source.0, source.1, shown.0, shown.1)
}

pub(crate) struct Hud {
    buffer: Buffer,
    last: Option<Instant>,
    since: Instant,
    frames: u32,
    sum_ms: f32,
    worst_ms: f32,
    sizes: ((u32, u32), (u32, u32)),
}

impl Hud {
    /// None when the card gives no buffer for it (said once; the picture goes without).
    pub(crate) fn new(card: &Arc<vk::Card>) -> Option<Hud> {
        match Buffer::committed(card, vk::Place::SystemCached, WIDTH as u64 * HEIGHT as u64 * 4) {
            Ok(buffer) => Some(Hud { buffer, last: None, since: Instant::now(), frames: 0, sum_ms: 0.0, worst_ms: 0.0, sizes: ((0, 0), (0, 0)) }),
            Err(e) => {
                eprintln!("facade: the performance band has no buffer ({}): none is shown", e.message());
                None
            }
        }
    }

    /// A present: its interval counted, the band drawn again once a second (or when a size
    /// changed). The buffer to copy onto the picture, or None when its bytes cannot be written.
    /// `opaque` is a pixel of the picture's format with full alpha and no colour.
    pub(crate) fn frame(&mut self, source: (u32, u32), shown: (u32, u32), opaque: u32) -> Option<vk::ash::vk::Buffer> {
        let now = Instant::now();
        if let Some(t) = self.last.replace(now) {
            let ms = now.duration_since(t).as_secs_f32() * 1000.0;
            self.frames += 1;
            self.sum_ms += ms;
            self.worst_ms = self.worst_ms.max(ms);
        }
        if now.duration_since(self.since).as_millis() >= 1000 || self.sizes != (source, shown) {
            let text = line(self.frames, self.sum_ms, self.worst_ms, source, shown);
            let px = draw(&text, 0xffff_ffff, opaque);
            let at = self.buffer.address().ok()? as *mut u32;
            // SAFETY: the buffer is `WIDTH * HEIGHT` pixels of four bytes, mapped, ours alone;
            // the card reads it only in presents' copies, which this thread records.
            unsafe { std::ptr::copy_nonoverlapping(px.as_ptr(), at, px.len()) };
            (self.since, self.frames, self.sum_ms, self.worst_ms, self.sizes) = (now, 0, 0.0, 0.0, (source, shown));
        }
        Some(self.buffer.raw())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_gives_the_rate_the_mean_and_the_worst() {
        assert_eq!(line(20, 1000.0, 61.04, (1920, 1080), (2560, 1440)), "ONYX | 20.0 FPS | 50.0 MS | PIRE 61.0 MS | 1920X1080 > 2560X1440");
        assert_eq!(line(0, 0.0, 0.0, (1, 1), (1, 1)), "ONYX | 0.0 FPS | 0.0 MS | PIRE 0.0 MS | 1X1 > 1X1");
    }

    #[test]
    fn every_letter_of_a_line_has_a_face_and_fits_the_band() {
        let text = line(999, 1000.0, 9999.9, (3840, 2160), (3840, 2160));
        assert!(8 + text.chars().count() * CELL <= WIDTH as usize, "the longest line fits");
        for c in text.chars().filter(|c| *c != ' ') {
            assert_ne!(face(c), [0; 7], "{c:?} has a face");
        }
        let px = draw("1", 7, 3);
        assert_eq!(px.len(), (WIDTH * HEIGHT) as usize);
        let inked = px.iter().filter(|&&p| p == 7).count();
        // '1' has 10 dots, each DOT by DOT pixels.
        assert_eq!(inked, 10 * DOT * DOT);
        assert!(px.iter().all(|&p| p == 7 || p == 3));
    }
}
