//! Looking inside: the lines of a picture, the sprites, the whole memory, the
//! voices and a BASIC program, each drawn on a sheet as wide as the screen.
//! Every page has something marked that the arrows move, says in words what it
//! is, and can stop the machine when something happens to it.

use crate::inside;
use crate::machine::Machine;
use crate::memory::CHARGEN_AT;
use crate::paint::Painter;
use crate::sid;
use crate::vic::{LINES, LINE_CYCLES, ROW_BYTES, WIDTH};
use crate::watch::{Trace, What};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Code,
    Beam,
    Sprites,
    Memory,
    Sound,
    Basic,
    Stops,
}

impl Page {
    pub const ALL: [Page; 7] = [Page::Code, Page::Beam, Page::Sprites, Page::Memory, Page::Sound, Page::Basic, Page::Stops];

    pub fn name(self) -> &'static str { ["code", "beam", "sprites", "memory", "sound", "BASIC", "stops"][self as usize] }

    pub fn next(self) -> Page { Self::ALL[(self as usize + 1) % Self::ALL.len()] }

    /// Is it drawn on a sheet? The others go with the C64's own picture.
    pub fn is_sheet(self) -> bool { !matches!(self, Page::Code | Page::Stops) }
}

/// Rows of a sheet: one for each line of the C64's picture.
pub const ROWS: usize = LINES as usize;
pub(crate) const W: usize = WIDTH;

/// Black on white, in the form of the C64's own picture: a set bit is light.
pub struct Sheet {
    pub bits: Vec<u8>,
}

impl Default for Sheet {
    fn default() -> Self { Self::new() }
}

impl Sheet {
    pub fn new() -> Self { Sheet { bits: vec![0xFF; ROWS * ROW_BYTES] } }

    pub fn wipe(&mut self) { self.bits.fill(0xFF); }

    pub fn dark(&self, x: usize, y: usize) -> bool { self.bits[y * ROW_BYTES + x / 8] << (x % 8) & 0x80 == 0 }

    pub fn dot(&mut self, x: usize, y: usize) {
        if x < W && y < ROWS {
            self.bits[y * ROW_BYTES + x / 8] &= !(0x80 >> (x % 8));
        }
    }

    pub fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, dark: bool) {
        for y in y..(y + h).min(ROWS) {
            for x in x..(x + w).min(W) {
                let b = &mut self.bits[y * ROW_BYTES + x / 8];
                if dark { *b &= !(0x80 >> (x % 8)) } else { *b |= 0x80 >> (x % 8) }
            }
        }
    }

    pub fn frame(&mut self, x: usize, y: usize, w: usize, h: usize, dark: bool) {
        self.fill(x, y, w, 1, dark);
        self.fill(x, y + h - 1, w, 1, dark);
        self.fill(x, y, 1, h, dark);
        self.fill(x + w - 1, y, 1, h, dark);
    }

    /// Letters from the machine's own font, eight dots wide.
    fn text(&mut self, m: &Machine, x: usize, y: usize, text: &str, turned: bool) {
        for (i, c) in text.bytes().enumerate() {
            let code = match c {
                b'a'..=b'z' => c - 96,
                b'@'..=b'_' => c - 64,
                b' '..=b'?' => c,
                _ => 46,
            };
            self.sign(m, x + i * 8, y, code, turned);
        }
    }

    /// One of the 256 signs, by its number on the screen.
    fn sign(&mut self, m: &Machine, x: usize, y: usize, code: u8, turned: bool) {
        if x + 8 > W || y + 8 > ROWS {
            return;
        }
        for r in 0..8 {
            let b = m.bus.ram[CHARGEN_AT + code as usize * 8 + r];
            let b = if turned { b } else { !b };
            for c in 0..8 {
                self.fill(x + c, y + r, 1, 1, b << c & 0x80 == 0);
            }
        }
    }
}

pub(crate) const COLOURS: [&str; 16] = [
    "black", "white", "red", "cyan", "purple", "green", "blue", "yellow", "orange", "brown", "light red", "dark gray", "gray", "light green",
    "light blue", "light gray",
];

