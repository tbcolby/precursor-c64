//! No flashing.
//!
//! Fast flashing of a large area can set off seizures. The usual limit is three
//! flashes in any second (one flash is a change of brightness and back) over a
//! quarter of the view. A picture that would go over it isn't shown: the one
//! before stays until enough time has passed.
//!
//! A program that would have gone over it is held to one flash for the next two
//! seconds. Of a picture that is light and dark in turn this shows only the light
//! ones, or only the dark ones, and whatever moves in them goes on moving.

use crate::vic::ROW_BYTES;

/// Blocks of 24 by 28 pixels, or 34 when the border is open.
const ACROSS: usize = ROW_BYTES / 3;
const DOWN: usize = 8;
const BLOCKS: usize = ACROSS * DOWN;
/// An area of so many blocks is a little more than a quarter of the picture. It is looked at in
/// every place, and three of its four parts changing together are enough.
const AREA: (usize, usize) = (6, 5);
const AREA_MOST: usize = AREA.0 * AREA.1 * 3 / 4;
const AREAS: (usize, usize) = (ACROSS - AREA.0 + 1, DOWN - AREA.1 + 1);
/// Blocks that change so shortly after each other change together.
const TOGETHER_MS: u64 = 60;
/// Changes of brightness in a second that are fine: three there and back.
const MOST: usize = 6;
/// The same for a program that wants more.
const FEW: usize = 2;
/// A second, and a quarter more: a picture can reach the screen late, and the
/// next one on time, so what was spread over more than a second may not be.
const WINDOW_MS: u64 = 1250;
const WARY_MS: u64 = 2000;
/// A tenth of full brightness.
const TENTH: u8 = 24;

#[derive(Clone, Copy, Default)]
struct Block {
    /// The brightest or darkest it has been since it last turned.
    peak: u8,
    rising: bool,
    turned: u64,
}

/// Changes of something large.
#[derive(Clone, Copy, Default)]
struct Beats {
    /// Latest first.
    at: [u64; MOST],
    rising: bool,
}

impl Beats {
    /// True if that was more than `most` lately.
    fn add(&mut self, most: usize, now: u64) -> bool {
        let full = self.at[most - 1] + WINDOW_MS > now;
        self.at.copy_within(..MOST - 1, 1);
        self.at[0] = now;
        full
    }
}

/// What was in a row of pictures.
#[derive(Clone)]
struct Past {
    blocks: [Block; BLOCKS],
    /// Areas that got lighter or darker. Something that only scrolls doesn't: one part gets
    /// lighter as the next gets darker.
    areas: [Beats; AREAS.0 * AREAS.1],
    /// But if half of all blocks change in the same picture, either way, that counts too: it is a
    /// pattern turning over.
    all: Beats,
}

impl Past {
    fn new() -> Self {
        Self { blocks: [Block::default(); BLOCKS], areas: [Beats::default(); AREAS.0 * AREAS.1], all: Beats::default() }
    }

    /// One more picture. True if it was one change too many.
    fn see(&mut self, light: &[u8; BLOCKS], most: usize, now: u64) -> bool {
        let mut n = 0;
        for (b, &l) in self.blocks.iter_mut().zip(light) {
            // Has it gone a tenth back from its peak?
            let turns = if b.rising { b.peak >= l.saturating_add(TENTH) } else { l >= b.peak.saturating_add(TENTH) };
            if turns {
                b.rising = !b.rising;
                b.turned = now;
                n += 1;
            }
            if turns || (l > b.peak) == b.rising {
                b.peak = l;
            }
        }
        if n == 0 {
            return false;
        }
        let mut over = n * 2 >= BLOCKS && self.all.add(most, now);
        for (i, a) in self.areas.iter_mut().enumerate() {
            let from = i / AREAS.0 * ACROSS + i % AREAS.0;
            let blocks = (0..AREA.1).flat_map(|y| &self.blocks[from + y * ACROSS..][..AREA.0]);
            if blocks.filter(|b| b.rising != a.rising && b.turned + TOGETHER_MS > now).count() >= AREA_MOST {
                a.rising = !a.rising;
                over |= a.add(most, now);
            }
        }
        over
    }
}

