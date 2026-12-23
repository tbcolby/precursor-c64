//! What stands in for the KERNAL when the user hasn't supplied one, and LOAD
//! and SAVE for both.
//!
//! There is no 6502 code here, copied or otherwise. The stand-in ROM is full of
//! an opcode that stops the CPU; when it stops at the address of a documented
//! routine, the routine is done in Rust and the CPU goes on. A real KERNAL is
//! left as it is, except that LOAD and SAVE stop the CPU in the same way, so
//! device 8 can be a disk image.

use crate::disk::DiskError;
use crate::files;
use crate::machine::{Machine, RomMode};
use crate::rom_stub::{ascii_to_petscii_screen, petscii_to_screen, IDLE, LINES};

/// Opcode that stops the CPU.
pub const STOP: u8 = 0x02;

const C: u8 = 1;
const Z: u8 = 2;
const I: u8 = 4;
const N: u8 = 0x80;

/// RAM vectors from $0314 with the addresses programs expect in them.
const VECTORS: [u16; 16] = [
    0xEA31, 0xFE66, 0xFE47, 0xF34A, 0xF291, 0xF20E, 0xF250, 0xF333, 0xF157, 0xF1CA, 0xF6ED, 0xF13E, 0xF32F, 0xFE66, 0xF4A5,
    0xF5ED,
];

/// PETSCII of the 64 keys in matrix order, then with shift.
const KEYS: &[u8; 64] = b"\x14\x0D\x1D\x88\x85\x86\x87\x113WA4ZSE\x005RD6CFTX7YG8BHUV9IJ0MKON+PL-.:@,\x5C*;\x13\x00=^/1_\x002 \x00Q\x03";
const SHIFTED: &[u8; 64] = b"\x94\x8D\x9D\x8C\x89\x8A\x8B\x91#\xD7\xC1$\xDA\xD3\xC5\x00%\xD2\xC4&\xC3\xC6\xD4\xD8'\xD9\xC7(\xC2\xC8\xD5\xD6)\xC9\xCA0\xCD\xCB\xCF\xCE\xDB\xD0\xCC\xDD>[\xBA<\xA9\xC0]\x93\x00=\xDE?!_\x00\"\xA0\x00\xD1\x83";
/// Colours by the PETSCII codes that select them.
const COLOURS: [u8; 16] = [144, 5, 28, 159, 156, 30, 31, 158, 129, 149, 150, 151, 152, 153, 154, 155];

impl Machine {
    fn ram(&mut self, a: usize) -> &mut u8 { &mut self.bus.ram[a & 0xFFFF] }

    fn word(&self, a: usize) -> u16 { u16::from_le_bytes([self.bus.ram[a], self.bus.ram[a + 1]]) }

    fn set_word(&mut self, a: usize, v: u16) { self.bus.ram[a..a + 2].copy_from_slice(&v.to_le_bytes()); }

    fn poke(&mut self, a: u16, v: u8) {
        use crate::cpu::MemAccess;
        self.bus.write(a, v, self.cpu.clock);
    }

    fn pull(&mut self) -> u8 {
        self.cpu.sp = self.cpu.sp.wrapping_add(1);
        self.bus.ram[0x100 + self.cpu.sp as usize]
    }

    pub(crate) fn push(&mut self, v: u8) {
        let at = 0x100 + self.cpu.sp as usize;
        self.bus.ram[at] = v;
        self.cpu.sp = self.cpu.sp.wrapping_sub(1);
    }

    fn flag(&mut self, f: u8, on: bool) { self.cpu.p = self.cpu.p & !f | if on { f } else { 0 }; }

    /// A is the answer: set it and the flags that go with it.
    fn answer(&mut self, a: u8) {
        self.cpu.a = a;
        self.flag(Z, a == 0);
        self.flag(N, a & 0x80 != 0);
    }

    fn rts(&mut self) {
        let lo = self.pull();
        self.cpu.pc = u16::from_le_bytes([lo, self.pull()]).wrapping_add(1);
    }

    /// The CPU has stopped. If it is at one of our routines, do that and return true.
    pub(crate) fn trap(&mut self) -> bool {
        let pc = self.cpu.halt_pc;
        if !self.bus.is_rom(pc) {
            return false;
        }
        self.cpu.halted = false;
        let known = match (self.mode, pc) {
            (_, 0xFFD5 | 0xF49E | 0xF4A5) => self.load_or_save(true),
            (_, 0xFFD8 | 0xF5DD | 0xF5ED) => self.load_or_save(false),
            (RomMode::Stub, _) => self.routine(pc),
            _ => false,
        };
        self.cpu.halted = !known;
        known
    }