/// What the picture chip's registers do, in a word or two.
fn register(addr: u16) -> &'static str {
    match addr {
        0xD000..=0xD3FF => match addr & 0x3F {
            r @ 0..=15 => if r % 2 == 0 { "sprite's x" } else { "sprite's y" },
            0x10 => "sprites' x, 9th bit",
            0x11 => "scroll down, mode",
            0x12 => "line to interrupt on",
            0x15 => "sprites on",
            0x16 => "scroll right, mode",
            0x17 => "sprites twice as tall",
            0x18 => "where screen and signs are",
            0x19 => "interrupt seen",
            0x1A => "interrupts wanted",
            0x1B => "sprites behind", // lint-allow(esc-key): a register, not a key
            0x1C => "sprites in four colors",
            0x1D => "sprites twice as wide",
            0x20 => "border",
            0x21 => "paper",
            0x22..=0x24 => "another paper",
            0x25 | 0x26 => "sprites' shared color",
            0x27..=0x2E => "sprite's color",
            _ => "picture chip",
        },
        0xD400..=0xD7FF => match addr & 31 {
            0x15..=0x17 => "filter",
            0x18 => "volume",
            r @ 0..=20 => ["pitch", "pitch", "pulse width", "pulse width", "shape and gate", "attack, decay", "sustain, release"][r as usize % 7],
            _ => "sound chip",
        },
        0xD800..=0xDBFF => "a color",
        0xDC00..=0xDCFF => "keys, joysticks, clock 1",
        _ => "bank, clock 2",
    }
}

/// A byte stays marked as changed for this many looks.
const FRESH: u8 = 3;

/// Which page, and what is marked on each.
#[derive(Default)]
pub struct Look {
    pub page: Page,
    /// The instruction marked in the listing; none is the next one.
    pub code: Option<u16>,
    line: u16,
    sprite: u8,
    voice: u8,
    byte: u16,
    /// The line of BASIC that is marked; none is the next one.
    basic: Option<u16>,
    pub stop: usize,
    /// All memory at the last look, and for each byte how long ago it changed.
    was: Vec<u8>,
    fresh: Vec<u8>,
}

fn shift(at: u16, by: i32, most: i32) -> u16 { (at as i32 + by).rem_euclid(most) as u16 }

impl Look {
    pub fn new() -> Self { Look { line: 100, byte: 0x0400, ..Self::default() } }

    /// Turn to a page. The copies of the memory aren't needed any more.
    pub fn turn(&mut self, to: Page) {
        self.page = to;
        self.was = Vec::new();
        self.fresh = Vec::new();
    }

    /// The machine has run: the listings follow it again.
    pub fn ran(&mut self) { (self.code, self.basic) = (None, None); }

    /// The arrows: one to the side, or one down.
    pub fn go(&mut self, m: &Machine, dx: i32, dy: i32) {
        match self.page {
            Page::Code => {
                let at = self.code.unwrap_or(m.cpu.pc);
                self.code = Some(if dy > 0 { at.wrapping_add(inside::instruction(at, |a| m.peek(a)).1) } else if dy < 0 { before(m, at) } else { at });
            }
            Page::Beam if dx != 0 => {
                // To the next line on which something was written.
                let t = m.trace_of(self.line as i32);
                let lines = t.iter().flat_map(|t| &t.writes).map(|w| (w.at / LINE_CYCLES) as u16);
                let to = if dx > 0 { lines.filter(|&l| l > self.line).min() } else { lines.filter(|&l| l < self.line).max() };
                self.line = to.unwrap_or(self.line);
            }
            Page::Beam => self.line = shift(self.line, dy, LINES),
            Page::Sprites => self.sprite = shift(self.sprite as u16, dx + 4 * dy, 8) as u8,
            Page::Sound => self.voice = shift(self.voice as u16, dx + dy, 3) as u8,
            Page::Memory => self.byte = shift(self.byte, dx + 256 * dy, 0x1_0000),
            Page::Basic => {
                let lines = m.basic_lines();
                let here = self.basic.or(m.basic_line().map(|l| l.0));
                let i = lines.iter().position(|l| Some(l.0) == here).unwrap_or(0) as i32 + dy;
                self.basic = lines.get(i.clamp(0, (lines.len() as i32 - 1).max(0)) as usize).map(|l| l.0);
            }
            Page::Stops => self.stop = shift(self.stop as u16, dy, m.stops().len().max(1) as i32) as usize,
        }
    }

    /// Straight to an address.
    pub fn go_to(&mut self, addr: u16) { self.byte = addr; }

    /// The voice marked on the sound page.
    pub fn voice(&self) -> u8 { self.voice }

    /// What `b` stops at on this page.
    pub fn what(&self, m: &Machine) -> Option<What> {
        Some(match self.page {
            Page::Code => What::At(self.code.unwrap_or(m.cpu.pc)),
            Page::Beam => What::Line(self.line),
            Page::Sprites => What::Sprite(self.sprite),
            Page::Sound => What::Voice(self.voice),
            Page::Memory => What::Byte(self.byte),
            Page::Basic => What::Basic(self.basic.or(m.basic_line().map(|l| l.0))?),
            Page::Stops => return None,
        })
    }

    /// And `t`, where there is a second thing to stop at.
    pub fn other(&self) -> Option<What> {
        match self.page {
            Page::Beam => Some(What::Interrupt),
            Page::Sprites => Some(What::Touch(self.sprite)),
            _ => None,
        }
    }

