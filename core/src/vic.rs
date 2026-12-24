//! VIC-II (PAL 6569), one raster line at a time, drawn in one bit.
//!
//! Each line is worked out at cycle [`LINE_AT`] with the registers as they are
//! then. That is all most lines need. If a register changes while the beam is on
//! its way, the rest of the line is worked out again from that cycle on: so
//! colours split along a line, the border opens at the sides, and a row of
//! letters can be fetched on every line, or from the middle of one.
//!
//! When the chip needs the bus, the processor waits: see [`Vic::hold`].

use crate::memory::{RamArray, CHARGEN_AT};
use crate::state::State;
use crate::tones::{Style, Tones, LUMA};

/// PAL: cycles per line, lines and cycles per frame.
pub const LINE_CYCLES: i32 = 63;
pub const LINES: i32 = 312;
pub const FRAME_CYCLES: i32 = LINE_CYCLES * LINES;
/// The cycle in each line at which the chip takes the bus and the line is drawn.
const LINE_AT: i32 = 14;

/// The picture: 40 columns with 8 pixels of border left and right, 25 rows
/// with 12 lines above and below. The rest of the border isn't shown.
pub const ROW_BYTES: usize = 1 + 40 + 1;
pub const WIDTH: usize = ROW_BYTES * 8;
pub const HEIGHT: usize = 224;
pub const FB_LEN: usize = ROW_BYTES * HEIGHT;
/// All that is worked out: 24 lines more at the top and at the bottom, for
/// programs that open the border there.
pub const WHOLE: usize = HEIGHT + 2 * MORE;
pub const MORE: usize = 24;
/// Raster line of the first row, and rows and columns of border.
const FIRST_LINE: i32 = 15;
/// The picture in colour has this much more border at each side.
pub const SIDE: usize = 24;
pub const WIDE: usize = WIDTH + 2 * SIDE;

/// Cycles, counted from 0 at the start of a line. A row of letters is fetched
/// from the first of these, until the second; the processor can wait from before.
const FETCH: i32 = 11;
const FETCHED: i32 = 54;
/// What is written in this cycle shows at the left edge of the picture.
const EDGE_AT: i32 = 14;
/// The border closes at the right if it isn't told otherwise in this very cycle.
const SHUT_AT: i32 = 55;
/// The end of a line for the counters of rows and letters, and for sprites that begin.
const ROW_DONE: i32 = 57;
const SPRITES_AT: i32 = 55;
/// Longer than any instruction.
pub const LONGEST: i32 = 8;
const NEVER: i32 = i32::MAX / 2;
pub const BORDER_ROWS: usize = 12;

const IRQ_RASTER: u8 = 1;
const IRQ_BACKGROUND: u8 = 2;
const IRQ_SPRITES: u8 = 4;

/// Tones for the colours in $D021 to $D024 (`key`).
#[derive(Clone, Default)]
struct Mixed {
    key: Option<[u8; 4]>,
    papers: [u8; 4],
    /// Letters of each colour on each paper.
    ink: [[u8; 16]; 4],
    /// Multicolour text: the two shared colours and the cell's own.
    shared: [u8; 2],
    own: [u8; 8],
}

#[derive(Clone)]
pub struct Vic {
    pub registers: [u8; 64],
    pub color_ram: Box<[u8; 1024]>,
    /// 336x272, 1 bit per pixel, 42 bytes per row, 1 is lit.
    pub framebuffer: Box<[u8]>,
    /// The same picture in the sixteen colours, a byte a pixel, 384x272, if somebody wants it.
    pub colours: Option<Box<[u8]>>,
    /// When the chip had the bus, for somebody who looks on.
    pub waits: Option<Vec<(i32, i32)>>,
    /// Sprites that touch something in this picture and in the one before, for the same.
    pub touches: Option<(u8, u8)>,
    /// Turn the picture into pixels? Everything else happens either way.
    pub draw: bool,
    pub tones: Tones,
    mixed: Mixed,
    /// Next line to do (0 to 311) and when.
    line: i32,
    pub line_at: i32,
    /// When the raster interrupt comes.
    pub raster_at: i32,
    flags: u8,
    /// The chip pulls the interrupt line.
    pub irq: bool,
    /// Address of the 16 KB bank the chip sees.
    pub bank: usize,
    /// DEN was set in line $30: there are bad lines in this frame.
    fetching: bool,
    vc_base: usize,
    rc: usize,
    display: bool,
    border: bool,
    /// The border was on when this line began; it stays open at its right end.
    side: bool,
    open: bool,
    /// Something was shown where the border usually is, in how many lines so far.
    pub opened: u32,
    /// The end of the line has been worked out; its sprites have been picked.
    row_done: bool,
    picked: bool,
    /// The sprites are at their next row, and those on their last one until then.
    advanced: bool,
    last: u8,
    /// When the present row began to be fetched, if that was too late.
    since: i32,
    /// Cells that passed before that.
    skip: usize,
    /// Where the sprites are on this line.
    sx: [i32; 8],
    /// A bit for each line (the lowest eight bits of it) that a sprite which is on begins on.
    starts: [u32; 8],
    /// From when and until when the chip has the bus next.
    pub hold: (i32, i32),
    /// It has had it until then.
    held: i32,
    matrix: [u8; 40],
    colors: [u8; 40],
    /// Cells of this row that need solid colours to be read, see `look`.
    plain: [bool; 40],
    /// Sprites being shown, their place in their 63 bytes, and the line
    /// doubling of expanded ones.
    active: u8,
    place: [u8; 8],
    second: u8,
    hit_sprites: u8,
    hit_background: u8,
}

impl Default for Vic {
    fn default() -> Self { Self::new() }
}

/// Left of everything.
const NOWHERE: i32 = -200;

/// Double each bit of a nibble.
const DOUBLE: [u8; 16] =
    [0x00, 0x03, 0x0C, 0x0F, 0x30, 0x33, 0x3C, 0x3F, 0xC0, 0xC3, 0xCC, 0xCF, 0xF0, 0xF3, 0xFC, 0xFF];

/// For a byte of bit pairs: all bits of pairs whose high, and whose low, bit is set.
#[inline(always)]
fn pairs(g: u8) -> (u8, u8) {
    let (h, l) = (g & 0xAA, g & 0x55);
    (h | h >> 1, l | l << 1)
}

/// Does a character have a mark at least 3 pixels wide and only one line high?
fn thin(g: u64) -> bool {
    let alone = g & !(g << 8) & !(g >> 8);
    let run = alone & alone << 1 & 0xFEFE_FEFE_FEFE_FEFE;
    run & alone << 2 & 0xFCFC_FCFC_FCFC_FCFC != 0
}

fn repeat(b: u8) -> u64 {
    let w = b as u32 * 0x0101_0101;
    (w as u64) << 32 | w as u64
}

impl Vic {
    pub fn new() -> Self {
        let mut v = Vic {
            registers: [0; 64],
            color_ram: Box::new([0; 1024]),
            framebuffer: vec![0; ROW_BYTES * WHOLE].into_boxed_slice(),
            colours: None,
            waits: None,
            touches: None,
            draw: true,
            tones: Tones::new(Style::Lines),
            mixed: Mixed::default(),
            line: 0,
            line_at: LINE_AT,
            raster_at: 0,
            flags: 0,
            irq: false,
            bank: 0,
            fetching: false,
            vc_base: 0,
            rc: 7,
            display: false,
            border: true,
            side: true,
            open: false,
            opened: 0,
            row_done: true,
            picked: false,
            advanced: true,
            last: 0,
            since: i32::MIN / 2,
            skip: 0,
            sx: [0; 8],
            starts: [0; 8],
            hold: (NEVER, NEVER),
            held: i32::MIN / 2,
            matrix: [0; 40],
            colors: [0; 40],
            plain: [false; 40],
            active: 0,
            place: [0; 8],
            second: 0,
            hit_sprites: 0,
            hit_background: 0,
        };
        for (r, b) in [(0x11, 0x1B), (0x16, 0x08), (0x18, 0x14), (0x20, 0x0E), (0x21, 0x06)] {
            v.registers[r] = b;
        }
        v
    }

    /// The raster line at a time not far from the present (there is no quick
    /// division on the Precursor).
    fn raster_line(&self, now: i32) -> i32 {
        let (mut line, mut from) = (self.line, self.line_at - LINE_AT);
        while now < from {
            line -= 1;
            from -= LINE_CYCLES;
        }
        while now >= from + LINE_CYCLES {
            line += 1;
            from += LINE_CYCLES;
        }
        if line >= LINES {
            line - LINES
        } else if line < 0 {
            line + LINES
        } else {
            line
        }
    }

