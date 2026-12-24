//! Turn the difference between two one-bit pictures into few rectangles.
//!
//! The Precursor's graphics server draws rectangles: each costs about as much
//! as 27 pixels, and each pixel is written one by one. So: only touch what
//! changed, join neighbours when the pixels between them are the right colour
//! anyway, stack equal pieces of neighbouring rows, and paint one colour as an
//! under-layer so that small marks of the other don't cut it up.

use crate::vic::{ROW_BYTES, WHOLE, WIDTH};

/// A rectangle costs as much as this many pixels.
const RECT: i32 = 27;
const WORDS: usize = ROW_BYTES.div_ceil(4);
type Row = [u32; WORDS];

/// Left, top, right, bottom; right and bottom are outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x0: i16,
    pub y0: i16,
    pub x1: i16,
    pub y1: i16,
}

/// What to do to a row: paint `x0..x1`, within a run of one colour `from..to`.
#[derive(Clone, Copy, Default)]
struct Piece {
    x0: i32,
    x1: i32,
    from: i32,
    to: i32,
}

/// A rectangle that the row above ended with.
type Open = (i32, i32, usize);

#[derive(Default)]
struct Layer {
    rects: Vec<Rect>,
    open: Vec<Open>,
    next: Vec<Open>,
    at: usize,
}

impl Layer {
    fn row(&mut self) {
        core::mem::swap(&mut self.open, &mut self.next);
        self.next.clear();
        self.at = 0;
    }

    /// Add a piece, making a rectangle from the row above longer if one fits.
    fn add(&mut self, p: Piece, y: i32) {
        while self.open.get(self.at).is_some_and(|o| o.1 <= p.x0) {
            self.at += 1;
        }
        if let Some(&(x0, x1, i)) = self.open.get(self.at) {
            let extra = (p.x0 - x0) + (x1 - p.x1);
            if x0 >= p.from && x1 <= p.to && x0 <= p.x0 && x1 >= p.x1 && extra < RECT {
                self.rects[i].y1 += 1;
                self.next.push((x0, x1, i));
                self.at += 1;
                return;
            }
        }
        self.next.push((p.x0, p.x1, self.rects.len()));
        self.rects.push(Rect { x0: p.x0 as i16, y0: y as i16, x1: p.x1 as i16, y1: y as i16 + 1 });
    }
}

/// What is on the glass, and the work of changing it.
pub struct Painter {
    glass: Box<[u8]>,
    under: Layer,
    over: Layer,
    pieces: Vec<Piece>,
}

/// A picture's rectangles. Paint `under` first, in `under_light`'s colour, then
/// `over` in the other.
pub struct Strokes<'a> {
    pub under: &'a [Rect],
    pub over: &'a [Rect],
    pub under_light: bool,
}

impl Strokes<'_> {
    pub fn is_empty(&self) -> bool { self.under.is_empty() && self.over.is_empty() }

    /// Rough cost in pixels.
    pub fn cost(&self) -> i32 {
        self.under.iter().chain(self.over).map(|r| (r.x1 - r.x0) as i32 * (r.y1 - r.y0) as i32 + RECT).sum()
    }
}

impl Default for Painter {
    fn default() -> Self { Self::new() }
}

fn load(b: &[u8]) -> Row {
    let mut r = [0; WORDS];
    for (w, c) in r.iter_mut().zip(b.chunks(4)) {
        let mut x = [0; 4];
        x[..c.len()].copy_from_slice(c);
        *w = u32::from_be_bytes(x);
    }
    r
}

/// First set bit at or after `from`, or WIDTH.
#[inline(always)]
fn next_set(r: &Row, invert: u32, from: i32) -> i32 {
    let mut i = from as usize / 32;
    if i >= WORDS {
        return WIDTH as i32;
    }
    let mut w = (r[i] ^ invert) & (u32::MAX >> (from & 31));
    while w == 0 {
        i += 1;
        if i == WORDS {
            return WIDTH as i32;
        }
        w = r[i] ^ invert;
    }
    ((i as i32) * 32 + w.leading_zeros() as i32).min(WIDTH as i32)
}

/// One past the last set bit before `to`, or 0.
#[inline(always)]
fn last_set(r: &Row, invert: u32, to: i32) -> i32 {
    if to == 0 {
        return 0;
    }
    let mut i = (to - 1) as usize / 32;
    let mut w = (r[i] ^ invert) & (u32::MAX << (31 - ((to - 1) & 31)));
    loop {
        if w != 0 {
            return i as i32 * 32 + 32 - w.trailing_zeros() as i32;
        }
        if i == 0 {
            return 0;
        }
        i -= 1;
        w = r[i] ^ invert;
    }
}

impl Painter {
    /// For a glass that is all light.
    pub fn new() -> Self { Self::with(WHOLE) }

    /// For pictures of up to so many rows.
    pub fn with(rows: usize) -> Self {
        Painter { glass: vec![0xFF; rows * ROW_BYTES].into_boxed_slice(), under: Layer::default(), over: Layer::default(), pieces: Vec::new() }
    }

    /// The glass has been wiped to one colour.
    pub fn wiped(&mut self, light: bool) { self.glass.fill(if light { 0xFF } else { 0 }); }