    // ---- words ---------------------------------------------------------------

    /// What is marked: a title and a few short lines. `mute` has a bit for each voice.
    pub fn words(&self, m: &Machine, mute: u8) -> Vec<String> {
        let v = &m.bus.vic;
        let r = &v.registers;
        match self.page {
            Page::Beam => {
                let from = self.line as i32 * LINE_CYCLES;
                let on = |at: i32| (from..from + LINE_CYCLES).contains(&at);
                let Some(t) = m.trace_of(self.line as i32) else {
                    return vec![format!("Line {}", self.line), "Nothing was seen yet. n runs one picture.".into()];
                };
                let waits: i32 = t.waits.iter().map(|&(a, b)| (b.min(from + LINE_CYCLES) - a.max(from)).max(0)).sum();
                let mut w = vec![format!("Line {}: {}", self.line, match waits {
                    0 => "no waiting".into(),
                    n => format!("it waits for {n} of 63 cycles"),
                })];
                w.extend(t.interrupts.iter().filter(|&&i| on(i)).map(|i| format!("Cycle {}: interrupt", i - from)));
                let writes: Vec<_> = t.writes.iter().filter(|w| on(w.at)).collect();
                w.extend(writes.iter().take(4).map(|w| {
                    format!("Cycle {}: ${:04X} = {:02X}, {} (by ${:04X})", w.at - from, w.addr, w.val, register(w.addr), w.by)
                }));
                if writes.len() > 4 {
                    w.push(format!("and {} more", writes.len() - 4));
                } else if w.len() == 1 {
                    w.push("Nothing was written. Left and right find a line with writes.".into());
                }
                w
            }
            Page::Sprites => {
                let n = self.sprite as usize;
                let bit = |reg: usize| r[reg] >> n & 1 != 0;
                let p = v.pointer(&m.bus.ram, n);
                let mut how = vec![COLOURS[r[0x27 + n] as usize & 15]];
                let marks = [(0x1C, "four colors"), (0x1D, "twice as wide"), (0x17, "twice as tall"), (0x1B, "behind the picture")];
                how.extend(marks.iter().filter(|(reg, _)| bit(*reg)).map(|x| x.1));
                let shape = v.bank | (p as usize) << 6;
                vec![
                    format!("Sprite {n}: {}", if bit(0x15) { "on" } else { "off" }),
                    format!("x {}, y {}: ${:04X} and ${:04X}", r[n * 2] as u16 | (bit(0x10) as u16) << 8, r[n * 2 + 1], 0xD000 + n * 2, 0xD001 + n * 2),
                    format!("Shape {p}, 63 bytes at ${shape:04X}"),
                    how.join(", "),
                    if v.touching() >> n & 1 != 0 { "It has touched something".into() } else { "It has touched nothing".into() },
                ]
            }
            Page::Sound => {
                let n = self.voice as usize;
                let l = m.bus.sid.look(n);
                let title = match (l.level, l.shape) {
                    (0..=3, _) => "silent now".into(),
                    (_, "noise") => "noise".into(),
                    (_, "pulse") => format!("pulse, {}% of the time up", l.width as u32 * 100 / 4095),
                    (_, s) => s.to_string(),
                };
                let [a, d, s, r] = [l.adsr >> 12, l.adsr >> 8 & 15, l.adsr >> 4 & 15, l.adsr & 15];
                let filter = m.bus.sid.regs[0x18];
                vec![
                    format!("Voice {}: {title}", n + 1),
                    format!("{:.0} Hz {}, note {}", l.hz, inside::note(l.hz), if l.on { "held" } else { "let go" }),
                    format!("Attack {a}, decay {d}, sustain {s}, release {r}"),
                    format!("{}, volume {} of 15", if l.filtered { format!("Filter: {}", sid::filter_name(filter)) } else { "Not filtered".into() }, filter & 15),
                    if mute >> n & 1 != 0 { "You silenced it. x lets it play".into() } else { "x silences it".into() },
                ]
            }
            Page::Memory => {
                let at = self.byte;
                let b = m.glimpse(at);
                let row = |k: i32| {
                    let from = (at & !7).wrapping_add((8 * k) as u16);
                    let b: Vec<_> = (0..8).map(|i| format!("{:02X}", m.glimpse(from.wrapping_add(i)))).collect();
                    format!("{from:04X}  {}", b.join(" "))
                };
                vec![format!("${at:04X} holds {b:02X}, {b}"), region(m, at), row(-1), row(0), row(1), row(2)]
            }
            Page::Basic => {
                let next = m.basic_line();
                let mut w = vec![match next {
                    Some((n, true)) => format!("Line {n} comes next"),
                    Some((n, _)) => format!("In line {n}"),
                    None if m.basic_lines().is_empty() => "There is no BASIC program".into(),
                    None => "The program isn't running".into(),
                }];
                w.push(if next.is_some() { "Below: its variables, and the screen at the cursor." } else { "Start it with RUN, then come back here." }.into());
                w
            }
            Page::Code | Page::Stops => vec![],
        }
    }

