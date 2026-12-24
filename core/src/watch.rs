//! Looking on while the machine runs: what happens on each line of a picture,
//! and stopping when something happens. Without anybody looking none of this
//! costs anything; with somebody, the machine goes one instruction at a time.

use crate::machine::Machine;
use crate::memory::Wrote;
use crate::vic::{FRAME_CYCLES, LINES, LINE_CYCLES};

/// Before each statement BASIC comes past here, ours and a real one.
const NEXT: u16 = crate::basic::RUN_ON;

/// What to wait for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// The instruction here comes next.
    At(u16),
    /// This byte changes.
    Byte(u16),
    /// The beam begins this line.
    Line(u16),
    /// The processor is interrupted.
    Interrupt,
    /// Something about a sprite changes: place, shape, colour, size.
    Sprite(u8),
    /// It touches another, or the picture.
    Touch(u8),
    /// This voice begins a note.
    Voice(u8),
    /// This line of a BASIC program comes next,
    Basic(u16),
    /// or any.
    AnyBasic,
}

impl What {
    /// "It stops when ..."
    pub fn text(self) -> String {
        match self {
            What::At(a) => format!("${a:04X} is next"),
            What::Byte(a) => format!("${a:04X} changes"),
            What::Line(n) => format!("the beam gets to line {n}"),
            What::Interrupt => "the processor is interrupted".into(),
            What::Sprite(n) => format!("sprite {n} changes"),
            What::Touch(n) => format!("sprite {n} touches something"),
            What::Voice(n) => format!("voice {} begins a note", n + 1),
            What::Basic(n) => format!("BASIC gets to line {n}"),
            What::AnyBasic => "the next BASIC line begins".into(),
        }
    }
}

/// It happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub what: What,
    /// The instruction that did it.
    pub by: u16,
    /// What a byte was and what it is now.
    pub byte: Option<(u8, u8)>,
}

impl Hit {
    pub fn text(&self) -> String {
        let by = self.by;
        match (self.what, self.byte) {
            (What::Byte(a), Some((old, new))) => format!("${a:04X} was {old:02X}, now {new:02X}. ${by:04X} did it."),
            (What::At(a), _) => format!("Stopped before ${a:04X}."),
            (What::Line(n), _) => format!("The beam is on line {n}."),
            (What::Interrupt, _) => format!("Interrupted before ${by:04X}."),
            (What::Sprite(n), _) => format!("Sprite {n} changed. ${by:04X} did it."),
            (What::Touch(n), _) => format!("Sprite {n} touches something."),
            (What::Voice(n), _) => format!("Voice {} begins a note. ${by:04X} did it.", n + 1),
            (What::Basic(n), _) => format!("Line {n} is next."),
            (What::Byte(_) | What::AnyBasic, _) => "Stopped.".into(),
        }
    }
}

/// What happened in one picture.
#[derive(Clone, Default)]
pub struct Trace {
    /// Writes to the chips, in order.
    pub writes: Vec<Wrote>,
    /// When the picture chip had the bus and the processor waited.
    pub waits: Vec<(i32, i32)>,
    pub interrupts: Vec<i32>,
}

/// Somebody looking on.
#[derive(Default)]
pub struct Eye {
    stops: Vec<What>,
    /// Stop only once, at the next line of BASIC.
    once: bool,
    /// Note down what happens.
    pub tracing: bool,
    pub now: Trace,
    /// The whole picture before this one.
    pub last: Trace,
    pub hit: Option<Hit>,
    /// How everything was before the last instruction, one for each stop.
    old: Vec<u64>,
    clock: i32,
}

impl Eye {
    pub(crate) fn active(&self) -> bool { self.tracing || self.once || !self.stops.is_empty() }

    pub(crate) fn end_frame(&mut self) {
        if self.tracing {
            self.last = core::mem::take(&mut self.now);
        }
        self.clock -= FRAME_CYCLES;
    }

    pub(crate) fn interrupted(&mut self, at: i32, pc: u16) -> bool {
        if self.tracing {
            self.now.interrupts.push(at);
        }
        let what = self.stops.iter().find(|&&w| w == What::Interrupt || w == What::At(pc));
        self.hit = what.map(|&what| Hit { what, by: pc, byte: None });
        self.hit.is_some()
    }
}

