//! The two CIA 6526 chips: timers, interrupt register, time-of-day clock with
//! alarm, and ports. Both chips are the same code; the bus wires their ports
//! (keyboard and joysticks on one, VIC bank and serial lines on the other).
//!
//! The chip is brought up to date only when somebody looks ([`Cia::sync`]) and
//! says when it next needs attention ([`Cia::next`]), so an idle timer is free.
//! Not modelled: the serial shift register (writes are kept, nothing is sent),
//! counting CNT pulses (no source), and start-up delays of a cycle or two.

/// Never, as a time.
pub const NEVER: i32 = i32::MAX / 2;
/// A PAL mains period in cycles (985,248 / 50): what drives the clock.
const MAINS: i32 = 19_705;

#[derive(Clone, Default)]
pub struct Timer {
    pub count: u16,
    pub latch: u16,
    pub ctrl: u8,
    /// Output on port B in toggle mode.
    toggle: bool,
}

impl Timer {
    fn new() -> Self { Timer { count: 0xFFFF, latch: 0xFFFF, ctrl: 0, toggle: false } }

    fn on(&self) -> bool { self.ctrl & 1 != 0 }

    /// Count `n` pulses; returns how many times the timer ran out. A counter at
    /// v runs out on pulse v+1 and reloads; in one-shot mode it then stops.
    fn count(&mut self, n: u32) -> u32 {
        if !self.on() || n == 0 {
            return 0;
        }
        if n <= self.count as u32 {
            self.count -= n as u16;
            return 0;
        }
        let rest = n - self.count as u32 - 1;
        let times = if self.ctrl & 8 != 0 {
            self.count = self.latch;
            self.ctrl &= !1;
            1
        } else {
            let period = self.latch as u32 + 1;
            self.count = self.latch - (rest % period) as u16;
            1 + rest / period
        };
        self.toggle ^= times & 1 != 0;
        times
    }

    fn control(&mut self, val: u8) {
        if val & 0x10 != 0 {
            self.count = self.latch;
        }
        if val & 1 != 0 && !self.on() {
            self.toggle = true;
        }
        self.ctrl = val & !0x10;
    }

    fn set_latch(&mut self, high: bool, val: u8) {
        if high {
            self.latch = self.latch & 0x00FF | (val as u16) << 8;
            if !self.on() {
                self.count = self.latch;
            }
        } else {
            self.latch = self.latch & 0xFF00 | val as u16;
        }
    }

    /// What the timer puts on its port B pin, if it does.
    fn pin(&self) -> Option<bool> { (self.ctrl & 2 != 0).then_some(self.ctrl & 4 != 0 && self.toggle) }
}

#[derive(Clone)]
pub struct Cia {
    /// What was written to the ports, and which bits are outputs.
    pub pra: u8,
    pub prb: u8,
    pub ddra: u8,
    pub ddrb: u8,
    pub a: Timer,
    pub b: Timer,
    sdr: u8,
    /// Interrupt sources seen since the register was read, and those let through.
    icr: u8,
    pub mask: u8,
    /// The chip pulls its interrupt line.
    pub irq: bool,
    /// Time of day in BCD: tenths, seconds, minutes, hours (bit 7: PM).
    tod: [u8; 4],
    alarm: [u8; 4],
    /// Reading the hours freezes what is read until the tenths are read.
    tod_latch: Option<[u8; 4]>,
    /// Writing the hours stops the clock until the tenths are written.
    tod_stopped: bool,
    /// Cycles since the last tenth.
    tod_cycles: i32,
    /// Time up to which the chip has been brought.
    pub last: i32,
    /// When it may next raise an interrupt.
    pub next: i32,
}

impl Default for Cia {
    fn default() -> Self { Self::new() }
}

/// One up in BCD, back to 0 at `limit`.
fn bcd_inc(v: u8, limit: u8) -> (u8, bool) {
    let n = if v & 0x0F >= 9 { (v & 0xF0).wrapping_add(0x10) } else { v + 1 };
    if n >= limit { (0, true) } else { (n, false) }
}

impl Cia {
    pub fn new() -> Self {
        Cia {
            pra: 0xFF,
            prb: 0xFF,
            ddra: 0,
            ddrb: 0,
            a: Timer::new(),
            b: Timer::new(),
            sdr: 0,
            icr: 0,
            mask: 0,
            irq: false,
            tod: [0, 0, 0, 1],
            alarm: [0; 4],
            tod_latch: None,
            tod_stopped: true,
            tod_cycles: 0,
            last: 0,
            next: NEVER,
        }
    }