    // ---- the sheet -------------------------------------------------------------

    /// Draw the page. `held`: the machine stands still, so show where the beam is.
    pub fn draw(&mut self, m: &Machine, held: bool, sheet: &mut Sheet) {
        sheet.wipe();
        match self.page {
            Page::Beam => self.draw_beam(m, held, sheet),
            Page::Sprites => self.draw_sprites(m, sheet),
            Page::Memory => self.draw_memory(m, sheet),
            Page::Sound => self.draw_sound(m, sheet),
            Page::Basic => self.draw_basic(m, sheet),
            Page::Code | Page::Stops => {}
        }
    }

    /// Line by line, four dots a cycle: what the program wrote (black), when it
    /// had to wait (grey). On the right the same lines of the picture.
    fn draw_beam(&self, m: &Machine, held: bool, sheet: &mut Sheet) {
        const TO: usize = 4 * LINE_CYCLES as usize;
        const X: usize = W - 80;
        let beam = (m.cpu.clock / LINE_CYCLES).clamp(0, LINES - 1);
        let traces = [(&m.eye.now, 0..beam + 1), (&m.eye.last, beam + 1..LINES)];
        let all = [(&m.eye.last, 0..LINES)];
        for (t, lines) in if held && !m.eye.now.writes.is_empty() { &traces[..] } else { &all[..] } {
            let cycle = |at: i32| Some((at / LINE_CYCLES, at % LINE_CYCLES)).filter(|(l, _)| lines.contains(l));
            for &(from, to) in &t.waits {
                for (l, c) in (from.max(0)..to).filter_map(cycle) {
                    for x in (0..4).filter(|x| (*x + l) % 2 == 0) {
                        sheet.dot((c * 4 + x) as usize, l as usize);
                    }
                }
            }
            for w in &t.writes {
                if let Some((l, c)) = cycle(w.at) {
                    // Sound and clocks are thinner.
                    sheet.fill(c as usize * 4, l as usize, if w.addr < 0xD400 { 4 } else { 2 }, 1, true);
                }
            }
            for &i in &t.interrupts {
                if let Some((l, c)) = cycle(i) {
                    sheet.fill(c as usize * 4 + 1, l as usize, 2, 4, true);
                }
            }
        }
        let picture = m.whole();
        for y in 0..picture.len() / ROW_BYTES {
            for x in 0..80 {
                let b = picture[y * ROW_BYTES + 1 + x / 2] >> if x % 2 == 0 { 4 } else { 0 } & 15;
                if b.count_ones() <= [[0, 2], [3, 1]][y & 1][x & 1] {
                    sheet.dot(X + x, y + 15);
                }
            }
        }
        sheet.fill(TO, 0, 1, ROWS, true);
        // The marked line, and the beam.
        let arrow = |sheet: &mut Sheet, y: i32, solid: bool| {
            for d in -5i32..=5 {
                let far = (6 - d.abs()) as usize;
                let y = y + d;
                if (0..LINES).contains(&y) {
                    if solid { sheet.fill(X - 2 - far, y as usize, far, 1, true) } else { sheet.fill(X - 2 - far, y as usize, 1, 1, true) }
                }
            }
        };
        arrow(sheet, self.line as i32, true);
        for x in (0..TO).step_by(8) {
            sheet.dot(x, self.line as usize);
        }
        if held {
            for x in (0..TO).step_by(3) {
                sheet.dot(x, beam as usize);
            }
            arrow(sheet, beam, false);
        }
    }

