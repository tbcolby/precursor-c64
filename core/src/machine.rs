//! The whole machine: CPU + bus + key queue + joystick + disk, a frame loop,
//! starting programs, and saving the state.

use crate::basic::Basic;
use crate::cpu::Cpu;
use crate::disk::Disk;
use crate::files::Files;
use crate::joystick::Joystick;
use crate::kernal::STOP;
use crate::keyboard::{self, Edge, KeyQueue, Stroke};
use crate::memory::{C64Memory, BASIC_LEN, CHARGEN_LEN, KERNAL_AT, KERNAL_LEN};
use crate::prg::{Prg, PrgError};
use crate::rom_stub;
use crate::state::State;
use crate::{lz, vic};

/// Cycles per emulated frame: PAL, 50.12 frames a second.
pub const CYCLES_PER_FRAME: u32 = vic::FRAME_CYCLES as u32;
/// How long a frame lasts, in microseconds.
pub const FRAME_US: u32 = 19_950;

/// The KERNAL's keyboard-wait loop in the stock 901227-03 ROM: the machine is
/// at the READY prompt when the PC is here.
const KERNAL_IDLE: core::ops::RangeInclusive<u16> = 0xE5CD..=0xE5D4;
/// BASIC's "print READY and wait for a line".
const BASIC_WARM_START: u16 = 0xA474;
/// Boot budget with real ROMs: the stock KERNAL reaches READY in about 2 million cycles.
pub const BOOT_BUDGET_CYCLES: u32 = 3_000_000;
/// First bytes of a saved state; the last one is the version.
const STATE_MAGIC: [u8; 4] = *b"C64\x01";

/// Which ROMs are in the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RomMode {
    /// The built-in stand-in: the KERNAL's routines, no BASIC.
    Stub,
    /// User-provided BASIC + KERNAL.
    Real,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LaunchError {
    Prg(PrgError),
}

/// What `launch_prg` did.
#[derive(Debug, PartialEq, Eq)]
pub struct Launched {
    pub load: u16,
    /// How the program was started.
    pub how: Start,
    /// With real ROMs: false if the READY prompt was never detected within the
    /// boot budget (custom KERNAL?). The program was started anyway.
    pub booted: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Start {
    /// Typed `RUN` into the keyboard buffer.
    Run,
    /// Jumped to this address (a `SYS` stub target, or the load address).
    Jump(u16),
}

pub struct Machine {
    pub cpu: Cpu,
    pub bus: C64Memory,
    keys: KeyQueue,
    pub joystick: Joystick,
    /// Joystick port in use: 0 is port 1, 1 is port 2. None: no joystick.
    pub port: Option<usize>,
    restore_frames: u8,
    /// The port the program seems to read, worked out from time to time.
    guess: Option<usize>,
    pub disk: Option<Disk>,
    pub(crate) files: Files,
    pub mode: RomMode,
    /// Where the real KERNAL's LOAD and SAVE go on.
    pub(crate) original: (u16, u16),
    pub(crate) basic: Basic,
    pub frames: u64,
}

/// Optional user ROMs.
#[derive(Default)]
pub struct RomSet<'a> {
    pub basic: Option<&'a [u8]>,
    pub kernal: Option<&'a [u8]>,
    pub chargen: Option<&'a [u8]>,
}

impl Machine {
    /// A machine with the built-in stand-in ROM and font.
    pub fn new() -> Self { Self::with_roms(&RomSet::default()) }

    /// BASIC and KERNAL are used only as a pair; the character ROM is separate
    /// (the built-in font stands in when it's absent).
    pub fn with_roms(roms: &RomSet) -> Self {
        let mut bus = C64Memory::new();
        let mut mode = RomMode::Stub;
        let mut original = (0, 0);
        match (roms.basic, roms.kernal) {
            (Some(b), Some(k)) if b.len() == BASIC_LEN && k.len() == KERNAL_LEN => {
                bus.load_basic_rom(b);
                bus.load_kernal_rom(k);
                mode = RomMode::Real;
                // LOAD and SAVE stop the CPU, see `kernal`. Both are a JMP in
                // the jump table; anything else is left alone.
                if k[0x1FD5] == 0x4C && k[0x1FD8] == 0x4C {
                    original = (u16::from_le_bytes([k[0x1FD6], k[0x1FD7]]), u16::from_le_bytes([k[0x1FD9], k[0x1FDA]]));
                    bus.ram[KERNAL_AT + 0x1FD5] = STOP;
                    bus.ram[KERNAL_AT + 0x1FD8] = STOP;
                }
            }
            _ => {
                bus.load_basic_rom(&vec![STOP; BASIC_LEN]);
                bus.load_kernal_rom(&rom_stub::kernal());
            }
        }
        match roms.chargen {
            Some(c) if c.len() == CHARGEN_LEN => bus.load_chargen_rom(c),
            _ => bus.load_chargen_rom(&rom_stub::builtin_font()),
        }
        let mut m = Machine {
            cpu: Cpu::new(),
            bus,
            keys: KeyQueue::default(),
            joystick: Joystick::new(),
            port: None,
            restore_frames: 0,
            guess: None,
            disk: None,
            files: Files::default(),
            mode,
            original,
            basic: Basic::default(),
            frames: 0,
        };
        m.cold_reset();
        m
    }

