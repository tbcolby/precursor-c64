//! SID as the processor sees it. What programs can read back works: oscillator
//! 3 and envelope 3 (used for random numbers and timing), and the paddle
//! inputs. What is written is noted down for [`crate::sound`], which plays it.
//! Not modelled for reading: hard sync and ring modulation of voice 3 by voice 2.

use crate::sound::Write;

/// The two registers that show what the third voice is doing.
const OSC3: u8 = 27;
const ENV3: u8 = 28;

/// Cycles in a second, PAL.
pub const CLOCK: u32 = 985_248;

/// Cycles per envelope step for each of the 16 rates.
const RATE: [i32; 16] = [9, 32, 63, 95, 149, 220, 267, 313, 392, 977, 1954, 3126, 3907, 11720, 19532, 31251];

/// One voice as somebody looking on would describe it.
pub struct Look {
    pub hz: f32,
    /// 0 to 255, the volume included.
    pub level: u8,
    pub shape: &'static str,
    /// The gate is open: the note is held.
    pub on: bool,
    /// Of a pulse, 0 to 4095.
    pub width: u16,
    pub adsr: u16,
    pub filtered: bool,
}

/// The shapes of $D404 and its brothers.
pub fn shape_name(ctrl: u8) -> &'static str {
    match ctrl >> 4 {
        0 => "none",
        1 => "triangle",
        2 => "saw",
        4 => "pulse",
        8 => "noise",
        _ => "mixed",
    }
}

/// What the filter lets through, from $D418.
pub fn filter_name(mode: u8) -> &'static str {
    ["off", "low", "band", "low and band", "high", "notch", "band and high", "all"][mode as usize >> 4 & 7]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Attack,
    Decay,
    Release,
}

/// How loud a voice is: up when its gate opens, down to a level, and off when it closes.
#[derive(Clone)]
pub struct Envelope {
    pub level: u8,
    phase: Phase,
    /// Cycles not yet turned into a step, and steps not yet into a change.
    cycles: i32,
    div: u8,
}

impl Envelope {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self { Envelope { level: 0, phase: Phase::Release, cycles: 0, div: 0 } }

    pub fn gate(&mut self, open: bool) { self.phase = if open { Phase::Attack } else { Phase::Release }; }
    /// Some cycles on, with these registers.
    pub fn run(&mut self, n: i32, ad: u8, sr: u8) {
        self.cycles += n;
        loop {
            let sustain = (sr >> 4) * 17;
            let at_rest = match self.phase {
                Phase::Attack => false,
                Phase::Decay => self.level <= sustain,
                Phase::Release => self.level == 0,
            };
            if at_rest {
                self.cycles = 0;
                return;
            }
            let rate = RATE[match self.phase {
                Phase::Attack => ad >> 4,
                Phase::Decay => ad & 15,
                Phase::Release => sr & 15,
            } as usize];
            if self.cycles < rate {
                return;
            }
            self.cycles -= rate;
            if self.phase == Phase::Attack {
                self.level = self.level.saturating_add(1);
                if self.level == 255 {
                    self.phase = Phase::Decay;
                }
                continue;
            }
            // Falling is slower the lower it gets, roughly an exponential.
            self.div += 1;
            let every = match self.level {
                94..=255 => 1,
                55..=93 => 2,
                27..=54 => 4,
                15..=26 => 8,
                7..=14 => 16,
                _ => 30,
            };
            if self.div >= every {
                self.div = 0;
                self.level -= 1;
            }
        }
    }
}

/// What the noise register shows of itself.
pub fn noise_byte(n: u32) -> u8 { [22, 20, 16, 13, 11, 7, 4, 2].iter().fold(0, |o, b| o << 1 | (n >> b & 1) as u8) }

#[derive(Clone)]
pub struct Sid {
    pub regs: [u8; 32],
    acc: u32,
    noise: u32,
    env: Envelope,
    /// The other two voices, kept only while somebody looks.
    others: [Envelope; 2],
    /// Work out all three voices' levels, for looking on.
    pub watched: bool,
    /// What was written since the log was last emptied, if somebody listens.
    pub log: Option<Vec<Write>>,
    pub last: i32,
}