    /// When the raster line that is being shown ends, if it already was at `since`.
    pub fn line_end(&self, since: i32, now: i32) -> i32 {
        let mut end = self.line_at - LINE_AT;
        while end <= now {
            end += LINE_CYCLES;
        }
        while end - LINE_CYCLES > now {
            end -= LINE_CYCLES;
        }
        if since >= end - LINE_CYCLES { end } else { now }
    }

    /// Sprites that have touched each other or the picture since it was last read.
    pub fn touching(&self) -> u8 { self.hit_sprites | self.hit_background }

    fn compare(&self) -> i32 { self.registers[0x12] as i32 | (self.registers[0x11] as i32 & 0x80) << 1 }

    fn raise(&mut self, bits: u8) {
        self.flags |= bits;
        self.irq = self.flags & self.registers[0x1A] & 15 != 0;
    }

    pub fn read(&mut self, reg: u8, now: i32) -> u8 {
        let r = reg as usize & 0x3F;
        match r {
            0x11 => self.registers[0x11] & 0x7F | (self.raster_line(now) >> 1 & 0x80) as u8,
            0x12 => self.raster_line(now) as u8,
            0x13 | 0x14 => 0, // no light pen
            0x16 => self.registers[r] | 0xC0,
            0x18 => self.registers[r] | 0x01,
            0x19 => self.flags | 0x70 | (self.irq as u8) << 7,
            0x1A => self.registers[r] | 0xF0,
            0x1E => core::mem::take(&mut self.hit_sprites),
            0x1F => core::mem::take(&mut self.hit_background),
            0x20..=0x2E => self.registers[r] | 0xF0,
            0x2F..=0x3F => 0xFF,
            _ => self.registers[r],
        }
    }

    /// Is a row of letters fetched on this line?
    fn is_bad(&self, line: i32) -> bool {
        self.fetching && (0x30..=0xF7).contains(&line) && line as u8 & 7 == self.registers[0x11] & 7
    }

    fn mark_starts(&mut self) {
        self.starts = [0; 8];
        for n in (0..8).filter(|n| self.registers[0x15] >> n & 1 != 0) {
            let y = self.registers[n * 2 + 1];
            self.starts[y as usize >> 5] |= 1 << (y & 31);
        }
    }

    /// Sprites that begin on this line.
    fn begin(&self, line: i32) -> u8 {
        let on = self.registers[0x15] & !self.staying();
        if on == 0 {
            return 0;
        }
        // Mostly none does.
        if self.starts[line as usize >> 5 & 7] >> (line & 31) & 1 == 0 {
            return 0;
        }
        (0..8).filter(|n| on >> n & 1 != 0 && self.registers[n * 2 + 1] == line as u8).fold(0, |m, n| m | 1 << n)
    }

    /// The active sprites without those that end with this line.
    fn staying(&self) -> u8 { if self.advanced { self.active } else { self.active & !self.last } }

    fn last_rows(&self) -> u8 {
        if self.active == 0 {
            return 0;
        }
        let again = self.registers[0x17] & !self.second; // the same row once more
        (0..8).filter(|&n| self.place[n] >= 60).fold(0, |m, n| m | 1 << n) & self.active & !again
    }

    /// The sprites go to their next row.
    fn advance(&mut self) {
        if core::mem::replace(&mut self.advanced, true) {
            return;
        }
        if self.active != 0 {
            for n in 0..8 {
                let bit = 1u8 << n;
                if self.active & bit == 0 {
                    continue;
                }
                if self.registers[0x17] & bit != 0 {
                    self.second ^= bit;
                    if self.second & bit != 0 {
                        continue;
                    }
                }
                self.place[n] += 3;
                if self.place[n] >= 63 {
                    self.active &= !bit;
                }
            }
        }
    }

    /// Pick the sprites that begin on the line before `self.line`.
    fn pick(&mut self) {
        if core::mem::replace(&mut self.picked, true) {
            return;
        }
        self.advance();
        let new = self.begin(if self.line == 0 { LINES - 1 } else { self.line - 1 });
        if new != 0 {
            self.active |= new;
            self.second &= !new;
            (0..8).filter(|n| new >> n & 1 != 0).for_each(|n| self.place[n] = 0);
        }
    }

