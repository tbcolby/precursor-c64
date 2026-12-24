//! A BASIC of our own.
//!
//! Written from how the language is documented to behave, not from anybody's
//! ROM: what the words mean, how a program lies in memory, which numbers its
//! words are stored as. So programs written for the C64 run, and programs that
//! look at their own memory find what they expect: the program from $0801, the
//! variables after it, texts from the top down, loops on the processor's stack.
//!
//! The processor stops at an address in the BASIC ROM's place, one statement is
//! done here, and the processor goes on, so interrupts keep their time. Nothing
//! that matters is kept outside the C64's memory: a saved place holds a running
//! BASIC program like any other.

pub mod float;
pub mod lessons;
pub mod samples;
mod store;
mod trouble;
mod value;
pub mod words;

pub use trouble::Trouble;
pub(crate) use value::SYS_USR;
use trouble::Trouble::*;
use value::Value;
use words::*;

use crate::disk::DiskError;
use crate::files;
use crate::machine::{Machine, RomMode};
use crate::rom_stub::IDLE;

/// The processor stops here to run the next statement,
pub(crate) const RUN_ON: u16 = 0xA7AE;
/// when a SYS comes back,
pub(crate) const SYS_BACK: u16 = 0xE147;
/// while INPUT waits for a line,
pub(crate) const ASK: u16 = 0xA560;
/// for the next line of LIST,
pub(crate) const LISTING: u16 = 0xA6C9;
/// and to say READY.
pub(crate) const READY: u16 = 0xA474;

/// Where a line typed without a number is kept.
pub(crate) const BUFFER: usize = 0x200;
/// Marks on the stack.
const FOR_MARK: u8 = 0x81;
const FOR_LEN: usize = 18;
const GOSUB_LEN: usize = 5;
/// The top of the stack while BASIC runs.
const STACK: u8 = 0xFA;
/// Brackets and functions within each other.
const DEEPEST: u8 = 24;

type Done<T = ()> = Result<T, Trouble>;

#[derive(Default)]
pub(crate) struct Basic {
    /// Cycles that the last statement still has to take.
    debt: i32,
    /// Where it is being read.
    p: usize,
    depth: u8,
    /// When it began.
    since: i32,
    /// What went wrong last, and in which line.
    trouble: Option<(Trouble, Option<u16>)>,
}

impl Basic {
    /// For [`crate::past`]. Trouble that was over is forgotten.
    pub(crate) fn exact(&mut self, s: &mut crate::state::State) {
        s.i32(&mut self.debt);
        let mut p = self.p as u32;
        s.u32(&mut p);
        self.p = p as usize;
        s.u8(&mut self.depth);
        s.i32(&mut self.since);
        let mut t = self.trouble.is_some();
        s.bool(&mut t);
        self.trouble = self.trouble.filter(|_| t);
    }
}

/// PETSCII from what a Precursor or a file writes.
pub fn petscii(s: &str) -> Vec<u8> {
    s.chars()
        .filter_map(|c| match c {
            'a'..='z' => Some(c.to_ascii_uppercase() as u8),
            ' '..='_' => Some(c as u8),
            '\u{3C0}' => Some(PI),
            '\u{80}'..='\u{FF}' => Some(c as u32 as u8),
            _ => None,
        })
        .collect()
}

impl Machine {
    /// If BASIC stopped with trouble: what it means, in plain words.
    pub fn advice(&self) -> Option<String> {
        let (t, line) = self.basic.trouble?;
        Some(match line {
            Some(n) => format!("Line {n}: {}", t.advice()),
            None => t.advice().to_string(),
        })
    }

    /// What went wrong last, and in which line. Gone with the next thing typed.
    pub fn trouble(&self) -> Option<(Trouble, Option<u16>)> { self.basic.trouble }

    /// Does somebody have to type a line now, for READY or for INPUT? Always no
    /// with ROMs, which have a prompt of their own.
    pub fn at_editor(&self) -> bool { self.at_ready() || self.mode == RomMode::Stub && self.cpu.pc == ASK }

    pub fn at_ready(&self) -> bool { self.mode == RomMode::Stub && self.cpu.pc == IDLE }

    /// Is this a place in the ROMs where the app does the work itself?
    pub fn is_stand_in(&self, at: u16) -> bool { self.mode == RomMode::Stub && self.bus.is_rom(at) }