    /// The reset button: memory stays, everything starts again.
    pub fn reset(&mut self) {
        self.keys.clear();
        self.joystick.release();
        self.guess = None;
        self.bus.reset();
        self.cpu.clock = 0;
        self.cpu.reset(&mut self.bus);
        if self.mode == RomMode::Stub {
            self.stub_start();
        }
    }

    /// Off and on again.
    pub fn cold_reset(&mut self) {
        // Memory comes up in stripes, as it does on many machines.
        for (i, b) in self.bus.ram[2..0x1_0000].iter_mut().enumerate() {
            *b = if (i + 2) & 0x40 == 0 { 0 } else { 0xFF };
        }
        self.bus.vic.color_ram.fill(0);
        self.frames = 0;
        self.files = Files::default();
        self.reset();
    }

    /// Run to a time in this frame.
    fn run_until(&mut self, end: i32) {
        use crate::cpu::MemAccess;
        loop {
            if self.bus.limit() <= self.cpu.clock {
                self.bus.events(&mut self.cpu.clock);
            }
            if self.cpu.clock >= end {
                return;
            }
            if self.bus.nmi {
                self.bus.nmi = false;
                self.cpu.nmi(&mut self.bus);
            } else if self.bus.irq_line() && !self.cpu.halted {
                self.cpu.irq(&mut self.bus);
            }
            self.cpu.irq_due = false;
            let limit = self.bus.limit().min(end);
            self.cpu.run(&mut self.bus, limit);
            if self.cpu.halted && !self.trap() {
                // Stopped for good, but the picture goes on.
                self.cpu.clock = limit.max(self.cpu.clock);
            }
        }
    }

    fn end_frame(&mut self) {
        let clock = self.cpu.clock;
        self.bus.rebase(clock);
        self.cpu.clock -= vic::FRAME_CYCLES;
    }

    /// Run at least `cycles` cycles without touching the keys or the picture.
    pub fn run_cycles(&mut self, cycles: u32) {
        let draw = core::mem::replace(&mut self.bus.vic.draw, false);
        let mut left = cycles as i32;
        while left > 0 {
            let start = self.cpu.clock;
            self.run_until((start + left).min(vic::FRAME_CYCLES));
            left -= self.cpu.clock - start;
            if self.cpu.clock >= vic::FRAME_CYCLES {
                self.end_frame();
            }
        }
        self.bus.vic.draw = draw;
    }

    /// One frame, drawn.
    pub fn frame(&mut self) { self.run_frame(true); }

    /// One frame. Without `draw` everything happens except the picture, which
    /// stays as it was.
    pub fn run_frame(&mut self, draw: bool) {
        self.input();
        self.bus.vic.draw = draw;
        self.run_until(vic::FRAME_CYCLES);
        self.end_frame();
        self.frames += 1;
        if self.frames % 25 == 0 {
            // Half a second of what the program read.
            let w = core::mem::take(&mut self.bus.watch);
            if w.port2 >= 3 {
                self.guess = Some(1);
            } else if w.port1 >= 3 {
                self.guess = Some(0);
            }
        }
    }

    /// One instruction, or what stands in for one. The rest of the picture is drawn as it goes.
    pub fn step(&mut self) {
        self.bus.vic.draw = true;
        self.run_until(self.cpu.clock + 1);
        if self.cpu.clock >= vic::FRAME_CYCLES {
            self.end_frame();
            self.frames += 1;
        }
    }

    pub fn framebuffer(&self) -> &[u8] { &self.bus.vic.framebuffer }

    /// The joystick port (0 or 1) that the program has been seen reading.
    pub fn guessed_port(&self) -> Option<usize> { self.guess }

    /// Keys, joystick and RESTORE for the coming frame.
    fn input(&mut self) {
        if self.mode == RomMode::Stub && self.at_editor() {
            // Nobody but the prompt is reading: keys can come as fast as they are typed.
            while self.bus.ram[0xC6] < 10 {
                let Some(s) = self.keys.quick() else { break };
                self.typed_key(s);
            }
        }
        self.apply_key_edge();
        let stick = self.joystick.tick();
        self.bus.joystick = [0; 2];
        if let Some(p) = self.port {
            self.bus.joystick[p & 1] = stick;
        }
        self.bus.restore = self.restore_frames > 0;
        self.restore_frames = self.restore_frames.saturating_sub(1);
        self.bus.nmi_edge();
    }

    fn matrix(&mut self, s: Stroke, down: bool) {
        let mut set = |p: keyboard::MatrixPos| {
            let k = &mut self.bus.keys[p.col as usize & 7];
            *k = if down { *k & !(1 << p.row) } else { *k | 1 << p.row };
        };
        set(s.pos);
        if s.shift {
            set(keyboard::LSHIFT);
        }
    }

    fn apply_key_edge(&mut self) {
        match self.keys.tick() {
            Edge::None => {}
            Edge::Press(s) => self.matrix(s, true),
            Edge::Release(s) => self.matrix(s, false),
        }
    }

    /// Queue a key press from a Precursor character. Returns false if it has no mapping.
    pub fn press_char(&mut self, ch: char) -> bool { keyboard::map_key(ch).map(|s| self.keys.push(s)).is_some() }

    pub fn press(&mut self, s: Stroke) { self.keys.push(s); }

    #[cfg(test)]
    pub(crate) fn keys_idle(&self) -> bool { self.keys.is_idle() && self.bus.ram[0xC6] == 0 }