impl Default for Sid {
    fn default() -> Self { Self::new() }
}

impl Sid {
    pub fn new() -> Self {
        let env = Envelope::new();
        Sid { regs: [0; 32], acc: 0, noise: 0x7F_FFF8, others: [env.clone(), env.clone()], env, watched: false, log: None, last: 0 }
    }

    /// The reset line. Whoever listens hears it.
    pub fn reset(&mut self) {
        let mut log = self.log.take();
        if let Some(l) = &mut log {
            l.extend((0..=0x18).map(|reg| Write { at: 0, reg, val: 0 }));
        }
        *self = Sid { log, watched: self.watched, ..Sid::new() };
    }

    pub fn write(&mut self, reg: u8, val: u8, now: i32) {
        self.sync(now);
        let reg = reg & 31;
        let old = core::mem::replace(&mut self.regs[reg as usize], val);
        if let Some(l) = &mut self.log {
            // Nobody needs more than this in a frame, and nobody may be reading.
            if reg <= 0x18 && l.len() < 4096 {
                l.push(Write { at: now, reg, val });
            }
        }
        if (reg == 4 || reg == 11) && val & 1 != old & 1 {
            self.others[reg as usize / 7].gate(val & 1 != 0);
        }
        if reg == 0x12 {
            if val & 1 != old & 1 {
                self.env.gate(val & 1 != 0);
            }
            if val & 8 != 0 {
                self.acc = 0; // the test bit holds the oscillator
                self.noise = 0x7F_FFF8;
            }
        }
    }

    pub fn read(&mut self, reg: u8, now: i32) -> u8 {
        match reg & 31 {
            0x19 | 0x1A => 0xFF, // no paddles
            OSC3 => {
                self.sync(now);
                self.osc3()
            }
            ENV3 => {
                self.sync(now);
                self.env.level
            }
            _ => 0,
        }
    }

    /// Voice 0 to 2.
    pub fn look(&self, voice: usize) -> Look {
        let r = &self.regs[voice % 3 * 7..];
        let freq = u16::from_le_bytes([r[0], r[1]]);
        Look {
            hz: freq as f32 * CLOCK as f32 / 16_777_216.0,
            level: ([&self.others[0], &self.others[1], &self.env][voice % 3].level as u32 * (self.regs[0x18] as u32 & 15) / 15) as u8,
            shape: shape_name(r[4]),
            on: r[4] & 1 != 0,
            width: u16::from_le_bytes([r[2], r[3] & 15]),
            adsr: u16::from_be_bytes([r[5], r[6]]),
            filtered: self.regs[0x17] >> (voice % 3) & 1 != 0,
        }
    }

    fn osc3(&self) -> u8 {
        let ctrl = self.regs[0x12];
        let mut v = 0xFFu8;
        if ctrl & 0x10 != 0 {
            let t = self.acc >> 15 & 0xFF; // triangle: the top bit turns it round
            v &= if self.acc & 0x80_0000 != 0 { !t as u8 } else { t as u8 };
        }
        if ctrl & 0x20 != 0 {
            v &= (self.acc >> 16) as u8;
        }
        if ctrl & 0x40 != 0 {
            let width = self.regs[0x10] as u32 | (self.regs[0x11] as u32 & 15) << 8;
            v &= if self.acc >> 12 >= width || ctrl & 8 != 0 { 0xFF } else { 0 };
        }
        if ctrl & 0x80 != 0 {
            v &= noise_byte(self.noise);
        }
        if ctrl & 0xF0 == 0 { 0 } else { v }
    }