    /// The rectangles that turn the glass into `picture`, which it then is.
    pub fn paint(&mut self, picture: &[u8]) -> Strokes<'_> {
        let lit: u32 = picture.chunks_exact(4).step_by(3).map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]]).count_ones()).sum();
        let under_light = lit as usize > picture.len() * 8 / 6;
        for l in [&mut self.under, &mut self.over] {
            l.rects.clear();
            l.open.clear();
            l.next.clear();
        }
        for y in 0..picture.len() / ROW_BYTES {
            let o = y * ROW_BYTES;
            let (new, old) = (&picture[o..o + ROW_BYTES], &mut self.glass[o..o + ROW_BYTES]);
            self.under.row();
            self.over.row();
            if new == old {
                continue;
            }
            let (new_row, old_row) = (load(new), load(old));
            old.copy_from_slice(new);
            // Bits set where the under colour is wanted.
            let flip = if under_light { 0 } else { u32::MAX };
            let n: Row = core::array::from_fn(|i| new_row[i] ^ flip);
            let d: Row = core::array::from_fn(|i| new_row[i] ^ old_row[i]);
            Self::find(&n, &d, &mut self.pieces, &mut self.over, y as i32);
            for p in self.pieces.drain(..) {
                self.under.add(p, y as i32);
            }
        }
        Strokes { under: &self.under.rects, over: &self.over.rects, under_light }
    }

    /// The pieces of one row: over ones straight into their layer, under ones
    /// into `pieces`, joined across over ones that are painted whole.
    fn find(n: &Row, d: &Row, pieces: &mut Vec<Piece>, over: &mut Layer, y: i32) {
        let mut x = 0;
        // The last over piece if it began where an under piece ended.
        let mut bridge: Option<(i32, i32)> = None;
        loop {
            x = next_set(d, 0, x);
            if x >= WIDTH as i32 {
                return;
            }
            let is_under = n[x as usize / 32] >> (31 - (x & 31)) & 1 != 0;
            let invert = if is_under { u32::MAX } else { 0 }; // finds the other colour
            let to = next_set(n, invert, x);
            let from = last_set(n, invert, x);
            // Changed parts of this run, cut where too much between them is right already.
            loop {
                let mut end = next_set(d, u32::MAX, x);
                let mut next = to;
                while end < to {
                    next = next_set(d, 0, end).min(to);
                    if next >= to || next - end >= RECT {
                        break;
                    }
                    end = next_set(d, u32::MAX, next);
                }
                let end = end.min(to);
                let p = Piece { x0: x, x1: end, from, to };
                if is_under {
                    match (bridge.take(), pieces.last_mut()) {
                        (Some((a, b)), Some(l)) if l.x1 == a && b == x => {
                            l.x1 = end;
                            l.to = to;
                        }
                        _ => pieces.push(p),
                    }
                } else {
                    over.add(p, y);
                    let joins = pieces.last().is_some_and(|l| l.x1 == x) && x == from && end == to && end - x < RECT;
                    bridge = joins.then_some((x, end));
                }
                if next >= to {
                    break;
                }
                x = next;
            }
            x = to;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vic::{FB_LEN, HEIGHT};

    fn apply(glass: &mut [u8], s: &Strokes) {
        for (rects, light) in [(s.under, s.under_light), (s.over, !s.under_light)] {
            for r in rects {
                assert!(r.x0 >= 0 && r.x0 < r.x1 && r.x1 <= WIDTH as i16 && r.y0 < r.y1 && r.y1 <= HEIGHT as i16, "{r:?}");
                for y in r.y0..r.y1 {
                    for x in r.x0..r.x1 {
                        let b = &mut glass[y as usize * ROW_BYTES + x as usize / 8];
                        let m = 0x80 >> (x % 8);
                        *b = if light { *b | m } else { *b & !m };
                    }
                }
            }
        }
    }

    #[test]
    fn any_picture_becomes_any_other() {
        let mut seed = 5u32;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let mut p = Painter::new();
        let mut glass = vec![0xFF; FB_LEN];
        let mut picture = glass.clone();
        for round in 0..150 {
            match round % 5 {
                0 => picture.iter_mut().for_each(|b| *b = rnd() as u8),
                1 => picture.iter_mut().for_each(|b| *b = if rnd() % 9 == 0 { rnd() as u8 } else { 0 }),
                2 => picture.fill((rnd() & 1) as u8 * 255),
                _ => {
                    // Boxes, as games have.
                    for _ in 0..30 {
                        let (x, y, w, h) = (rnd() as usize % ROW_BYTES, rnd() as usize % HEIGHT, rnd() as usize % 12, rnd() as usize % 40);
                        let v = [0, 255, 0x0F, 0xE1, 0x55][rnd() as usize % 5];
                        for yy in y..(y + h).min(HEIGHT) {
                            picture[yy * ROW_BYTES + x..yy * ROW_BYTES + (x + w).min(ROW_BYTES)].fill(v);
                        }
                    }
                }
            }
            let s = p.paint(&picture);
            apply(&mut glass, &s);
            assert!(glass == picture, "round {round}");
        }
        assert!(p.paint(&picture).is_empty());
    }

    #[test]
    fn pictures_take_few_rectangles() {
        let mut p = Painter::new();
        p.wiped(false);
        // A white box with a black dot in it, on black: the box is one or two.
        let mut a = vec![0u8; FB_LEN];
        for y in 50..90 {
            a[y * ROW_BYTES + 5..y * ROW_BYTES + 15].fill(255);
        }
        let s = p.paint(&a);
        assert_eq!((s.under.len(), s.over.len()), (0, 1));
        // Moving it 4 pixels: an edge on each side.
        for y in 50..90 {
            a[y * ROW_BYTES + 5] = 0x0F;
            a[y * ROW_BYTES + 15] = 0xF0;
        }
        let s = p.paint(&a);
        assert_eq!((s.under.len(), s.over.len()), (1, 1));
        // A row of narrow marks shares its background when all of it is painted.
        p.wiped(true);
        let mut a = vec![0xFF; FB_LEN];
        a[..ROW_BYTES].fill(0xE7);
        p.paint(&a);
        a.fill(0);
        a[..ROW_BYTES].fill(0x18);
        let s = p.paint(&a);
        assert_eq!((s.under.len(), s.over.len()), (1, 42));
    }
}