    /// Queue a C64 function key, 1 to 8.
    pub fn press_function(&mut self, n: u8) -> bool { keyboard::function_key(n).map(|s| self.keys.push(s)).is_some() }

    /// Push the joystick (see [`crate::memory::joy`]).
    pub fn push_stick(&mut self, what: u8) { self.joystick.press(what); }

    /// The RESTORE key, which interrupts whatever is running.
    pub fn press_restore(&mut self) { self.restore_frames = 3; }

    /// RUN/STOP held while RESTORE is hit: back to the prompt.
    pub fn press_stop_restore(&mut self) {
        self.press_char(keyboard::RUN_STOP_CHAR);
        self.press_restore();
    }

    /// Let go of all keys and the joystick.
    pub fn release_all(&mut self) {
        self.keys.clear();
        self.joystick.release();
        self.bus.keys = [0xFF; 8];
    }

    /// Reset and run until the machine is ready for a program. Returns false
    /// if that wasn't seen in the budget.
    pub fn boot(&mut self) -> bool {
        self.cold_reset();
        let mut left = BOOT_BUDGET_CYCLES as i32;
        while left > 0 && !self.cpu.halted {
            if self.at_prompt() {
                self.run_frame(true);
                return true;
            }
            self.run_cycles(2_000);
            left -= 2_000;
        }
        self.run_frame(true);
        false
    }

    fn at_prompt(&self) -> bool {
        match self.mode {
            RomMode::Real => KERNAL_IDLE.contains(&self.cpu.pc),
            RomMode::Stub => self.cpu.pc == rom_stub::IDLE,
        }
    }

    /// Boot, copy the program in and start it. See [`Start`].
    ///
    /// * Real ROMs, program at $0801: set the BASIC pointers and type `RUN`.
    /// * Programs with a `SYS` line, without ROMs: jump to its target.
    /// * Machine code elsewhere: jump to where it was loaded, or through the
    ///   output vector if the program put its own address there to start itself.
    /// * No ROMs, plain BASIC program: run by our own BASIC.
    pub fn launch_prg(&mut self, file: &[u8]) -> Result<Launched, LaunchError> {
        use crate::cpu::MemAccess;
        let prg = Prg::parse(file).map_err(LaunchError::Prg)?;
        let basic = prg.load == 0x0801;
        let sys = prg.sys_target();
        let (pokes, sys) = match prg.loader() {
            Some((pokes, target)) if sys.is_none() => (pokes, Some(target)),
            _ => (Vec::new(), sys),
        };
        let booted = self.boot();
        if self.mode == RomMode::Stub {
            // The words there are for when nothing runs, and so is the cursor.
            self.cursor_off();
            self.bus.ram[0x400..0x7E8].fill(32);
        }
        let at = prg.load as usize;
        self.bus.ram[at..at + prg.data.len()].copy_from_slice(prg.data);
        let end = prg.end() as u16;
        for a in [0x2D, 0x2F, 0x31, 0xAE] {
            self.bus.ram[a..a + 2].copy_from_slice(&end.to_le_bytes());
        }
        let how = if self.mode == RomMode::Stub && basic && sys.is_none() {
            self.run_program(end);
            Start::Run
        } else if basic && booted && self.mode == RomMode::Real {
            self.type_into_buffer(b"RUN\r");
            Start::Run
        } else {
            for (a, v) in pokes {
                self.bus.write(a, v, self.cpu.clock);
            }
            let covers = |a: usize| (at..prg.end() as usize - 1).contains(&a);
            let hooked = covers(0x326).then(|| u16::from_le_bytes([self.bus.ram[0x326], self.bus.ram[0x327]]));
            let target = sys.or(hooked).unwrap_or(prg.load);
            // A program that ends with RTS goes back to the prompt.
            let back = match self.mode {
                RomMode::Real => BASIC_WARM_START,
                RomMode::Stub => crate::basic::READY,
            } - 1;
            self.push((back >> 8) as u8);
            self.push(back as u8);
            self.cpu.pc = target;
            self.cpu.p &= !0x04; // the KERNAL leaves interrupts enabled
            Start::Jump(target)
        };
        Ok(Launched { load: prg.load, how, booted })
    }

    /// Put PETSCII text straight into the KERNAL keyboard buffer ($0277, count at $C6; 10 max).
    pub fn type_into_buffer(&mut self, text: &[u8]) {
        let n = text.len().min(10);
        self.bus.ram[0x0277..0x0277 + n].copy_from_slice(&text[..n]);
        self.bus.ram[0xC6] = n as u8;
    }

    /// Why the CPU stopped, if it did.
    pub fn halt_reason(&self) -> Option<String> {
        if !self.cpu.halted {
            return None;
        }
        let at = self.cpu.halt_pc;
        Some(if self.mode == RomMode::Stub && self.bus.is_rom(at) {
            format!("Stopped: this program uses the C64's own ROM (${at:04X}). Import your ROM files to run it.")
        } else {
            format!("Stopped: the program ran into ${:02X} at ${at:04X}, which jams the processor.", self.cpu.last_opcode)
        })
    }

    /// Has the program returned to the built-in prompt, with nothing left to do?
    pub fn finished(&self) -> bool { self.at_ready() && !self.has_program() }

    /// Read a byte as the CPU would, without disturbing anything.
    pub fn peek(&self, addr: u16) -> u8 { self.bus.peek(addr) }