    /// LOAD and SAVE. Another device, or no disk: the real KERNAL carries on.
    fn load_or_save(&mut self, load: bool) -> bool {
        self.cpu.clock += 2000;
        let mine = self.bus.ram[0xBA] >= 8 && self.disk.is_some();
        if !mine {
            if self.mode == RomMode::Real {
                self.cpu.pc = if load { self.original.0 } else { self.original.1 };
                return true;
            }
            self.answer(5); // device not present
            self.flag(C, true);
            self.rts();
            return true;
        }
        let result = if load { self.load() } else { self.save() };
        match result {
            Ok(()) => {
                self.bus.ram[0x90] = if load { 0x40 } else { 0 };
                self.flag(C, false);
            }
            Err(e) => {
                self.answer(e.kernal());
                self.flag(C, true);
            }
        }
        self.rts();
        true
    }

    fn file_name(&self) -> Vec<u8> {
        let at = self.word(0xBB);
        (0..self.bus.ram[0xB7] as u16).map(|i| self.bus.peek(at.wrapping_add(i))).collect()
    }

    fn load(&mut self) -> Result<(), DiskError> {
        let name = self.file_name();
        let disk = self.disk.as_mut().ok_or(DiskError::NotFound)?;
        let file = if name.starts_with(b"$") { disk.listing() } else { disk.find(&name)? };
        let (Some(head), Some(body)) = (file.get(..2), file.get(2..)) else { return Err(DiskError::Damaged) };
        // Secondary address 0: load where the caller says, not where the file does.
        let at = if self.bus.ram[0xB9] == 0 {
            u16::from_le_bytes([self.cpu.x, self.cpu.y])
        } else {
            u16::from_le_bytes([head[0], head[1]])
        };
        let mut a = at;
        for &b in body {
            if self.cpu.a == 0 {
                self.poke(a, b);
            }
            a = a.wrapping_add(1);
        }
        self.set_word(0xAE, a);
        [self.cpu.x, self.cpu.y] = a.to_le_bytes();
        // About as long as a fast loader takes, so programs see time pass.
        self.cpu.clock += body.len() as i32 / 4;
        Ok(())
    }

    fn save(&mut self) -> Result<(), DiskError> {
        let name = self.file_name();
        let start = self.word(self.cpu.a as usize);
        let end = u16::from_le_bytes([self.cpu.x, self.cpu.y]);
        let mut file = start.to_le_bytes().to_vec();
        file.extend((0..end.wrapping_sub(start)).map(|i| self.bus.ram[start.wrapping_add(i) as usize]));
        self.disk.as_mut().ok_or(DiskError::NotFound)?.write(&name, &file)
    }

    /// Leave an interrupt: Y, X, A, then flags and address.
    fn leave_interrupt(&mut self) {
        self.cpu.y = self.pull();
        self.cpu.x = self.pull();
        self.cpu.a = self.pull();
        self.cpu.p = self.pull() & !0x10 | 0x20;
        let lo = self.pull();
        self.cpu.pc = u16::from_le_bytes([lo, self.pull()]);
    }

