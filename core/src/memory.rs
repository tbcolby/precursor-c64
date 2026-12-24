//! The C64 system bus: 64 KB RAM, BASIC/KERNAL/character ROM, I/O, and the
//! $0000/$0001 processor port that switches between them. Large arrays are heap
//! allocated: the Xous main thread has a 32 KiB stack.
//!
//! RAM and ROMs are one array, and a table says what to add to an address in
//! each 4 KB page to find what the CPU sees there, so a read is one lookup.

use crate::cia::{Cia, NEVER};
use crate::cpu::MemAccess;
use crate::sid::Sid;
use crate::state::State;
use crate::vic::{Vic, FRAME_CYCLES, LONGEST};

pub const BASIC_LEN: usize = 8192;
pub const KERNAL_LEN: usize = 8192;
pub const CHARGEN_LEN: usize = 4096;

/// Where the ROMs are in the array, after the 64 KB of RAM.
pub const BASIC_AT: usize = 0x1_0000;
pub const KERNAL_AT: usize = 0x1_2000;
pub const CHARGEN_AT: usize = 0x1_4000;
/// Three bytes to put an instruction together when it isn't in one piece.
const SCRATCH: usize = 0x1_5000;
pub type RamArray = [u8; SCRATCH + 4];

/// In the page table: chips, not memory.
const IO: u32 = u32::MAX;

/// Joystick lines, active high here.
pub mod joy {
    pub const UP: u8 = 1;
    pub const DOWN: u8 = 2;
    pub const LEFT: u8 = 4;
    pub const RIGHT: u8 = 8;
    pub const FIRE: u8 = 16;
}

/// What a program has looked at, to guess which joystick port it uses.
#[derive(Clone, Copy, Default, Debug)]
pub struct Watch {
    /// Reads of port A ($DC00): only joystick 2 can be on it.
    pub port2: u32,
    /// Reads of port B ($DC01) with no keyboard column selected: joystick 1.
    pub port1: u32,
}

/// A write to one of the chips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wrote {
    pub at: i32,
    pub addr: u16,
    pub val: u8,
    /// The instruction that did it, once that is known.
    pub by: u16,
}

pub struct C64Memory {
    /// The first 64 KB are RAM (bytes 0 and 1 show the processor port).
    pub ram: Box<RamArray>,
    map: [u32; 16],
    /// The page of the chips, or 16 if they are switched out.
    io_page: u32,
    ddr: u8,
    port: u8,
    pub vic: Box<Vic>,
    pub cia1: Cia,
    pub cia2: Cia,
    pub sid: Sid,
    /// Keyboard matrix: 8 columns, each byte has 8 row bits, 0 = pressed.
    pub keys: [u8; 8],
    /// Joysticks in ports 1 and 2, see [`joy`].
    pub joystick: [u8; 2],
    /// RESTORE is down.
    pub restore: bool,
    nmi_line: bool,
    /// The non-maskable interrupt line has gone down since it was last taken.
    pub nmi: bool,
    limit: i32,
    /// When a chip next has something to do.
    due: i32,
    /// Since when the interrupt line is down.
    pub irq_from: i32,
    pub watch: Watch,
    /// Writes to the chips, for somebody who looks on.
    pub trace: Option<Vec<Wrote>>,
}

impl Default for C64Memory {
    fn default() -> Self { Self::new() }
}

impl C64Memory {
    pub fn new() -> Self {
        let ram: Box<[u8]> = vec![0; SCRATCH + 4].into_boxed_slice();
        let mut mem = C64Memory {
            ram: ram.try_into().unwrap(),
            map: [0; 16],
            io_page: 16,
            ddr: 0,
            port: 0,
            vic: Box::new(Vic::new()),
            cia1: Cia::new(),
            cia2: Cia::new(),
            sid: Sid::new(),
            keys: [0xFF; 8],
            joystick: [0; 2],
            restore: false,
            nmi_line: false,
            nmi: false,
            limit: 0,
            due: 0,
            irq_from: i32::MIN / 2,
            watch: Watch::default(),
            trace: None,
        };
        mem.reset();
        mem
    }