    fn draw_sprites(&self, m: &Machine, sheet: &mut Sheet) {
        let r = &m.bus.vic.registers;
        for n in 0..8 {
            let (x, y) = (n % 4 * 84, n / 4 * 80);
            shape(m, n, 3, x + 6, y + 6, sheet);
            if n == self.sprite as usize {
                sheet.frame(x, y, 84, 76, true);
                sheet.frame(x + 1, y + 1, 82, 74, true);
            }
            if r[0x15] >> n & 1 != 0 {
                sheet.fill(x + 6, y + 71, 72, 2, true);
            }
        }
        // The picture at half its size, and where they are in it.
        const Y: usize = 170;
        let picture = m.whole();
        let light = |x: usize, y: usize| picture[y * ROW_BYTES + x / 8] << (x % 8) & 0x80 != 0;
        for y in 0..picture.len() / ROW_BYTES / 2 {
            for x in 0..W / 2 {
                let lit = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().filter(|(a, b)| light(2 * x + a, 2 * y + b)).count();
                if lit <= [[0, 2], [3, 1]][y & 1][x & 1] {
                    sheet.dot(x, Y + y);
                }
            }
        }
        for n in (0..8).filter(|n| r[0x15] >> n & 1 != 0) {
            let bit = |reg: usize| (r[reg] >> n & 1) as i32;
            let (x, y) = ((r[n * 2] as i32 | bit(0x10) << 8) - 16, r[n * 2 + 1] as i32 - 14);
            let (w, h) = (24 << bit(0x1D), 21 << bit(0x17));
            let (x0, x1) = ((x / 2).clamp(0, 167) as usize, ((x + w) / 2).clamp(1, 168) as usize);
            let (y0, y1) = ((y / 2).clamp(0, 135) as usize, ((y + h) / 2).clamp(1, 136) as usize);
            if x1 > x0 + 2 && y1 > y0 + 2 {
                sheet.frame(x0, Y + y0, x1 - x0, y1 - y0, true);
                if n == self.sprite as usize {
                    sheet.frame(x0 + 1, Y + y0 + 1, x1 - x0 - 2, y1 - y0 - 2, false);
                }
            }
        }
        sheet.frame(0, Y, 168, 136, true);
        shape(m, self.sprite as usize, 6, 180, Y + 4, sheet);
        sheet.frame(178, Y + 2, 148, 130, true);
    }

    /// Every byte of memory is a dot: 256 to a line. Those that changed in the
    /// last second are large. Below, the bytes from the marked one on as signs.
    fn draw_memory(&mut self, m: &Machine, sheet: &mut Sheet) {
        const Y: usize = 8;
        let first = self.was.is_empty();
        if first && (self.was.try_reserve_exact(0x1_0000).is_err() || self.fresh.try_reserve_exact(0x1_0000).is_err()) {
            sheet.text(m, 8, 100, "too little memory for this page", false);
            return;
        }
        if first {
            self.was.extend((0..=0xFFFF).map(|a| m.glimpse(a)));
            self.fresh.resize(0x1_0000, 0);
        }
        for a in 0..0x1_0000usize {
            let v = m.glimpse(a as u16);
            let (x, y) = (a % 256, Y + a / 256);
            if v != core::mem::replace(&mut self.was[a], v) {
                self.fresh[a] = FRESH;
            }
            if self.fresh[a] > 0 {
                self.fresh[a] -= 1;
                sheet.fill(x.saturating_sub(1), y.saturating_sub(1), 3, 3, true);
            } else if v != 0 && (x + y) % 2 == 0 {
                sheet.dot(x, y);
            }
        }
        sheet.fill(256, Y, 1, 256, true);
        for k in 0..16 {
            sheet.fill(257, Y + k * 16, 3, 1, true);
            sheet.text(m, 262, Y + k * 16, &format!("{k:X}000"), false);
        }
        // A cross-hair, because a byte is smaller than a pen.
        let (x, y) = (self.byte as usize % 256, Y + self.byte as usize / 256);
        for (dx, dy, w, h) in [(-12, 0, 9, 1), (4, 0, 9, 1), (0, -12, 1, 9), (0, 4, 1, 9)] {
            let (x, y) = (x as i32 + dx, y as i32 + dy);
            if x >= 1 && y >= 1 && x + w < 256 {
                sheet.fill(x as usize - 1, y as usize - 1, w as usize + 2, h as usize + 2, false);
                sheet.fill(x as usize, y as usize, w as usize, h as usize, true);
            }
        }
        for i in 0..160u16 {
            let code = m.glimpse(self.byte.wrapping_add(i));
            sheet.sign(m, 8 + i as usize % 40 * 8, 272 + i as usize / 40 * 9, code, false);
        }
    }