    pub fn sync(&mut self, now: i32) {
        let n = now - self.last;
        if n <= 0 {
            return;
        }
        self.last = now;
        if self.regs[0x12] & 8 == 0 {
            let freq = self.regs[0x0E] as u32 | (self.regs[0x0F] as u32) << 8;
            let far = self.acc as u64 + freq as u64 * n as u64;
            if self.regs[0x12] & 0x80 != 0 {
                // The noise register moves each time bit 19 goes up.
                let ups = |t: u64| (t + 0x8_0000) >> 20;
                for _ in 0..(ups(far) - ups(self.acc as u64)).min(2000) {
                    let bit = (self.noise >> 22 ^ self.noise >> 17) & 1;
                    self.noise = (self.noise << 1 | bit) & 0x7F_FFFF;
                }
            }
            self.acc = far as u32 & 0xFF_FFFF;
        }
        self.env.run(n, self.regs[0x13], self.regs[0x14]);
        if self.watched {
            for (i, e) in self.others.iter_mut().enumerate() {
                e.run(n, self.regs[i * 7 + 5], self.regs[i * 7 + 6]);
            }
        }
    }

    /// For [`crate::past`]: all of it.
    pub(crate) fn exact(&mut self, s: &mut crate::state::State) {
        s.bytes(&mut self.regs);
        s.u32(&mut self.acc);
        s.u32(&mut self.noise);
        s.i32(&mut self.last);
        for e in [&mut self.env].into_iter().chain(&mut self.others) {
            s.u8(&mut e.level);
            let mut p = e.phase as u8;
            s.u8(&mut p);
            e.phase = [Phase::Attack, Phase::Decay, Phase::Release][p as usize % 3];
            s.i32(&mut e.cycles);
            s.u8(&mut e.div);
        }
    }

    pub(crate) fn state(&mut self, s: &mut crate::state::State) {
        s.bytes(&mut self.regs);
        s.u32(&mut self.acc);
        s.u32(&mut self.noise);
        s.u8(&mut self.env.level);
        let mut p = self.env.phase as u8;
        s.u8(&mut p);
        self.env.phase = [Phase::Attack, Phase::Decay, Phase::Release][p as usize % 3];
        s.i32(&mut self.last);
        self.acc &= 0xFF_FFFF;
        (self.env.cycles, self.env.div) = (0, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice3(ctrl: u8, freq: u16) -> Sid {
        let mut s = Sid::new();
        s.write(0x0E, freq as u8, 0);
        s.write(0x0F, (freq >> 8) as u8, 0);
        s.write(0x12, ctrl, 0);
        s
    }

    #[test]
    fn sawtooth_and_triangle_follow_the_frequency() {
        let mut s = voice3(0x20, 0x1000);
        assert_eq!(s.read(0x1B, 16 * 5), 5);
        assert_eq!(s.read(0x1B, 16 * 255), 255);
        assert_eq!(s.read(0x1B, 16 * 256), 0);
        let mut s = voice3(0x10, 0x1000);
        assert_eq!([64, 128 + 64].map(|t| s.read(0x1B, 16 * t)), [128, 127]);
    }

    #[test]
    fn pulse_has_its_width() {
        let mut s = voice3(0x40, 0x1000);
        s.write(0x11, 8, 0);
        assert_eq!([100, 200].map(|t| s.read(0x1B, 16 * t)), [0, 255]);
    }

    #[test]
    fn noise_is_noisy() {
        let mut s = voice3(0x80, 0xFFFF);
        let seen: std::collections::HashSet<u8> = (1..500).map(|i| s.read(0x1B, i * 40)).collect();
        assert!(seen.len() > 150, "{}", seen.len());
    }

    #[test]
    fn envelope_rises_falls_to_sustain_and_is_let_go() {
        let mut s = Sid::new();
        s.write(0x13, 0x00, 0);
        s.write(0x14, 0x80, 0);
        s.write(0x12, 0x11, 0);
        assert_eq!(s.read(0x1C, 9 * 100), 100);
        assert_eq!(s.read(0x1C, 30_000), 0x88, "sustain level");
        s.write(0x12, 0x10, 30_000);
        assert_eq!(s.read(0x1C, 80_000), 0);
        s.sync(i32::MAX / 4); // a long wait is no trouble
    }
}