    /// What the reset line does; RAM keeps its contents.
    pub fn reset(&mut self) {
        let touches = self.vic.touches;
        let (draw, style, colours, waits) = (self.vic.draw, self.vic.tones.style, self.vic.colours.take(), self.vic.waits.take());
        *self.vic = Vic::new();
        self.vic.colours = colours;
        self.vic.waits = waits;
        self.vic.touches = touches;
        self.vic.draw = draw;
        self.vic.set_style(style);
        self.cia1 = Cia::new();
        self.cia2 = Cia::new();
        self.sid.reset();
        self.keys = [0xFF; 8];
        self.joystick = [0; 2];
        self.restore = false;
        self.nmi_line = false;
        self.nmi = false;
        self.set_port(0x2F, 0x37);
        self.plan();
    }

    pub fn load_basic_rom(&mut self, data: &[u8]) { self.load(BASIC_AT, BASIC_LEN, data); }

    pub fn load_kernal_rom(&mut self, data: &[u8]) { self.load(KERNAL_AT, KERNAL_LEN, data); }

    pub fn load_chargen_rom(&mut self, data: &[u8]) { self.load(CHARGEN_AT, CHARGEN_LEN, data); }

    fn load(&mut self, at: usize, len: usize, data: &[u8]) {
        let len = data.len().min(len);
        self.ram[at..at + len].copy_from_slice(&data[..len]);
    }

    /// Set the processor port: output bits come from the latch. Of the
    /// inputs, the three bank bits and the cassette button read high.
    fn set_port(&mut self, ddr: u8, port: u8) {
        (self.ddr, self.port) = (ddr, port);
        self.ram[0] = ddr;
        self.ram[1] = port & ddr | !ddr & 0x17;
        let (loram, hiram, charen) = (self.ram[1] & 1 != 0, self.ram[1] & 2 != 0, self.ram[1] & 4 != 0);
        self.map = [0; 16];
        self.io_page = 16;
        if loram && hiram {
            self.map[0xA..0xC].fill((BASIC_AT - 0xA000) as u32);
        }
        if hiram {
            self.map[0xE..].fill((KERNAL_AT - 0xE000) as u32);
        }
        if loram || hiram {
            self.map[0xD] = if charen { IO } else { (CHARGEN_AT - 0xD000) as u32 };
            if charen {
                self.io_page = 0xD;
            }
        }
    }

    /// Does the CPU see BASIC or the KERNAL (or their stand-ins) here?
    pub fn is_rom(&self, addr: u16) -> bool { addr >> 12 != 0xD && self.map[addr as usize >> 12] != 0 }

    /// Does the CPU see plain memory here?
    pub fn is_ram(&self, addr: u16) -> bool { self.map[addr as usize >> 12] == 0 }

    /// A byte as the CPU would see it, without disturbing the chips.
    pub fn peek(&self, addr: u16) -> u8 {
        match self.map[addr as usize >> 12] {
            IO if addr & 0xFC00 == 0xD800 => self.vic.color_ram[addr as usize & 0x3FF],
            IO if addr < 0xD400 => self.vic.registers[addr as usize & 0x3F],
            IO => 0xFF,
            o => self.ram[addr as usize + o as usize],
        }
    }

    /// Port A of CIA 1 selects keyboard columns and joystick 2 pulls on it.
    fn cia1_port_a(&self) -> u8 {
        let (mut a, b) = (self.cia1.out_a() & !self.joystick[1], self.cia1.out_b() & !self.joystick[0]);
        if b != 0xFF {
            // Scanning the other way round: rows driven low show in the columns.
            for (col, rows) in self.keys.iter().enumerate() {
                if !rows & !b != 0 {
                    a &= !(1 << col);
                }
            }
        }
        a
    }

    fn cia1_port_b(&self) -> u8 {
        let (a, mut b) = (self.cia1.out_a() & !self.joystick[1], self.cia1.out_b() & !self.joystick[0]);
        if self.keys != [0xFF; 8] {
            for (col, rows) in self.keys.iter().enumerate() {
                if a & 1 << col == 0 {
                    b &= rows;
                }
            }
        }
        b
    }

    fn cia2_port_a(&self) -> u8 {
        // Nothing is on the serial bus: its lines read back what we drive, inverted.
        let out = self.cia2.out_a();
        out & 0x3F | (!out & 0x30) << 2
    }