    fn draw_sound(&self, m: &Machine, sheet: &mut Sheet) {
        const HIGH: usize = 100;
        for n in 0..3 {
            let v = m.bus.sid.look(n);
            let y = n * (HIGH + 4);
            let mid = y + 34;
            sheet.text(m, 6, y + 6, &(n + 1).to_string(), false);
            // Two turns of its shape, as high as it is loud.
            sheet.fill(24, mid, 224, 1, true);
            let level = v.level as i32 * 28 / 255;
            let mut old = mid;
            for x in 0..224usize {
                let at = (x % 112) as i32 * 4095 / 111;
                let h = match v.shape {
                    "triangle" => (if at < 2048 { at - 1024 } else { 3071 - at }) * level / 1024,
                    "saw" => (at - 2048) * level / 2048,
                    "pulse" => if at < v.width as i32 { level } else { -level },
                    "noise" | "mixed" => (((x / 5 * 0x9E37) ^ (x / 5 * (x / 5) * 0x1D5)) as i32 >> 5 & 31) * level / 16 - level,
                    _ => 0,
                };
                let to = (mid as i32 - h) as usize;
                if level > 0 {
                    let (a, b) = if x == 0 { (to, to) } else { (old.min(to), old.max(to)) };
                    sheet.fill(24 + x, a, 1, b - a + 2, true);
                }
                old = to;
            }
            // How it swells and fades, as its four numbers say.
            let [a, d, s, r] = [v.adsr >> 12, v.adsr >> 8 & 15, v.adsr >> 4 & 15, v.adsr & 15].map(|x| x as usize);
            let (low, top) = (y + HIGH - 8, 24);
            let turns = [(24, 0), (28 + a * 3, top), (32 + a * 3 + d * 3, top * s / 15), (92 + a * 3 + d * 3, top * s / 15), (96 + (a + d + r) * 3, 0)];
            for w in turns.windows(2) {
                let ((x0, h0), (x1, h1)) = (w[0], w[1]);
                for x in x0..=x1 {
                    let h = h0 as i32 + (h1 as i32 - h0 as i32) * (x - x0) as i32 / (x1 - x0).max(1) as i32;
                    sheet.fill(x, low - h as usize, 1, 2, true);
                }
            }
            // How loud it is now.
            for k in 0..16 {
                let high = y + HIGH - 10 - k * 5;
                sheet.fill(276, high, 40, if (k as u32) < (v.level as u32).div_ceil(16) { 4 } else { 1 }, true);
            }
            if n == self.voice as usize {
                sheet.frame(0, y, W, HIGH, true);
                sheet.frame(1, y + 1, W - 2, HIGH - 2, true);
            }
        }
    }

    /// The program around the marked line. Under it on the left the variables, and
    /// on the right what the C64's screen shows around the cursor.
    fn draw_basic(&self, m: &Machine, sheet: &mut Sheet) {
        const ACROSS: usize = W / 8;
        const DOWN: usize = 18;
        let lines = m.basic_lines();
        let next = m.basic_line().map(|l| l.0);
        let mark = self.basic.or(next);
        let at = lines.iter().position(|l| Some(l.0) == mark).unwrap_or(0);
        // As many before it as leave room for those after it.
        let high = |i: usize| (lines[i].1.len() + 3).div_ceil(ACROSS - 1).clamp(1, 4);
        let (mut from, mut room) = (at, DOWN / 2);
        while from > 0 && high(from - 1) <= room {
            from -= 1;
            room -= high(from);
        }
        let mut y = 0;
        for (i, (n, text)) in lines.iter().enumerate().skip(from) {
            if y + high(i) > DOWN {
                break;
            }
            let sign = if Some(*n) == next { ">" } else if m.stops().contains(&What::Basic(*n)) { "*" } else { " " };
            sheet.text(m, 0, y * 9 + 2, sign, false);
            let chars: Vec<char> = text.chars().collect();
            for (k, part) in chars.chunks(ACROSS - 1).take(high(i)).enumerate() {
                let part: String = part.iter().collect();
                let part = if i == at { format!("{part:41}") } else { part };
                sheet.text(m, 8, (y + k) * 9 + 2, &part, i == at);
            }
            y += high(i);
        }
        let top = DOWN * 9 + 4;
        sheet.fill(0, top, W, 1, true);
        let vars = m.basic_values();
        let rows = (ROWS - top - 6) / 9;
        for (i, (name, value)) in vars.iter().take(rows).enumerate() {
            let mut t = format!("{name}={value}");
            if t.chars().count() > 20 {
                t = t.chars().take(19).chain(['+']).collect();
            }
            sheet.text(m, 2, top + 5 + i * 9, &t, false);
        }
        if vars.is_empty() {
            sheet.text(m, 2, top + 5, "no variables yet", false);
        }
        sheet.fill(X - 3, top, 1, ROWS - top, true);
        const X: usize = 168;
        let picture = m.whole();
        // Rows of letters begin on line 51; the first line of the picture is 15.
        let row = (m.bus.ram[0xD6] as usize).min(24);
        let from = 36 + (row + 2).saturating_sub((ROWS - top) / 8) * 8;
        for y in top + 1..ROWS {
            let o = (from + y - top - 1) * ROW_BYTES + 1;
            if o + 21 <= picture.len() {
                sheet.bits[y * ROW_BYTES + X / 8..][..21].copy_from_slice(&picture[o..o + 21]);
            }
        }
    }
}

/// The instruction before an address, as far as that can be known: one from
/// which the instructions run up to it.
fn before(m: &Machine, at: u16) -> u16 {
    for back in (1..=12u16).rev() {
        let mut a = at.wrapping_sub(back);
        let mut last = a;
        while (at.wrapping_sub(a) as i16) > 0 {
            last = a;
            a = a.wrapping_add(inside::instruction(a, |a| m.peek(a)).1);
        }
        if a == at {
            return last;
        }
    }
    at.wrapping_sub(1)
}