    /// Port levels as this chip drives them; inputs float high.
    pub fn out_a(&self) -> u8 { self.pra | !self.ddra }

    pub fn out_b(&self) -> u8 {
        let mut v = self.prb | !self.ddrb;
        for (timer, bit) in [(&self.a, 0x40), (&self.b, 0x80)] {
            if let Some(high) = timer.pin() {
                v = v & !bit | if high { bit } else { 0 };
            }
        }
        v
    }

    /// Registers other than the ports ($0 and $1 are the bus's business).
    pub fn read(&mut self, reg: u8, now: i32) -> u8 {
        self.sync(now);
        match reg & 15 {
            0 => self.out_a(),
            1 => self.out_b(),
            2 => self.ddra,
            3 => self.ddrb,
            4 => self.a.count as u8,
            5 => (self.a.count >> 8) as u8,
            6 => self.b.count as u8,
            7 => (self.b.count >> 8) as u8,
            r @ 8..=11 => {
                if r == 11 && self.tod_latch.is_none() {
                    self.tod_latch = Some(self.tod);
                }
                let v = self.tod_latch.as_ref().unwrap_or(&self.tod)[r as usize - 8];
                if r == 8 {
                    self.tod_latch = None;
                }
                v
            }
            12 => self.sdr,
            13 => {
                // Reading acknowledges: the flags and the line go.
                let v = self.icr | (self.irq as u8) << 7;
                self.icr = 0;
                self.irq = false;
                v
            }
            14 => self.a.ctrl,
            _ => self.b.ctrl,
        }
    }

    /// Is a timer connected to a port B pin?
    pub fn pins(&self) -> bool { (self.a.ctrl | self.b.ctrl) & 2 != 0 }

    /// Write a port or its directions, which changes nothing else in the chip.
    pub fn write_port(&mut self, reg: u8, val: u8) {
        *match reg & 3 {
            0 => &mut self.pra,
            1 => &mut self.prb,
            2 => &mut self.ddra,
            _ => &mut self.ddrb,
        } = val;
    }

    pub fn write(&mut self, reg: u8, val: u8, now: i32) {
        self.sync(now);
        match reg & 15 {
            0..=3 => self.write_port(reg, val),
            4 | 5 => self.a.set_latch(reg & 1 != 0, val),
            6 | 7 => self.b.set_latch(reg & 1 != 0, val),
            r @ 8..=11 => {
                let i = r as usize - 8;
                let val = val & [0x0F, 0x7F, 0x7F, 0x9F][i];
                if self.b.ctrl & 0x80 != 0 {
                    self.alarm[i] = val;
                } else {
                    self.tod[i] = val;
                    match i {
                        3 => self.tod_stopped = true,
                        0 => {
                            self.tod_stopped = false;
                            self.tod_cycles = 0;
                        }
                        _ => {}
                    }
                }
            }
            12 => self.sdr = val,
            13 => {
                if val & 0x80 != 0 {
                    self.mask |= val & 0x1F;
                } else {
                    self.mask &= !val;
                }
                self.raise(0);
            }
            14 => self.a.control(val),
            _ => self.b.control(val),
        }
        self.plan();
    }

    fn raise(&mut self, bits: u8) {
        self.icr |= bits;
        if self.icr & self.mask != 0 {
            self.irq = true;
        }
    }

    /// Bring the chip up to `now`.
    pub fn sync(&mut self, now: i32) {
        let n = now - self.last;
        if n <= 0 {
            return;
        }
        self.last = now;
        let ran_out = if self.a.ctrl & 0x20 == 0 { self.a.count(n as u32) } else { 0 };
        if ran_out > 0 {
            self.raise(1);
        }
        let pulses = match self.b.ctrl >> 5 & 3 {
            0 => n as u32,
            1 => 0,
            _ => ran_out,
        };
        if self.b.count(pulses) > 0 {
            self.raise(2);
        }
        if !self.tod_stopped {
            self.tod_cycles += n;
            // The chip counts 5 mains periods a tenth if told it's 50 Hz, else 6.
            let tenth = MAINS * if self.a.ctrl & 0x80 != 0 { 5 } else { 6 };
            while self.tod_cycles >= tenth {
                self.tod_cycles -= tenth;
                self.tenth();
            }
        }
        self.plan();
    }