    #[inline(never)]
    fn io_read(&mut self, addr: u16, now: i32) -> u8 {
        let reg = addr as u8;
        match addr >> 8 & 15 {
            0..=3 => {
                self.vic.catch_up(now, &self.ram);
                self.vic.read(reg, now)
            }
            4..=7 => self.sid.read(reg, now),
            8..=11 => self.vic.color_ram[addr as usize & 0x3FF] | 0xF0,
            12 => match reg & 15 {
                0 => {
                    self.watch.port2 += 1;
                    self.cia1_port_a()
                }
                1 => {
                    if self.cia1.pins() {
                        self.cia1.sync(now);
                    }
                    if self.cia1.out_a() == 0xFF {
                        self.watch.port1 += 1;
                    }
                    self.cia1_port_b()
                }
                _ => self.cia1.read(reg, now),
            },
            13 => match reg & 15 {
                0 => self.cia2_port_a(),
                r => {
                    let v = self.cia2.read(r, now);
                    if r == 13 {
                        self.nmi_edge();
                    }
                    v
                }
            },
            _ => 0xFF, // nothing in the expansion port
        }
    }

    /// Returns true if interrupts may have changed.
    #[inline(never)]
    fn io_write(&mut self, addr: u16, val: u8, now: i32) -> bool {
        let reg = addr as u8;
        if let Some(t) = self.trace.as_mut().filter(|_| addr & 0xFC00 != 0xD800) {
            t.push(Wrote { at: now, addr, val, by: 0 });
        }
        let irq = self.irq_line();
        match addr >> 8 & 15 {
            0..=3 => {
                if !self.vic.write(reg, val, now, &self.ram) {
                    return false;
                }
            }
            4..=7 => {
                self.sid.write(reg, val, now);
                return false;
            }
            8..=11 => {
                self.vic.color_ram[addr as usize & 0x3FF] = val & 15;
                return false;
            }
            12 if reg & 15 < 4 => {
                self.cia1.write_port(reg & 15, val);
                return false;
            }
            12 => self.cia1.write(reg, val, now),
            13 => {
                self.cia2.write(reg, val, now);
                self.vic.bank = (!self.cia2.out_a() as usize & 3) << 14;
                self.nmi_edge();
            }
            _ => return false,
        }
        let was = irq;
        self.plan();
        if !was {
            self.irq_from = now;
        }
        if self.nmi || self.irq_line() {
            self.limit = i32::MIN; // let the machine have a look
        }
        true
    }

    /// Call when RESTORE or CIA 2's line may have changed.
    pub fn nmi_edge(&mut self) {
        let line = self.restore || self.cia2.irq;
        if line && !self.nmi_line {
            self.nmi = true;
        }
        self.nmi_line = line;
    }

    /// Work out how long the CPU may run without a look at the chips.
    pub fn plan(&mut self) {
        self.due = self.vic.line_at.min(self.vic.raster_at).min(self.cia1.next).min(self.cia2.next);
        self.limit = self.due.min(self.vic.hold.0 - LONGEST);
    }

    /// Do everything that is due. Moves `clock` on by the cycles the VIC takes.
    pub fn events(&mut self, clock: &mut i32) {
        loop {
            let irq = self.irq_line();
            if self.vic.raster_at <= *clock {
                self.irq_from = if irq { self.irq_from } else { self.vic.raster_at };
                self.vic.raster_event();
            }
            // In the order that they come: the processor can be far ahead.
            if self.vic.hold.0 <= (*clock).min(self.vic.line_at) {
                *clock += self.vic.release();
            }
            if self.vic.line_at <= *clock {
                let irq = self.irq_line();
                let at = self.vic.line_at;
                self.vic.next_line(&self.ram);
                self.irq_from = if !irq && self.irq_line() { at } else { self.irq_from };
            }
            if self.cia1.next <= *clock {
                self.irq_from = if self.irq_line() { self.irq_from } else { self.cia1.next };
                self.cia1.sync(*clock);
            }
            if self.cia2.next <= *clock {
                self.cia2.sync(*clock);
                self.nmi_edge();
            }
            self.plan();
            if self.due() > *clock {
                return;
            }
        }
    }