impl Machine {
    /// What to stop at. An empty list costs nothing.
    pub fn stop_at(&mut self, stops: &[What]) {
        self.eye.stops = stops.to_vec();
        self.bus.vic.touches = stops.iter().any(|s| matches!(s, What::Touch(_))).then_some((0, 0));
        self.look_again();
    }

    pub fn stops(&self) -> &[What] { &self.eye.stops }

    /// Everything as it is now is old.
    pub(crate) fn look_again(&mut self) {
        self.eye.hit = None;
        self.eye.clock = self.cpu.clock;
        self.eye.old = self.eye.stops.iter().map(|&w| self.key(w)).collect();
    }

    /// Note down what happens in each picture, or stop doing so. The last
    /// whole picture stays.
    pub fn trace(&mut self, on: bool) {
        if on != self.eye.tracing {
            self.eye.tracing = on;
            self.eye.now = Trace::default();
            self.bus.trace = on.then(Vec::new);
            self.bus.vic.waits = on.then(Vec::new);
        }
    }

    /// What made it stop. It is asked for once.
    pub fn take_hit(&mut self) -> Option<Hit> { self.eye.hit.take() }

    /// Run until the next line of a BASIC program is about to begin, for at
    /// most so many pictures. False if none did.
    pub fn next_basic_line(&mut self, pictures: u32) -> bool {
        self.eye.once = true;
        let stops = core::mem::take(&mut self.eye.stops);
        self.look_again();
        let mut found = false;
        for _ in 0..pictures {
            self.run_frame(true);
            found = self.take_hit().is_some();
            if found || self.at_editor() {
                break;
            }
        }
        self.eye.once = false;
        self.stop_at(&stops);
        found
    }

    /// The line of BASIC that comes next, and whether it is at its beginning.
    /// None if no program runs.
    pub fn basic_line(&self) -> Option<(u16, bool)> {
        let word = |a: u16| u16::from_le_bytes([self.bus.ram[a as usize], self.bus.ram[a.wrapping_add(1) as usize]]);
        if self.bus.ram[0x3A] == 0xFF {
            return None;
        }
        if self.cpu.pc == NEXT {
            let mut p = word(0x7A);
            while self.bus.ram[p as usize] == b' ' && p < 0xFFF0 {
                p += 1;
            }
            if self.bus.ram[p as usize] == 0 && p < 0xFFF0 {
                return (word(p + 1) >> 8 != 0).then(|| (word(p + 3), true));
            }
        }
        Some((word(0x39), false))
    }

    /// A number that is different when something has changed.
    fn key(&self, w: What) -> u64 {
        let (v, ram) = (&self.bus.vic, &self.bus.ram);
        match w {
            What::Byte(a) => self.glimpse(a) as u64,
            What::Voice(n) => self.bus.sid.regs[n as usize % 3 * 7 + 4] as u64 & 1,
            // In this picture, but not in the one before.
            What::Touch(n) => v.touches.map_or(0, |(now, before)| (now & !before) >> (n & 7) & 1) as u64,
            What::Sprite(n) => {
                let (n, r) = (n as usize & 7, &v.registers);
                let bits = [0x10, 0x15, 0x17, 0x1B, 0x1C, 0x1D].iter().fold(0u64, |k, &a| k << 1 | (r[a] >> n & 1) as u64);
                [r[n * 2], r[n * 2 + 1], r[0x27 + n] & 15, v.pointer(ram, n)].iter().fold(bits, |k, &b| k << 8 | b as u64)
            }
            _ => 0,
        }
    }

    /// A byte as the processor sees it; of the sound chip, what was written.
    pub fn glimpse(&self, a: u16) -> u8 {
        if a & 0xFC00 == 0xD400 && !self.bus.is_ram(a) { self.bus.sid.regs[a as usize & 31] } else { self.peek(a) }
    }