    /// The stand-in for a KERNAL routine (or one of BASIC's that programs like
    /// to call). False if there is none at this address.
    fn routine(&mut self, pc: u16) -> bool {
        self.cpu.clock += 30;
        match pc {
            // Interrupts.
            0xFF48 => {
                let (a, x, y) = (self.cpu.a, self.cpu.x, self.cpu.y);
                for r in [a, x, y] {
                    self.push(r);
                }
                let brk = self.bus.ram[0x100 + self.cpu.sp.wrapping_add(4) as usize] & 0x10 != 0;
                self.cpu.pc = self.word(if brk { 0x316 } else { 0x314 });
                return true;
            }
            0xFE43 => {
                self.cpu.p |= I;
                self.cpu.pc = self.word(0x318);
                return true;
            }
            0xFE47 => {
                for r in [self.cpu.a, self.cpu.x, self.cpu.y] {
                    self.push(r);
                }
                let now = self.cpu.clock;
                self.bus.cia2.read(13, now);
                self.bus.nmi_edge();
                self.leave_interrupt();
                return true;
            }
            0xEA31 | 0xEA7B | 0xEA7E | 0xEA81 | 0xFEBC | 0xFEC1 => {
                if pc == 0xEA31 {
                    self.cpu.clock += 200;
                    self.count_jiffy();
                }
                if matches!(pc, 0xEA31 | 0xEA7B) {
                    self.scan_keys();
                }
                if pc < 0xEA81 {
                    let now = self.cpu.clock;
                    self.bus.cia1.read(13, now);
                }
                if pc == 0xFEC1 {
                    self.cpu.p = self.pull() & !0x10 | 0x20;
                    let lo = self.pull();
                    self.cpu.pc = u16::from_le_bytes([lo, self.pull()]);
                } else {
                    self.leave_interrupt();
                }
                return true;
            }
            // Back to BASIC, or a restart: the program is over.
            0xFCE2 | 0xFE66 | 0xA474 | 0xA7AE | 0xE386 | 0xE37B | 0xE39A | 0xA483 => {
                self.stub_start();
                return true;
            }
            0xFFCF | 0xF157 | 0xFFE4 | 0xF13E if self.files.reading() => {
                let (b, status) = self.files.read();
                self.cpu.clock += 60;
                *self.ram(0x90) = status;
                self.answer(b);
                self.flag(C, false);
            }
            0xFFD2 | 0xF1CA if self.files.writing() => {
                self.files.write(self.cpu.a);
                self.cpu.clock += 60;
                self.flag(C, false);
            }
            // Waits for a key without holding up interrupts.
            0xFFCF | 0xF157 => {
                self.scan_if_masked();
                if self.bus.ram[0xC6] == 0 {
                    self.cpu.pc = pc;
                    self.cpu.clock += 500;
                    return true;
                }
                let c = self.next_key();
                self.print(c);
                self.answer(c);
                self.flag(C, false);
            }
            0xFFE4 | 0xF13E => {
                let c = if self.bus.ram[0xC6] == 0 { 0 } else { self.next_key() };
                self.answer(c);
                self.flag(C, false);
            }
            0xFFD2 | 0xF1CA | 0xE716 | 0xAB47 => {
                self.print(self.cpu.a);
                self.flag(C, false);
            }
            0xAB1E => {
                let at = u16::from_le_bytes([self.cpu.a, self.cpu.y]);
                for i in 0..=255 {
                    match self.bus.peek(at.wrapping_add(i)) {
                        0 => break,
                        c => self.print(c),
                    }
                }
            }
            0xBDCD => {
                for c in u16::from_be_bytes([self.cpu.a, self.cpu.x]).to_string().bytes() {
                    self.print(c);
                }
            }
            0xFFE1 | 0xF6ED => {
                let stop = self.bus.keys[7] & 0x80 == 0;
                self.flag(Z, stop);
                self.cpu.a = if stop { 0x7F } else { 0xFF };
            }
            0xFF9F | 0xEA87 => self.scan_keys(),
            0xFFEA | 0xF69B => self.count_jiffy(),
            0xFFDE => {
                let t: [u8; 3] = self.bus.ram[0xA0..0xA3].try_into().unwrap();
                [self.cpu.y, self.cpu.x, self.cpu.a] = t;
            }
            0xFFDB => {
                let t = [self.cpu.y, self.cpu.x, self.cpu.a];
                self.bus.ram[0xA0..0xA3].copy_from_slice(&t);
            }
            0xFF81 | 0xFF5B | 0xE518 => {
                self.vic_defaults();
                *self.ram(0x286) = 14;
                self.clear_screen();
            }
            0xE5A0 | 0xE5A8 => self.vic_defaults(),
            0xE544 => self.clear_screen(),
            0xE566 => self.locate(0, 0),
            0xE8EA => self.scroll(),
            0xFF84 | 0xFDA3 => self.chips(),
            0xFF87 | 0xFD50 => {
                for a in (2..0x100).chain(0x200..0x400) {
                    self.bus.ram[a] = 0;
                }
                self.pointers();
            }
            0xFF8A | 0xFD15 => self.vectors(),
            0xFFB7 => self.answer(self.bus.ram[0x90]),
            0xFFBA => {
                (*self.ram(0xB8), *self.ram(0xBA), *self.ram(0xB9)) = (self.cpu.a, self.cpu.x, self.cpu.y)
            }
            0xFFBD => {
                *self.ram(0xB7) = self.cpu.a;
                self.set_word(0xBB, u16::from_le_bytes([self.cpu.x, self.cpu.y]));
            }
            0xFFC0 | 0xF34A => {
                let name = self.file_name();
                let (number, device, secondary) = (self.bus.ram[0xB8], self.bus.ram[0xBA], self.bus.ram[0xB9]);
                *self.ram(0x90) = 0;
                let done = match &mut self.disk {
                    Some(d) if device >= 8 => self.files.open(d, number, secondary, &name),
                    _ => Err(files::NO_DEVICE),
                };
                self.file_done(done);
            }
            0xFFC6 | 0xF20E | 0xFFC9 | 0xF250 => {
                let done = self.files.select(self.cpu.x, matches!(pc, 0xFFC9 | 0xF250));
                self.file_done(done);
            }
            0xFFC3 | 0xF291 => {
                self.files.close(self.disk.as_mut(), self.cpu.a);
                self.file_done(Ok(()));
            }
            0xFFCC | 0xF333 => {
                self.files.deselect(self.disk.as_mut());
                self.file_done(Ok(()));
            }
            0xFFE7 | 0xF32F => {
                self.files.close_all(self.disk.as_mut());
                self.file_done(Ok(()));
            }
            0xFF90 | 0xFFA2 => self.flag(C, false),
            0xFFED => (self.cpu.x, self.cpu.y) = (40, 25),
            0xFFF0 | 0xE50A => {
                if self.cpu.p & C == 0 {
                    self.locate(self.cpu.x, self.cpu.y);
                }
                (self.cpu.x, self.cpu.y) = (self.bus.ram[0xD6], self.bus.ram[0xD3]);
            }
            0xFFF3 => (self.cpu.x, self.cpu.y) = (0, 0xDC),
            _ => return false,
        }
        self.rts();
        true
    }