    pub fn stand_in(&self, at: u16) -> &'static str {
        match at {
            IDLE => "READY, waiting for a line",
            ASK => "INPUT, waiting for a line",
            RUN_ON | SYS_BACK => "BASIC, the next statement",
            LISTING => "BASIC, the next line of LIST",
            READY => "BASIC, READY",
            _ => "our stand-in for the ROM",
        }
    }

    /// Is there a BASIC program in memory, more than a line that starts machine code?
    pub(crate) fn has_program(&self) -> bool {
        let r = &self.bus.ram;
        r[0x800] == 0 && self.word(0x2B) == 0x801 && self.word(0x2D) > 0x803 && r[0x802] == 8 && r[0x805] != 0x9E
    }

    /// Type and enter a whole line at the prompt, below what is being typed.
    pub fn command(&mut self, line: &str) -> bool {
        if !self.at_ready() {
            return false;
        }
        self.cursor_off();
        self.fresh_line();
        self.say(&format!("{line:39}\r"));
        self.typed(petscii(line));
        true
    }

    pub(crate) fn owe(&mut self, cycles: i32) { self.basic.debt += cycles; }

    /// The processor has stopped at one of our addresses.
    pub(crate) fn basic_trap(&mut self, pc: u16) {
        self.cpu.pc = pc;
        if self.basic.debt > 0 {
            // A statement takes as long as it should, but interrupts don't wait for its end.
            let part = self.basic.debt.min(self.quiet_for(400));
            self.basic.debt -= part + 2; // the trap itself takes 2
            self.cpu.clock += part;
            return;
        }
        self.basic.since = self.cpu.clock;
        match pc {
            READY => self.ready(),
            LISTING => self.list_one(),
            SYS_USR => {} // seen by call_usr
            SYS_BACK => {
                let r = [self.cpu.a, self.cpu.x, self.cpu.y, self.cpu.p];
                self.bus.ram[0x30C..0x310].copy_from_slice(&r);
                self.cpu.p &= !8;
                self.cpu.pc = RUN_ON;
            }
            _ => {
                let r = self.statement();
                self.settle(r);
            }
        }
        // What it printed takes time too, and interrupts don't wait for that either.
        self.basic.debt += self.cpu.clock - self.basic.since;
        self.cpu.clock = self.basic.since;
    }

    /// After a statement, or whatever else can go wrong.
    pub(crate) fn settle(&mut self, r: Done) {
        if let Err(t) = r {
            self.report(t);
        }
    }

    fn report(&mut self, t: Trouble) {
        let line = (!self.direct()).then(|| self.word(0x39));
        self.basic.trouble = Some((t, line));
        self.files.deselect(self.disk.as_mut());
        self.fresh_line();
        let sign = if t == Stopped { "" } else { "?" };
        let place = line.map_or(String::new(), |n| format!(" IN {n}"));
        self.say(&format!("{sign}{}{place}\r", t.short()));
        if t != Stopped {
            self.set_word(0x3D, 0); // CONT can't
        }
        self.cpu.sp = STACK;
        self.cpu.pc = READY;
    }

    pub(crate) fn has_our_basic(&self) -> bool { self.mode == RomMode::Stub }

    /// As with RUN/STOP, but at once, and to the prompt.
    pub(crate) fn stop_basic(&mut self) {
        self.basic.debt = 0;
        self.report(Stopped);
        for _ in 0..200 {
            if self.at_ready() {
                break;
            }
            self.run_cycles(500);
        }
    }

    fn ready(&mut self) {
        self.files.deselect(self.disk.as_mut());
        if !self.direct() {
            self.set_word(0x3B, self.word(0x39)); // for CONT
        }
        *self.ram(0x3A) = 0xFF;
        self.fresh_line();
        self.say("READY\r");
        self.cpu.sp = STACK;
        self.cpu.p &= !0x0C;
        self.cpu.pc = IDLE;
    }

    /// The last statement still has to take its time.
    pub(crate) fn owes(&self) -> bool { self.basic.debt > 0 }

    fn direct(&self) -> bool { self.bus.ram[0x3A] == 0xFF }

    pub(crate) fn say(&mut self, s: &str) { s.bytes().for_each(|c| self.print(c)) }

    fn fresh_line(&mut self) {
        if self.bus.ram[0xD3] != 0 {
            self.print(13);
        }
    }

    /// To the screen, or the file that output goes to.
    fn put(&mut self, c: u8) {
        if self.files.writing() {
            self.files.write(c);
            self.owe(60);
        } else {
            self.print(c);
        }
    }

    // ---- reading the program -------------------------------------------------

    /// 0, the end of a line, beyond the end of the memory.
    fn byte(&self) -> u8 { if self.basic.p < 0xFFF0 { self.bus.ram[self.basic.p] } else { 0 } }

    /// The next byte that isn't a space, without going past it.
    fn look(&mut self) -> u8 {
        while self.byte() == b' ' {
            self.basic.p += 1;
        }
        self.byte()
    }

    fn take(&mut self) -> u8 {
        let c = self.look();
        if c != 0 {
            self.basic.p += 1;
        }
        c
    }

    fn eat(&mut self, c: u8) -> bool {
        let yes = self.look() == c;
        self.basic.p += yes as usize;
        yes
    }

    fn need(&mut self, c: u8) -> Done { if self.eat(c) { Ok(()) } else { Err(Unreadable) } }

    fn at_end(&mut self) -> bool { matches!(self.look(), 0 | b':') }

    /// A line number. Without digits it is 0, as documented.
    fn line_number(&mut self) -> Done<u16> {
        let mut n = 0u32;
        while self.look().is_ascii_digit() {
            n = n * 10 + (self.take() - b'0') as u32;
            if n > 63999 {
                return Err(Unreadable);
            }
        }
        Ok(n as u16)
    }

    /// Past the end of this statement, or of the line.
    fn skip(&mut self, line: bool) {
        let mut quoted = false;
        loop {
            match self.byte() {
                0 => return,
                b':' if !quoted && !line => return,
                b'"' => quoted = !quoted,
                _ => {}
            }
            self.basic.p += 1;
        }
    }

    // ---- statements ----------------------------------------------------------

    /// Do the next one. The text pointer is at the end of the one before.
    fn statement(&mut self) -> Done {
        if self.bus.ram[0x91] == 0x7F || self.bus.keys[7] & 0x80 == 0 {
            // Wait until it is let go, or it stops the next thing too.
            *self.ram(0x91) = 0xFF;
            *self.ram(0xC6) = 0;
            self.basic.p = self.word(0x7A) as usize;
            if !self.direct() {
                self.set_word(0x3D, self.basic.p as u16);
            }
            return Err(Stopped);
        }
        self.basic.p = self.word(0x7A) as usize;
        let c = self.look();
        if self.basic.p != BUFFER - 1 {
            match c {
                0 if self.direct() => {
                    self.cpu.pc = READY;
                    return Ok(());
                }
                0 => {
                    let p = self.basic.p + 1;
                    if p > 0xFFF0 || self.word(p) >> 8 == 0 {
                        self.set_word(0x3D, 0);
                        self.cpu.pc = READY;
                        return Ok(());
                    }
                    let n = self.word(p + 2);
                    self.set_word(0x39, n);
                    self.basic.p = p + 3;
                }
                b':' => {}
                _ => return Err(Unreadable),
            }
        }
        if !self.direct() {
            // Where CONT and a second try at INPUT begin.
            self.set_word(0x3D, self.word(0x7A));
        }
        self.basic.p += 1;
        self.basic.depth = 0;
        let start = self.basic.p;
        self.cpu.pc = RUN_ON;
        self.execute()?;
        self.set_word(0x7A, self.basic.p as u16);
        self.owe(250 + 35 * self.basic.p.abs_diff(start).min(80) as i32);
        Ok(())
    }

    fn execute(&mut self) -> Done {
        let c = self.look();
        if c < 0x80 {
            return if c == 0 || c == b':' { Ok(()) } else { self.assign() };
        }
        self.basic.p += 1;
        match c {
            0x80 => {
                self.cpu.pc = READY; // END
                self.set_word(0x3D, self.basic.p as u16);
            }
            0x81 => self.start_loop()?,
            0x82 => self.next()?,
            0x83 => self.skip(false),
            0x84 => self.input_file()?,
            0x85 => self.ask_for()?,
            0x86 => loop {
                self.dim()?;
                if !self.eat(b',') {
                    break;
                }
            },
            0x87 => self.read()?,
            0x88 => self.assign()?,
            GOTO => self.goto()?,
            0x8A => {
                if self.at_end() {
                    self.clear();
                    self.basic.p = self.word(0x2B) as usize - 1;
                } else {
                    let n = self.line_number()?;
                    self.clear();
                    self.jump(n)?;
                }
                self.basic.trouble = None;
                *self.ram(0x3A) = 0;
            }
            0x8B => self.if_then()?,
            0x8C => self.set_word(0x41, self.word(0x2B) - 1),
            GOSUB => self.gosub()?,
            0x8E => self.come_back()?,
            REM => self.skip(true),
            0x90 => {
                self.set_word(0x3D, self.basic.p as u16);
                return Err(Stopped);
            }
            0x91 => self.on()?,
            0x92 => {
                let (at, mask) = (self.address()?, { self.need(b',')?; self.small()? });
                let flip = if self.eat(b',') { self.small()? } else { 0 };
                if (self.peek_at(at) ^ flip) & mask == 0 {
                    // Look again later.
                    self.basic.p = self.word(0x7A) as usize;
                    if self.basic.p == BUFFER - 1 {
                        self.basic.debt += 100;
                    }
                }
            }
            0x93 => self.load_file(false)?,
            0x94 => self.save_file()?,
            0x95 => self.load_file(true)?,
            0x96 => self.define()?,
            0x97 => {
                let at = self.address()?;
                self.need(b',')?;
                let v = self.small()?;
                self.poke(at, v);
            }
            PRINT_FILE => {
                let n = self.small()?;
                if !self.at_end() {
                    self.need(b',')?;
                }
                self.output_to(n)?;
                let r = self.print_items();
                self.files.deselect(self.disk.as_mut());
                r?;
            }
            PRINT => self.print_items()?,
            0x9A => {
                let at = self.word(0x3D);
                if !self.direct() || at < 0x300 {
                    return Err(CantGoOn);
                }
                self.basic.p = at as usize;
                self.set_word(0x39, self.word(0x3B));
                self.basic.trouble = None;
            }
            0x9B => self.list()?,
            0x9C => self.clear(),
            0x9D => {
                let n = self.small()?;
                if self.eat(b',') {
                    self.output_to(n)?;
                    self.print_items()?;
                } else {
                    self.output_to(n)?;
                }
            }
            0x9E => {
                let at = self.address()?;
                self.set_word(0x7A, self.basic.p as u16);
                for b in (SYS_BACK - 1).to_be_bytes() {
                    self.push(b);
                }
                let r: [u8; 4] = self.bus.ram[0x30C..0x310].try_into().unwrap_or_default();
                (self.cpu.a, self.cpu.x, self.cpu.y) = (r[0], r[1], r[2]);
                self.cpu.p = r[3] & !0x1C | self.cpu.p & 4 | 0x20;
                self.cpu.pc = at;
            }
            0x9F => self.open()?,
            0xA0 => {
                let n = self.small()?;
                self.files.close(self.disk.as_mut(), n);
                *self.ram(0x98) = self.files.count();
                while self.eat(b',') {
                    self.value()?;
                }
            }
            0xA1 => self.get()?,
            0xA2 => {
                let p = self.word(0x2B) as usize;
                self.bus.ram[p - 1..p + 2].fill(0);
                self.set_word(0x2D, p as u16 + 2);
                self.clear();
                self.set_word(0x3D, 0);
                self.cpu.pc = READY;
            }
            GO => {
                self.need(TO)?;
                self.goto()?;
            }
            _ => return Err(Unreadable),
        }
        Ok(())
    }

    fn assign(&mut self) -> Done {
        let place = self.place()?;
        self.need(EQUAL)?;
        let v = self.value()?;
        self.set(place, v)
    }

    /// Go to a line: from here on if it comes later.
    fn jump(&mut self, n: u16) -> Done {
        let (at, there) = self.find_line(n);
        if !there {
            return Err(NoLine);
        }
        self.owe(((at - self.word(0x2B) as usize) as i32 * 2).min(3000));
        self.basic.p = at - 1;
        *self.ram(0x3A) = 0;
        Ok(())
    }

    fn goto(&mut self) -> Done {
        let n = self.line_number()?;
        self.jump(n)
    }

    fn gosub(&mut self) -> Done {
        let n = self.line_number()?;
        self.skip(false);
        let back = [&[GOSUB][..], &self.bus.ram[0x39..0x3B], &(self.basic.p as u16).to_le_bytes()].concat();
        self.jump(n)?;
        self.stack(&back)
    }

    /// Put something on the processor's stack.
    fn stack(&mut self, b: &[u8]) -> Done {
        let sp = self.cpu.sp as usize;
        if sp < b.len() + 0x3E {
            return Err(Full);
        }
        let at = 0x101 + sp - b.len();
        self.bus.ram[at..at + b.len()].copy_from_slice(b);
        self.cpu.sp = (sp - b.len()) as u8;
        Ok(())
    }

    fn top(&self) -> usize { 0x101 + self.cpu.sp as usize }

    fn come_back(&mut self) -> Done {
        loop {
            let at = self.top();
            match self.bus.ram[at] {
                FOR_MARK if at + FOR_LEN <= 0x200 => self.cpu.sp += FOR_LEN as u8,
                GOSUB if at + GOSUB_LEN <= 0x200 => {
                    self.set_word(0x39, self.word(at + 1));
                    self.basic.p = self.word(at + 3) as usize;
                    self.cpu.sp += GOSUB_LEN as u8;
                    return Ok(());
                }
                _ => return Err(NoGosub),
            }
        }
    }

    /// The FOR of a variable (of any, for 0), if it is above the last GOSUB.
    fn running_loop(&self, var: u16) -> Option<usize> {
        let mut at = self.top();
        while at + FOR_LEN <= 0x200 && self.bus.ram[at] == FOR_MARK {
            if var == 0 || self.word(at + 1) == var {
                return Some(at);
            }
            at += FOR_LEN;
        }
        None
    }

    fn start_loop(&mut self) -> Done {
        let place = self.place()?;
        let store::Place::Number(var) = place else { return Err(Unreadable) };
        self.need(EQUAL)?;
        let from = self.number()?;
        self.set(place, Value::Number(from))?;
        self.need(TO)?;
        let to = self.number()?;
        let step = if self.eat(STEP) { self.number()? } else { 1.0 };
        if let Some(at) = self.running_loop(var as u16) {
            self.cpu.sp = (at + FOR_LEN - 0x101) as u8;
        }
        let sign = (step > 0.0) as u8 | ((step < 0.0) as u8) << 7;
        let entry = [
            &[FOR_MARK][..],
            &(var as u16).to_le_bytes(),
            &float::pack(step),
            &[sign],
            &float::pack(to),
            &self.bus.ram[0x39..0x3B],
            &(self.basic.p as u16).to_le_bytes(),
        ]
        .concat();
        self.stack(&entry)
    }

    fn next(&mut self) -> Done {
        loop {
            let var = if self.at_end() {
                0
            } else {
                match self.place()? {
                    store::Place::Number(a) => a as u16,
                    _ => return Err(Unreadable),
                }
            };
            let at = self.running_loop(var).ok_or(NoFor)?;
            let five = |m: &Machine, a: usize| float::unpack(m.bus.ram[a..a + 5].try_into().unwrap_or_default());
            let var = self.word(at + 1) as usize;
            let (step, to) = (five(self, at + 3), five(self, at + 9));
            let v = float::fit(five(self, var) + step).ok_or(TooLarge)?;
            self.bus.ram[var..var + 5].copy_from_slice(&float::pack(v));
            self.owe(750);
            // With a step of 0 it goes on until the variable is there.
            let over = if step > 0.0 { v > to } else if step < 0.0 { v < to } else { v == to };
            if !over {
                self.cpu.sp = (at - 0x101) as u8;
                self.set_word(0x39, self.word(at + 14));
                self.basic.p = self.word(at + 16) as usize;
                return Ok(());
            }
            self.cpu.sp = (at + FOR_LEN - 0x101) as u8;
            if !self.eat(b',') {
                return Ok(());
            }
        }
    }

    fn if_then(&mut self) -> Done {
        let yes = match self.value()? {
            Value::Number(n) => n != 0.0,
            Value::Text(t) => !t.is_empty(),
        };
        if self.look() != GOTO {
            self.need(THEN)?;
        } else if yes {
            return self.execute();
        }
        if !yes {
            self.skip(true);
        } else if self.look().is_ascii_digit() {
            return self.goto();
        } else {
            return self.execute();
        }
        Ok(())
    }

    fn on(&mut self) -> Done {
        let mut n = self.small()?;
        let sub = match self.take() {
            GOTO => false,
            GOSUB => true,
            GO if self.eat(TO) => false,
            _ => return Err(Unreadable),
        };
        loop {
            n = n.wrapping_sub(1);
            if n == 0 {
                return if sub { self.gosub() } else { self.goto() };
            }
            self.line_number()?;
            if !self.eat(b',') {
                return Ok(());
            }
        }
    }

    /// FN and a name, for DEF and for using it.
    fn function_name(&mut self) -> Done<[u8; 2]> {
        let (name, kind) = self.name()?;
        if kind != store::Kind::Number {
            return Err(Mixed);
        }
        Ok([name[0] | 0x80, name[1]])
    }

    fn define(&mut self) -> Done {
        if self.direct() {
            return Err(OnlyInProgram);
        }
        self.need(FN)?;
        let name = self.function_name()?;
        self.need(b'(')?;
        let store::Place::Number(var) = self.place()? else { return Err(Mixed) };
        self.need(b')')?;
        self.need(EQUAL)?;
        let at = self.variable(name)?;
        let body = (self.basic.p as u16).to_le_bytes();
        let var = (var as u16).to_le_bytes();
        self.bus.ram[at..at + 5].copy_from_slice(&[body[0], body[1], var[0], var[1], 0]);
        self.skip(false);
        Ok(())
    }

    // ---- printing ------------------------------------------------------------

    fn print_items(&mut self) -> Done {
        let mut line = true;
        while !self.at_end() {
            line = false;
            let c = self.look();
            match c {
                b';' => self.basic.p += 1,
                b',' => {
                    self.basic.p += 1;
                    let n = 10 - self.column() % 10;
                    (0..n).for_each(|_| self.put(if self.files.writing() { b' ' } else { 29 }));
                }
                TAB | SPC => {
                    self.basic.p += 1;
                    let n = self.small()?;
                    self.need(b')')?;
                    let n = if c == TAB { n.saturating_sub(self.column()) } else { n };
                    (0..n).for_each(|_| self.put(if self.files.writing() { b' ' } else { 29 }));
                }
                _ => {
                    match self.value()? {
                        Value::Number(n) => {
                            let t = float::text(n);
                            if n >= 0.0 {
                                self.put(b' ');
                            }
                            t.bytes().for_each(|c| self.put(c));
                            self.put(if self.files.writing() { b' ' } else { 29 });
                            self.owe(2500);
                        }
                        Value::Text(t) => t.iter().for_each(|&c| self.put(c)),
                    }
                    line = true;
                    continue;
                }
            }
        }
        if line {
            self.put(13);
        }
        Ok(())
    }

    fn column(&self) -> u8 { self.bus.ram[0xD3] % 40 }

    // ---- reading -------------------------------------------------------------

    fn read(&mut self) -> Done {
        loop {
            let place = self.place()?;
            let back = self.basic.p;
            let item = self.next_data();
            let line = self.word(0x39);
            let set = item.and_then(|t| {
                let number = place.is_number();
                self.parse_item(&t, number).ok_or(NotANumber).and_then(|v| self.set(place, v))
            });
            self.basic.p = back;
            if let Err(t) = set {
                if t == NotANumber {
                    // The mistake is in the DATA.
                    self.set_word(0x39, self.word(0x3F));
                    let r = Err(t);
                    self.set_word(0x3D, line);
                    return r;
                }
                return Err(t);
            }
            if !self.eat(b',') {
                return Ok(());
            }
        }
    }

    /// What is between two commas in the DATA.
    fn next_data(&mut self) -> Done<Vec<u8>> {
        self.basic.p = self.word(0x41) as usize;
        if self.look() != b',' {
            // Go on to the next DATA.
            loop {
                self.skip(false);
                if self.byte() == 0 {
                    let p = self.basic.p + 1;
                    if p > 0xFFF0 || self.word(p) >> 8 == 0 {
                        return Err(NoData);
                    }
                    self.set_word(0x3F, self.word(p + 2));
                    self.basic.p = p + 3;
                }
                self.basic.p += 1;
                self.owe(40);
                match self.look() {
                    DATA => break,
                    REM => self.skip(true),
                    _ => {}
                }
            }
        }
        self.basic.p += 1;
        let item = self.item();
        self.set_word(0x41, self.basic.p as u16);
        Ok(item)
    }

    /// A text in quotes, or everything up to a comma or colon.
    fn item(&mut self) -> Vec<u8> {
        let mut t = Vec::new();
        let quoted = self.look() == b'"';
        self.basic.p += quoted as usize;
        loop {
            match self.byte() {
                0 => break,
                b'"' if quoted => {
                    self.basic.p += 1;
                    self.look();
                    break;
                }
                b',' | b':' if !quoted => break,
                c => t.push(c),
            }
            self.basic.p += 1;
        }
        t
    }

    fn parse_item(&self, t: &[u8], number: bool) -> Option<Value> {
        if !number {
            return Some(Value::Text(t.to_vec()));
        }
        let (sign, digits) = match t.first() {
            Some(b'-' | &MINUS) => (-1.0, &t[1..]),
            Some(b'+' | &PLUS) => (1.0, &t[1..]),
            _ => (1.0, t),
        };
        let (n, len) = float::read(|i| digits.get(i).copied().unwrap_or(0))?;
        (digits[len..].iter().all(|&c| c == b' ')).then_some(Value::Number(sign * n))
    }

    /// INPUT: ask, then wait for a line. [`Machine::answered`] goes on with it.
    fn ask_for(&mut self) -> Done {
        if self.direct() {
            return Err(OnlyInProgram);
        }
        if self.look() == b'"' {
            self.basic.p += 1;
            while !matches!(self.byte(), 0 | b'"') {
                let c = self.byte();
                self.print(c);
                self.basic.p += 1;
            }
            self.basic.p += (self.byte() != 0) as usize;
            self.need(b';')?;
        }
        self.ask("? ", true);
        Ok(())
    }

    fn ask(&mut self, sign: &str, first: bool) {
        self.say(sign);
        *self.ram(0xD4) = 0;
        *self.ram(0x11) = first as u8;
        self.set_word(0x43, self.basic.p as u16);
        (*self.ram(0xC9), *self.ram(0xCA)) = (self.bus.ram[0xD6], self.bus.ram[0xD3]);
        self.cpu.pc = ASK;
    }

    /// The line that INPUT waited for.
    pub(crate) fn answered(&mut self, text: Option<Vec<u8>>) {
        let r = self.answer_line(text);
        self.settle(r);
    }

    fn answer_line(&mut self, text: Option<Vec<u8>>) -> Done {
        let Some(mut text) = text else { return Err(Stopped) };
        let first = self.bus.ram[0x11] != 0;
        self.basic.p = self.word(0x43) as usize;
        self.basic.depth = 0;
        text.truncate(88);
        self.cpu.pc = RUN_ON;
        if text.iter().all(|&c| c == b' ') && first {
            // Nothing typed: the variables stay as they were.
            self.skip(false);
            self.set_word(0x7A, self.basic.p as u16);
            return Ok(());
        }
        let mut rest = &text[..];
        loop {
            let place = self.place()?;
            // The same rules as for DATA, but a colon ends it too.
            self.bus.ram[BUFFER..BUFFER + rest.len()].copy_from_slice(rest);
            *self.ram(BUFFER + rest.len()) = 0;
            let back = core::mem::replace(&mut self.basic.p, BUFFER);
            let item = self.item();
            let used = self.basic.p - BUFFER;
            let more = self.byte() == b',';
            self.basic.p = back;
            rest = &rest[used..];
            let Some(v) = self.parse_item(&item, place.is_number()) else {
                self.say("A NUMBER, PLEASE\r");
                // The whole INPUT again.
                self.set_word(0x7A, self.word(0x3D));
                return Ok(());
            };
            self.set(place, v)?;
            let another = self.eat(b',');
            if more {
                rest = &rest[1..];
            }
            if !another {
                if more {
                    self.say("THE REST WASN'T NEEDED\r");
                }
                self.set_word(0x7A, self.basic.p as u16);
                return Ok(());
            }
            if !more {
                self.ask("AND? ", false);
                return Ok(());
            }
        }
    }

    fn get(&mut self) -> Done {
        if self.direct() {
            return Err(OnlyInProgram);
        }
        let file = self.eat(b'#');
        if file {
            let n = self.small()?;
            self.need(b',')?;
            self.input_from(n)?;
        }
        let r = loop {
            let place = match self.place() {
                Ok(p) => p,
                Err(t) => break Err(t),
            };
            let c = if file {
                let (b, status) = self.files.read();
                *self.ram(0x90) = status;
                Some(b)
            } else {
                (self.bus.ram[0xC6] != 0).then(|| self.next_key())
            };
            let v = if place.is_number() {
                match c {
                    None | Some(b' ' | b'+' | b'-' | b'.' | 13 | 0) => Value::Number(0.0),
                    Some(d) if d.is_ascii_digit() => Value::Number((d - b'0') as f64),
                    _ => break Err(NotANumber),
                }
            } else {
                Value::Text(c.filter(|&c| c != 0).into_iter().collect())
            };
            if let Err(t) = self.set(place, v) {
                break Err(t);
            }
            if !self.eat(b',') {
                break Ok(());
            }
        };
        if file {
            self.files.deselect(self.disk.as_mut());
        }
        r
    }

    // ---- files ---------------------------------------------------------------

    fn open(&mut self) -> Done {
        let number = self.small()?;
        let (mut device, mut second, mut name) = (8, 0, Vec::new());
        if self.eat(b',') {
            device = self.small()?;
            if self.eat(b',') {
                second = self.small()?;
                if self.eat(b',') {
                    name = self.text()?;
                }
            }
        }
        *self.ram(0x90) = 0;
        self.disk_used = true;
        let r = match (device, &mut self.disk) {
            (3, _) => self.files.open_screen(number),
            (8..=11, Some(d)) => self.files.open(d, number, second, &name),
            _ => Err(files::NO_DEVICE),
        };
        *self.ram(0x98) = self.files.count();
        r.map_err(file_trouble)
    }

    fn output_to(&mut self, n: u8) -> Done { self.files.select(n, true).map_err(file_trouble) }

    fn input_from(&mut self, n: u8) -> Done { self.files.select(n, false).map_err(file_trouble) }

    fn input_file(&mut self) -> Done {
        let n = self.small()?;
        self.need(b',')?;
        self.input_from(n)?;
        let r = self.input_items();
        self.files.deselect(self.disk.as_mut());
        r
    }

    fn input_items(&mut self) -> Done {
        loop {
            let place = self.place()?;
            // Up to a comma or the end of a line, without the spaces before it.
            let (mut t, mut quoted, mut any) = (Vec::new(), false, false);
            loop {
                let (b, status) = self.files.read();
                *self.ram(0x90) = status;
                self.owe(80);
                match b {
                    b'"' if !any => (quoted, any) = (true, true),
                    b'"' if quoted => quoted = false,
                    b' ' if !any => {}
                    13 => break,
                    b',' | b':' if !quoted => break,
                    _ => {
                        any = true;
                        t.push(b);
                    }
                }
                if t.len() > 254 {
                    return Err(TextTooLong);
                }
                if status & 0x40 != 0 {
                    break;
                }
            }
            let v = self.parse_item(&t, place.is_number()).ok_or(NotANumber)?;
            self.set(place, v)?;
            if !self.eat(b',') {
                return Ok(());
            }
        }
    }

    /// The name, device and second number after LOAD and SAVE. Without a
    /// device it is the disk: there is no tape.
    fn file_words(&mut self) -> Done<(Vec<u8>, u8)> {
        if self.at_end() {
            return Err(NoName);
        }
        let name = self.text()?;
        let (mut device, mut second) = (8, 0);
        if self.eat(b',') {
            device = self.small()?;
            if self.eat(b',') {
                second = self.small()?;
            }
        }
        if name.is_empty() {
            return Err(NoName);
        }
        self.disk_used = true;
        if !matches!(device, 1 | 8..=11) || self.disk.is_none() {
            return Err(NoDevice);
        }
        Ok((name, second))
    }

    fn load_file(&mut self, compare: bool) -> Done {
        let (name, second) = self.file_words()?;
        let direct = self.direct();
        if direct {
            self.say(if compare { "\rCOMPARING\r" } else { "\rLOADING\r" });
        }
        let disk = self.disk.as_mut().ok_or(NoDevice)?;
        let file = if name.starts_with(b"$") { disk.listing() } else { disk.find(&name).map_err(disk_trouble)? };
        let (Some(head), Some(body)) = (file.get(..2), file.get(2..)) else { return Err(DiskTrouble) };
        let start = self.word(0x2B) as usize;
        let at = if second == 0 { start } else { u16::from_le_bytes([head[0], head[1]]) as usize };
        let end = at + body.len();
        self.owe(body.len() as i32 * 40);
        if end > 0x1_0000 || at < 0x200 {
            return Err(Full);
        }
        *self.ram(0x90) = 0x40;
        if compare {
            return if self.bus.ram[at..end] == *body { Ok(()) } else { Err(Different) };
        }
        if second == 0 && end + 100 > self.word(0x37) as usize {
            return Err(Full);
        }
        for (i, &b) in body.iter().enumerate() {
            self.poke((at + i) as u16, b);
        }
        self.set_word(0xAE, end as u16);
        if at == start {
            self.relink();
        }
        if direct {
            if at == start {
                self.set_word(0x2D, end as u16);
                self.clear();
                self.set_word(0x3D, 0);
                self.cpu.pc = READY;
            }
        } else {
            // The program that was loaded, or this one again, runs from its
            // start and keeps the variables.
            if at == start && end > self.word(0x2D) as usize {
                self.set_word(0x2D, end as u16);
                self.clear();
            }
            self.set_word(0x41, start as u16 - 1);
            self.cpu.sp = STACK;
            self.basic.p = start - 1;
        }
        Ok(())
    }

    fn save_file(&mut self) -> Done {
        let (name, _) = self.file_words()?;
        if self.direct() {
            self.say("\rSAVING\r");
        }
        let (start, end) = (self.word(0x2B), self.word(0x2D));
        let mut file = start.to_le_bytes().to_vec();
        file.extend_from_slice(&self.bus.ram[start as usize..end.max(start) as usize]);
        self.owe(file.len() as i32 * 40);
        self.disk.as_mut().ok_or(NoDevice)?.write(&name, &file).map_err(disk_trouble)
    }

    // ---- listing -------------------------------------------------------------

    fn list(&mut self) -> Done {
        let (mut from, mut to) = (0, 63999);
        if self.look().is_ascii_digit() {
            from = self.line_number()?;
            to = from;
        }
        if self.eat(MINUS) {
            to = if self.look().is_ascii_digit() { self.line_number()? } else { 63999 };
        }
        if !self.at_end() {
            return Err(Unreadable);
        }
        let (at, _) = self.find_line(from);
        self.set_word(0x5F, at as u16);
        self.set_word(0x14, to);
        self.cpu.pc = LISTING;
        Ok(())
    }

    fn list_one(&mut self) {
        let at = self.word(0x5F) as usize;
        if self.bus.ram[0x91] == 0x7F {
            *self.ram(0x91) = 0xFF;
            *self.ram(0xC6) = 0;
            self.fresh_line();
            self.cpu.pc = READY;
            return;
        }
        if at > 0xFFF0 || self.word(at) >> 8 == 0 || self.word(at + 2) > self.word(0x14) {
            self.cpu.pc = READY;
            return;
        }
        let number = self.word(at + 2);
        let line: Vec<u8> = self.bus.ram[at + 4..].iter().take(256).copied().take_while(|&c| c != 0).collect();
        for c in number.to_string().bytes().chain([b' ']).chain(spell(&line)).chain([13]) {
            self.put(c);
        }
        self.set_word(0x5F, self.word(at));
        if self.word(at) as usize <= at {
            self.cpu.pc = READY; // not a program
        }
    }

    // ---- lines that are typed ------------------------------------------------

    /// A line from the screen: one with a number is stored, others are done.
    pub(crate) fn typed(&mut self, line: Vec<u8>) {
        let start = line.iter().position(|&c| c != b' ').unwrap_or(line.len());
        let line = &line[start..];
        if line.is_empty() {
            return;
        }
        self.basic.trouble = None;
        let r = self.typed_line(line);
        self.settle(r);
    }

    fn typed_line(&mut self, line: &[u8]) -> Done {
        *self.ram(0x3A) = 0xFF;
        if line[0].is_ascii_digit() {
            let (mut n, mut i) = (0u32, 0);
            while line.get(i).is_some_and(|c| c.is_ascii_digit() || *c == b' ') {
                if line[i] != b' ' {
                    n = n * 10 + (line[i] - b'0') as u32;
                    if n > 63999 {
                        return Err(Unreadable);
                    }
                }
                i += 1;
            }
            return self.store_line(n as u16, &crunch(&line[i..]));
        }
        let code = crunch(line);
        if code.len() > 0x58 {
            return Err(TextTooLong);
        }
        self.bus.ram[BUFFER..BUFFER + code.len()].copy_from_slice(&code);
        *self.ram(BUFFER + code.len()) = 0;
        self.set_word(0x7A, BUFFER as u16 - 1);
        self.cpu.pc = RUN_ON;
        Ok(())
    }

    /// After the start screen.
    pub(crate) fn basic_start(&mut self) {
        self.basic = Basic::default();
        self.cpu.sp = STACK;
        self.say("READY\r");
        self.cpu.p &= !4;
        self.cpu.pc = IDLE;
    }

    pub(crate) fn basic_clear(&mut self) { self.clear() }

    /// Work for machine code that a program calls. False if it went wrong, and
    /// the program is over.
    pub(crate) fn help(&mut self, what: u16) -> bool {
        (self.basic.p, self.basic.depth) = (self.word(0x7A) as usize, 0);
        let r = self.help_with(what);
        if r.is_ok() && !matches!(what, 0xB391 | 0xB7F7) {
            self.look();
            self.set_word(0x7A, self.basic.p as u16);
        }
        let done = r.is_ok();
        self.settle(r);
        done
    }

    fn help_with(&mut self, what: u16) -> Done {
        match what {
            0xAEF7 => self.need(b')')?,
            0xAEFA => self.need(b'(')?,
            0xAEFD => self.need(b',')?,
            0xAEFF => self.need(self.cpu.a)?,
            // Any value: a number goes to $61, a text's length and place to $61 to $63.
            0xAD8A | 0xAD9E => match self.value()? {
                Value::Number(n) => {
                    *self.ram(0x0D) = 0;
                    self.set_fac(n);
                }
                Value::Text(_) if what == 0xAD8A => return Err(Mixed),
                Value::Text(t) => {
                    let at = self.keep_text(&t)?;
                    *self.ram(0x0D) = 0xFF;
                    *self.ram(0x61) = t.len() as u8;
                    self.set_word(0x62, at);
                    self.set_word(0x64, 0x61);
                }
            },
            // A byte, from here or from the next place on.
            0xB79B | 0xB79E => {
                self.basic.p += (what == 0xB79B) as usize;
                self.cpu.x = self.small()?;
            }
            // An address and a byte, as POKE has them.
            0xB7EB => {
                let at = self.address()?;
                self.set_word(0x14, at);
                self.need(b',')?;
                self.cpu.x = self.small()?;
            }
            0xB7F7 => {
                let n = float::int(self.fac());
                if !(0.0..=65535.0).contains(&n) {
                    return Err(BadNumber);
                }
                self.set_word(0x14, n as u16);
                [self.cpu.y, self.cpu.a] = (n as u16).to_le_bytes();
            }
            _ => self.set_fac(i16::from_be_bytes([self.cpu.a, self.cpu.y]) as f64),
        }
        Ok(())
    }

    /// Put a program at $0801, as LOAD does, without starting it.
    pub fn put_program(&mut self, bytes: &[u8]) {
        let end = 0x801 + bytes.len().min(0x9000);
        self.bus.ram[0x801..end].copy_from_slice(&bytes[..end - 0x801]);
        self.relink();
        self.set_word(0x2D, end as u16);
        self.clear();
    }

    /// Is a BASIC program at work? Waiting for INPUT counts, LIST doesn't.
    pub fn runs_program(&self) -> bool { self.mode == RomMode::Stub && !self.at_ready() && !self.direct() }

    /// Start a program that has been put at $0801.
    pub(crate) fn run_program(&mut self, end: u16) {
        self.relink();
        self.set_word(0x2D, end);
        self.clear();
        self.set_word(0x7A, self.word(0x2B) - 1);
        (*self.ram(0x39), *self.ram(0x3A)) = (0, 0);
        self.basic.trouble = None;
        self.cpu.pc = RUN_ON;
    }
}

fn file_trouble(e: u8) -> Trouble {
    match e {
        files::TOO_MANY => TooManyFiles,
        files::ALREADY_OPEN => AlreadyOpen,
        files::NOT_OPEN => NotOpen,
        _ => NoDevice,
    }
}

fn disk_trouble(e: DiskError) -> Trouble {
    match e {
        DiskError::NotFound | DiskError::Empty => NoFile,
        DiskError::Exists => FileExists,
        DiskError::NoName => NoName,
        _ => DiskTrouble,
    }
}

#[cfg(test)]
mod tests;