    /// After the instruction at `by`. True: stop here.
    pub(crate) fn looked(&mut self, by: u16) -> bool {
        if self.eye.tracing {
            if let Some(new) = &mut self.bus.trace {
                let all = &mut self.eye.now.writes;
                all.extend(new.drain(..).map(|w| Wrote { by, ..w }));
                all.truncate(MOST);
            }
            if let Some(w) = &mut self.bus.vic.waits {
                self.eye.now.waits.append(w);
            }
        }
        let was = core::mem::replace(&mut self.eye.clock, self.cpu.clock);
        let now = self.cpu.clock;
        for i in 0..self.eye.stops.len() {
            let what = self.eye.stops[i];
            let new = self.key(what);
            let old = core::mem::replace(&mut self.eye.old[i], new);
            let hit = match what {
                What::At(a) => self.cpu.pc == a,
                What::Byte(_) | What::Sprite(_) => new != old,
                What::Touch(_) | What::Voice(_) => new > old,
                What::Line(n) => {
                    let at = if n == 0 { LINES } else { n as i32 } * LINE_CYCLES;
                    was < at && at <= now
                }
                What::Basic(n) => self.at_statement() && self.basic_line() == Some((n, true)),
                What::AnyBasic | What::Interrupt => false,
            };
            if hit {
                let byte = matches!(what, What::Byte(_)).then_some((old as u8, new as u8));
                self.eye.hit = Some(Hit { what, by, byte });
                return true;
            }
        }
        if self.eye.once && self.at_statement() {
            if let Some((_, true)) = self.basic_line() {
                self.eye.hit = Some(Hit { what: What::AnyBasic, by, byte: None });
                return true;
            }
        }
        false
    }

    /// The statement before has taken all of its time.
    fn at_statement(&self) -> bool { self.cpu.pc == NEXT && !self.owes() }
}