    fn state(&mut self, s: &mut State) {
        let c = &mut self.cpu;
        for r in [&mut c.a, &mut c.x, &mut c.y, &mut c.sp, &mut c.p, &mut c.last_opcode] {
            s.u8(r);
        }
        s.u16(&mut c.pc);
        s.i32(&mut c.clock);
        s.bool(&mut c.halted);
        s.u16(&mut c.halt_pc);
        c.clock = c.clock.clamp(0, vic::FRAME_CYCLES);
        self.bus.state(s);
    }

    /// Everything needed to go on from here, compressed. ROMs and the disk
    /// aren't in it.
    pub fn save_state(&mut self) -> Vec<u8> {
        let mut s = State::writer();
        // Keys that are down now won't be when it is loaded.
        let held = (self.bus.keys, self.bus.joystick, self.bus.restore);
        self.state(&mut s);
        (self.bus.keys, self.bus.joystick, self.bus.restore) = held;
        let mut out = STATE_MAGIC.to_vec();
        out.push(self.mode as u8);
        out.extend(lz::compress(&s.finish()));
        out
    }

    /// Go on from a saved state. If it can't be used the machine is unchanged,
    /// and the answer says why.
    pub fn load_state(&mut self, saved: &[u8]) -> Result<(), &'static str> {
        const BROKEN: &str = "The saved game is damaged and can't be loaded.";
        if saved.len() < 5 || saved[..3] != STATE_MAGIC[..3] {
            return Err(BROKEN);
        }
        if saved[3] != STATE_MAGIC[3] {
            return Err("The saved game is from another version of this app.");
        }
        if saved[4] != self.mode as u8 {
            return Err(if self.mode == RomMode::Real {
                "This was saved without your ROM files, so it can't go on with them."
            } else {
                "This was saved with your BASIC and KERNAL. Import them to go on."
            });
        }
        let data = lz::expand(&saved[5..], 80_000).ok_or(BROKEN)?;
        // Same length as ours: then every field is there.
        let mut own = State::writer();
        self.state(&mut own);
        let own = own.finish();
        let mut s = State::reader(if data.len() == own.len() { &data } else { &own });
        self.state(&mut s);
        self.keys.clear();
        self.joystick.release();
        self.files = Files::default(); // open files aren't part of it
        self.basic = Basic::default();
        if data.len() == own.len() { Ok(()) } else { Err(BROKEN) }
    }
}

impl Default for Machine {
    fn default() -> Self { Self::new() }
}

