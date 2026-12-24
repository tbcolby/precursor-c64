//! No flashing.
//!
//! Fast flashing of a large area can cause seizures. The usual limit is three
//! flashes in any second (one flash is a change of brightness and back) over a
//! quarter of the view. A picture that would go over it isn't shown: the one
//! before stays until enough time has passed.

use crate::vic::ROW_BYTES;

/// Blocks of 24 by 28 pixels, or 34 when the border is open.
const ACROSS: usize = ROW_BYTES / 3;
const DOWN: usize = 8;
const BLOCKS: usize = ACROSS * DOWN;
/// Changes of brightness in a second that are fine: three there and back.
const MOST: usize = 6;
/// A second, and a quarter more: a picture can reach the screen late, and the
/// next one on time, so what was spread over more than a second may not be.
const WINDOW_MS: u64 = 1250;

#[derive(Clone, Copy, Default)]
struct Block {
    /// The brightest or darkest it has been since it last turned.
    peak: u8,
    rising: bool,
    /// When it turned, latest first.
    turned: [u64; MOST + 1],
}

pub struct Calm {
    blocks: Box<[Block]>,
}

impl Default for Calm {
    fn default() -> Self { Self::new() }
}

impl Calm {
    pub fn new() -> Self { Calm { blocks: vec![Block::default(); BLOCKS].into_boxed_slice() } }

    /// May this picture be shown at this time? If the answer is yes it counts
    /// as shown.
    pub fn allow(&mut self, picture: &[u8], now_ms: u64) -> bool {
        // Times start one window in, so that 0 is long ago.
        let now = now_ms + WINDOW_MS;
        let mut next = [(0u8, false); BLOCKS];
        let rows = picture.len() / ROW_BYTES / DOWN;
        let mut many = 0;
        for (i, (b, n)) in self.blocks.iter().zip(&mut next).enumerate() {
            let (x, y) = (i % ACROSS * 3, i / ACROSS * rows);
            // Every third line is enough, and doesn't favour one of the patterns.
            let mut lit = 0;
            for r in (y..y + rows).step_by(3) {
                let o = r * ROW_BYTES + x;
                lit += u32::from_le_bytes([picture[o], picture[o + 1], picture[o + 2], 0]).count_ones();
            }
            let light = lit as u8; // 240 at most
            *n = (light, Self::turns(b, light));
            let recent = b.turned[MOST - n.1 as usize];
            many += (recent + WINDOW_MS > now) as usize;
        }
        if many * 4 >= BLOCKS {
            return false;
        }
        for (b, (light, turns)) in self.blocks.iter_mut().zip(next) {
            if turns {
                b.turned.copy_within(..MOST, 1);
                b.turned[0] = now;
                b.rising = !b.rising;
                b.peak = light;
            } else if (light > b.peak) == b.rising {
                b.peak = light;
            }
        }
        true
    }

    /// Has it gone a tenth of full brightness back from its peak?
    fn turns(b: &Block, light: u8) -> bool {
        const TENTH: u8 = 24;
        if b.rising { b.peak >= light + TENTH.min(255 - light) } else { light >= b.peak.saturating_add(TENTH) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vic::FB_LEN;

    /// Show pictures 25 times a second for some seconds. How many got through,
    /// and the most changes of brightness of the whole in a second.
    fn show(mut picture: impl FnMut(u32) -> Vec<u8>) -> (usize, usize) {
        let mut c = Calm::new();
        let (mut shown, mut turned) = (0, Vec::new());
        let (mut last, mut up) = (0i64, false);
        for i in 0..250u32 {
            let p = picture(i);
            let now = i as u64 * 40;
            if !c.allow(&p, now) {
                continue;
            }
            shown += 1;
            let l: i64 = p.iter().map(|b| b.count_ones() as i64).sum();
            let step = (FB_LEN * 8 / 10) as i64;
            if (l - last) * if up { -1 } else { 1 } >= step {
                turned.push(now);
                (last, up) = (l, !up);
            } else if (l > last) == up {
                last = l;
            }
        }
        let most = turned.iter().map(|&t| turned.iter().filter(|&&u| u >= t && u < t + 1000).count()).max().unwrap_or(0);
        (shown, most)
    }

    #[test]
    fn flashing_is_held_to_three_times_a_second() {
        for period in [1, 2, 3, 4] {
            let (shown, most) = show(|i| vec![if i / period % 2 == 0 { 0xFF } else { 0 }; FB_LEN]);
            assert!(most <= MOST && shown > 50, "{period}: {shown} shown, {most} changes");
        }
        // Greys that come and go.
        let (_, most) = show(|i| vec![[0, 0x11, 0x55, 0x77][i as usize % 4]; FB_LEN]);
        assert!(most <= MOST, "{most}");
    }

    #[test]
    fn slow_changes_and_small_things_are_left_alone() {
        assert_eq!(show(|i| vec![if i / 13 % 2 == 0 { 0xFF } else { 0 }; FB_LEN]).0, 250);
        let small = |i: u32| {
            let mut p = vec![0; FB_LEN];
            p[..FB_LEN / 9].fill((i % 2) as u8 * 255);
            p
        };
        assert_eq!(show(small).0, 250);
        // Scrolling stripes keep their brightness.
        assert_eq!(show(|i| (0..FB_LEN).map(|b| if (b % ROW_BYTES + i as usize) % 2 == 0 { 0xF0 } else { 0x0F }).collect()).0, 250);
    }
}