    /// Work out when the chip has the bus next. Called whenever that may have changed.
    pub fn plan_hold(&mut self, now: i32) {
        let now = now.max(self.held);
        let (mut line, mut start) = (self.line, self.line_at - LINE_AT);
        self.hold = (NEVER, NEVER);
        // Before a line's own cycle comes, the end of the one before it still counts.
        let before = now < start;
        if before {
            line -= 1;
            start -= LINE_CYCLES;
        }
        let (bad, next) = (self.is_bad(line), before && self.is_bad(line + 1));
        let near = if line == 0 { LINES - 1 } else { line - 1 };
        let starts = |l: i32| self.starts[l as usize >> 5 & 7] >> (l & 31) & 1 != 0;
        let sprites = self.active != 0 || starts(line) || starts(near);
        if !(bad || next || sprites) {
            return;
        }
        let mut hold = (NEVER, NEVER);
        // In the order of time: join those that touch, and stop at the first gap after `now`.
        let mut add = |from: i32, to: i32| -> bool {
            if from <= hold.1 && hold.0 != NEVER {
                hold.1 = hold.1.max(to);
            } else if hold.0 == NEVER || hold.1 <= now {
                hold = (from, to);
            } else {
                return true;
            }
            false
        };
        let late = if self.since > start { self.since + 1 } else { start };
        'all: {
            if !before && sprites {
                // Its first cycles, for the sprites that the line before didn't get to.
                let mask = if self.picked { self.staying() } else { self.staying() | self.begin(near) };
                if Self::sprite_holds(mask, start - LINE_CYCLES, &mut add) {
                    break 'all;
                }
            }
            if bad && add((start + FETCH).max(late), start + FETCHED) {
                break 'all;
            }
            if before && sprites {
                let mask = if self.picked { self.staying() } else { self.staying() | self.begin(line) };
                if Self::sprite_holds(mask, start, &mut add) {
                    break 'all;
                }
            }
            if next {
                add(start + LINE_CYCLES + FETCH, start + LINE_CYCLES + FETCHED);
            }
        }
        if hold.1 > now {
            self.hold = (hold.0.max(self.held), hold.1);
        }
    }

    /// The chip has had the bus. Returns for how long the processor waited.
    pub fn release(&mut self) -> i32 {
        let (from, to) = self.hold;
        if let Some(w) = &mut self.waits {
            w.push((from, to));
        }
        self.held = to;
        self.plan_hold(to);
        to - from
    }

    /// The end of a line: two cycles for each sprite, and three before the first of a row.
    fn sprite_holds(mask: u8, start: i32, add: &mut impl FnMut(i32, i32) -> bool) -> bool {
        let (mut left, mut at) = (mask as u32, start + FETCHED);
        while left != 0 {
            // A row of sprites, which one that is missing doesn't interrupt.
            let skip = left.trailing_zeros();
            left >>= skip;
            let gap = (!(left | left << 1)).trailing_zeros().max(1);
            let row = left & ((1 << gap) - 1);
            let last = 31 - row.leading_zeros();
            at += 2 * skip as i32;
            if add(at, at + 5 + 2 * last as i32) {
                return true;
            }
            left >>= last + 1;
            at += 2 * (last as i32 + 1);
        }
        false
    }

    /// Everything up to `now` that a register may depend on.
    pub fn catch_up(&mut self, now: i32, mem: &RamArray) {
        if self.raster_at <= now {
            self.raster_event();
        }
        if self.line_at <= now {
            self.next_line(mem);
        }
    }

    /// The cycle of the line that has been drawn last, or None if that is over.
    fn cycle(&self, now: i32) -> Option<i32> {
        let c = now - (self.line_at - LINE_AT - LINE_CYCLES);
        (LINE_AT..LINE_CYCLES).contains(&c).then_some(c)
    }

    /// Returns true if an interrupt may have to be taken or the processor has to
    /// wait, now or at another time.
    pub fn write(&mut self, reg: u8, val: u8, now: i32, mem: &RamArray) -> bool {
        self.catch_up(now, mem);
        let r = reg as usize & 0x3F;
        let old = self.registers[r];
        let cycle = self.cycle(now);
        match r {
            // What the line did before this counts.
            0x01 | 0x03 | 0x05 | 0x07 | 0x09 | 0x0B | 0x0D | 0x0F | 0x15 | 0x17 => {
                if now - (self.line_at - LINE_AT - LINE_CYCLES) >= SPRITES_AT {
                    self.pick();
                }
                self.registers[r] = val;
                if r == 0x17 {
                    self.last = self.last_rows();
                }
                if val != old {
                    if r != 0x17 {
                        self.mark_starts();
                    }
                    self.plan_hold(now);
                    return true;
                }
                return false;
            }
            0x11 => {
                if now - (self.line_at - LINE_AT - LINE_CYCLES) >= ROW_DONE {
                    self.end_row();
                }
                let line = self.raster_line(now);
                let was = self.is_bad(line);
                let again = self.write_plain(r, val, now);
                if self.is_bad(line) && !was {
                    self.since = now;
                    if cycle.is_some_and(|c| c < FETCHED) {
                        self.late_row(now, mem);
                    }
                }
                if (val ^ old) & 0x7F != 0 {
                    self.patch(cycle, 1, mem);
                    self.plan_hold(now);
                }
                return again;
            }
            _ => {}
        }
        let again = self.write_plain(r, val, now);
        let changed = val ^ old;
        if changed == 0 {
            return again;
        }
        match r {
            0x27..=0x2E if !self.has_dots(mem, r - 0x27) => {}
            0x20..=0x2E if changed & 15 != 0 => self.patch(cycle, 0, mem),
            0x16 => {
                if cycle == Some(SHUT_AT) && old & 8 != 0 && val & 8 == 0 {
                    self.open = true;
                    self.opened = self.opened.wrapping_add(1);
                    self.patch(cycle, -1, mem);
                }
                // Without a picture there is nothing to scroll: only the edge moves.
                let empty = !self.display && self.registers[0x11] & 0x60 == 0 && mem[self.at(0x3FFF)] == 0 && (changed & 0x10) == 0;
                let from = cycle.map(|c| if empty && c > EDGE_AT { c.max(EDGE_AT + 38) } else { c });
                self.patch(from, 1, mem);
            }
            0x18 => self.patch(cycle, 1, mem),
            0x1B..=0x1D => self.patch(cycle, 0, mem),
            0..=0x10 if self.active != 0 => {
                if let Some(c) = cycle {
                    // A sprite that has begun goes on; one that is still to come moves.
                    let beam = (c - EDGE_AT) * 8;
                    let mut moved = false;
                    for n in (0..8).filter(|n| if r == 0x10 { changed >> n & 1 != 0 } else { *n == r / 2 }) {
                        let x = self.sprite_x(n);
                        if self.sx[n] >= beam && self.active >> n & 1 != 0 {
                            self.sx[n] = if x >= beam { x } else { NOWHERE };
                            moved |= self.has_dots(mem, n);
                        }
                    }
                    if moved {
                        self.patch(cycle, 0, mem);
                    }
                }
            }
            _ => {}
        }
        again
    }

    /// A row of letters is asked for when the line has begun: what has passed
    /// stays as it was, and the first three come before the bus is free.
    fn late_row(&mut self, now: i32, mem: &RamArray) {
        let c = now - (self.line_at - LINE_AT - LINE_CYCLES);
        if !self.display {
            self.skip = (c - EDGE_AT).clamp(0, 39) as usize;
            self.display = true;
        }
        self.fetch(mem, (c + 1 - EDGE_AT) as usize - self.skip, 3);
        self.vc_base = self.vc_base.wrapping_sub(self.skip) & 0x3FF;
        self.matrix.rotate_right(self.skip);
        self.colors.rotate_right(self.skip);
        self.look(mem);
    }

    /// Read a row of the screen, from this cell on. The first few of them are
    /// what is on the bus while the processor still has it.
    fn fetch(&mut self, mem: &RamArray, from: usize, lost: usize) {
        let m = self.at((self.registers[0x18] as usize & 0xF0) << 6);
        for i in from..40 {
            let vc = (self.vc_base + i) & 0x3FF;
            (self.matrix[i], self.colors[i]) = if i < from + lost { (0xFF, 15) } else { (mem[m + vc], self.color_ram[vc]) };
        }
    }

    /// The counters at the end of a line.
    fn end_row(&mut self) {
        if core::mem::replace(&mut self.row_done, true) {
            return;
        }
        let bad = self.is_bad(self.line - 1);
        if self.skip > 0 {
            self.matrix.rotate_left(self.skip);
            self.colors.rotate_left(self.skip);
        }
        if self.display {
            if self.rc == 7 {
                self.vc_base = (self.vc_base + 40) & 0x3FF;
                self.display = bad;
            } else {
                self.vc_base = (self.vc_base + self.skip) & 0x3FF;
            }
        }
        self.skip = 0;
        if self.display {
            self.rc = (self.rc + 1) & 7;
        }
    }

    /// Where a sprite is in the picture, as its registers have it.
    fn sprite_x(&self, n: usize) -> i32 {
        let r = &self.registers;
        let x = (r[n * 2] as i32 | (r[0x10] as i32 >> n & 1) << 8) - 16;
        if x >= 480 { x - 504 } else { x }
    }

    /// Does a sprite have anything to show on this line?
    fn has_dots(&self, mem: &RamArray, n: usize) -> bool {
        let row = self.place[n] as usize;
        let data = (self.pointer(mem, n) as usize) << 6;
        (row..row + 3).any(|i| mem[self.at(data + i)] != 0)
    }

    /// Draw a line again from where the beam is. The sequencer is `late` cells
    /// behind what goes out.
    fn patch(&mut self, cycle: Option<i32>, late: i32, mem: &RamArray) {
        let Some(c) = cycle.filter(|_| self.draw) else { return };
        let from = (c - EDGE_AT + late).max(0) as usize;
        let row = self.line - 1 - FIRST_LINE;
        if from >= ROW_BYTES || !(0..WHOLE as i32).contains(&row) {
            return;
        }
        let y = row as usize;
        let hits = (self.hit_sprites, self.hit_background, self.flags, self.irq, self.touches);
        let line = self.compose(mem, y, from);
        (self.hit_sprites, self.hit_background, self.flags, self.irq, self.touches) = hits;
        self.framebuffer[y * ROW_BYTES + from..(y + 1) * ROW_BYTES].copy_from_slice(&line[from..]);
        if let Some(mut c) = self.colours.take() {
            let mut whole = [0u8; WIDE];
            self.colour_line(mem, &mut whole);
            let from = if from == 0 { 0 } else { SIDE + from * 8 };
            c[y * WIDE + from..(y + 1) * WIDE].copy_from_slice(&whole[from..]);
            self.colours = Some(c);
        }
    }

    /// Returns true if an interrupt may have to be taken, now or at another time.
    fn write_plain(&mut self, r: usize, val: u8, now: i32) -> bool {
        if r == 0x19 {
            self.flags &= !val;
            self.raise(0);
            return true;
        }
        let before = self.compare();
        self.registers[r] = val;
        match r {
            0x11 | 0x12 => {
                if r == 0x11 && val & 0x10 != 0 && self.raster_line(now) == 0x30 {
                    self.fetching = true;
                }
                if self.compare() != before {
                    self.plan_raster(now);
                }
                true
            }
            0x1A => {
                self.raise(0);
                true
            }
            _ => false,
        }
    }

    /// The line to interrupt on has changed: at once if it is this one.
    fn plan_raster(&mut self, now: i32) {
        let (want, line) = (self.compare(), self.raster_line(now));
        let frame = now / FRAME_CYCLES * FRAME_CYCLES;
        self.raster_at = if want >= LINES {
            i32::MAX / 2
        } else if want == line {
            self.raise(IRQ_RASTER);
            frame + want * LINE_CYCLES + FRAME_CYCLES
        } else {
            frame + want * LINE_CYCLES + if want < line { FRAME_CYCLES } else { 0 }
        };
    }

    /// The raster interrupt's time has come.
    pub fn raster_event(&mut self) {
        self.raster_at += FRAME_CYCLES;
        self.raise(IRQ_RASTER);
    }

    /// A frame has passed: times start again from its end.
    pub fn rebase(&mut self) {
        if self.raster_at < i32::MAX / 4 {
            self.raster_at -= FRAME_CYCLES;
        }
        self.touches = self.touches.map(|(now, _)| (0, now));
        self.line = 0;
        self.line_at = LINE_AT;
        self.since = self.since.saturating_sub(FRAME_CYCLES).max(i32::MIN / 2);
        self.held = self.held.saturating_sub(FRAME_CYCLES).max(i32::MIN / 2);
        if self.hold.0 != NEVER {
            self.hold = (self.hold.0 - FRAME_CYCLES, self.hold.1 - FRAME_CYCLES);
        }
    }

    pub fn bg_color(&self) -> u8 { self.registers[0x21] & 0x0F }

    pub fn border_color(&self) -> u8 { self.registers[0x20] & 0x0F }

    /// Is the border more light than dark?
    pub fn border_lit(&self) -> bool { self.tones.tone(self.border_color()) >= 4 }

    pub fn set_style(&mut self, style: Style) {
        let (crisp, dark) = (self.tones.crisp, self.tones.dark);
        self.tones = Tones::new(style);
        (self.tones.crisp, self.tones.dark) = (crisp, dark);
        self.mixed.key = None;
    }

    /// For programs made for this screen: see [`Tones::crisp`].
    pub fn set_crisp(&mut self, crisp: bool) { self.tones.crisp = crisp; }

    /// See [`Tones::dark`].
    pub fn set_dark(&mut self, dark: u16) { self.tones.dark = dark; }

    /// Where an address the chip sees is in the machine's memory: the character
    /// ROM shows up at $1000-$1FFF in banks 0 and 2, everything else is RAM.
    #[inline(always)]
    fn at(&self, a: usize) -> usize {
        if a & 0x3000 == 0x1000 && self.bank & 0x4000 == 0 { CHARGEN_AT + (a & 0x0FFF) } else { self.bank | a & 0x3FFF }
    }

    /// Do one raster line.
    pub fn next_line(&mut self, mem: &RamArray) {
        self.end_row();
        self.pick();
        // The border as the line before left it.
        self.side = !self.open || self.side && self.border;
        self.open = false;
        self.row_done = false;
        self.picked = false;
        let start = self.line_at - LINE_AT;
        let line = self.line;
        self.line += 1;
        self.line_at += LINE_CYCLES;
        let r11 = self.registers[0x11];
        if line == 0 {
            self.vc_base = 0;
        }
        if line == 0x30 {
            self.fetching = r11 & 0x10 != 0;
        }
        let (top, bottom) = if r11 & 8 != 0 { (51, 251) } else { (55, 247) };
        if line == bottom {
            self.border = true;
        } else if line == top && r11 & 0x10 != 0 {
            self.border = false;
        }

        if self.is_bad(line) {
            // A bad line: the chip reads a row of the screen. If it was asked for
            // too late, the first cells are lost, and the row isn't a new one.
            let late = self.since - start;
            if !(LINE_AT - 1..=LINE_CYCLES).contains(&late) {
                self.rc = 0;
            }
            self.display = true;
            let lost = if (FETCH..LINE_CYCLES).contains(&late) { late + 1 - FETCH } else { 0 };
            self.fetch(mem, 0, lost as usize);
            if self.draw {
                self.look(mem);
            }
        }
        if self.active != 0 {
            for n in 0..8 {
                self.sx[n] = self.sprite_x(n);
            }
        }

        let row = line - FIRST_LINE;
        let row = (0..WHOLE as i32).contains(&row).then_some(row as usize);
        if self.draw {
            if let Some(y) = row {
                self.draw_line(mem, y);
            }
        } else if self.active != 0 {
            self.collide(mem);
        }
        if self.draw && row.is_none() && self.active != 0 {
            self.collide(mem);
        }

        self.advanced = false;
        self.last = self.last_rows();
        self.plan_hold(start + LINE_AT);
    }

    /// Before a row of cells is drawn: which have lettering that a grey would
    /// break up? In a bitmap, those with marks one line high. In text, characters
    /// darker than the paper that are mostly ink: letters cut out of a bar.
    fn look(&mut self, mem: &RamArray) {
        let (r11, r16, r18) = (self.registers[0x11], self.registers[0x16], self.registers[0x18] as usize);
        self.plain = [false; 40];
        if r11 & 0x40 != 0 || r11 & 0x20 != 0 && r16 & 0x10 != 0 {
            return;
        }
        let glyph = |a: usize| -> u64 { u64::from_be_bytes(mem[a..a + 8].try_into().unwrap()) };
        if r11 & 0x20 != 0 {
            let mut last = (0u64, false);
            for i in 0..40 {
                let g = glyph(self.at((r18 & 8) << 10 | ((self.vc_base + i) & 0x3FF) << 3));
                if g != last.0 {
                    last = (g, thin(g) || thin(!g));
                }
                self.plain[i] = last.1;
            }
        } else {
            let set = self.at((r18 & 0x0E) << 10);
            let paper = LUMA[self.registers[0x21] as usize & 15];
            for i in 0..40 {
                let c = self.colors[i] as usize & 15;
                if c == 0 || (c < 8 || r16 & 0x10 == 0) && LUMA[c] < paper {
                    let g = glyph(set + ((self.matrix[i] as usize) << 3));
                    self.plain[i] = g.count_ones() > 32 || g as u8 == 0xFF || g >> 56 == 0xFF;
                }
            }
        }
    }

    /// Bytes 1 to 40 of `out`: which pixels count as in front, for sprites.
    fn foreground(&self, mem: &RamArray, out: &mut [u8; ROW_BYTES]) {
        if self.border {
            return;
        }
        let (r11, r16) = (self.registers[0x11], self.registers[0x16]);
        let (ecm, bmm, mcm) = (r11 & 0x40 != 0, r11 & 0x20 != 0, r16 & 0x10 != 0);
        let shift = r16 as u32 & 7;
        if !self.display {
            let g = mem[self.at(if ecm { 0x39FF } else { 0x3FFF })];
            let mut before = 0u32;
            for o in &mut out[1..41] {
                before = before << 8 | g as u32;
                *o = (before >> shift) as u8;
            }
            return;
        }
        let base = (self.registers[0x18] as usize & 0x0E) << 10;
        let mut before = 0u32;
        for i in 0..40 {
            let g = if bmm {
                let a = base & 0x2000 | ((self.vc_base + i) & 0x3FF) << 3 | self.rc;
                mem[self.at(if ecm { a & 0x39FF } else { a })]
            } else {
                let c = self.matrix[i] as usize & if ecm { 0x3F } else { 0xFF };
                mem[self.at(base | c << 3 | self.rc)]
            };
            let g = if mcm && (bmm || self.colors[i] & 8 != 0) { pairs(g).0 } else { g };
            before = before << 8 | g as u32;
            out[i + 1] = (before >> shift) as u8;
        }
    }

    fn draw_line(&mut self, mem: &RamArray, y: usize) {
        let line = self.compose(mem, y, 0);
        if !((MORE + BORDER_ROWS..MORE + BORDER_ROWS + 200).contains(&y) || self.border && self.side) {
            self.opened = self.opened.wrapping_add(1);
        }
        let o = y * ROW_BYTES;
        self.framebuffer[o..o + ROW_BYTES].copy_from_slice(&line);
        if let Some(mut c) = self.colours.take() {
            self.colour_line(mem, (&mut c[y * WIDE..(y + 1) * WIDE]).try_into().unwrap());
            self.colours = Some(c);
        }
    }

    /// A line of the picture as it would be if the registers were like this all
    /// along. It has to be right only from byte `from` on.
    fn compose(&mut self, mem: &RamArray, y: usize, from: usize) -> [u8; ROW_BYTES] {
        let pat = *self.tones.row(y);
        // A border in the colour of the paper isn't meant to be seen.
        let same = (self.registers[0x20] ^ self.registers[0x21]) & 15 == 0 && self.registers[0x11] & 0x20 == 0;
        let edge = pat[if same { self.tones.paper(self.border_color()) } else { self.tones.tone(self.border_color()) } as usize];
        let mut line = [edge; ROW_BYTES];
        if self.border && self.side && !self.open {
            if self.active != 0 {
                self.collide(mem);
            }
            return line;
        }
        if self.border || !self.side || self.open {
            // Where the border is missing there is nothing but paper.
            self.mix();
            line = [pat[self.mixed.papers[0] as usize]; ROW_BYTES];
        }
        let mut fg = [0u8; ROW_BYTES];
        if !self.border {
            let shift = self.registers[0x16] as u32 & 7;
            if shift == 0 {
                self.window(mem, &pat, (&mut line[1..41]).try_into().unwrap());
            } else {
                // Patterns turned so that they are in place again after scrolling.
                let turned = pat.map(|p| p.rotate_left(shift));
                let mut cells = [0u8; 40];
                let mut c = self.window(mem, &turned, &mut cells) as u32;
                for (o, &cell) in line[1..41].iter_mut().zip(&cells) {
                    c = c << 8 | cell as u32;
                    *o = (c >> shift) as u8;
                }
            }
            if self.active != 0 {
                self.foreground(mem, &mut fg);
            }
        }
        if self.active != 0 {
            self.sprites(mem, &mut fg, Some((&mut line, &pat)), from);
        }
        let narrow = self.registers[0x16] & 8 == 0;
        if self.side {
            line[0] = edge;
            if self.border {
                line[..41].fill(edge); // it only opens at the right
            } else if narrow {
                // 38 columns: 7 pixels more on the left, 9 on the right.
                line[1] = edge & 0xFE | line[1] & 0x01;
            }
        }
        if !self.open {
            line[41] = edge;
            if narrow {
                line[39] = edge & 0x01 | line[39] & 0xFE;
                line[40] = edge;
            }
        }
        line
    }

    /// The cells of a line, those before a late row included.
    fn window(&mut self, mem: &RamArray, pat: &[u8; 9], out: &mut [u8; 40]) -> u8 {
        let gap = self.cells(mem, pat, out);
        if self.skip > 0 {
            let mut idle = [0u8; 40];
            self.display = false;
            self.cells(mem, pat, &mut idle);
            self.display = true;
            out[..self.skip].copy_from_slice(&idle[..self.skip]);
        }
        gap
    }

    /// Keep the picture in colour too, from the next frame on.
    pub fn keep_colours(&mut self) {
        if self.colours.is_none() {
            self.colours = Some(vec![0; WIDE * WHOLE].into_boxed_slice());
        }
    }

    /// The picture in colour as it would be if nothing changed from here on.
    pub fn still(&self, mem: &RamArray) -> Box<[u8]> {
        let mut v = self.clone();
        v.keep_colours();
        v.draw = true;
        // The rest of this frame, and one whole.
        for line in v.line..LINES * 2 {
            if line == LINES {
                v.rebase();
            }
            v.next_line(mem);
        }
        v.colours.unwrap_or_default()
    }

    /// The number of the shape a sprite shows.
    pub fn pointer(&self, mem: &RamArray, n: usize) -> u8 { mem[self.at((self.registers[0x18] as usize & 0xF0) << 6 | 0x3F8) + (n & 7)] }

    /// The 63 bytes of that shape.
    pub fn shape(&self, mem: &RamArray, n: usize) -> [u8; 63] {
        let data = (self.pointer(mem, n) as usize) << 6;
        core::array::from_fn(|i| mem[self.at(data + i)])
    }

    pub fn mode_name(&self) -> &'static str {
        let (r11, r16) = (self.registers[0x11], self.registers[0x16]);
        match (r11 & 0x40 != 0, r11 & 0x20 != 0, r16 & 0x10 != 0) {
            (false, false, false) => "text",
            (false, false, true) => "multicolor text",
            (false, true, false) => "bitmap",
            (false, true, true) => "multicolor bitmap",
            (true, false, false) => "extended color text",
            _ => "none",
        }
    }

    /// One line in colour, a pixel at a time: slow and plain. For looking on
    /// from outside; the Precursor's own screen never needs it.
    fn colour_line(&self, mem: &RamArray, out: &mut [u8; WIDE]) {
        let r = &self.registers;
        let c = |n: usize| r[n] & 15;
        out.fill(c(0x20));
        if self.border && self.side && !self.open {
            return;
        }
        out.fill(c(0x21));
        let (ecm, bmm, mcm) = (r[0x11] & 0x40 != 0, r[0x11] & 0x20 != 0, r[0x16] & 0x10 != 0);
        let shift = r[0x16] as usize & 7;
        let base = (r[0x18] as usize & 0x0E) << 10;
        // The colour, and whether it is in front, of each pixel of the window.
        let mut front = [false; WIDE];
        for x in 0..if self.border { 0 } else { 320 } {
            let o = x + 8 + SIDE;
            out[o] = if ecm && (bmm || mcm) { 0 } else { c(0x21) };
            let Some(x) = x.checked_sub(shift) else { continue };
            let (i, bit) = (x / 8, 7 - x % 8);
            let vc = (self.vc_base + i) & 0x3FF;
            let display = self.display && i >= self.skip;
            let (m, own) = if display { (self.matrix[i], self.colors[i] & 15) } else { (0, 0) };
            let a = match (display, bmm) {
                (false, _) => 0x3FFF,
                (_, true) => base & 0x2000 | vc << 3 | self.rc,
                _ => base | (m as usize & if ecm { 0x3F } else { 0xFF }) << 3 | self.rc,
            };
            let g = mem[self.at(if ecm { a & 0x39FF } else { a })];
            let two = mcm && (bmm || own & 8 != 0);
            let pair = g >> (bit & 6) & 3;
            let one = g >> bit & 1;
            front[o] = if two { pair > 1 } else { one != 0 };
            out[o] = match (ecm, bmm, two) {
                (true, ..) if bmm || mcm => 0,
                (true, ..) => if one != 0 { own } else { c(0x21 + (m as usize >> 6)) },
                (_, true, true) => [c(0x21), m >> 4, m & 15, own][pair as usize],
                (_, true, _) => if one != 0 { m >> 4 } else { m & 15 },
                (_, _, true) => [c(0x21), c(0x22), c(0x23), own & 7][pair as usize],
                _ => if one != 0 { if mcm { own & 7 } else { own } } else { c(0x21) },
            };
        }
        let mut taken = [false; WIDE];
        for n in 0..8 {
            if self.active >> n & 1 == 0 {
                continue;
            }
            let data = (self.pointer(mem, n) as usize) << 6 | self.place[n] as usize;
            let bits = (0..3).fold(0u32, |v, i| v << 8 | mem[self.at(data + i)] as u32);
            let x = self.sx[n] + SIDE as i32;
            let (multi, wide, under) = (r[0x1C] >> n & 1 != 0, r[0x1D] >> n & 1, r[0x1B] >> n & 1 != 0);
            for i in 0..24i32 << wide {
                let bit = 23 - (i >> wide) as u32;
                let v = if multi { bits >> (bit & !1) & 3 } else { (bits >> bit & 1) * 2 };
                let Some(o) = usize::try_from(x + i).ok().filter(|&o| o < WIDE && v != 0) else { continue };
                if core::mem::replace(&mut taken[o], true) || under && front[o] {
                    continue;
                }
                out[o] = [0, c(0x25), c(0x27 + n), c(0x26)][v as usize];
            }
        }
        let (left, right) = if r[0x16] & 8 != 0 { (SIDE + 8, SIDE + 328) } else { (SIDE + 15, SIDE + 319) };
        if self.side {
            out[..if self.border { right } else { left }].fill(c(0x20));
        }
        if !self.open {
            out[right..].fill(c(0x20));
        }
    }

    /// Work out the tones for the colours in $D021 to $D024 again if they have changed.
    fn mix(&mut self) {
        let r = &self.registers;
        let key = [r[0x21] & 15, r[0x22] & 15, r[0x23] & 15, r[0x24] & 15];
        if self.mixed.key == Some(key) {
            return;
        }
        let t = &self.tones;
        let bg = key[0];
        let shared = t.four([bg, key[1], key[2], bg]);
        self.mixed = Mixed {
            key: Some(key),
            papers: key.map(|c| t.paper(c)),
            ink: core::array::from_fn(|i| core::array::from_fn(|c| t.ink(c as u8, key[i]))),
            shared: [shared[1], shared[2]],
            own: core::array::from_fn(|c| t.four([bg, key[1], key[2], c as u8])[3]),
        };
    }

    /// The 40 cells of a line before scrolling. Returns the pattern for the
    /// gap that scrolling opens on the left.
    fn cells(&mut self, mem: &RamArray, pat: &[u8; 9], out: &mut [u8; 40]) -> u8 {
        self.mix();
        let r = &self.registers;
        let mixed = &self.mixed;
        let p = |t: u8| pat[t as usize];
        let (ecm, bmm, mcm) = (r[0x11] & 0x40 != 0, r[0x11] & 0x20 != 0, r[0x16] & 0x10 != 0);
        let paper = p(mixed.papers[0]);
        if ecm && (bmm || mcm) {
            out.fill(0); // an invalid mode shows black
            return 0;
        }
        if !self.display {
            let g = mem[self.at(if ecm { 0x39FF } else { 0x3FFF })];
            // As if every cell held nothing: letters, and all of a bitmap, are black.
            let g = if bmm && mcm { pairs(g).0 | pairs(g).1 } else { g };
            out.fill(if bmm && !mcm { p(self.tones.tone(0)) } else { g & p(mixed.ink[0][0]) | !g & paper });
            return paper;
        }
        let base = (r[0x18] as usize & 0x0E) << 10;
        let rc = self.rc;
        let cells = out.iter_mut().zip(self.matrix.iter().zip(&self.colors));
        if bmm {
            let base = base & 0x2000 | rc;
            let vc = self.vc_base;
            if !mcm {
                // The colours of the last cell, and what they became.
                let mut last = (u16::MAX, (0u8, 0u8));
                for (i, (o, (&m, _))) in cells.enumerate() {
                    let g = mem[self.at(base | ((vc + i) & 0x3FF) << 3)];
                    let key = m as u16 | (self.plain[i] as u16) << 8;
                    if key != last.0 {
                        let (a, b) = if self.plain[i] {
                            (self.tones.ink(m >> 4, m & 15), self.tones.paper(m & 15))
                        } else {
                            self.tones.pair(m >> 4, m & 15)
                        };
                        last = (key, (p(a), p(b)));
                    }
                    *o = g & last.1 .0 | !g & last.1 .1;
                }
                return paper;
            }
            let own: [u8; 16] = core::array::from_fn(|c| p(self.tones.tone(c as u8)));
            let p0 = own[r[0x21] as usize & 15];
            for (i, (o, (&m, &c))) in cells.enumerate() {
                let g = mem[self.at(base | ((vc + i) & 0x3FF) << 3)];
                let (h, l) = pairs(g);
                *o = h & (l & own[c as usize & 15] | !l & own[m as usize & 15]) | !h & (l & own[m as usize >> 4] | !l & p0);
            }
            return p0;
        }
        let bar = r[0x21] & 15 != 0;
        // What to turn over in the paper for each colour of letter.
        let ink: [u8; 16] = core::array::from_fn(|c| p(mixed.ink[0][c]) ^ paper);
        // A character set is 2 KB and never straddles the ROM's window.
        let set = self.at(base);
        let set: &[u8; 0x800] = mem[set..set + 0x800].try_into().unwrap();
        if ecm {
            for (o, (&m, &c)) in cells {
                let g = set[(m as usize & 0x3F) << 3 | rc];
                let which = m as usize >> 6;
                *o = g & p(mixed.ink[which][c as usize & 15]) | !g & p(mixed.papers[which]);
            }
        } else if mcm {
            let (p1, p2) = (p(mixed.shared[0]), p(mixed.shared[1]));
            let own: [u8; 8] = core::array::from_fn(|c| p(mixed.own[c]));
            for (i, (o, (&m, &c))) in cells.enumerate() {
                let g = set[(m as usize) << 3 | rc];
                if bar && self.plain[i] {
                    *o = !g;
                } else if c & 8 == 0 {
                    *o = g & ink[c as usize & 7] ^ paper;
                } else {
                    let (h, l) = pairs(g);
                    *o = h & (l & own[c as usize & 7] | !l & p2) | !h & (l & p1 | !l & paper);
                }
            }
        } else {
            for (i, (o, (&m, &c))) in cells.enumerate() {
                let g = set[(m as usize) << 3 | rc];
                *o = if bar && self.plain[i] { !g } else { g & ink[c as usize & 15] ^ paper };
            }
        }
        paper
    }

    /// Find collisions without drawing. What has been noted down already isn't looked for again.
    fn collide(&mut self, mem: &RamArray) {
        let mut fg = [0u8; ROW_BYTES];
        let all = self.touches.is_some();
        let picture = (all || self.active & !self.hit_background != 0) && !self.border && (self.display || mem[self.at(0x3FFF)] != 0 || self.registers[0x11] & 0x40 != 0);
        if picture {
            self.foreground(mem, &mut fg);
        }
        if picture || (all || self.active & !self.hit_sprites != 0) && self.active & (self.active - 1) != 0 {
            self.sprites(mem, &mut fg, None, 0);
        }
    }

    /// Put the active sprites into a line, last to first, and find collisions.
    /// `fg` says where the picture is in front. Pixels only if `into` is given.
    /// Sprites that end before byte `from` are left out.
    fn sprites(&mut self, mem: &RamArray, fg: &mut [u8; ROW_BYTES], mut into: Option<(&mut [u8; ROW_BYTES], &[u8; 9])>, from: usize) {
        let pointers = self.at((self.registers[0x18] as usize & 0xF0) << 6 | 0x3F8);
        let r = &self.registers;
        let behind = into.as_ref().map(|(l, _)| **l);
        let mut masks = [(0i32, 0u64); 8];
        let (mut hits, mut hit_bg) = (0u8, 0u8);
        for n in (0..8).rev() {
            let bit = 1u8 << n;
            if self.active & bit == 0 || self.sx[n] + 48 <= from as i32 * 8 {
                continue;
            }
            let data = (mem[pointers + n] as usize) << 6 | self.place[n] as usize;
            let b: [u8; 3] = core::array::from_fn(|i| mem[self.at(data + i)]);
            if b == [0; 3] {
                continue;
            }
            let x = self.sx[n];
            let multi = r[0x1C] & bit != 0;
            let wide = r[0x1D] & bit != 0;
            // Three bytes at the top of 64 bits, doubled if expanded.
            let place = |b: [u8; 3]| -> u64 {
                let (hi, lo) = if wide {
                    let d = b.map(|b| (DOUBLE[b as usize >> 4] as u32) << 8 | DOUBLE[b as usize & 15] as u32);
                    (d[0] << 16 | d[1], d[2] << 16)
                } else {
                    ((b[0] as u32) << 24 | (b[1] as u32) << 16 | (b[2] as u32) << 8, 0)
                };
                ((hi as u64) << 32 | lo as u64) >> (x & 7)
            };
            let (h, l) = if multi { (b.map(|b| pairs(b).0), b.map(|b| pairs(b).1)) } else { (b, [0; 3]) };
            let (h, l) = (place(h), if multi { place(l) } else { 0 });
            let all = h | l;
            let first = x >> 3;
            for (m, &(at, other)) in masks.iter().enumerate().skip(n + 1) {
                let d = (at - first) * 8;
                if other != 0 && d.abs() < 64 && (if d >= 0 { all & other >> d } else { all >> -d & other }) != 0 {
                    hits |= bit | 1 << m;
                }
            }
            masks[n] = (first, all);
            let inside = |k: i32| (0..ROW_BYTES as i32).contains(&(first + k)).then_some((first + k) as usize);
            let bytes = if wide { 7 } else { 4 };
            if (0..bytes).any(|k| inside(k).is_some_and(|i| fg[i] & (all >> (56 - 8 * k)) as u8 != 0)) {
                hit_bg |= bit;
            }
            let (Some((line, pat)), Some(behind)) = (&mut into, &behind) else { continue };
            let bg = r[0x21];
            let shade = |c: u8| repeat(pat[self.tones.sprite(c, bg) as usize]);
            let own = shade(r[0x27 + n]);
            let lit = if multi { h & !l & own | l & !h & shade(r[0x25]) | h & l & shade(r[0x26]) } else { h & own };
            let under = r[0x1B] & bit != 0;
            for k in 0..bytes {
                let Some(i) = inside(k) else { continue };
                let (m, v) = ((all >> (56 - 8 * k)) as u8, (lit >> (56 - 8 * k)) as u8);
                // A sprite behind the picture still hides the sprites after it.
                let hidden = if under { m & fg[i] } else { 0 };
                line[i] = line[i] & !m | v & m & !hidden | behind[i] & hidden;
            }
        }
        if let Some((now, _)) = &mut self.touches {
            *now |= hits | hit_bg;
        }
        if hits & !self.hit_sprites != 0 {
            let first = self.hit_sprites == 0;
            self.hit_sprites |= hits;
            if first {
                self.raise(IRQ_SPRITES);
            }
        }
        if hit_bg & !self.hit_background != 0 {
            let first = self.hit_background == 0;
            self.hit_background |= hit_bg;
            if first {
                self.raise(IRQ_BACKGROUND);
            }
        }
    }

    /// For [`crate::past`]: all of it, also in the middle of a line.
    pub(crate) fn exact(&mut self, s: &mut State) {
        s.bytes(&mut self.registers);
        s.bytes(&mut self.color_ram[..]);
        let mut n = [self.vc_base, self.rc, self.skip].map(|n| n as u16);
        n.iter_mut().for_each(|n| s.u16(n));
        [self.vc_base, self.rc, self.skip] = n.map(|n| n as usize);
        let (hold, sx) = (&mut self.hold, &mut self.sx);
        let times = [&mut self.line, &mut self.line_at, &mut self.raster_at, &mut self.since, &mut self.held, &mut hold.0, &mut hold.1];
        times.into_iter().chain(sx).for_each(|t| s.i32(t));
        s.u32(&mut self.opened);
        for b in [
            &mut self.irq, &mut self.fetching, &mut self.display, &mut self.border, &mut self.side, &mut self.open, &mut self.row_done,
            &mut self.picked, &mut self.advanced,
        ] {
            s.bool(b);
        }
        let bytes = [&mut self.flags, &mut self.last, &mut self.active, &mut self.second, &mut self.hit_sprites, &mut self.hit_background];
        bytes.into_iter().chain(&mut self.place).chain(&mut self.matrix).chain(&mut self.colors).for_each(|b| s.u8(b));
        self.plain.iter_mut().for_each(|b| s.bool(b));
        self.mark_starts();
    }

    pub(crate) fn state(&mut self, s: &mut State) {
        self.end_row();
        self.pick();
        s.bytes(&mut self.registers);
        s.bytes(&mut self.color_ram[..]);
        s.i32(&mut self.line);
        s.i32(&mut self.raster_at);
        s.u8(&mut self.flags);
        s.bool(&mut self.fetching);
        let mut v = self.vc_base as u16;
        s.u16(&mut v);
        self.vc_base = v as usize & 0x3FF;
        let mut v = self.rc as u8;
        s.u8(&mut v);
        self.rc = v as usize & 7;
        s.bool(&mut self.display);
        s.bool(&mut self.border);
        s.bytes(&mut self.matrix);
        s.bytes(&mut self.colors);
        s.u8(&mut self.active);
        s.bytes(&mut self.place);
        s.u8(&mut self.second);
        s.u8(&mut self.hit_sprites);
        s.u8(&mut self.hit_background);
        self.place.iter_mut().for_each(|p| *p = (*p).min(60));
        self.line = self.line.clamp(0, LINES);
        self.line_at = self.line * LINE_CYCLES + LINE_AT;
        self.raise(0);
        (self.row_done, self.picked, self.skip, self.side, self.open) = (true, false, 0, true, false);
        self.advanced = true;
        self.mark_starts();
        (self.since, self.held) = (i32::MIN / 2, i32::MIN / 2);
        self.sx = core::array::from_fn(|n| self.sprite_x(n));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::C64Memory;

    /// A bus with the chips, driven a line at a time.
    struct Rig {
        m: C64Memory,
        now: i32,
    }

    impl Rig {
        fn new() -> Rig {
            let mut m = C64Memory::new();
            m.vic.set_style(Style::Solid);
            m.vic.registers[0x20] = 0; // black border and paper, white letters
            m.vic.registers[0x21] = 0;
            m.vic.color_ram.fill(1);
            m.vic.registers[0x18] = 0x18; // screen $0400, characters $2000
            m.ram[0x2008..0x2010].fill(0xFF); // character 1 is solid
            Rig { m, now: 0 }
        }

        fn set(&mut self, r: u8, v: u8) { self.m.vic.write(r, v, self.now, &self.m.ram); }

        /// Up to the start of a raster line.
        fn until(&mut self, line: i32) -> i32 {
            let mut stolen = 0;
            while self.m.vic.line < line {
                self.now = self.m.vic.line_at;
                self.m.vic.next_line(&self.m.ram);
                while self.m.vic.hold.0 < self.m.vic.line_at {
                    stolen += self.m.vic.release();
                }
            }
            self.now = line * LINE_CYCLES;
            stolen
        }

        fn frame(&mut self) -> i32 {
            let s = self.until(LINES);
            self.m.vic.rebase();
            self.now = 0;
            s
        }

        fn px(&self, x: usize, y: usize) -> bool { self.m.vic.framebuffer[(y + MORE) * ROW_BYTES + x / 8] >> (7 - x % 8) & 1 != 0 }

        /// Lit pixels in a row, as ranges.
        fn runs(&self, y: usize) -> Vec<(usize, usize)> {
            let mut out: Vec<(usize, usize)> = Vec::new();
            for x in 0..WIDTH {
                if self.px(x, y) {
                    match out.last_mut() {
                        Some(r) if r.1 == x => r.1 += 1,
                        _ => out.push((x, x + 1)),
                    }
                }
            }
            out
        }

        fn sprite(&mut self, n: usize, x: u16, y: u8, data: [u8; 3]) {
            let at = 0x3000 + n * 64;
            self.m.ram[0x7F8 + n] = (at / 64) as u8;
            for i in 0..21 {
                self.m.ram[at + i * 3..at + i * 3 + 3].copy_from_slice(&data);
            }
            self.set(n as u8 * 2, x as u8);
            self.set(n as u8 * 2 + 1, y);
            let bit = 1 << n;
            let r = &mut self.m.vic.registers;
            r[0x10] = r[0x10] & !bit | if x > 255 { bit } else { 0 };
            r[0x15] |= bit;
            r[0x27 + n] = 1;
            self.m.vic.mark_starts();
        }
    }

    #[test]
    fn characters_land_in_their_cells_and_scroll() {
        let mut r = Rig::new();
        r.m.ram[0x400] = 1;
        r.m.ram[0x400 + 41] = 1;
        r.frame();
        assert_eq!(r.runs(BORDER_ROWS), [(8, 16)]);
        assert_eq!((r.runs(BORDER_ROWS - 1), r.runs(BORDER_ROWS + 7), r.runs(BORDER_ROWS + 8)), (vec![], vec![(8, 16)], vec![(16, 24)]));
        r.set(0x16, 0x08 | 5);
        r.frame();
        assert_eq!(r.runs(BORDER_ROWS), [(13, 21)]);
        // Down four lines with Y scroll 7; three up with 0.
        r.set(0x16, 0x08);
        r.set(0x11, 0x1F);
        r.frame();
        assert_eq!((r.runs(BORDER_ROWS + 3), r.runs(BORDER_ROWS + 4)), (vec![], vec![(8, 16)]));
        r.set(0x11, 0x18);
        r.frame();
        assert_eq!((r.runs(BORDER_ROWS + 4), r.runs(BORDER_ROWS + 5)), (vec![(8, 16)], vec![(16, 24)]));
    }

    #[test]
    fn narrow_modes_cover_the_edges() {
        let mut r = Rig::new();
        r.m.ram[0x400..0x7E8].fill(1);
        r.frame();
        let rows = |r: &Rig| (0..HEIGHT).filter(|&y| !r.runs(y).is_empty()).count();
        assert_eq!((r.runs(100), rows(&r)), (vec![(8, 328)], 200));
        r.set(0x16, 0);
        r.set(0x11, 0x13);
        r.frame();
        assert_eq!((r.runs(100), rows(&r)), (vec![(15, 319)], 192));
        r.set(0x11, 0x0B); // screen off
        r.frame();
        assert_eq!(rows(&r), 0);
    }

    #[test]
    fn multicolour_text_mixes_with_plain() {
        let mut r = Rig::new();
        r.m.vic.set_style(Style::Solid);
        r.m.ram[0x2010..0x2018].fill(0b00_01_10_11);
        r.m.ram[0x400] = 2;
        r.m.ram[0x401] = 2;
        r.set(0x16, 0x18);
        r.set(0x22, 1);
        r.set(0x23, 0);
        r.m.vic.color_ram[0] = 9; // multicolour, white
        r.m.vic.color_ram[1] = 1; // plain, white
        r.frame();
        assert_eq!(r.runs(BORDER_ROWS), [(10, 12), (14, 16), (19, 20), (20, 21), (22, 24)].iter().fold(Vec::new(), |mut v: Vec<(usize, usize)>, &b| {
            match v.last_mut() {
                Some(l) if l.1 == b.0 => l.1 = b.1,
                _ => v.push(b),
            }
            v
        }));
    }

    #[test]
    fn extended_colour_picks_one_of_four_papers() {
        let mut r = Rig::new();
        r.m.ram[0x400..0x404].copy_from_slice(&[0x00, 0x40, 0x80, 0xC0]);
        r.set(0x11, 0x5B);
        for (reg, c) in [(0x21, 0), (0x22, 1), (0x23, 0), (0x24, 1)] {
            r.set(reg, c);
        }
        r.frame();
        assert_eq!(r.runs(BORDER_ROWS), [(16, 24), (32, 40)]);
    }

    #[test]
    fn both_bitmap_modes() {
        let mut r = Rig::new();
        r.m.ram[0x2000..0x2008].fill(0xF0);
        r.m.ram[0x2008..0x2010].fill(0b00_01_10_11);
        r.m.ram[0x400] = 0x10; // white on black
        r.m.ram[0x401] = 0x10;
        r.set(0x11, 0x3B);
        r.frame();
        assert_eq!(r.runs(BORDER_ROWS)[0], (8, 12));
        r.set(0x16, 0x18);
        r.m.vic.color_ram[1] = 1;
        r.frame();
        // 00 paper, 01 high nibble (white), 10 low nibble (black), 11 colour RAM (white).
        assert_eq!(r.runs(BORDER_ROWS)[1..3], [(18, 20), (22, 24)]);
    }

    #[test]
    fn invalid_modes_are_black() {
        let mut r = Rig::new();
        r.m.ram[0x400..0x7E8].fill(1);
        r.set(0x21, 1);
        for (a, b) in [(0x7B, 8), (0x5B, 0x18), (0x7B, 0x18)] {
            r.set(0x11, a);
            r.set(0x16, b);
            r.frame();
            assert!(r.runs(100).is_empty());
        }
    }

    #[test]
    fn a_change_between_lines_splits_the_picture() {
        let mut r = Rig::new();
        r.m.ram[0x400..0x7E8].fill(1);
        r.until(100);
        r.set(0x16, 0x0C);
        r.set(0x20, 1);
        r.frame();
        let y = (100 - FIRST_LINE) as usize - MORE;
        assert_eq!((r.runs(y - 1), r.runs(y)), (vec![(8, 328)], vec![(0, 8), (12, 336)]));
    }

    #[test]
    fn sprites_have_the_right_place_and_size() {
        let mut r = Rig::new();
        r.sprite(0, 24, 50, [0xFF, 0xFF, 0xFF]); // the top left corner of the screen
        r.sprite(1, 320, 100, [0x80, 0, 1]);
        r.frame();
        assert_eq!(r.runs(BORDER_ROWS), [(8, 32)]);
        assert_eq!((r.runs(BORDER_ROWS - 1).len(), r.runs(BORDER_ROWS + 20).len(), r.runs(BORDER_ROWS + 21).len()), (0, 1, 0));
        assert_eq!(r.runs(BORDER_ROWS + 50), [(304, 305), (327, 328)]);
        r.set(0x1D, 3);
        r.set(0x17, 3);
        r.frame();
        assert_eq!((r.runs(BORDER_ROWS), r.runs(BORDER_ROWS + 41).len(), r.runs(BORDER_ROWS + 42).len()), (vec![(8, 56)], 1, 0));
        assert_eq!(r.runs(BORDER_ROWS + 50), [(304, 306)], "the rest is under the border");
    }

    #[test]
    fn one_sprite_can_be_shown_again_further_down() {
        let mut r = Rig::new();
        r.sprite(0, 24, 60, [0xFF, 0, 0]);
        r.until(100);
        r.set(1, 120);
        r.set(0, 124);
        r.frame();
        assert_eq!((r.runs(BORDER_ROWS + 10), r.runs(BORDER_ROWS + 70)), (vec![(8, 16)], vec![(108, 116)]));
    }

    #[test]
    fn priorities_hide_and_uncover() {
        let mut r = Rig::new();
        r.m.ram[0x400] = 1;
        r.m.vic.color_ram[0] = 0; // black on black, but still in front
        r.sprite(0, 24, 50, [0xFF, 0xFF, 0]);
        r.frame();
        assert_eq!(r.runs(BORDER_ROWS), [(8, 24)]);
        r.set(0x1B, 1);
        r.frame();
        assert_eq!(r.runs(BORDER_ROWS), [(16, 24)]);
        // Sprite 0 behind the picture still hides sprite 1 in front of it.
        r.sprite(1, 24, 50, [0xFF, 0xFF, 0xFF]);
        r.frame();
        assert_eq!(r.runs(BORDER_ROWS), [(16, 32)]);
    }

    #[test]
    fn collisions_are_latched_and_interrupt_once() {
        let mut r = Rig::new();
        r.set(0x1A, 4);
        r.sprite(2, 100, 100, [0x80, 0, 0]);
        r.sprite(5, 100, 110, [0x80, 0, 0]);
        r.sprite(6, 101, 110, [0x80, 0, 0]); // next to it
        r.until(108);
        assert!(!r.m.vic.irq);
        r.frame();
        assert!(r.m.vic.irq);
        assert_eq!((r.m.vic.read(0x19, 0) & 0x86, r.m.vic.read(0x1E, 0)), (0x84, 0b10_0100));
        r.set(0x19, 4);
        assert!(!r.m.vic.irq);
        // With the picture: only foreground counts, in multicolour not pair 01.
        assert_eq!(r.m.vic.read(0x1F, 0), 0);
        r.m.ram[0x400 + 6 * 40 + 9] = 1;
        r.m.vic.draw = false; // the same without drawing
        r.frame();
        assert_eq!(r.m.vic.read(0x1F, 0), 1 << 2);
        r.m.ram[0x2008..0x2010].fill(0x55);
        r.m.vic.color_ram.fill(9);
        r.set(0x16, 0x18);
        r.frame();
        assert_eq!(r.m.vic.read(0x1F, 0), 0);
    }

    #[test]
    fn bad_lines_and_sprites_take_cycles() {
        let mut r = Rig::new();
        assert_eq!(r.frame(), 25 * 43);
        r.sprite(0, 100, 100, [1, 0, 0]);
        assert_eq!(r.frame(), 25 * 43 + 21 * 5);
        r.sprite(1, 100, 100, [1, 0, 0]);
        assert_eq!(r.frame(), 25 * 43 + 21 * 7);
        r.set(0x15, 0);
        r.set(0x11, 0x0B);
        assert_eq!(r.frame(), 0);
    }

    #[test]
    fn raster_register_and_interrupt() {
        let mut m = C64Memory::new();
        for now in 0..FRAME_CYCLES + 10 {
            assert_eq!(m.vic.raster_line(now), now / LINE_CYCLES % LINES);
            if now % 40 == 0 && m.vic.line_at <= now {
                m.vic.next_line(&m.ram);
            }
        }
        let mut m = C64Memory::new();
        m.vic.write(0x12, 100, 0, &m.ram);
        m.vic.write(0x1A, 1, 0, &m.ram);
        assert_eq!(m.vic.raster_at, 6300);
        assert_eq!((m.vic.read(0x12, 6299), m.vic.read(0x12, 6300)), (99, 100));
        assert_eq!((m.vic.read(0x12, 300 * 63), m.vic.read(0x11, 300 * 63) & 0x80), (44, 0x80));
        m.vic.raster_event();
        assert!(m.vic.irq);
        assert_eq!(m.vic.raster_at, 6300 + FRAME_CYCLES);
        m.vic.write(0x19, 1, 6310, &m.ram);
        assert!(!m.vic.irq);
        // Asking for the line that is being shown interrupts at once.
        m.vic.write(0x12, 120, 120 * 63 + 5, &m.ram);
        assert!(m.vic.irq);
        m.vic.write(0x11, 0x9B, 0, &m.ram); // line 376: never
        assert!(m.vic.raster_at > FRAME_CYCLES * 2);
    }

    #[test]
    fn a_frame_without_drawing_leaves_the_same_state() {
        let mut seed = 99u32;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        for _ in 0..60 {
            let (mut a, mut b) = (Rig::new(), Rig::new());
            b.m.vic.draw = false;
            for i in 0..0x4000 {
                let v = rnd() as u8;
                (a.m.ram[i], b.m.ram[i]) = (v, v);
            }
            for _ in 0..40 {
                let (reg, v) = (rnd() as u8 & 0x3F, rnd() as u8);
                let line = a.m.vic.line + (rnd() % 20) as i32;
                assert_eq!(a.until(line.min(311)), b.until(line.min(311)));
                a.set(reg, v);
                b.set(reg, v);
            }
            let (x, y) = (&a.m.vic, &b.m.vic);
            assert_eq!((x.hit_sprites, x.hit_background, x.flags, x.irq), (y.hit_sprites, y.hit_background, y.flags, y.irq));
        }
    }

    /// The two ways to draw agree wherever there is nothing but black and white.
    #[test]
    fn the_picture_in_colour_is_the_same_picture() {
        let mut seed = 7u32;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        for round in 0..200 {
            let mut r = Rig::new();
            r.m.vic.keep_colours();
            for i in 0..0x4000 {
                r.m.ram[i] = rnd() as u8;
            }
            r.m.ram[0x400..0x800].iter_mut().for_each(|b| *b &= 0x11);
            r.m.vic.color_ram.iter_mut().for_each(|b| *b = rnd() as u8 & 9);
            for reg in 0..0x2F {
                let v = rnd() as u8;
                let v = match reg {
                    0x11 => v & 0x7F | 0x10,
                    0x18 => v & 0x0E | 0x10,
                    0x20..=0x2E => v & 1,
                    0x12 | 0x19 | 0x1A => 0,
                    _ => v,
                };
                r.set(reg, v);
            }
            if r.m.vic.registers[0x16] & 0x10 != 0 {
                r.m.vic.color_ram.iter_mut().for_each(|b| *b |= 8); // white would be 9 there
            }
            r.frame();
            r.frame();
            let c = r.m.vic.colours.clone().unwrap();
            for y in 0..HEIGHT {
                for x in 0..WIDTH {
                    let v = c[(y + MORE) * WIDE + SIDE + x];
                    if v < 2 {
                        assert_eq!(r.px(x, y), v == 1, "round {round}, {x} {y}, {:02X?}", r.m.vic.registers);
                    }
                }
            }
            assert!(c[..] == r.m.vic.still(&r.m.ram)[..]);
        }
    }

    #[test]
    fn letters_cut_out_of_a_dark_bar_can_be_read() {
        // Black on dark red, mostly ink: the holes are lit, a full cell is dark.
        let mut m = crate::machine::Machine::new();
        m.bus.vic.registers[0x20] = 0;
        m.bus.vic.registers[0x21] = 2;
        m.bus.ram[0x0400] = 0xA0; // reversed space
        m.bus.ram[0x0401] = 0x81; // reversed A
        m.bus.vic.color_ram[..2].fill(0);
        m.cpu.halted = true;
        m.frame();
        let at = |x: usize| (0..8).map(|r| m.framebuffer()[(BORDER_ROWS + r) * ROW_BYTES + 1 + x].count_ones()).sum::<u32>();
        assert_eq!(at(0), 0);
        assert!((12..32).contains(&at(1)), "{}", at(1));
    }

    #[test]
    fn thin_marks_are_found() {
        assert!(thin(0x007E_0000_0000_0000) && thin(0x3C66_607E_0000_0000));
        assert!(!thin(0x00FF_FF00_0000_0000) && !thin(0) && !thin(u64::MAX) && !thin(0x1818_1818_1818_1818));
    }
}