    /// A frame has passed: all times start again from its end.
    pub fn rebase(&mut self, now: i32) {
        self.cia1.sync(now);
        self.cia2.sync(now);
        self.sid.sync(now);
        self.nmi_edge();
        self.vic.rebase();
        self.cia1.rebase(FRAME_CYCLES);
        self.cia2.rebase(FRAME_CYCLES);
        self.sid.last -= FRAME_CYCLES;
        self.irq_from = self.irq_from.saturating_sub(FRAME_CYCLES).max(i32::MIN / 2);
        self.plan();
        debug_assert!(self.limit < NEVER);
    }

    /// When [`C64Memory::events`] is needed next.
    pub fn due(&self) -> i32 { self.due.min(self.vic.hold.0) }

    /// For [`crate::past`]: all of it.
    pub(crate) fn exact(&mut self, s: &mut State) {
        let (mut ddr, mut port) = (self.ddr, self.port);
        s.u8(&mut ddr);
        s.u8(&mut port);
        s.bytes(&mut self.ram[..0x1_0000]);
        self.set_port(ddr, port);
        self.vic.exact(s);
        self.cia1.exact(s);
        self.cia2.exact(s);
        self.sid.exact(s);
        for b in [&mut self.nmi_line, &mut self.nmi, &mut self.restore] {
            s.bool(b);
        }
        s.i32(&mut self.irq_from);
        self.vic.bank = (!self.cia2.out_a() as usize & 3) << 14;
        self.plan();
    }

    pub(crate) fn state(&mut self, s: &mut State) {
        let (mut ddr, mut port) = (self.ddr, self.port);
        s.u8(&mut ddr);
        s.u8(&mut port);
        s.bytes(&mut self.ram[..0x1_0000]);
        self.set_port(ddr, port);
        self.vic.state(s);
        self.cia1.state(s);
        self.cia2.state(s);
        self.sid.state(s);
        s.bool(&mut self.nmi_line);
        s.bool(&mut self.nmi);
        self.vic.bank = (!self.cia2.out_a() as usize & 3) << 14;
        self.keys = [0xFF; 8];
        self.joystick = [0; 2];
        self.restore = false;
        self.plan();
    }
}

impl MemAccess for C64Memory {
    #[inline(always)]
    fn read(&mut self, addr: u16, now: i32) -> u8 {
        let o = self.map[addr as usize >> 12];
        if o == IO { self.io_read(addr, now) } else { self.byte(addr as usize + o as usize) }
    }

    #[inline(always)]
    fn write(&mut self, addr: u16, val: u8, now: i32) -> bool {
        if addr as u32 >> 12 == self.io_page {
            return self.io_write(addr, val, now);
        }
        // Everything else, ROM areas included, writes the RAM.
        if addr < 2 {
            self.set_low(addr, val);
        } else {
            self.ram[addr as usize] = val;
        }
        false
    }

    fn write_back(&mut self, addr: u16, old: u8, now: i32) {
        if addr as u32 >> 12 == self.io_page {
            self.io_write(addr, old, now);
        }
    }

    #[inline(always)]
    fn code(&mut self, pc: u16) -> usize {
        let o = self.map[pc as usize >> 12];
        if pc & 0xFFF > 0xFFD || o == IO {
            for i in 0..3 {
                self.ram[SCRATCH + i] = self.peek(pc.wrapping_add(i as u16));
            }
            return SCRATCH;
        }
        pc as usize + o as usize
    }

    #[inline(always)]
    fn byte(&self, at: usize) -> u8 {
        debug_assert!(at < self.ram.len());
        // SAFETY: `at` is an address (below $10000) plus the map's offset for its
        // page, or up to two past what `code` gave. Offsets lead to the end of the
        // ROMs at most ($FFFF + KERNAL, $DFFF + characters), `code` never gives
        // the last two bytes of a page, and SCRATCH has room for three.
        unsafe { *self.ram.get_unchecked(at) }
    }

    #[inline(always)]
    fn low(&mut self, addr: u16) -> u8 { self.ram[addr as usize] }

    #[inline(always)]
    fn set_low(&mut self, addr: u16, val: u8) {
        if addr < 2 {
            if addr == 0 {
                self.set_port(val, self.port);
            } else {
                self.set_port(self.ddr, val);
            }
        } else {
            self.ram[addr as usize] = val;
        }
    }

    fn limit(&self) -> i32 { self.limit }