    /// After a file routine: how it went, and how many are open.
    fn file_done(&mut self, done: Result<(), u8>) {
        *self.ram(0x98) = self.files.count();
        if let Err(e) = done {
            self.answer(e);
        }
        self.flag(C, done.is_err());
    }

    fn vectors(&mut self) {
        for (i, v) in VECTORS.iter().enumerate() {
            self.set_word(0x314 + i * 2, *v);
        }
    }

    fn pointers(&mut self) {
        self.set_word(0x2B, 0x0801);
        self.set_word(0x37, 0xA000);
        self.set_word(0x281, 0x0800);
        self.set_word(0x283, 0xA000);
        *self.ram(0x288) = 4;
    }

    fn chips(&mut self) {
        self.poke(0xDC0D, 0x7F);
        self.poke(0xDD0D, 0x7F);
        for (a, v) in [
            (0xDC00, 0x7F), (0xDC0E, 8), (0xDC0F, 8), (0xDD0E, 8), (0xDD0F, 8), (0xDC03, 0), (0xDC02, 0xFF), (0xD418, 0),
            (0xDD00, 7), (0xDD02, 0x3F), (0x0001, 0x37), (0x0000, 0x2F),
            // 60 interrupts a second.
            (0xDC04, 0x25), (0xDC05, 0x40), (0xDC0D, 0x81), (0xDC0E, 0x11),
        ] {
            self.poke(a, v);
        }
    }

    fn vic_defaults(&mut self) {
        for r in 0..0x2F {
            self.poke(0xD000 + r, 0);
        }
        for (r, v) in [(0x11, 0x1B), (0x16, 0x08), (0x18, 0x15), (0x19, 0x0F), (0x20, 14), (0x21, 6), (0x22, 1), (0x23, 2), (0x24, 3), (0x25, 4)] {
            self.poke(0xD000 + r, v);
        }
        for n in 0..8 {
            self.poke(0xD027 + n, n as u8 + 1);
        }
    }

    /// What a C64 without ROMs starts with: everything set up as the KERNAL
    /// would leave it, a word of explanation, and a loop that does nothing.
    pub(crate) fn stub_start(&mut self) {
        self.cpu.p = 0x20 | I;
        self.cpu.sp = 0xFF;
        self.chips();
        for a in (2..0x100).chain(0x200..0x400) {
            self.bus.ram[a] = 0;
        }
        self.pointers();
        self.vectors();
        self.vic_defaults();
        *self.ram(0x286) = 13;
        self.clear_screen();
        self.poke(0xD020, 0);
        self.poke(0xD021, 0);
        for (y, l) in LINES.iter().enumerate() {
            for (x, c) in l.bytes().enumerate() {
                *self.ram(0x400 + y * 40 + x) = ascii_to_petscii_screen(c);
            }
        }
        self.locate(14, 0);
        self.cpu.p &= !I;
        self.cpu.pc = IDLE;
    }

    fn count_jiffy(&mut self) {
        let t = u32::from_be_bytes([0, self.bus.ram[0xA0], self.bus.ram[0xA1], self.bus.ram[0xA2]]) + 1;
        let t = if t >= 5_184_000 { 0 } else { t }; // a day
        self.bus.ram[0xA0..0xA3].copy_from_slice(&t.to_be_bytes()[1..]);
        *self.ram(0x91) = self.bus.keys[7];
    }

