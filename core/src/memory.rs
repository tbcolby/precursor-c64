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
use crate::vic::{Vic, FRAME_CYCLES};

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
    pub watch: Watch,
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
            watch: Watch::default(),
        };
        mem.reset();
        mem
    }

    /// What the reset line does; RAM keeps its contents.
    pub fn reset(&mut self) {
        let (draw, style) = (self.vic.draw, self.vic.tones.style);
        *self.vic = Vic::new();
        self.vic.draw = draw;
        self.vic.set_style(style);
        self.cia1 = Cia::new();
        self.cia2 = Cia::new();
        self.sid = Sid::new();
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
        for (col, rows) in self.keys.iter().enumerate() {
            if a & 1 << col == 0 {
                b &= rows;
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
            0..=3 => self.vic.read(reg, now),
            4..=7 => self.sid.read(reg, now),
            8..=11 => self.vic.color_ram[addr as usize & 0x3FF] | 0xF0,
            12 => match reg & 15 {
                0 => {
                    self.watch.port2 += 1;
                    self.cia1_port_a()
                }
                1 => {
                    self.cia1.sync(now); // timers may be on its pins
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
        match addr >> 8 & 15 {
            0..=3 => {
                if !self.vic.write(reg, val, now) {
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
            12 => self.cia1.write(reg, val, now),
            13 => {
                self.cia2.write(reg, val, now);
                self.vic.bank = (!self.cia2.out_a() as usize & 3) << 14;
                self.nmi_edge();
            }
            _ => return false,
        }
        self.plan();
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
        self.limit = self.vic.line_at.min(self.vic.raster_at).min(self.cia1.next).min(self.cia2.next);
    }

    /// Do everything that is due. Moves `clock` on by the cycles the VIC takes.
    pub fn events(&mut self, clock: &mut i32) {
        loop {
            if self.vic.raster_at <= *clock {
                self.vic.raster_event();
            }
            if self.vic.line_at <= *clock {
                *clock += self.vic.next_line(&self.ram);
            }
            if self.cia1.next <= *clock {
                self.cia1.sync(*clock);
            }
            if self.cia2.next <= *clock {
                self.cia2.sync(*clock);
                self.nmi_edge();
            }
            self.plan();
            if self.limit > *clock {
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
        self.plan();
        debug_assert!(self.limit < NEVER);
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
        if o == IO { self.io_read(addr, now) } else { self.ram[addr as usize + o as usize] }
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
    fn byte(&self, at: usize) -> u8 { self.ram[at] }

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
}