/// A sprite's shape, each dot `by` times as large. Its shared colours are lighter.
fn shape(m: &Machine, n: usize, by: usize, x: usize, y: usize, sheet: &mut Sheet) {
    let s = m.bus.vic.shape(&m.bus.ram, n);
    let multi = m.bus.vic.registers[0x1C] >> n & 1 != 0;
    for (r, row) in s.chunks(3).enumerate() {
        for c in 0..24 {
            let b = row[c / 8];
            let v = if multi { b >> (6 - ((c % 8) & 6)) & 3 } else { (b >> (7 - c % 8) & 1) * 2 };
            for (dx, dy) in (0..by * by).map(|k| (k % by, k / by)) {
                let (px, py) = (x + c * by + dx, y + r * by + dy);
                if match v {
                    0 => false,
                    1 => (px + py) % 2 == 0,
                    2 => true,
                    _ => px % 2 == 0 && py % 2 == 0,
                } {
                    sheet.dot(px, py);
                }
            }
        }
    }
}

/// What lives at an address, as the machine is set up now.
fn region(m: &Machine, at: u16) -> String {
    let (v, a) = (&m.bus.vic, at as usize);
    let screen = v.bank | (v.registers[0x18] as usize & 0xF0) << 6;
    if (screen..screen + 1000).contains(&a) {
        return format!("Screen: row {}, column {}", (a - screen) / 40, (a - screen) % 40);
    }
    if (screen + 1016..screen + 1024).contains(&a) {
        return format!("The shape of sprite {}", a - screen - 1016);
    }
    if !m.bus.is_ram(at) {
        return match at {
            0xD800..=0xDBE7 => format!("Color: row {}, column {}", (a - 0xD800) / 40, (a - 0xD800) % 40),
            0xD000..=0xDFFF => format!("A chip: {}", register(at)),
            0xA000..=0xBFFF => "BASIC, read only".into(),
            _ => "KERNAL, read only".into(),
        };
    }
    if let Some(n) = (0..8).find(|&n| v.registers[0x15] >> n & 1 != 0 && a.wrapping_sub(v.bank | (v.pointer(&m.bus.ram, n) as usize) << 6) < 63) {
        return format!("Sprite {n}'s shape");
    }
    let word = |a: usize| m.bus.ram[a] as usize | (m.bus.ram[a + 1] as usize) << 8;
    let basic = !m.basic_lines().is_empty();
    match a {
        0..=0xFF => "Page zero, the quickest memory".into(),
        0x100..=0x1FF => "The stack".into(),
        0x200..=0x3FF => "For BASIC and KERNAL".into(),
        _ if basic && (word(0x2B)..word(0x2D)).contains(&a) => "The BASIC program".into(),
        _ if basic && (word(0x2D)..word(0x31)).contains(&a) => "BASIC's variables".into(),
        _ => "Memory".into(),
    }
}

impl Machine {
    /// What was seen on this line: in the picture that is being drawn, or, if
    /// the beam hasn't got there, in the one before.
    pub fn trace_of(&self, line: i32) -> Option<&Trace> {
        let t = if line <= self.cpu.clock / LINE_CYCLES && !self.eye.now.writes.is_empty() { &self.eye.now } else { &self.eye.last };
        (!t.writes.is_empty() || !t.waits.is_empty()).then_some(t)
    }

    /// The BASIC program in memory: line numbers, and the lines as text.
    pub fn basic_lines(&self) -> Vec<(u16, String)> {
        let word = |a: usize| u16::from_le_bytes([self.bus.ram[a], self.bus.ram[a + 1]]) as usize;
        let mut out = Vec::new();
        let mut at = word(0x2B);
        while at > 0xFF && at < 0xFF00 && out.len() < 2000 {
            let next = word(at);
            if next <= at + 4 || next > at + 300 {
                break;
            }
            let body: Vec<u8> = self.bus.ram[at + 4..next].iter().copied().take_while(|&b| b != 0).collect();
            let text: String = crate::basic::words::spell(&body).iter().map(|&c| if (32..96).contains(&c) { c as char } else { '.' }).collect();
            out.push((word(at + 2) as u16, format!("{} {text}", word(at + 2))));
            at = next;
        }
        out
    }
}