    fn tenth(&mut self) {
        let t = &mut self.tod;
        let mut carry;
        (t[0], carry) = bcd_inc(t[0], 0x10);
        for part in &mut t[1..3] {
            if carry {
                (*part, carry) = bcd_inc(*part, 0x60);
            }
        }
        if carry {
            let pm = t[3] & 0x80;
            t[3] = match t[3] & 0x1F {
                0x11 => 0x12 | pm ^ 0x80,
                0x12 => 0x01 | pm,
                h => bcd_inc(h, 0x13).0 | pm,
            };
        }
        if self.tod == self.alarm {
            self.raise(4);
        }
    }

    /// Work out when an interrupt can come next.
    fn plan(&mut self) {
        let mut next = NEVER as i64;
        let a = (self.a.on() && self.a.ctrl & 0x20 == 0).then_some(self.a.count as i64 + 1);
        if self.mask & 1 != 0 {
            next = next.min(a.unwrap_or(next));
        }
        if self.mask & 2 != 0 && self.b.on() {
            let b = match (self.b.ctrl >> 5 & 3, a) {
                (0, _) => self.b.count as i64 + 1,
                (2 | 3, Some(a)) => a + self.b.count as i64 * (self.a.latch as i64 + 1),
                _ => next,
            };
            next = next.min(b);
        }
        if self.mask & 4 != 0 && !self.tod_stopped {
            next = next.min((MAINS * 5 - self.tod_cycles).max(1) as i64);
        }
        self.next = (self.last as i64 + next).min(NEVER as i64) as i32;
    }

    /// Take `cycles` off all times.
    pub fn rebase(&mut self, cycles: i32) {
        self.last -= cycles;
        self.plan();
    }

    /// For [`crate::past`]: also what the clock shows while it is being read.
    pub(crate) fn exact(&mut self, s: &mut crate::state::State) {
        let mut latch = self.tod_latch.map_or([0; 5], |[a, b, c, d]| [1, a, b, c, d]);
        s.bytes(&mut latch);
        self.state(s);
        let [on, time @ ..] = latch;
        self.tod_latch = (on != 0).then_some(time);
    }