/// Writes noted down in one picture: more than there can be instructions that write.
const MOST: usize = 5000;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::programs;

    fn started(id: &str, frames: u32) -> Machine {
        let b = &programs::BUILTINS[programs::find(id).unwrap()];
        let mut m = Machine::new();
        m.launch_prg(&b.file()).ok().unwrap();
        (0..frames).for_each(|_| { m.run_frame(true); });
        m
    }

    /// Run until it stops, for at most so many pictures.
    fn until(m: &mut Machine, pictures: u32) -> Option<Hit> { (0..pictures).find_map(|_| { m.run_frame(true); m.take_hit() }) }

    // It must be the same machine whether somebody looks or not.
    #[test]
    fn looking_on_changes_nothing() {
        for id in ["edges", "raster", "swarm", "rooftops"] {
            let (mut a, mut b) = (started(id, 60), started(id, 60));
            b.trace(true);
            b.stop_at(&[What::At(0x0002), What::Byte(0xFFF0)]);
            for f in 0..25 {
                a.run_frame(true);
                b.run_frame(true);
                assert_eq!(b.take_hit(), None);
                assert!(a.whole() == b.whole(), "{id} picture {f}");
                assert_eq!((a.cpu.clock, a.cpu.pc), (b.cpu.clock, b.cpu.pc), "{id} {f}");
            }
            assert!(a.save_state() == b.save_state(), "{id}");
        }
    }

    // Stopping in the middle and going on isn't noticed by the program either.
    #[test]
    fn after_a_stop_it_goes_on_as_if_nothing_had_been() {
        let (mut a, mut b) = (started("edges", 60), started("edges", 60));
        b.stop_at(&[What::Line(100), What::Interrupt]);
        for _ in 0..20 {
            a.run_frame(true);
            let mut stopped = 0;
            loop {
                b.run_frame(true);
                if b.take_hit().is_none() {
                    break;
                }
                stopped += 1;
            }
            assert!(stopped >= 2, "{stopped}");
            assert!(a.whole() == b.whole());
        }
        assert!(a.save_state() == b.save_state());
    }

    #[test]
    fn it_stops_where_it_should() {
        let mut m = started("edges", 60);
        m.stop_at(&[What::Line(120)]);
        assert_eq!(until(&mut m, 3).unwrap().text(), "The beam is on line 120.");
        assert_eq!(m.cpu.clock / LINE_CYCLES, 120);
        m.stop_at(&[What::Interrupt]);
        let h = until(&mut m, 3).unwrap();
        assert!(h.what == What::Interrupt && m.cpu.p & 4 != 0, "in the interrupt, before its first instruction");
        let pc = m.cpu.pc;
        m.stop_at(&[What::At(pc)]);
        assert_eq!(until(&mut m, 3).unwrap().what, What::At(pc));
        assert_eq!(m.cpu.pc, pc);
        m.stop_at(&[What::Byte(0xD012)]);
        let h = until(&mut m, 3);
        assert!(h.is_none() || h.unwrap().byte.unwrap().0 != h.unwrap().byte.unwrap().1);
    }

    #[test]
    fn it_stops_for_sprites_and_notes() {
        let mut m = started("swarm", 100);
        for what in [What::Sprite(0), What::Voice(0), What::Voice(1), What::Voice(2)] {
            m.stop_at(&[what]);
            if let Some(h) = until(&mut m, 200) {
                assert_eq!(h.what, what);
            } else {
                assert!(matches!(what, What::Voice(_)), "{what:?}");
            }
        }
    }

    #[test]
    fn a_touch_is_seen_once_even_if_the_program_never_asks() {
        let mut m = Machine::new();
        // Sprite 1 goes over a letter in the middle of the screen, 2 dots a picture.
        let p = "10 FOR I=0 TO 62:POKE 832+I,255:NEXT:POKE 2041,13:POKE 1524,1\n20 POKE 53269,2:POKE 53251,140\n\
                 30 FOR X=60 TO 250 STEP 2:POKE 53250,X:NEXT:GOTO 30";
        m.launch_prg(&crate::basic::words::program(p)).ok().unwrap();
        m.stop_at(&[What::Touch(1)]);
        let mut xs = Vec::new();
        for _ in 0..3 {
            let h = until(&mut m, 2000).expect("it touches");
            assert_eq!(h.what, What::Touch(1));
            xs.push(m.bus.vic.registers[2]);
        }
        // The letter is at 24 + 8 * 20 = 184, and the sprite 24 wide. BASIC takes a few
        // steps in each picture.
        assert!(xs.iter().all(|x| (158..=174).contains(x)), "{xs:?}");
    }

    #[test]
    fn what_is_noted_down_is_what_was_written() {
        let mut m = started("edges", 60);
        m.trace(true);
        (0..3).for_each(|_| { m.run_frame(true); });
        let t = &m.eye.last;
        assert!(t.writes.len() > 20 && !t.interrupts.is_empty() && !t.waits.is_empty());
        assert!(t.writes.windows(2).all(|w| w[0].at <= w[1].at));
        assert!(t.writes.iter().all(|w| w.at >= 0 && w.at < FRAME_CYCLES + 8 && w.by > 0));
        // The last colour that was written is still there.
        let last = t.writes.iter().rev().find(|w| w.addr == 0xD020).unwrap();
        assert_eq!(m.bus.vic.registers[0x20] & 15, last.val & 15);
        // Turned off, it is as quick as before and what was seen stays.
        let n = t.writes.len();
        m.trace(false);
        assert!(!m.eye.active() && m.eye.last.writes.len() == n);
    }

    #[test]
    fn basic_goes_line_by_line() {
        let mut m = Machine::new();
        m.launch_prg(&crate::basic::words::program("10 FOR I=1 TO 3\n20 A=A+I:B=A*2\n30 NEXT\n40 PRINT A")).ok().unwrap();
        assert_eq!(m.basic_line(), Some((10, true)));
        let mut seen = Vec::new();
        while m.next_basic_line(50) {
            seen.push(m.basic_line().unwrap().0);
        }
        assert_eq!(seen, [20, 30, 20, 30, 20, 30, 40]);
        assert!(m.at_ready() && m.basic_line().is_none());
        // Stop at one of them only.
        m.stop_at(&[What::Basic(30)]);
        m.command("RUN");
        let mut n = 0;
        while until(&mut m, 60).is_some() {
            assert_eq!(m.basic_line(), Some((30, true)));
            n += 1;
        }
        assert_eq!(n, 3);
    }
}