pub struct Calm {
    /// What the program would show, and what is on the screen.
    raw: Box<Past>,
    seen: Box<Past>,
    /// Held to little until then.
    wary: u64,
}

impl Default for Calm {
    fn default() -> Self { Self::new() }
}

impl Calm {
    pub fn new() -> Self { Calm { raw: Box::new(Past::new()), seen: Box::new(Past::new()), wary: 0 } }

    /// May this picture be shown at this time? If the answer is yes it counts
    /// as shown.
    pub fn allow(&mut self, picture: &[u8], now_ms: u64) -> bool {
        // Times start one window in, so that 0 is long ago.
        let now = now_ms + WINDOW_MS;
        let light = brightness(picture);
        if self.raw.see(&light, MOST, now) {
            self.wary = now + WARY_MS;
        }
        let mut then = (*self.seen).clone();
        let over = then.see(&light, if now < self.wary { FEW } else { MOST }, now);
        if !over {
            *self.seen = then;
        }
        !over
    }
}

/// How light each block is, 240 at most.
fn brightness(picture: &[u8]) -> [u8; BLOCKS] {
    let rows = picture.len() / ROW_BYTES / DOWN;
    core::array::from_fn(|i| {
        let (x, y) = (i % ACROSS * 3, i / ACROSS * rows);
        // Every third line is enough, and doesn't favour one of the patterns.
        let lines = (y..y + rows).step_by(3).map(|r| r * ROW_BYTES + x);
        lines.map(|o| u32::from_le_bytes([picture[o], picture[o + 1], picture[o + 2], 0]).count_ones()).sum::<u32>() as u8
    })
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
            assert!(most <= MOST && shown >= 75, "{period}: {shown} shown, {most} changes");
        }
        // Greys that come and go.
        let (_, most) = show(|i| vec![[0, 0x11, 0x55, 0x77][i as usize % 4]; FB_LEN]);
        assert!(most <= MOST, "{most}");
    }

    /// Light and dark in turn, with a small square that walks: it can still be seen walking.
    #[test]
    fn what_moves_in_it_goes_on_moving() {
        // All of it, and a bit more than a quarter.
        for (lines, across) in [(224, 42), (140, 21)] {
            for period in 1..=4 {
                let (mut c, mut places, mut turns, mut old) = (Calm::new(), Vec::new(), Vec::new(), 0);
                for i in 0..500usize {
                    let mut p = vec![0; FB_LEN];
                    let light = i / period % 2;
                    for r in p.chunks_mut(ROW_BYTES).take(lines) {
                        r[..across].fill(light as u8 * 0xFF);
                    }
                    p[200 * ROW_BYTES + i / 12 % 42] ^= 0xFF;
                    if c.allow(&p, i as u64 * 20) {
                        places.push(i / 12);
                        if light != old {
                            turns.push(i as u64 * 20);
                            old = light;
                        }
                    }
                }
                places.dedup();
                assert!(places.len() > 30, "{lines} {period}: {}", places.len());
                assert!(turns.windows(7).all(|w| w[6] - w[0] >= 1000), "{turns:?}");
                let late: Vec<_> = turns.into_iter().filter(|t| *t > 2000).collect();
                assert!(late.windows(3).all(|w| w[2] - w[0] >= 1000), "{late:?}");
            }
        }
    }

    #[test]
    fn it_forgives() {
        let mut c = Calm::new();
        for i in 0..500u64 {
            let ok = c.allow(&vec![if i < 50 { i as u8 % 2 * 255 } else { 0 }; FB_LEN], i * 20);
            assert!(ok || i < 50 + 170, "{i}");
        }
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