    pub(crate) fn state(&mut self, s: &mut crate::state::State) {
        for t in [&mut self.a, &mut self.b] {
            s.u16(&mut t.count);
            s.u16(&mut t.latch);
            s.u8(&mut t.ctrl);
            s.bool(&mut t.toggle);
        }
        for v in [&mut self.pra, &mut self.prb, &mut self.ddra, &mut self.ddrb, &mut self.sdr, &mut self.icr, &mut self.mask] {
            s.u8(v);
        }
        s.bool(&mut self.irq);
        s.bytes(&mut self.tod);
        s.bytes(&mut self.alarm);
        s.bool(&mut self.tod_stopped);
        s.i32(&mut self.tod_cycles);
        s.i32(&mut self.last);
        self.tod_cycles = self.tod_cycles.clamp(0, MAINS * 6);
        self.tod_latch = None;
        self.plan();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running_a(latch: u16) -> Cia {
        let mut c = Cia::new();
        c.write(4, latch as u8, 0);
        c.write(5, (latch >> 8) as u8, 0);
        c.write(13, 0x81, 0); // enable timer A interrupt
        c.write(14, 0x11, 0); // start + force load
        c
    }

    #[test]
    fn timer_runs_out_after_latch_plus_one_cycles_and_says_when() {
        let mut c = running_a(9);
        assert_eq!(c.next, 10);
        c.sync(9);
        assert_eq!((c.a.count, c.irq), (0, false));
        c.sync(10);
        assert_eq!((c.a.count, c.irq, c.next), (9, true, 20));
        c.sync(24);
        assert_eq!(c.a.count, 5, "the remainder carries over");
    }

    #[test]
    fn a_long_gap_counts_every_period() {
        let mut c = running_a(0);
        c.sync(1_000_000); // must not take a loop per cycle
        assert!(c.irq);
        let mut c = Cia::new();
        c.write(4, 1, 0);
        c.write(5, 0, 0);
        c.write(6, 200, 0);
        c.write(7, 0, 0);
        c.write(15, 0x51, 0);
        c.write(14, 0x11, 0);
        c.sync(200); // 100 underflows of A
        assert_eq!(c.b.count, 100);
    }

    // Regression for C-15: reading $DC0D acknowledges the interrupt.
    #[test]
    fn icr_read_clears_and_drops_the_line() {
        let mut c = running_a(4);
        c.sync(5);
        assert!(c.irq);
        c.sync(6);
        assert!(c.irq, "stays until read");
        assert_eq!(c.read(13, 7), 0x81);
        assert!(!c.irq);
        assert_eq!(c.read(13, 8), 0, "second read sees nothing");
    }

    #[test]
    fn masked_source_is_readable_and_unmasking_raises_the_line() {
        let mut c = Cia::new();
        c.write(4, 3, 0);
        c.write(5, 0, 0);
        c.write(14, 0x11, 0);
        c.sync(10);
        assert!(!c.irq);
        c.write(13, 0x81, 11);
        assert!(c.irq, "a source that is already waiting counts");
        assert_eq!(c.read(13, 11), 0x81);
        c.write(13, 0x01, 11);
        assert_eq!(c.mask, 0);
        c.sync(20);
        assert_eq!((c.irq, c.read(13, 20)), (false, 1), "flag visible, bit 7 clear");
    }

    #[test]
    fn one_shot_stops_and_reloads() {
        let mut c = running_a(3);
        c.write(14, 0x19, 0); // start, one-shot, force load
        c.sync(100);
        assert_eq!((c.read(14, 100) & 1, c.a.count, c.irq), (0, 3, true));
        c.read(13, 100);
        c.sync(200);
        assert!(!c.irq, "once");
    }

    #[test]
    fn force_load_restarts_the_count() {
        let mut c = running_a(100);
        c.sync(50);
        c.write(14, 0x11, 50);
        assert_eq!(c.a.count, 100);
        assert_eq!(c.next, 151);
        // Without it, a new latch waits for the end of the period.
        c.write(4, 10, 60);
        assert_eq!(c.a.count, 90);
        c.sync(151);
        assert_eq!(c.a.count, 10);
    }

    #[test]
    fn timer_b_counts_timer_a() {
        let mut c = Cia::new();
        for (r, v) in [(4, 1), (5, 0), (6, 2), (7, 0), (13, 0x82), (15, 0x51), (14, 0x11)] {
            c.write(r, v, 0);
        }
        // A period is 2 cycles. B needs 3 underflows (2+1) = 6 cycles.
        assert_eq!(c.next, 6);
        c.sync(5);
        assert!(!c.irq);
        c.sync(6);
        assert!(c.irq);
        assert_eq!(c.read(13, 6) & 2, 2);
    }

    #[test]
    fn timer_output_on_port_b() {
        let mut c = Cia::new();
        for (r, v) in [(4, 9), (5, 0), (14, 0x17)] {
            c.write(r, v, 0); // start, toggle on PB6
        }
        assert_eq!(c.read(1, 5) & 0x40, 0x40);
        assert_eq!(c.read(1, 15) & 0x40, 0);
        assert_eq!(c.read(1, 25) & 0x40, 0x40);
    }

    #[test]
    fn time_of_day_runs_latches_stops_and_rolls_over() {
        let mut c = Cia::new();
        let second = MAINS * 50;
        c.write(14, 0x80, 0); // 50 Hz
        assert_eq!(c.read(8, second), 0, "stopped until the tenths are written");
        for (r, v) in [(11, 0x11), (10, 0x59), (9, 0x59), (8, 0x00)] {
            c.write(r, v, second);
        }
        c.sync(second + second * 9 / 10);
        assert_eq!(c.read(11, c.last), 0x11);
        c.sync(second * 2);
        assert_eq!([c.read(10, c.last), c.read(9, c.last), c.read(8, c.last)], [0x59, 0x59, 9], "frozen while being read");
        assert_eq!([3, 2, 1, 0].map(|r| c.read(8 + r, c.last)), [0x92, 0, 0, 0], "noon");
        c.write(14, 0, c.last); // told the mains is 60 Hz, it runs slow on 50
        let t = c.last;
        c.sync(t + second);
        assert_eq!(c.read(8, c.last), 8);
    }

    #[test]
    fn alarm_interrupts() {
        let mut c = Cia::new();
        c.write(14, 0x80, 0);
        c.write(15, 0x80, 0); // the next writes set the alarm
        for (r, v) in [(11, 1), (10, 0), (9, 0), (8, 3)] {
            c.write(r, v, 0);
        }
        c.write(15, 0, 0);
        for (r, v) in [(11, 1), (10, 0), (9, 0), (8, 0), (13, 0x84)] {
            c.write(r, v, 0);
        }
        c.sync(MAINS * 5 * 2);
        assert!(!c.irq && c.next <= MAINS * 15);
        c.sync(MAINS * 5 * 3);
        assert!(c.irq);
    }

    #[test]
    fn rebasing_changes_nothing() {
        let mut c = running_a(30_000);
        c.sync(19_656);
        c.rebase(19_656);
        assert_eq!((c.last, c.next), (0, 30_001 - 19_656));
    }
}