/// Re-exported for the shell's drawing code.
pub use vic::{HEIGHT, WIDTH};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::MemAccess;

    /// A synthetic KERNAL (original code, not Commodore's): reset sets up the
    /// stack and VIC bank, then loops in the same place the stock ROM waits for
    /// keys. When the keyboard buffer is non-empty it copies the first byte to
    /// $07F8 and empties the buffer, so tests can see what was typed.
    fn fake_kernal() -> Vec<u8> {
        let mut k = vec![0xEAu8; 8192];
        let code: &[(u16, &[u8])] = &[
            // reset: SEI, CLD, LDX #$FF, TXS, CLI, JMP $E5CD
            (0xE000, &[0x78, 0xD8, 0xA2, 0xFF, 0x9A, 0x58, 0x4C, 0xCD, 0xE5]),
            // E5CD: LDA $C6; STA $CC; STA $0292; BEQ $E5CD
            (0xE5CD, &[0xA5, 0xC6, 0x85, 0xCC, 0x8D, 0x92, 0x02, 0xF0, 0xF7]),
            // E5D6: LDA $0277; STA $07F8; LDA #0; STA $C6; JMP $E5CD
            (0xE5D6, &[0xAD, 0x77, 0x02, 0x8D, 0xF8, 0x07, 0xA9, 0x00, 0x85, 0xC6, 0x4C, 0xCD, 0xE5]),
            // IRQ handler: RTI
            (0xFF48, &[0x40]),
        ];
        for (addr, bytes) in code {
            let o = (*addr - 0xE000) as usize;
            k[o..o + bytes.len()].copy_from_slice(bytes);
        }
        k[0x1FFC] = 0x00; // reset -> $E000
        k[0x1FFD] = 0xE0;
        k[0x1FFE] = 0x48; // IRQ -> $FF48
        k[0x1FFF] = 0xFF;
        k
    }

    fn real_machine() -> Machine {
        let basic = vec![0u8; 8192];
        let kernal = fake_kernal();
        Machine::with_roms(&RomSet { basic: Some(&basic), kernal: Some(&kernal), chargen: None })
    }

    fn basic_prg(body_len: usize) -> Vec<u8> {
        // 10 PRINT-ish: not a SYS line (token $99).
        let mut v = vec![0x01, 0x08, 0x0B, 0x08, 0x0A, 0x00, 0x99, 0x22, 0x41, 0x22, 0x00, 0x00, 0x00];
        v.resize(2 + body_len.max(11), 0);
        v
    }

    #[test]
    fn heap_allocation_keeps_struct_small() {
        assert!(std::mem::size_of::<Machine>() < 4096);
    }

    #[test]
    fn stub_machine_boots_and_draws_a_banner() {
        let mut m = Machine::new();
        assert!(m.boot(), "stub finishes initialisation");
        assert_ne!(m.bus.ram[0x0400 + 40 + 9], 0x20);
        assert!(m.framebuffer().iter().any(|&b| b != 0));
    }

    #[test]
    fn boots_real_rom_to_idle_loop() {
        let mut m = real_machine();
        assert_eq!(m.mode, RomMode::Real);
        assert!(m.boot());
        assert!(KERNAL_IDLE.contains(&m.cpu.pc));
    }

    // Regression for C-2: a BASIC PRG sets pointers, and RUN reaches the keyboard buffer
    // after the machine has booted (so BASIC's cold start can't discard the program).
    #[test]
    fn basic_prg_gets_pointers_and_run_in_keyboard_buffer() {
        let mut m = real_machine();
        let prg = basic_prg(20);
        let l = m.launch_prg(&prg).unwrap();
        assert_eq!(l.how, Start::Run);
        assert!(l.booted);
        let end = 0x0801u16 + (prg.len() - 2) as u16;
        assert_eq!((m.bus.ram[0x2D], m.bus.ram[0x2E]), (end as u8, (end >> 8) as u8));
        assert_eq!((m.bus.ram[0xAE], m.bus.ram[0xAF]), (end as u8, (end >> 8) as u8));
        assert_eq!(m.bus.ram[0xC6], 4);
        assert_eq!(&m.bus.ram[0x0277..0x027B], b"RUN\r");
        assert_eq!(m.bus.ram[0x0801], 0x0B, "program bytes copied");
        // The (fake) KERNAL consumes the buffer: the first typed byte lands at $07F8.
        m.run_cycles(5_000);
        assert_eq!(m.bus.ram[0x07F8], b'R');
        assert_eq!(m.bus.ram[0xC6], 0);
    }

    #[test]
    fn machine_code_prg_is_entered_at_its_load_address() {
        let mut m = real_machine();
        // LDA #$42; STA $0400; JMP *
        let prg = [0x00, 0xC0, 0xA9, 0x42, 0x8D, 0x00, 0x04, 0x4C, 0x05, 0xC0];
        let l = m.launch_prg(&prg).unwrap();
        assert_eq!(l.how, Start::Jump(0xC000));
        m.run_cycles(100);
        assert_eq!(m.bus.ram[0x0400], 0x42);
    }

    #[test]
    fn sys_stub_prg_jumps_to_its_target_without_basic() {
        // Stub machine, BASIC loader "10 SYS 2061" followed by code at $080D = 2061:
        // LDA #$07; STA $D020; JMP *
        let mut prg = vec![0x01, 0x08, 0x0B, 0x08, 0x0A, 0x00, 0x9E];
        prg.extend_from_slice(b"2061");
        prg.extend_from_slice(&[0x00, 0x00, 0x00]);
        assert_eq!(0x0801 + prg.len() - 2, 0x080D);
        prg.extend_from_slice(&[0xA9, 0x07, 0x8D, 0x20, 0xD0, 0x4C, 0x12, 0x08]);
        let mut m = Machine::new();
        let l = m.launch_prg(&prg).unwrap();
        assert_eq!(l.how, Start::Jump(2061));
        m.run_cycles(100);
        assert_eq!(m.bus.vic.border_color(), 7);
    }

    #[test]
    fn plain_basic_runs_without_roms() {
        let mut m = Machine::new();
        assert_eq!(m.launch_prg(&basic_prg(20)).unwrap().how, Start::Run);
    }

    #[test]
    fn bad_prg_is_reported() {
        let mut m = Machine::new();
        assert_eq!(m.launch_prg(&[1]), Err(LaunchError::Prg(PrgError::TooShort)));
    }

    #[test]
    fn partial_rom_set_falls_back_to_stub() {
        let basic = vec![0u8; 8192];
        let m = Machine::with_roms(&RomSet { basic: Some(&basic), kernal: None, chargen: None });
        assert_eq!(m.mode, RomMode::Stub);
        let m = Machine::with_roms(&RomSet { basic: Some(&basic[..100]), kernal: Some(&fake_kernal()), chargen: None });
        assert_eq!(m.mode, RomMode::Stub, "wrong size is rejected");
    }

    // The CIA timer interrupt is delivered level-triggered and acknowledged by reading $DC0D.
    #[test]
    fn timer_irq_is_delivered_and_acknowledged() {
        let mut m = real_machine();
        // Install an IRQ handler that bumps $0500 then reads $DC0D and returns:
        // INC $0500; LDA $DC0D; RTI
        let h = [0xEE, 0x00, 0x05, 0xAD, 0x0D, 0xDC, 0x40];
        let o = 0xFF48 - 0xE000;
        m.bus.ram[KERNAL_AT + o..KERNAL_AT + o + h.len()].copy_from_slice(&h);
        m.boot();
        m.bus.write(0xDC04, 200, 0);
        m.bus.write(0xDC05, 0, 0);
        m.bus.write(0xDC0D, 0x81, 0);
        m.bus.write(0xDC0E, 0x11, 0);
        m.run_cycles(1000);
        let n = m.bus.ram[0x0500];
        assert!((3..=6).contains(&n), "about 1000/201 interrupts, got {n}");
    }

    #[test]
    fn raster_wait_loop_terminates() {
        // Regression for C-9: LDA $D012; CMP #$80; BNE loop
        let mut m = Machine::new();
        m.boot();
        let code = [0xAD, 0x12, 0xD0, 0xC9, 0x80, 0xD0, 0xF9, 0x8D, 0x00, 0x06, 0x4C, 0x0A, 0xC0];
        m.bus.ram[0xC000..0xC000 + code.len()].copy_from_slice(&code);
        // STA $0600 stores A (== $80) once the raster reaches line 128.
        m.cpu.pc = 0xC000;
        m.cpu.p &= !0x04;
        m.run_cycles(20_000);
        assert_eq!(m.bus.ram[0x0600], 0x80);
    }

    #[test]
    fn jam_halts_with_a_reason() {
        let mut m = Machine::new();
        m.boot();
        m.bus.ram[0xC000] = 0x02;
        m.cpu.pc = 0xC000;
        m.run_cycles(100);
        assert!(m.cpu.halted);
        assert_eq!(m.halt_reason().unwrap(), "Stopped: the program ran into $02 at $C000, which jams the processor.");
        // Further frames don't run or panic.
        m.frame();
    }

    // Regression: calling a ROM routine that isn't there ran through zeros
    // (BRK) for ever with nothing on the screen.
    #[test]
    fn calling_a_missing_rom_routine_says_so() {
        let mut m = Machine::new();
        m.launch_prg(&[0x00, 0xC0, 0x20, 0x00, 0xE1, 0x60]).unwrap(); // JSR $E100
        m.frame();
        let why = m.halt_reason().unwrap();
        assert!(why.contains("ROM") && why.contains("$E100"), "{why}");
    }

    // Regression: RTS at the end of a program returned to whatever was on the stack.
    #[test]
    fn program_ending_in_rts_returns_to_the_prompt() {
        let mut m = Machine::new();
        m.launch_prg(&[0x00, 0xC0, 0xA9, 0x01, 0x8D, 0x00, 0x04, 0x60]).unwrap();
        assert!(!m.finished());
        for _ in 0..5 {
            m.frame();
        }
        assert_eq!((m.finished(), m.halt_reason(), m.bus.ram[0x0400]), (true, None, 1));
        let mut m = real_machine();
        m.launch_prg(&[0x00, 0xC0, 0x60]).unwrap();
        m.cpu.step(&mut m.bus);
        assert_eq!(m.cpu.pc, BASIC_WARM_START);
    }

    #[test]
    fn typed_keys_reach_the_matrix_with_release() {
        let mut m = Machine::new();
        assert!(m.press_char('a'));
        assert!(m.press_char('a'));
        assert!(!m.press_char('\u{F001}'));
        let mut transitions = 0;
        let mut last = m.bus.keys[1];
        for _ in 0..9 {
            m.apply_key_edge();
            if m.bus.keys[1] != last {
                transitions += 1;
                last = m.bus.keys[1];
            }
        }
        assert_eq!(transitions, 4, "down, up, down, up");
    }

    #[test]
    fn shifted_key_presses_left_shift_too() {
        let mut m = Machine::new();
        m.press_char('"');
        m.apply_key_edge();
        assert_eq!(m.bus.keys[1] & 0x80, 0, "left shift held");
        for _ in 0..3 {
            m.apply_key_edge();
        }
        assert_eq!(m.bus.keys[1] & 0x80, 0x80, "released");
    }

    #[test]
    fn frame_renders_and_counts() {
        let mut m = Machine::new();
        m.frame();
        assert_eq!(m.frames, 1);
        assert_eq!(m.framebuffer().len(), vic::FB_LEN);
    }

    /// A program at $C000 on the stand-in ROM.
    fn run(code: &[u8], frames: u32) -> Machine {
        let mut m = Machine::new();
        let mut prg = vec![0x00, 0xC0];
        prg.extend_from_slice(code);
        m.launch_prg(&prg).unwrap();
        for _ in 0..frames {
            m.frame();
        }
        m
    }

    fn screen(m: &Machine, at: usize, len: usize) -> Vec<u8> { m.bus.ram[0x400 + at..0x400 + at + len].to_vec() }

    #[test]
    fn the_stand_in_prints_and_reads_keys() {
        // LDA #$93; JSR $FFD2; LDA #'A'; JSR $FFD2; l: JSR $FFE4; BEQ l; JSR $FFD2; JMP l
        let mut m = run(
            &[0xA9, 0x93, 0x20, 0xD2, 0xFF, 0xA9, 0x41, 0x20, 0xD2, 0xFF, 0x20, 0xE4, 0xFF, 0xF0, 0xFB, 0x20, 0xD2, 0xFF, 0x4C, 0x0A, 0xC0],
            3,
        );
        assert_eq!(screen(&m, 0, 3), [1, 32, 32]);
        for c in "hi 1!".chars() {
            m.press_char(c);
        }
        for _ in 0..60 {
            m.frame();
        }
        assert_eq!(screen(&m, 0, 7), [1, 8, 9, 32, 0x31, 0x21, 32]);
    }

    #[test]
    fn a_program_can_hook_the_interrupt_and_go_on_to_the_kernal() {
        // SEI; LDA #<h; STA $0314; LDA #>h; STA $0315; CLI; JMP *; h: INC $0500; JMP $EA31
        let code = [0x78, 0xA9, 0x0F, 0x8D, 0x14, 0x03, 0xA9, 0xC0, 0x8D, 0x15, 0x03, 0x58, 0x4C, 0x0C, 0xC0, 0xEE, 0x00, 0x05, 0x4C, 0x31, 0xEA];
        let mut m = run(&code, 0);
        m.bus.ram[0x500] = 0;
        let t = m.bus.ram[0xA2];
        for _ in 0..50 {
            m.frame();
        }
        assert!((58..=61).contains(&m.bus.ram[0x500]), "60 a second: {}", m.bus.ram[0x500]);
        assert_eq!(m.bus.ram[0xA2].wrapping_sub(t), m.bus.ram[0x500]);
        assert_eq!(m.cpu.sp, 0xF8, "the stack is level");
    }

    fn disk() -> Disk {
        let mut d = Disk::blank(b"D");
        d.write(b"ONE", &[0x00, 0x60, 1, 2, 3]).unwrap();
        d
    }

    /// Calls SETLFS (device 8, secondary 1), SETNAM and LOAD, keeps the results at $0500.
    const LOADER: [u8; 45] = [
        0xA9, 1, 0xA2, 8, 0xA0, 1, 0x20, 0xBA, 0xFF, // SETLFS
        0xA9, 3, 0xA2, 0x2A, 0xA0, 0xC0, 0x20, 0xBD, 0xFF, // SETNAM
        0xA9, 0, 0x20, 0xD5, 0xFF, // LOAD
        0x8D, 0x00, 0x05, 0x8E, 0x01, 0x05, 0x8C, 0x02, 0x05, 0xA9, 0, 0x2A, 0x8D, 0x03, 0x05, // A, X, Y, C
        0x4C, 0x26, 0xC0, 0xEA, b'O', b'N', b'E',
    ];

    #[test]
    fn load_reads_the_disk_with_and_without_roms() {
        for real in [false, true] {
            let mut m = if real {
                // Only the jump table matters here; SETLFS and SETNAM in original code.
                let mut k = fake_kernal();
                for (a, c) in [
                    (0x1FBA, &[0x4C, 0x00, 0xE1][..]), (0x1FBD, &[0x4C, 0x07, 0xE1]), (0x1FD5, &[0x4C, 0x10, 0xE1]), (0x1FD8, &[0x4C, 0x10, 0xE1]),
                    (0x0100, &[0x85, 0xB8, 0x86, 0xBA, 0x84, 0xB9, 0x60]), (0x0107, &[0x85, 0xB7, 0x86, 0xBB, 0x84, 0xBC, 0x60]),
                    (0x0110, &[0xA9, 0x99, 0x38, 0x60]), // "our own LOAD": A = $99, carry set
                ] {
                    k[a..a + c.len()].copy_from_slice(c);
                }
                Machine::with_roms(&RomSet { basic: Some(&[0; 8192]), kernal: Some(&k), chargen: None })
            } else {
                Machine::new()
            };
            m.disk = Some(disk());
            let mut prg = vec![0x00, 0xC0];
            prg.extend_from_slice(&LOADER);
            m.launch_prg(&prg).unwrap();
            m.frame();
            assert_eq!(m.halt_reason(), None);
            assert_eq!(m.bus.ram[0x6000..0x6003], [1, 2, 3], "real {real}");
            assert_eq!((m.bus.ram[0x501], m.bus.ram[0x502], m.bus.ram[0x503]), (3, 0x60, 0));
            // Not there: error 4. No disk: 5, or whatever the ROM does.
            prg[0x2C] = b'X';
            m.launch_prg(&prg).unwrap();
            m.frame();
            assert_eq!((m.bus.ram[0x500], m.bus.ram[0x503]), (4, 1));
            m.disk = None;
            m.launch_prg(&prg).unwrap();
            m.frame();
            assert_eq!((m.bus.ram[0x500], m.bus.ram[0x503]), (if real { 0x99 } else { 5 }, 1));
        }
    }

    #[test]
    fn save_writes_the_disk() {
        let mut m = Machine::new();
        m.disk = Some(disk());
        m.boot();
        m.bus.ram[0x4000..0x4004].copy_from_slice(&[9, 8, 7, 6]);
        m.bus.ram[0x5000..0x5003].copy_from_slice(b"NEW");
        m.bus.ram[0xFB..0xFD].copy_from_slice(&[0x00, 0x40]);
        (m.bus.ram[0xBA], m.bus.ram[0xB7], m.bus.ram[0xBB], m.bus.ram[0xBC]) = (8, 3, 0x00, 0x50);
        (m.cpu.a, m.cpu.x, m.cpu.y) = (0xFB, 0x04, 0x40);
        (m.bus.ram[0x1FE], m.bus.ram[0x1FF], m.cpu.sp) = (0xCC, 0xE5, 0xFD);
        m.cpu.pc = 0xFFD8;
        m.run_cycles(3000);
        assert_eq!((m.cpu.pc, m.cpu.p & 1), (rom_stub::IDLE, 0));
        assert_eq!(m.disk.as_mut().unwrap().find(b"NEW"), Ok(vec![0x00, 0x40, 9, 8, 7, 6]));
    }

    #[test]
    fn joystick_goes_to_the_chosen_port_and_the_port_is_guessed() {
        // l: LDA $DC00; STA $0500; LDA $DC01; STA $0501; JMP l
        let code = [0xAD, 0x00, 0xDC, 0x8D, 0x00, 0x05, 0xAD, 0x01, 0xDC, 0x8D, 0x01, 0x05, 0x4C, 0x00, 0xC0];
        let mut m = run(&code, 30);
        assert_eq!(m.guessed_port(), Some(1));
        m.port = Some(1);
        m.push_stick(crate::memory::joy::LEFT);
        m.frame();
        assert_eq!(m.bus.ram[0x500] & 0x1F, 0x1B);
        m.port = Some(0);
        m.frame();
        assert_eq!((m.bus.ram[0x500] & 4, m.bus.ram[0x501] & 0x1F), (4, 0x1B));
    }

    #[test]
    fn restore_and_cia2_interrupt_even_with_interrupts_off() {
        // SEI; LDA #<h; STA $0318; LDA #>h; STA $0319; JMP *; h: INC $0500; RTI
        let code = [0x78, 0xA9, 0x0E, 0x8D, 0x18, 0x03, 0xA9, 0xC0, 0x8D, 0x19, 0x03, 0x4C, 0x0B, 0xC0, 0xEE, 0x00, 0x05, 0x40];
        let mut m = run(&code, 2);
        m.bus.ram[0x500] = 0;
        m.press_restore();
        for _ in 0..6 {
            m.frame();
        }
        assert_eq!(m.bus.ram[0x500], 1);
        for (a, v) in [(0xDD04, 0x00), (0xDD05, 0x10), (0xDD0D, 0x81), (0xDD0E, 0x19)] {
            m.bus.write(a, v, 0); // one shot
        }
        for _ in 0..3 {
            m.frame();
        }
        assert_eq!(m.bus.ram[0x500], 2);
    }

    #[test]
    fn speed_is_pal() {
        // Raster interrupt handler counts frames; timer A counts cycles between two of them.
        assert_eq!(CYCLES_PER_FRAME * 50, 982_800);
        let mut m = run(&[0xEE, 0x00, 0x05, 0x4C, 0x00, 0xC0], 0); // INC (6), JMP (3)
        m.bus.write(0xD011, 0x0B, 0); // screen off: no cycles stolen
        m.frame();
        m.bus.ram[0x500] = 0;
        m.bus.write(0xDC0D, 0x7F, 0);
        m.frame();
        assert!((19656 / 9 % 256 - 1..=19656 / 9 % 256 + 1).contains(&(m.bus.ram[0x500] as i32)), "{}", m.bus.ram[0x500]);
    }

    #[test]
    fn a_saved_state_goes_on_exactly_as_the_original_does() {
        for b in crate::programs::BUILTINS {
            let mut m = Machine::new();
            m.launch_prg(&b.file()).unwrap();
            for i in 0..150 {
                if i == 100 {
                    m.press_char(' ');
                }
                m.frame();
            }
            m.release_all();
            let saved = m.save_state();
            assert!(saved.len() < 60_000, "{} {}", b.name, saved.len());
            let mut other = Machine::new();
            other.load_state(&saved).unwrap();
            for _ in 0..100 {
                m.frame();
                other.frame();
            }
            assert!(m.framebuffer() == other.framebuffer(), "{}", b.name);
            assert!(m.bus.ram[..] == other.bus.ram[..], "{}", b.name);
            assert_eq!((m.cpu.pc, m.cpu.clock), (other.cpu.pc, other.cpu.clock));
        }
    }

    #[test]
    fn damaged_states_are_refused_or_harmless() {
        let mut m = Machine::new();
        m.launch_prg(crate::programs::BUILTINS[0].prg).unwrap();
        m.frame();
        let good = m.save_state();
        let ram = m.bus.ram.to_vec();
        assert!(m.load_state(&good[..good.len() / 2]).is_err());
        assert!(m.load_state(b"").is_err() && m.load_state(b"C64").is_err() && m.load_state(b"C64\x01\x00").is_err());
        assert!(m.load_state(b"C64\x07\x00aaaa").unwrap_err().contains("another version"));
        assert!(m.load_state(b"C64\x01\x01aaaa").unwrap_err().contains("BASIC and KERNAL"));
        assert!(m.bus.ram[..] == ram[..], "unchanged");
        let mut seed = 7u32;
        for _ in 0..200 {
            let mut bad = good.clone();
            for _ in 0..4 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let i = 5 + (seed >> 8) as usize % (bad.len() - 5);
                bad[i] = (seed >> 3) as u8;
            }
            if m.load_state(&bad).is_ok() {
                m.frame();
                m.frame();
            }
        }
    }

    /// Random bytes everywhere, chips included: nothing may panic or hang.
    #[test]
    fn random_programs_and_files_never_panic() {
        let mut seed = 0x1234_5678u32;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let mut m = Machine::new();
        for round in 0..400 {
            let len = 3 + rnd() as usize % if round % 8 == 0 { 60_000 } else { 600 };
            let mut prg: Vec<u8> = (0..len).map(|_| rnd() as u8).collect();
            if round % 2 == 0 {
                (prg[0], prg[1]) = (0x00, 0x10); // somewhere sensible
                // Lots of writes to the chips.
                for p in prg[2..].chunks_exact_mut(5) {
                    let r = rnd();
                    let io = [0xD0, 0xD0, 0xD0, 0xDC, 0xDD, 0xD4][r as usize % 6];
                    p.copy_from_slice(&[0xA9, (r >> 8) as u8, 0x8D, (r >> 16) as u8 & 0x3F, io]);
                }
            }
            if m.launch_prg(&prg).is_ok() {
                for i in 0..4 {
                    m.run_frame(i % 2 == 0);
                }
                assert!((0..20_000).contains(&m.cpu.clock), "{}", m.cpu.clock);
            }
        }
    }
}
