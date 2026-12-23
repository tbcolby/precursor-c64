//! SID: nothing is played. What programs can read back works: oscillator 3
//! and envelope 3 (used for random numbers and timing), and the paddle inputs.
//! Not modelled: hard sync and ring modulation of voice 3 by voice 2.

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

#[derive(Clone)]
pub struct Sid {
    pub regs: [u8; 32],
    acc: u32,
    noise: u32,
    env: u8,
    phase: Phase,
    /// Cycles not yet turned into an envelope step, and steps not yet into a change.
    env_cycles: i32,
    env_div: u8,
    pub last: i32,
}

impl Default for Sid {
    fn default() -> Self { Self::new() }
}

impl Sid {
    pub fn new() -> Self {
        Sid { regs: [0; 32], acc: 0, noise: 0x7F_FFF8, env: 0, phase: Phase::Release, env_cycles: 0, env_div: 0, last: 0 }
    }

    pub fn write(&mut self, reg: u8, val: u8, now: i32) {
        self.sync(now);
        let old = core::mem::replace(&mut self.regs[reg as usize & 31], val);
        if reg & 31 == 0x12 {
            if val & 1 != old & 1 {
                self.phase = if val & 1 != 0 { Phase::Attack } else { Phase::Release };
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
                self.env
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
            level: (if voice == 2 { self.env } else { 0 } as u32 * (self.regs[0x18] as u32 & 15) / 15) as u8,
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
            let n = self.noise;
            v &= [22, 20, 16, 13, 11, 7, 4, 2].iter().fold(0, |o, b| o << 1 | (n >> b & 1) as u8);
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
        self.envelope(n);
    }

    fn envelope(&mut self, n: i32) {
        let (ad, sr) = (self.regs[0x13], self.regs[0x14]);
        self.env_cycles += n;
        loop {
            let sustain = (sr >> 4) * 17;
            let rate = match self.phase {
                Phase::Attack => ad >> 4,
                Phase::Decay => ad & 15,
                Phase::Release => sr & 15,
            };
            let rate = RATE[rate as usize];
            let at_rest = match self.phase {
                Phase::Attack => false,
                Phase::Decay => self.env <= sustain,
                Phase::Release => self.env == 0,
            };
            if at_rest {
                self.env_cycles = 0;
            }
            if self.env_cycles < rate {
                return;
            }
            self.env_cycles -= rate;
            if self.phase == Phase::Attack {
                self.env = self.env.saturating_add(1);
                if self.env == 255 {
                    self.phase = Phase::Decay;
                }
                continue;
            }
            // Falling is slower the lower it gets, roughly an exponential.
            self.env_div += 1;
            let every = match self.env {
                94..=255 => 1,
                55..=93 => 2,
                27..=54 => 4,
                15..=26 => 8,
                7..=14 => 16,
                _ => 30,
            };
            if self.env_div >= every {
                self.env_div = 0;
                self.env -= 1;
            }
        }
    }

    pub(crate) fn state(&mut self, s: &mut crate::state::State) {
        s.bytes(&mut self.regs);
        s.u32(&mut self.acc);
        s.u32(&mut self.noise);
        s.u8(&mut self.env);
        let mut p = self.phase as u8;
        s.u8(&mut p);
        self.phase = [Phase::Attack, Phase::Decay, Phase::Release][p as usize % 3];
        s.i32(&mut self.last);
        self.acc &= 0xFF_FFFF;
        (self.env_cycles, self.env_div) = (0, 0);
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