/// A painter whose glass has room for a sheet.
pub fn painter() -> Painter { Painter::with(ROWS) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::programs;

    fn started(id: &str, frames: u32) -> Machine {
        let b = &programs::BUILTINS[programs::find(id).unwrap()];
        let mut m = Machine::new();
        m.launch_prg(&b.file()).ok().unwrap();
        m.bus.sid.watched = true;
        m.trace(true);
        for _ in 0..frames {
            m.run_frame(true);
        }
        m
    }

    fn page(m: &Machine, l: &mut Look, p: Page) -> Sheet {
        let mut s = Sheet::new();
        l.turn(p);
        l.draw(m, true, &mut s);
        s
    }

    #[test]
    fn a_write_is_where_it_happened() {
        let m = started("edges", 60);
        let s = page(&m, &mut Look::new(), Page::Beam);
        for w in &m.eye.last.writes {
            let (l, c) = ((w.at / LINE_CYCLES) as usize, (w.at % LINE_CYCLES) as usize);
            assert!(l >= ROWS || s.dark(c * 4, l));
        }
        // The border opens in the same cycle of each of its lines, and the words say so.
        let mut l = Look { page: Page::Beam, line: 120, ..Look::new() };
        let t = l.words(&m, 0).join("\n");
        assert!(t.contains("$D016") && t.contains("it waits for 17 of 63"), "{t}");
        l.go(&m, 1, 0);
        assert_eq!(l.line, 121);
    }

    #[test]
    fn changed_bytes_stand_out_for_a_while() {
        let mut m = started("maze", 30);
        let mut l = Look::new();
        l.turn(Page::Memory);
        let mut s = Sheet::new();
        l.draw(&m, true, &mut s);
        m.bus.ram[0xC080] = 0;
        l.draw(&m, true, &mut s);
        s.wipe();
        m.bus.ram[0xC080] = 1;
        l.draw(&m, true, &mut s);
        assert!((0..9).all(|k| s.dark(0x7F + k % 3, 8 + 0xBF + k / 3)));
        (0..4).for_each(|_| { s.wipe(); l.draw(&m, true, &mut s); });
        assert!((0..9).any(|k| !s.dark(0x7F + k % 3, 8 + 0xBF + k / 3)));
    }

    #[test]
    fn basic_shows_its_lines_and_what_the_variables_hold() {
        let mut m = Machine::new();
        let p = "10 A=1.5:N$=\"HELLO\"\n20 B%=-7:DIM F(3,20)\n30 PRINT N$;A\n40 GOTO 30";
        m.launch_prg(&crate::basic::words::program(p)).ok().unwrap();
        for _ in 0..5 {
            m.next_basic_line(50);
        }
        assert_eq!(m.basic_lines().iter().map(|l| l.1.as_str()).collect::<Vec<_>>().join("\n"), p);
        let v: Vec<String> = m.basic_values().iter().map(|(a, b)| format!("{a}={b}")).collect();
        assert_eq!(v, ["A=1.5", "N$=\"HELLO\"", "B%=-7", "F(3,20)=84 NUMBERS"]);
        let mut l = Look::new();
        l.turn(Page::Basic);
        l.go(&m, 0, -9);
        assert_eq!(l.what(&m), Some(What::Basic(10)));
        l.go(&m, 0, 1);
        assert_eq!(l.what(&m), Some(What::Basic(20)));
        l.go(&m, 0, 99);
        assert_eq!(l.what(&m), Some(What::Basic(40)));
    }

    #[test]
    fn the_listing_goes_up_as_it_goes_down() {
        let m = started("swarm", 20);
        let mut l = Look { code: Some(0x0900), ..Look::new() };
        let mut seen = vec![0x0900];
        (0..20).for_each(|_| { l.go(&m, 0, 1); seen.push(l.code.unwrap()); });
        // Going back finds the same ones, except perhaps the very first.
        for want in seen.iter().rev().skip(1).take(15) {
            l.go(&m, 0, -1);
            assert_eq!(l.code, Some(*want));
        }
    }

    // Any page, at any time, with anything in memory.
    #[test]
    fn no_page_trips_over_anything() {
        let mut m = started("swarm", 10);
        let mut x = 7u32;
        for round in 0..6 {
            for a in 2..0x1_0000 {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                m.bus.ram[a] = (x >> 24) as u8;
            }
            for r in 0..0x2F {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                m.bus.vic.registers[r] = (x >> 24) as u8;
                m.bus.sid.regs[r % 25] = (x >> 16) as u8;
            }
            m.cpu.pc = (x >> 8) as u16;
            let mut l = Look::new();
            for p in Page::ALL {
                page(&m, &mut l, p);
                for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0), (0, -1), (0, -1)] {
                    l.go(&m, dx, dy);
                    l.draw(&m, round % 2 == 0, &mut Sheet::new());
                    let w = l.words(&m, 1);
                    assert!(w.iter().all(|t| t.len() < 70), "{w:?}");
                    if let Some(w) = l.what(&m) {
                        w.text();
                    }
                }
            }
        }
    }
}
