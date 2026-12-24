//! What stands in for the KERNAL when the user hasn't supplied one, and LOAD
//! and SAVE for both.
//!
//! There is no 6502 code here, copied or otherwise. The stand-in ROM is full of
//! an opcode that stops the CPU; when it stops at the address of a documented
//! routine, the routine is done in Rust and the CPU goes on. A real KERNAL is
//! left as it is, except that LOAD and SAVE stop the CPU in the same way, so
//! device 8 can be a disk image.

use crate::basic;
use crate::disk::DiskError;
use crate::files;
use crate::machine::{Machine, RomMode};
use crate::rom_stub::{petscii_to_screen, IDLE, LINES};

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
    pub(crate) fn ram(&mut self, a: usize) -> &mut u8 { &mut self.bus.ram[a & 0xFFFF] }

    pub(crate) fn word(&self, a: usize) -> u16 { u16::from_le_bytes([self.bus.ram[a & 0xFFFF], self.bus.ram[(a + 1) & 0xFFFF]]) }

    pub(crate) fn set_word(&mut self, a: usize, v: u16) { self.bus.ram[a..a + 2].copy_from_slice(&v.to_le_bytes()); }

    pub(crate) fn poke(&mut self, a: u16, v: u8) {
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
        self.disk_used = true;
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
                    self.blink();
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
            IDLE | basic::ASK => {
                self.edit(pc);
                return true;
            }
            basic::RUN_ON | basic::LISTING | basic::READY | basic::SYS_BACK | basic::SYS_USR => {
                self.cpu.clock -= 30; // it keeps its own time
                self.basic_trap(pc);
                return true;
            }
            0xE386 | 0xE37B | 0xE39A | 0xA483 => {
                self.cpu.pc = basic::READY;
                return true;
            }
            // A restart.
            0xFCE2 => {
                self.stub_start();
                return true;
            }
            // RUN/STOP and RESTORE: back to the prompt, with the program still there.
            0xFE66 => {
                self.chips();
                self.vectors();
                self.vic_defaults();
                *self.ram(0x286) = 14;
                self.clear_screen();
                self.cpu.p &= !I;
                self.cpu.pc = basic::READY;
                return true;
            }
            // What a routine called with SYS uses to read more after it.
            0xAD8A | 0xAD9E | 0xAEF7 | 0xAEFA | 0xAEFD | 0xAEFF | 0xB391 | 0xB79B | 0xB79E | 0xB7EB | 0xB7F7 => {
                if !self.help(pc) {
                    return true;
                }
            }
            // CLR and back to the first line, before a jump to $A7AE.
            0xA659 | 0xA68E => {
                if pc == 0xA659 {
                    self.basic_clear();
                }
                let start = self.word(0x2B).wrapping_sub(1);
                self.set_word(0x7A, start);
                self.bus.ram[0x39..0x3B].fill(0);
            }
            // CHRGET and CHRGOT.
            0xE3A2 | 0xE3A5 => {
                let mut at = self.word(0x7A).wrapping_add((pc == 0xE3A2) as u16);
                while self.bus.peek(at) == b' ' {
                    at = at.wrapping_add(1);
                }
                self.set_word(0x7A, at);
                let c = self.bus.peek(at);
                self.answer(c);
                self.flag(Z, c == 0 || c == b':');
                self.flag(C, !c.is_ascii_digit());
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
                self.disk_used = true;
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
        self.bus.ram[0x800..0x803].fill(0);
        for a in [0x2D, 0x2F, 0x31] {
            self.set_word(a, 0x0803);
        }
        self.set_word(0x33, 0xA000);
        self.set_word(0x41, 0x0800);
        self.bus.ram[0x311..0x313].copy_from_slice(&[0, 0]);
        *self.ram(0x310) = 0x4C;
        *self.ram(0x3A) = 0xFF;
        *self.ram(0x8F) = 0x37; // the dice
        self.chrget();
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
        let now = self.cpu.clock;
        self.cpu.p = 0x20 | I;
        self.cpu.sp = 0xFF;
        self.chips();
        for a in (2..0x100).chain(0x200..0x400) {
            self.bus.ram[a] = 0;
        }
        self.pointers();
        self.vectors();
        self.vic_defaults();
        *self.ram(0x286) = 14;
        self.clear_screen();
        for l in LINES {
            self.say(l);
            self.print(13);
        }
        self.basic_start();
        self.cpu.clock = now; // nobody has to wait for the start screen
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

    pub(crate) fn next_key(&mut self) -> u8 {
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
        (0..25).for_each(|r| self.link(r, false));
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
        for r in 0..24 {
            let on = r > 0 && self.goes_on(r + 1);
            self.link(r, on);
        }
        self.link(24, false);
        self.cpu.clock += 14_000;
    }

    /// Is this row the rest of the line above? The table at $D9 says so: the page
    /// of each row, with the top bit where a line begins.
    fn goes_on(&self, row: usize) -> bool {
        (1..25).contains(&row) && self.bus.ram[0xD9 + row] == ((self.screen_page() + row * 40) >> 8) as u8
    }

    fn link(&mut self, row: usize, on: bool) {
        let page = ((self.screen_page() + row * 40) >> 8) as u8;
        *self.ram(0xD9 + row) = if on { page & 0x7F } else { page | 0x80 };
    }

    /// The rows of the line that the cursor is on.
    fn line_rows(&self) -> (usize, usize) {
        let row = self.bus.ram[0xD6].min(24) as usize;
        let first = if self.goes_on(row) { row - 1 } else { row };
        (first, if self.goes_on(first + 1) { first + 1 } else { first })
    }

    /// One PETSCII character's place on the screen: its code there.
    fn screen_code(&self, c: u8) -> u8 {
        match c {
            // Codes that do something, seen as reversed letters in quotes.
            0..=31 => c | 0x80,
            128..=159 => c.wrapping_add(64),
            _ => petscii_to_screen(c) | self.bus.ram[0xC7] & 0x80,
        }
    }

    /// Print one PETSCII character at the cursor.
    pub(crate) fn print(&mut self, c: u8) {
        let (mut row, mut col) = (self.bus.ram[0xD6].min(24) as i32, self.bus.ram[0xD3] as i32 % 40);
        self.cpu.clock += 700; // about what the real one takes, and some programs rely on it
        let quoted = self.bus.ram[0xD4] & 1 != 0;
        let mut put = None;
        // After a quote, what would move the cursor or change a colour is written down instead.
        let shown = quoted && c & 0x60 == 0 && !matches!(c, 13 | 141 | 20) || self.bus.ram[0xD8] > 0 && c & 0x60 == 0 && !matches!(c, 13 | 141 | 148);
        if c == b'"' {
            *self.ram(0xD4) = !quoted as u8;
        }
        match c {
            _ if shown => put = Some((self.screen_code(c), 1)),
            13 | 141 => {
                (row, col) = (self.line_rows().1 as i32 + 1, 0);
                (*self.ram(0xC7), *self.ram(0xD4), *self.ram(0xD8)) = (0, 0, 0);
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
            20 | 148 => {
                self.squeeze(c == 148);
                return;
            }
            32..=127 | 160..=255 => put = Some((self.screen_code(c), 1)),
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
            *self.ram(0xD8) = self.bus.ram[0xD8].saturating_sub(1);
            col += step;
        }
        let mut wrapped = false;
        if col > 39 {
            wrapped = put.is_some();
            (row, col) = (row + 1, 0);
        }
        if row > 24 {
            self.scroll();
            row = 24;
        }
        if wrapped {
            // A line can have two rows.
            let on = !self.goes_on(row as usize - 1);
            self.link(row as usize, on);
        }
        self.locate(row as u8, col as u8);
    }

    /// INST and DEL: the rest of the line moves right or left.
    fn squeeze(&mut self, open: bool) {
        let (first, last) = self.line_rows();
        let at = self.bus.ram[0xD6].min(24) as usize * 40 + self.bus.ram[0xD3] as usize % 40;
        let (from, end) = (first * 40, last * 40 + 40);
        let page = self.screen_page();
        let r = &mut self.bus.ram;
        if open {
            if r[page + end - 1] & 0x7F != 32 {
                return; // full
            }
            r.copy_within(page + at..page + end - 1, page + at + 1);
            self.bus.vic.color_ram.copy_within(at..end - 1, at + 1);
            self.bus.ram[page + at] = 32;
            *self.ram(0xD8) = self.bus.ram[0xD8].saturating_add(1);
        } else if at > 0 {
            let to = at - 1;
            if at > from {
                r.copy_within(page + at..page + end, page + to);
                self.bus.vic.color_ram.copy_within(at..end, to);
                self.bus.ram[page + end - 1] = 32;
            } else {
                r[page + to] = 32;
            }
            self.locate((to / 40) as u8, (to % 40) as u8);
        }
    }

    // ---- the prompt ----------------------------------------------------------

    /// A key goes straight into the buffer, for a prompt.
    pub(crate) fn typed_key(&mut self, s: crate::keyboard::Stroke) {
        let i = s.pos.col as usize * 8 + s.pos.row as usize;
        let c = if s.shift { SHIFTED[i & 63] } else { KEYS[i & 63] };
        let n = self.bus.ram[0xC6] as usize;
        if c != 0 && n < 10 {
            *self.ram(0x277 + n) = c;
            *self.ram(0xC6) = n as u8 + 1;
        }
    }

    /// Wait for keys at the prompt, or for INPUT, and act on one.
    fn edit(&mut self, pc: u16) {
        self.cpu.pc = pc;
        let input = pc == basic::ASK;
        self.scan_if_masked();
        if self.bus.ram[0xC6] == 0 {
            *self.ram(0xCC) = 0; // the cursor blinks
            self.cpu.clock += self.quiet_for(400);
            return;
        }
        self.cursor_off();
        let c = self.next_key();
        match c {
            3 if input => self.answered(None),
            13 => {
                let line = self.line_on_screen(input);
                self.print(13);
                if input { self.answered(Some(line)) } else { self.typed(line) }
            }
            _ => {
                // A row that is written past its end takes the next one, and
                // what is there makes room.
                let (row, col) = (self.bus.ram[0xD6].min(24) as usize, self.bus.ram[0xD3] % 40);
                let writes = c & 0x60 != 0;
                if col == 39 && writes && row < 24 && !self.goes_on(row) && !self.goes_on(row + 1) {
                    self.open_row(row + 1);
                }
                self.print(c);
            }
        }
    }

    /// Cycles until a chip may do something, up to `most`: to skip in one step.
    pub(crate) fn quiet_for(&self, most: i32) -> i32 {
        use crate::cpu::MemAccess;
        (self.bus.limit() - self.cpu.clock).clamp(8, most)
    }

    /// An empty row here; those below go down, and the last one is lost.
    fn open_row(&mut self, row: usize) {
        let page = self.screen_page();
        if self.bus.ram[page + row * 40..page + row * 40 + 40].iter().all(|&c| c == 32) {
            return;
        }
        self.bus.ram.copy_within(page + row * 40..page + 960, page + row * 40 + 40);
        self.bus.vic.color_ram.copy_within(row * 40..960, row * 40 + 40);
        self.bus.ram[page + row * 40..page + row * 40 + 40].fill(32);
        for r in (row + 1..25).rev() {
            let on = self.goes_on(r - 1);
            self.link(r, on);
        }
        self.link(row, false);
        self.cpu.clock += 14_000;
    }

    /// What the cursor's line says, as PETSCII. For INPUT, from where it asked.
    fn line_on_screen(&mut self, input: bool) -> Vec<u8> {
        let (first, last) = self.line_rows();
        let mut from = first * 40;
        if input {
            let asked = self.bus.ram[0xC9] as usize * 40 + self.bus.ram[0xCA] as usize;
            if (from..last * 40 + 40).contains(&asked) {
                from = asked;
            }
        }
        let page = self.screen_page();
        let mut quoted = false;
        let mut line: Vec<u8> = (from..last * 40 + 40)
            .map(|i| {
                let s = self.bus.ram[page + i];
                let c = s & 0x7F;
                if c == 34 {
                    quoted = !quoted;
                }
                match (c, s & 0x80 != 0 && quoted) {
                    (0..=31, true) => c,
                    (64..=95, true) => c + 64,
                    (0..=31, _) => c + 64,
                    (32..=63, _) => c,
                    (94, _) => 255,
                    (64..=95, _) => c + 128,
                    (_, _) => c + 64,
                }
            })
            .collect();
        while line.last() == Some(&b' ') {
            line.pop();
        }
        line
    }

    fn cursor_at(&self) -> usize { self.bus.ram[0xD6].min(24) as usize * 40 + self.bus.ram[0xD3] as usize % 40 }

    /// Called by the interrupt: a block that blinks where the next letter goes.
    fn blink(&mut self) {
        if self.bus.ram[0xCC] != 0 {
            return;
        }
        let left = self.bus.ram[0xCD].wrapping_sub(1);
        *self.ram(0xCD) = left;
        if left == 0 || left > 20 {
            *self.ram(0xCD) = 20;
            let at = self.screen_page() + self.cursor_at();
            if self.bus.ram[0xCF] == 0 {
                *self.ram(0xCE) = self.bus.ram[at];
            }
            *self.ram(at) ^= 0x80;
            *self.ram(0xCF) ^= 1;
        }
    }

    pub(crate) fn cursor_off(&mut self) {
        if self.bus.ram[0xCC] == 0 && self.bus.ram[0xCF] != 0 {
            let at = self.screen_page() + self.cursor_at();
            *self.ram(at) = self.bus.ram[0xCE];
        }
        (*self.ram(0xCF), *self.ram(0xCC), *self.ram(0xCD)) = (0, 1, 1);
    }

    /// CHRGET, which programs call at $73: ours, a jump there and back. What it
    /// reads is at $7A, which has to be inside an instruction: that is documented.
    fn chrget(&mut self) {
        let [a, b] = [0xE3A2u16, 0xE3A5].map(u16::to_le_bytes);
        self.bus.ram[0x73..0x80].copy_from_slice(&[0x4C, a[0], a[1], 0, 0, 0, 0xAD, 0, 2, 0x4C, b[0], b[1], 0]);
    }
}

#[cfg(test)]
mod tests {
}