    fn irq_line(&self) -> bool { self.cia1.irq | self.vic.irq }

    fn still_until(&mut self, from: u16, to: u16, since: i32, now: i32) -> i32 {
        // A straight run of plain loads, compares and stores up to the branch.
        // Loads must be of something that stays as it is, and stores must not
        // be to anything it loads: then each round stores the same again.
        let mut until = i32::MAX;
        let (mut loads, mut stores) = ([0u16; 4], [0u16; 4]);
        let (mut nl, mut ns) = (0, 0);
        let mut pc = from;
        if to <= from || !(3..=20).contains(&(to - from)) {
            return now;
        }
        while pc != to - 2 {
            if pc > to - 2 {
                return now;
            }
            let op = self.peek(pc);
            let (lo, hi) = (self.peek(pc + 1), self.peek(pc.wrapping_add(2)));
            let (addr, len) = match op {
                // # AND CMP CPX CPY EOR LDA LDX LDY ORA; transfers and flags; NOP
                0x29 | 0xC9 | 0xE0 | 0xC0 | 0x49 | 0xA9 | 0xA2 | 0xA0 | 0x09 => (None, 2),
                0xAA | 0xA8 | 0x8A | 0x98 | 0x18 | 0x38 | 0xEA => (None, 1),
                0x25 | 0xC5 | 0xE4 | 0xC4 | 0x45 | 0xA5 | 0xA6 | 0xA4 | 0x05 | 0x24 | 0x85 | 0x86 | 0x84 => (Some(lo as u16), 2),
                0x2D | 0xCD | 0xEC | 0xCC | 0x4D | 0xAD | 0xAE | 0xAC | 0x0D | 0x2C | 0x8D | 0x8E | 0x8C => {
                    (Some(u16::from_le_bytes([lo, hi])), 3)
                }
                _ => return now,
            };
            if let Some(a) = addr {
                let io = a as u32 >> 12 == self.io_page;
                if matches!(op, 0x84..=0x86 | 0x8C..=0x8E) {
                    if io || a < 2 || ns == 4 {
                        return now;
                    }
                    stores[ns] = a;
                    ns += 1;
                } else {
                    if io {
                        let steady = match a >> 8 & 15 {
                            0..=3 => match a & 0x3F {
                                0x11 | 0x12 => self.vic.line_end(since, now),
                                0x1E | 0x1F => now, // reading clears them
                                _ => i32::MAX,
                            },
                            8..=11 => i32::MAX,
                            12 if a & 15 < 2 && !self.cia1.pins() => i32::MAX,
                            _ => now,
                        };
                        until = until.min(steady);
                    }
                    if nl == 4 {
                        return now;
                    }
                    loads[nl] = a;
                    nl += 1;
                }
            }
            pc += len;
        }
        if stores[..ns].iter().any(|s| loads[..nl].contains(s) || (from..to).contains(s)) { now } else { until }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem_with_roms() -> C64Memory {
        let mut m = C64Memory::new();
        m.load_basic_rom(&[0xBA; BASIC_LEN]);
        m.load_kernal_rom(&[0xEE; KERNAL_LEN]);
        m.load_chargen_rom(&[0xCC; CHARGEN_LEN]);
        m
    }

    #[test]
    fn every_setting_of_the_port_maps_the_right_things() {
        let mut m = mem_with_roms();
        for (at, v) in [(0xA000, 1), (0xBFFF, 1), (0xD021, 2), (0xE000, 3), (0xFFFF, 3), (0x9FFF, 4), (0xC000, 5)] {
            m.ram[at] = v;
        }
        // $1: BASIC, $D000 (RAM 2, characters $CC, chips), KERNAL.
        let want = [(7, 0xBA, 0xF6, 0xEE), (6, 1, 0xF6, 0xEE), (5, 1, 0xF6, 3), (4, 1, 2, 3), (3, 0xBA, 0xCC, 0xEE), (2, 1, 0xCC, 0xEE), (1, 1, 0xCC, 3), (0, 1, 2, 3)];
        for (port, a, d, e) in want {
            m.write(1, 0x30 | port, 0);
            assert_eq!([0xA000, 0xBFFF, 0xD021, 0xE000, 0xFFFF, 0x9FFF, 0xC000].map(|a| m.read(a, 0)), [a, a, d, e, e, 4, 5], "port {port}");
        }
    }

    #[test]
    fn input_bits_of_the_port_read_high() {
        let mut m = C64Memory::new();
        m.write(0, 0, 0); // all inputs
        m.write(1, 0, 0);
        assert_eq!(m.read(1, 0), 0x17);
        m.write(0, 0x2F, 0);
        assert_eq!(m.read(1, 0) & 0x07, 0, "output bits follow $0001");
        assert_eq!(m.read(0, 0), 0x2F);
    }

    // Regression for C-14: writes to I/O do not land in the RAM underneath.
    #[test]
    fn writes_go_to_the_chips_or_to_the_ram_under_the_roms() {
        let mut m = mem_with_roms();
        m.write(0xD020, 0x03, 0);
        assert_eq!((m.ram[0xD020], m.vic.border_color()), (0, 3));
        m.write(0xDC0E, 0x01, 0);
        assert_eq!((m.ram[0xDC0E], m.cia1.a.ctrl), (0, 1));
        m.write(0xA000, 0x42, 0);
        assert_eq!((m.ram[0xA000], m.read(0xA000, 0)), (0x42, 0xBA));
        m.write(1, 0x30, 0);
        m.write(0xD020, 9, 0);
        assert_eq!((m.ram[0xD020], m.vic.border_color()), (9, 3));
    }

    #[test]
    fn colour_ram_is_four_bits_and_registers_repeat() {
        let mut m = C64Memory::new();
        m.write(0xD800, 0xAB, 0);
        assert_eq!(m.read(0xD800, 0) & 0x0F, 0x0B);
        m.write(0xD3E0, 7, 0); // $D020 again
        assert_eq!(m.vic.border_color(), 7);
        m.write(0xDCF2, 0x5A, 0);
        assert_eq!(m.read(0xDC02, 0), 0x5A);
    }

    #[test]
    fn instructions_that_straddle_a_page_or_wrap_around_are_read_right() {
        let mut m = mem_with_roms();
        m.ram[0x9FFF] = 0xAD;
        let at = m.code(0x9FFF);
        assert_eq!([m.byte(at), m.byte(at + 1), m.byte(at + 2)], [0xAD, 0xBA, 0xBA]);
        let at = m.code(0xFFFF);
        assert_eq!([m.byte(at), m.byte(at + 1), m.byte(at + 2)], [0xEE, 0x2F, 0x37]);
    }

    #[test]
    fn keyboard_reads_both_ways_and_joysticks_pull_on_the_ports() {
        let mut m = C64Memory::new();
        m.keys[1] &= !(1 << 2); // A
        m.write(0xDC02, 0xFF, 0);
        m.write(0xDC00, !(1 << 1), 0);
        assert_eq!(m.read(0xDC01, 0), !(1 << 2));
        m.write(0xDC00, !(1 << 3), 0);
        assert_eq!(m.read(0xDC01, 0), 0xFF);
        m.write(0xDC00, 0, 0);
        assert_eq!(m.read(0xDC01, 0), !(1 << 2), "all columns");
        // The other way round.
        for (a, v) in [(0xDC02, 0), (0xDC03, 0xFF), (0xDC01, !(1 << 2))] {
            m.write(a, v, 0);
        }
        assert_eq!(m.read(0xDC00, 0), !(1 << 1));
        let mut m = C64Memory::new();
        m.write(0xDC02, 0xFF, 0);
        m.write(0xDC00, 0xFF, 0);
        m.joystick = [joy::FIRE | joy::UP, joy::LEFT];
        assert_eq!((m.read(0xDC01, 0), m.read(0xDC00, 0)), (0xEE, 0xFB));
        assert_eq!((m.watch.port1, m.watch.port2), (1, 1));
    }

    #[test]
    fn cia2_switches_the_vic_bank() {
        let mut m = C64Memory::new();
        assert_eq!(m.vic.bank, 0);
        m.write(0xDD02, 3, 0);
        for (v, bank) in [(3, 0), (2, 0x4000), (1, 0x8000), (0, 0xC000)] {
            m.write(0xDD00, v, 0);
            assert_eq!(m.vic.bank, bank);
        }
    }

    #[test]
    fn machine_state_is_heap_allocated() {
        // The struct itself must be small (stack safety on Xous: 32 KiB).
        assert!(std::mem::size_of::<C64Memory>() < 1024);
        assert!(std::mem::size_of::<crate::machine::Machine>() < 2048);
    }

    /// The same bus without the short cut for loops.
    struct Plain(C64Memory);

    impl MemAccess for Plain {
        fn read(&mut self, a: u16, now: i32) -> u8 { self.0.read(a, now) }
        fn write(&mut self, a: u16, v: u8, now: i32) -> bool { self.0.write(a, v, now) }
        fn write_back(&mut self, a: u16, v: u8, now: i32) { self.0.write_back(a, v, now) }
        fn code(&mut self, pc: u16) -> usize { self.0.code(pc) }
        fn byte(&self, at: usize) -> u8 { self.0.byte(at) }
        fn low(&mut self, a: u16) -> u8 { self.0.low(a) }
        fn set_low(&mut self, a: u16, v: u8) { self.0.set_low(a, v) }
        fn limit(&self) -> i32 { self.0.limit() }
        fn irq_line(&self) -> bool { self.0.irq_line() }
    }

    #[test]
    fn skipping_round_a_waiting_loop_changes_nothing() {
        let loops: [&[u8]; 12] = [
            &[0xAD, 0x12, 0xD0, 0xC9, 0x80, 0xD0, 0xF9],             // wait for a line
            &[0xAD, 0x11, 0xD0, 0x10, 0xFB],                         // or for the bottom
            &[0xCD, 0x12, 0xD0, 0xF0, 0xFB],                         // or for the next line
            &[0xAD, 0x01, 0xDC, 0xC9, 0xFF, 0xF0, 0xF9],             // a key
            &[0xA5, 0x20, 0xF0, 0xFC],                               // a flag
            &[0xA5, 0x20, 0x85, 0x21, 0x8D, 0x00, 0x05, 0xF0, 0xF7], // stores of the same
            &[0xA5, 0x20, 0xA6, 0x21, 0x86, 0x20, 0x85, 0x21, 0x4C, 0x00, 0xC0], // a swap
            &[0xAD, 0x1B, 0xD4, 0x10, 0xFB],                         // the noise register
            &[0xAD, 0x04, 0xDC, 0xD0, 0xFB],                         // a timer
            &[0xE6, 0x20, 0xD0, 0xFC],
            &[0xA5, 0x20, 0x29, 0x00, 0x85, 0x20, 0xF0, 0xF8],       // loads what it stores
            &[0xAD, 0x19, 0xD0, 0x29, 0x01, 0xF0, 0xF9],             // the raster flag
        ];
        for (i, code) in loops.iter().enumerate() {
            for start in [0, 7, 1000, 7950] {
                let mut a = C64Memory::new();
                a.write(0xDC04, 0x34, 0);
                a.write(0xDC0E, 0x11, 0);
                a.write(0xD012, 150, 0);
                a.ram[0xC000..0xC000 + code.len()].copy_from_slice(code);
                a.ram[0xC000 + code.len()] = 0xEE; // INC $0600, JMP back
                a.ram[0xC001 + code.len()..0xC006 + code.len()].copy_from_slice(&[0x00, 0x06, 0x4C, 0x00, 0xC0]);
                let mut b = C64Memory::new();
                let mut s = State::writer();
                a.state(&mut s);
                let bytes = s.finish();
                b.state(&mut State::reader(&bytes));
                let mut b = Plain(b);
                let (mut p, mut q) = (crate::cpu::Cpu::new(), crate::cpu::Cpu::new());
                (p.pc, q.pc) = (0xC000, 0xC000);
                (p.clock, q.clock) = (start, start);
                for _ in 0..400 {
                    a.events(&mut p.clock);
                    b.0.events(&mut q.clock);
                    let l = a.limit;
                    p.run(&mut a, l);
                    q.run(&mut b, l);
                    assert_eq!((p.pc, p.clock, p.a, p.p), (q.pc, q.clock, q.a, q.p), "loop {i} from {start}");
                    if p.clock > 19_000 {
                        break;
                    }
                }
                assert!(a.ram[..0x1_0000] == b.0.ram[..0x1_0000], "loop {i}");
            }
        }
    }
}