    /// Read the keyboard into $CB, $028D and the buffer at $0277.
    fn scan_keys(&mut self) {
        let k = self.bus.keys;
        let shift = k[1] & 0x80 == 0 || k[6] & 0x10 == 0;
        *self.ram(0x28D) = shift as u8 | ((k[7] & 0x20 == 0) as u8 * 2) | ((k[7] & 4 == 0) as u8 * 4);
        let modifiers = [0, 0x80, 0, 0, 0, 0, 0x10, 0x24];
        let down = (0..64usize).rev().find(|i| k[i / 8] & 1 << (i % 8) == 0 && modifiers[i / 8] & 1 << (i % 8) == 0);
        let code = down.unwrap_or(64) as u8;
        let before = core::mem::replace(self.ram(0xC5), code);
        *self.ram(0xCB) = code;
        let Some(i) = down.filter(|_| code != before) else { return };
        let n = self.bus.ram[0xC6] as usize;
        if n < 10 {
            *self.ram(0x277 + n) = if shift { SHIFTED[i] } else { KEYS[i] };
            *self.ram(0xC6) = n as u8 + 1;
        }
    }

    /// CHRIN called with interrupts off would wait for ever.
    fn scan_if_masked(&mut self) {
        if self.cpu.p & I != 0 {
            self.scan_keys();
        }
    }

    fn next_key(&mut self) -> u8 {
        let c = self.bus.ram[0x277];
        self.bus.ram.copy_within(0x278..0x281, 0x277);
        let n = &mut self.bus.ram[0xC6];
        *n = (*n - 1).min(9);
        c
    }

    fn screen_page(&self) -> usize { (self.bus.ram[0x288] as usize) << 8 & 0xFC00 }

    fn locate(&mut self, row: u8, col: u8) {
        let (row, col) = (row.min(24), col.min(39));
        (*self.ram(0xD6), *self.ram(0xD3)) = (row, col);
        let at = row as u16 * 40;
        self.set_word(0xD1, (self.screen_page() as u16).wrapping_add(at));
        self.set_word(0xF3, 0xD800 + at);
        *self.ram(0xD5) = 39;
    }

    fn clear_screen(&mut self) {
        let page = self.screen_page();
        let colour = self.bus.ram[0x286] & 15;
        for i in 0..1000 {
            *self.ram(page + i) = 32;
            self.bus.vic.color_ram[i] = colour;
        }
        self.cpu.clock += 14_000;
        self.locate(0, 0);
    }

    fn scroll(&mut self) {
        let page = self.screen_page();
        if page + 1000 <= 0x1_0000 {
            self.bus.ram.copy_within(page + 40..page + 1000, page);
            self.bus.ram[page + 960..page + 1000].fill(32);
        }
        self.bus.vic.color_ram.copy_within(40..1000, 0);
        self.cpu.clock += 14_000;
    }

    /// Print one PETSCII character at the cursor.
    fn print(&mut self, c: u8) {
        let (mut row, mut col) = (self.bus.ram[0xD6].min(24) as i32, self.bus.ram[0xD3] as i32 % 40);
        self.cpu.clock += 700; // about what the real one takes, and some programs rely on it
        let mut put = None;
        match c {
            13 | 141 => {
                (row, col) = (row + 1, 0);
                *self.ram(0xC7) = 0;
            }
            17 => row += 1,
            145 => row = (row - 1).max(0),
            29 => col += 1,
            157 => col -= 1,
            19 => (row, col) = (0, 0),
            147 => {
                self.clear_screen();
                return;
            }
            18 => *self.ram(0xC7) = 0x80,
            146 => *self.ram(0xC7) = 0,
            14 | 142 => {
                let v = self.bus.vic.registers[0x18] & !2 | if c == 14 { 2 } else { 0 };
                self.poke(0xD018, v);
            }
            20 if col + row > 0 => {
                col -= 1;
                put = Some((32, 0));
            }
            32..=127 | 160..=255 => put = Some((petscii_to_screen(c) | self.bus.ram[0xC7] & 0x80, 1)),
            _ => {
                if let Some(i) = COLOURS.iter().position(|&k| k == c) {
                    *self.ram(0x286) = i as u8;
                }
            }
        }
        if col < 0 {
            (row, col) = if row > 0 { (row - 1, 39) } else { (0, 0) };
        }
        if let Some((s, step)) = put {
            let at = (row * 40 + col) as usize;
            *self.ram(self.screen_page() + at) = s;
            self.bus.vic.color_ram[at] = self.bus.ram[0x286] & 15;
            col += step;
        }
        if col > 39 {
            (row, col) = (row + 1, 0);
        }
        if row > 24 {
            self.scroll();
            row = 24;
        }
        self.locate(row as u8, col as u8);
    }
}
