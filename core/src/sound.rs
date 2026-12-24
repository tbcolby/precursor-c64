//! What comes out of the sound chip: three voices, the filter and the volume,
//! at 8000 samples a second.
//!
//! The machine only notes down what is written to the chip and when
//! ([`crate::sid::Sid::log`]). [`Synth`] plays those notes a moment later, at the
//! loudspeaker's own pace. If the machine falls behind because a picture takes
//! long, a note is held a little longer: the tune waits, and there is no hole.
//!
//! Everything is worked out four times as often as it is heard, and filtered
//! down, so that high notes don't bring false low ones with them.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::sid::{Envelope, CLOCK};
use crate::vic::FRAME_CYCLES;

pub const RATE: u32 = 8000;
const TIMES: u32 = 4;
/// Cycles in one step, in 256ths. The same number turns a voice's frequency
/// into the step of its 32 bit phase.
const STEP: u32 = (CLOCK as u64 * 256 / (RATE * TIMES) as u64) as u32;
/// Cycles in one sample, in 16ths.
const SAMPLE: i32 = (CLOCK as u64 * 16 / RATE as u64) as i32;

/// How far behind the machine to play, in cycles, and how far at most.
const BEHIND: i32 = CLOCK as i32 / 16;
const FAR_BEHIND: i32 = CLOCK as i32 / 4;
/// Writes that may wait. Programs that play samples make thousands a second.
const MOST: usize = 8192;
/// Samples to fade in or out: 32 ms.
const FADE: i32 = 256;
/// Never louder than this, whatever a program does.
pub const LIMIT: i32 = 20_000;

/// A low-pass at 3400 Hz for 32000 samples a second, of 24 (a windowed sinc,
/// the sum is 4096). Only half: the other half is the same backwards.
const DOWN: [i32; 12] = [11, 11, 2, -26, -66, -96, -75, 29, 224, 474, 709, 851];

/// Somebody wrote to a register of the chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Write {
    /// Cycles from the start of the frame.
    pub at: i32,
    pub reg: u8,
    pub val: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Loud {
    Off,
    Quiet,
    #[default]
    Normal,
    Loud,
}

impl Loud {
    pub const ALL: [Loud; 4] = [Loud::Off, Loud::Quiet, Loud::Normal, Loud::Loud];

    pub fn name(self) -> &'static str { ["off", "quiet", "normal", "loud"][self as usize] }

    pub fn next(self) -> Loud { Self::ALL[(self as usize + 1) % 4] }

    pub fn from_index(i: u8) -> Loud { Self::ALL.get(i as usize).copied().unwrap_or_default() }

    /// In sixteenths.
    fn gain(self) -> i32 { [0, 14, 36, 72][self as usize] }
}

#[derive(Clone)]
struct Voice {
    phase: u32,
    noise: u32,
    env: Envelope,
    /// The top bit of the phase went up in this step: the next voice may be tied to it.
    turned: bool,
}

impl Voice {
    /// The noise moves each time bit 19 of 24 goes up.
    fn shuffle(&mut self, was: u32, speed: u32) {
        let half = 1u64 << 27;
        let ups = ((was as u64 + speed as u64 + half) >> 28) - ((was as u64 + half) >> 28);
        for _ in 0..ups {
            self.noise = (self.noise << 1 | (self.noise >> 22 ^ self.noise >> 17) & 1) & 0x7F_FFFF;
        }
    }
}

pub struct Synth {
    regs: [u8; 32],
    voices: [Voice; 3],
    /// Writes, with the time as `now` counts it.
    queue: VecDeque<Write>,
    /// The time that is being heard, in cycles. It goes round and round.
    now: i32,
    /// Cycles the machine has run that haven't been heard, and 16ths of one.
    ahead: i32,
    part: i32,
    low: i32,
    band: i32,
    /// The latest 24 steps, twice, so that they always lie in one piece somewhere.
    recent: [i32; 48],
    at: usize,
    /// For taking the constant part out.
    before: i32,
    out: i32,
    fade: i32,
    on: bool,
    pub loud: Loud,
    /// Voices that whoever listens doesn't want to hear, a bit for each.
    pub mute: u8,
}

impl Default for Synth {
    fn default() -> Self { Self::new() }
}

impl Synth {
    pub fn new() -> Self {
        let voice = Voice { phase: 0, noise: 0x7F_FFF8, env: Envelope::new(), turned: false };
        Synth {
            regs: [0; 32],
            voices: [voice.clone(), voice.clone(), voice],
            queue: VecDeque::new(),
            now: 0,
            ahead: 0,
            part: 0,
            low: 0,
            band: 0,
            recent: [0; 48],
            at: 0,
            before: 0,
            out: 0,
            fade: 0,
            on: false,
            loud: Loud::Normal,
            mute: 0,
        }
    }

    /// Another program, or a saved place: the chip as it is there, and no echo
    /// of what was before.
    pub fn begin(&mut self, regs: &[u8; 32]) {
        *self = Synth { fade: self.fade, on: self.on, loud: self.loud, mute: self.mute, out: self.out, ..Synth::new() };
        for (r, &v) in regs.iter().enumerate() {
            self.set(r as u8, v);
        }
    }

    /// Play, or fall silent.
    pub fn play(&mut self, on: bool) { self.on = on; }

    /// Nothing to hear now, nor soon.
    pub fn quiet(&self) -> bool { self.fade == 0 && (!self.on || self.loud == Loud::Off) }

    /// The machine has done a frame, and wrote this.
    pub fn frame(&mut self, writes: &mut Vec<Write>) {
        if self.quiet() {
            // Nobody listens. Only what is in the registers counts.
            while let Some(w) = self.queue.pop_front() {
                self.set(w.reg, w.val);
            }
            writes.drain(..).for_each(|w| self.set(w.reg, w.val));
            self.ahead = 0;
            return;
        }
        for w in writes.drain(..) {
            if self.queue.len() >= MOST {
                if let Some(w) = self.queue.pop_front() {
                    self.set(w.reg, w.val);
                }
            }
            self.queue.push_back(Write { at: self.now.wrapping_add(self.ahead + w.at.max(0)), ..w });
        }
        self.ahead += FRAME_CYCLES;
        if self.ahead > FAR_BEHIND {
            self.pass(self.ahead - BEHIND);
        }
    }

    /// Time goes by: do what was written in it.
    fn pass(&mut self, cycles: i32) {
        self.ahead -= cycles;
        self.now = self.now.wrapping_add(cycles);
        while let Some(&w) = self.queue.front().filter(|w| w.at.wrapping_sub(self.now) < 0) {
            self.queue.pop_front();
            self.set(w.reg, w.val);
        }
    }

    fn set(&mut self, reg: u8, val: u8) {
        let reg = reg as usize & 31;
        let old = core::mem::replace(&mut self.regs[reg], val);
        if reg < 21 && reg % 7 == 4 {
            let v = &mut self.voices[reg / 7];
            if (val ^ old) & 1 != 0 {
                v.env.gate(val & 1 != 0);
            }
            if val & 8 != 0 {
                (v.phase, v.noise) = (0, 0x7F_FFF8);
            }
        }
    }

    /// How loud each voice is, 0 to 255.
    pub fn levels(&self) -> [u8; 3] { core::array::from_fn(|n| self.voices[n].env.level) }

    /// The next samples. False when all of them are silence and so will be the next.
    pub fn render(&mut self, out: &mut [i16]) -> bool {
        for o in out.iter_mut() {
            if self.quiet() {
                *o = 0;
                continue;
            }
            // The tune goes a little faster when it is late and slower when the
            // machine is hardly ahead. The pitch stays.
            let pace = match self.ahead {
                a if a > BEHIND * 2 => SAMPLE + SAMPLE / 16,
                a if a < BEHIND / 2 => SAMPLE - SAMPLE / 16,
                _ => SAMPLE,
            };
            self.part += pace;
            let cycles = (self.part >> 4).min(self.ahead);
            self.part &= 15;
            self.pass(cycles);
            *o = self.sample() as i16;
        }
        !self.quiet()
    }

    fn sample(&mut self) -> i32 {
        for (n, v) in self.voices.iter_mut().enumerate() {
            let r = &self.regs[n * 7..];
            v.env.run(SAMPLE >> 4, r[5], r[6]);
        }
        let volume = self.regs[0x18] as i32 & 15;
        for v in self.steps() {
            // A constant voltage goes through the volume too: that's how samples are played.
            let v = (v + 1500) * volume;
            self.recent[self.at] = v;
            self.recent[self.at + 24] = v;
            self.at = if self.at == 23 { 0 } else { self.at + 1 };
        }
        // The two halves of the low-pass are the same.
        let recent: &[i32; 24] = self.recent[self.at..self.at + 24].try_into().unwrap();
        let sum: i32 = (0..12).map(|i| DOWN[i] * ((recent[i] + recent[23 - i]) >> 4)).sum();
        let x = sum >> 8;
        // Out with everything below about 20 Hz.
        self.out += (x - self.before) - (self.out >> 6);
        self.before = x;
        let want = if self.on && self.loud != Loud::Off { FADE } else { 0 };
        self.fade += (want - self.fade).signum();
        if self.fade == 0 {
            self.out = 0;
        }
        let gain = if self.loud == Loud::Off { Loud::Quiet.gain() } else { self.loud.gain() };
        limit((((self.out >> 2) * gain) >> 6) * self.fade / FADE)
    }

    /// The steps of one sample. Voices that have nothing to do with each other,
    /// as most of the time, are done one after the other, which is quicker.
    fn steps(&mut self) -> [i32; TIMES as usize] {
        if (self.regs[4] | self.regs[11] | self.regs[18]) & 0x0E != 0 {
            return core::array::from_fn(|_| self.step());
        }
        let (route, mode) = (self.regs[0x17], self.regs[0x18]);
        let (mut dry, mut wet) = ([0i32; TIMES as usize], [0i32; TIMES as usize]);
        for (n, v) in self.voices.iter_mut().enumerate() {
            let r: &[u8; 7] = self.regs[n * 7..n * 7 + 7].try_into().unwrap();
            let speed = u16::from_le_bytes([r[0], r[1]]) as u32 * STEP;
            let level = v.env.level as i32;
            let to = if route >> n & 1 != 0 { &mut wet } else { &mut dry };
            let heard = level != 0 && self.mute >> n & 1 == 0 && r[4] & 0xF0 != 0 && (route >> n & 1 != 0 || n < 2 || mode & 0x80 == 0);
            if !heard && r[4] & 0x80 == 0 {
                let last = v.phase.wrapping_add(speed * (TIMES - 1));
                v.phase = last.wrapping_add(speed);
                v.turned = !last & v.phase & 0x8000_0000 != 0;
                continue;
            }
            for o in to {
                let was = v.phase;
                v.phase = was.wrapping_add(speed);
                v.turned = !was & v.phase & 0x8000_0000 != 0;
                if r[4] & 0x80 != 0 {
                    v.shuffle(was, speed);
                }
                if heard {
                    *o += ((wave(r, was, v.phase, speed, v.noise, 0) - 2048) * level) >> 8;
                }
            }
        }
        if route & 7 == 0 && self.low | self.band == 0 {
            return dry;
        }
        core::array::from_fn(|i| self.filter(dry[i], wet[i]))
    }

    /// All voices mixed, one step: about 6000 either way at most.
    fn step(&mut self) -> i32 {
        let route = self.regs[0x17];
        let mode = self.regs[0x18];
        let (mut dry, mut wet) = (0i32, 0i32);
        let turned = self.voices[2].turned; // as of the last step
        let mut last = (self.voices[2].phase, turned);
        for n in 0..3 {
            let r: &[u8; 7] = self.regs[n * 7..n * 7 + 7].try_into().unwrap();
            let v = &mut self.voices[n];
            let ctrl = r[4];
            let speed = u16::from_le_bytes([r[0], r[1]]) as u32 * STEP;
            let was = v.phase;
            v.turned = false;
            if ctrl & 8 == 0 {
                v.phase = was.wrapping_add(speed);
                v.turned = !was & v.phase & 0x8000_0000 != 0;
                if ctrl & 2 != 0 && last.1 {
                    v.phase = 0;
                }
                if ctrl & 0x80 != 0 {
                    v.shuffle(was, speed);
                }
            }
            let level = v.env.level as i32;
            let mix = if level == 0 || self.mute >> n & 1 != 0 || ctrl & 0xF0 == 0 { 0 } else { ((wave(r, was, v.phase, speed, v.noise, last.0) - 2048) * level) >> 8 };
            last = (v.phase, v.turned);
            if route >> n & 1 != 0 {
                wet += mix;
            } else if n < 2 || mode & 0x80 == 0 {
                dry += mix;
            }
        }
        if route & 7 == 0 && self.low | self.band == 0 {
            return dry;
        }
        self.filter(dry, wet)
    }

    fn filter(&mut self, dry: i32, wet: i32) -> i32 {
        let (route, mode) = (self.regs[0x17], self.regs[0x18]);
        // A state variable filter. The cutoff rises evenly, as on the later chips.
        let cut = (self.regs[0x16] as i32) << 3 | self.regs[0x15] as i32 & 7;
        let f = (24 + cut * 19 / 4).min(4096); // 2 sin(pi * cutoff / 32000) * 4096, nearly
        let damp = 5800 - (route as i32 >> 4) * 290;
        self.low = (self.low + ((f * self.band) >> 12)).clamp(-30_000, 30_000);
        let high = wet - self.low - ((damp * self.band) >> 12);
        self.band = (self.band + ((f * high) >> 12)).clamp(-30_000, 30_000);
        if wet == 0 && self.low.abs() < 8 && self.band.abs() < 8 {
            (self.low, self.band) = (0, 0);
        }
        dry + if mode & 0x10 != 0 { self.low } else { 0 } + if mode & 0x20 != 0 { self.band } else { 0 } + if mode & 0x40 != 0 { high } else { 0 }
    }
}

/// The shape of a voice over one step, 0 to 4095. `was` and `phase` are its
/// ends; jumps in the middle count for the part they take.
fn wave(r: &[u8; 7], was: u32, phase: u32, speed: u32, noise: u32, other: u32) -> i32 {
    let ctrl = r[4];
    let mut v = 4095;
    if ctrl & 0x10 != 0 {
        let turn = phase ^ if ctrl & 4 != 0 { other & 0x8000_0000 } else { 0 };
        let t = if turn & 0x8000_0000 != 0 { !phase } else { phase };
        v &= (t >> 19) as i32 & 4095;
    }
    if ctrl & 0x20 != 0 {
        let s = if phase < was && speed > 1 << 20 && ctrl & 0x50 == 0 {
            // It fell in this step: how much of it was before and after?
            let after = (phase / (speed >> 12)).min(4096) as i32;
            (4095 * (4096 - after)) >> 12
        } else {
            (phase >> 20) as i32
        };
        v &= s;
    }
    if ctrl & 0x40 != 0 {
        let width = (u16::from_le_bytes([r[2], r[3]]) as u32 & 0xFFF) << 20;
        let high = |p: u32| p >= width;
        let p = if ctrl & 8 != 0 {
            4095
        } else if high(phase) == high(was) || speed < 1 << 20 || ctrl & 0x30 != 0 {
            if high(phase) { 4095 } else { 0 }
        } else if high(phase) {
            ((phase - width) / (speed >> 12)).min(4095) as i32
        } else {
            4095 - (phase / (speed >> 12)).min(4095) as i32
        };
        v &= p;
    }
    if ctrl & 0x80 != 0 {
        v &= (crate::sid::noise_byte(noise) as i32) << 4;
    }
    v
}

/// Straight up to three quarters of the limit, then ever flatter, never over it.
fn limit(v: i32) -> i32 {
    const KNEE: i32 = LIMIT * 3 / 4;
    const ROOM: i32 = LIMIT - KNEE;
    let a = v.abs();
    let l = if a <= KNEE { a } else { KNEE + ROOM - ROOM * ROOM / (ROOM + (a - KNEE).min(200_000)) };
    if v < 0 { -l } else { l }
}

/// The synth, shared by the app and whoever has a loudspeaker.
#[derive(Clone, Default)]
pub struct Speaker(Arc<Mutex<Synth>>);

impl Speaker {
    /// Only numbers are in there: fine even if somebody panicked holding it.
    pub fn synth(&self) -> MutexGuard<'_, Synth> { self.0.lock().unwrap_or_else(|e| e.into_inner()) }
}

/// How many blocks of 32 ms to keep ready for the loudspeaker, or one more: few, so that a
/// shot is heard at once, and more from the time that they once ran out.
pub struct Feed {
    wanted: usize,
    running: bool,
}

impl Default for Feed {
    fn default() -> Self { Feed { wanted: 2, running: false } }
}

impl Feed {
    /// The loudspeaker starts, with nothing waiting.
    pub fn begin(&mut self) { self.running = false; }

    /// `waiting` blocks are left: how many more?
    pub fn ask(&mut self, waiting: usize) -> usize {
        if self.running && waiting == 0 {
            self.wanted = (self.wanted + 1).min(8);
        }
        self.running = true;
        // Handing them over costs the same for one as for all.
        if waiting < self.wanted { self.wanted + 1 - waiting } else { 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn writes(w: &[(u8, u8)]) -> Vec<Write> { w.iter().map(|&(reg, val)| Write { at: 0, reg, val }).collect() }

    /// A synth playing one voice, after it has faded in.
    fn one(ctrl: u8, freq: u16, more: &[(u8, u8)]) -> Synth {
        let mut s = Synth::new();
        s.play(true);
        let mut w = vec![(0x18, 15), (5, 0), (6, 0xF0), (0, freq as u8), (1, (freq >> 8) as u8), (3, 8)];
        w.extend_from_slice(more);
        w.push((4, ctrl));
        s.frame(&mut writes(&w));
        listen(&mut s, 1600);
        s
    }

    /// Samples with the machine running along.
    fn listen(s: &mut Synth, n: usize) -> Vec<i16> {
        let mut v = Vec::new();
        let mut owed = 0.0;
        while v.len() < n {
            let mut b = [0i16; 40];
            s.render(&mut b);
            v.extend(b);
            owed += 40.0 * CLOCK as f64 / 8000.0;
            if owed >= FRAME_CYCLES as f64 {
                owed -= FRAME_CYCLES as f64;
                s.frame(&mut Vec::new());
            }
        }
        v
    }

    /// How much of a frequency there is (Goertzel).
    fn power(v: &[i16], hz: f64) -> f64 {
        let w = core::f64::consts::TAU * hz / 8000.0;
        let (mut a, mut b) = (0.0, 0.0);
        for (i, &x) in v.iter().enumerate() {
            let hann = 0.5 - 0.5 * (core::f64::consts::TAU * i as f64 / v.len() as f64).cos();
            let c = x as f64 * hann + 2.0 * w.cos() * a - b;
            (a, b) = (c, a);
        }
        ((a * a + b * b - 2.0 * w.cos() * a * b).max(0.0)).sqrt() / v.len() as f64
    }

    fn freq(hz: f64) -> u16 { (hz * 16_777_216.0 / CLOCK as f64).round() as u16 }

    #[test]
    fn the_loudspeaker_gets_more_once_it_ran_out() {
        let mut f = Feed::default();
        assert_eq!([f.ask(0), f.ask(1), f.ask(0), f.ask(1), f.ask(4)], [3, 2, 4, 3, 0]);
        f.begin();
        assert_eq!(f.ask(0), 4, "nothing is wrong with an empty start");
        assert!((0..50).all(|_| f.ask(0) <= 9));
    }

    #[test]
    fn the_low_pass_adds_up() { assert_eq!(DOWN.iter().sum::<i32>() * 2, 4096); }

    #[test]
    fn a_note_has_the_right_pitch() {
        for hz in [55.0, 440.0, 1760.0] {
            for ctrl in [0x11, 0x21, 0x41] {
                let v = listen(&mut one(ctrl, freq(hz), &[]), 8000);
                let best = (-40..=40).map(|c| hz * 2f64.powf(c as f64 / 1200.0)).max_by(|a, b| power(&v, *a).total_cmp(&power(&v, *b))).unwrap();
                assert!((best / hz - 1.0).abs() < 0.004, "{ctrl:x} {hz}: {best}");
            }
        }
    }

    /// High notes bring no loud false ones. Listen between the harmonics.
    #[test]
    fn what_folds_back_is_faint() {
        for ctrl in [0x21, 0x41] {
            let hz = 1318.5;
            let v = listen(&mut one(ctrl, freq(hz), &[]), 8000);
            let note = power(&v, hz);
            let worst = (100..3900).step_by(5).map(|f| f as f64).filter(|f| (f / hz - (f / hz).round()).abs() * hz > 25.0).map(|f| power(&v, f)).fold(0.0, f64::max);
            assert!(worst < note / 25.0, "{ctrl:x}: {worst} against {note}");
        }
    }

    #[test]
    fn a_square_has_no_even_harmonics_and_a_narrow_pulse_has() {
        let v = listen(&mut one(0x41, freq(300.0), &[]), 8000);
        assert!(power(&v, 600.0) < power(&v, 300.0) / 30.0 && power(&v, 900.0) > power(&v, 300.0) / 4.0);
        let v = listen(&mut one(0x41, freq(300.0), &[(3, 2)]), 8000);
        assert!(power(&v, 600.0) > power(&v, 300.0) / 2.0);
    }

    #[test]
    fn the_filter_takes_away_what_it_should() {
        // A saw at 200 Hz: the note against its tenth harmonic.
        let ratio = |mode: u8, cut: u8| {
            let v = listen(&mut one(0x21, freq(200.0), &[(0x17, 1), (0x16, cut), (0x18, mode | 15)]), 8000);
            power(&v, 200.0) / power(&v, 2000.0)
        };
        let open = ratio(0x10, 255);
        assert!((5.0..20.0).contains(&open), "{open}");
        assert!(ratio(0x10, 10) > open * 6.0, "low pass");
        assert!(ratio(0x40, 60) < open / 4.0, "high pass");
        // Resonance: the harmonic at the cutoff sticks out.
        let peak = |res: u8| {
            let v = listen(&mut one(0x21, freq(200.0), &[(0x17, 1 | res << 4), (0x16, 26), (0x18, 0x1F)]), 8000);
            power(&v, 1200.0)
        };
        assert!(peak(15) > peak(0) * 1.6, "{} {}", peak(15), peak(0));
    }

    #[test]
    fn ring_and_sync_need_the_other_voice() {
        let base = |ctrl| listen(&mut one(ctrl, freq(500.0), &[(14, freq(180.0) as u8), (15, (freq(180.0) >> 8) as u8)]), 8000);
        let (plain, ring) = (base(0x11), base(0x15));
        assert!(power(&ring, 680.0) > power(&plain, 680.0) * 10.0 && power(&ring, 320.0) > power(&plain, 320.0) * 10.0);
        let sync = base(0x23);
        assert!(power(&sync, 180.0) > power(&base(0x21), 180.0) * 10.0, "the other voice sets the pitch");
    }

    #[test]
    fn notes_end_and_samples_are_heard() {
        let mut s = one(0x21, freq(440.0), &[]);
        let loud = |v: &[i16]| v.iter().map(|x| x.unsigned_abs() as u32).max().unwrap();
        assert!(loud(&listen(&mut s, 800)) > 2000);
        s.frame(&mut writes(&[(4, 0x20)]));
        listen(&mut s, 4000);
        assert!(loud(&listen(&mut s, 800)) < 40, "{}", loud(&listen(&mut s, 800)));
        // Volume up and down 500 times a second, no voice on.
        let mut v = Vec::new();
        for f in 0..50 {
            let mut w: Vec<Write> = (0..20).map(|i| Write { at: i * FRAME_CYCLES / 20, reg: 0x18, val: (i % 2 * 15) as u8 }).collect();
            s.frame(&mut w);
            let mut b = [0i16; 160];
            s.render(&mut b);
            if f > 10 {
                v.extend(b);
            }
        }
        assert!(loud(&v) > 1000 && power(&v, 500.0) > 20.0 * power(&v, 330.0));
    }

    /// Whatever a program does: never over the limit, no jump when it starts or stops.
    #[test]
    fn nothing_is_ever_too_loud_or_sudden() {
        let mut seed = 5u32;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let mut s = Synth::new();
        s.loud = Loud::Loud;
        for round in 0..3000 {
            let mut w: Vec<Write> = (0..rnd() % 40).map(|i| Write { at: (i * 480) as i32, reg: rnd() as u8, val: rnd() as u8 }).collect();
            s.frame(&mut w);
            if round % 50 == 0 {
                s.play(round % 100 == 0);
            }
            let mut b = vec![0i16; 100 + (rnd() % 120) as usize];
            s.render(&mut b);
            assert!(b.iter().all(|v| (*v as i32).abs() <= LIMIT));
            assert!(s.queue.len() <= MOST && (0..=FAR_BEHIND).contains(&s.ahead), "{}", s.ahead);
        }
        // From silence into the loudest there is.
        let mut s = Synth::new();
        s.loud = Loud::Loud;
        assert!(!s.render(&mut [1; 9]));
        let mut w = Vec::new();
        for v in 0..3 {
            w.extend([(v * 7 + 1, 30), (v * 7 + 6, 0xF0), (v * 7 + 4, 0x21)]);
        }
        w.push((0x18, 15));
        s.frame(&mut writes(&w));
        s.play(true);
        let v = listen(&mut s, 400);
        let peak = |v: &[i16]| v.iter().map(|x| x.unsigned_abs() as i32).max().unwrap();
        assert!(peak(&v[..40]) < LIMIT / 5 && peak(&v[..100]) < LIMIT / 2 && peak(&v[300..]) > LIMIT / 2, "{} {} {}", peak(&v[..40]), peak(&v[..100]), peak(&v[300..]));
        s.play(false);
        let v = listen(&mut s, 400);
        assert!(peak(&v[240..260]) < LIMIT / 8 && peak(&v[300..]) == 0 && s.quiet());
    }

    /// The machine stops for a while: the note goes on, then the rest is heard.
    #[test]
    fn a_late_machine_leaves_no_hole() {
        let mut s = one(0x21, freq(440.0), &[]);
        let mut b = vec![0i16; 4000];
        s.render(&mut b);
        assert!(b[3000..].iter().any(|v| *v > 1500));
        s.frame(&mut vec![Write { at: 10_000, reg: 1, val: 60 }]);
        assert_eq!(s.regs[1], (freq(440.0) >> 8) as u8);
        listen(&mut s, 2000);
        assert_eq!(s.regs[1], 60);
        // Far ahead: it doesn't fall behind for ever.
        for _ in 0..100 {
            s.frame(&mut Vec::new());
        }
        assert!(s.ahead <= FAR_BEHIND);
    }

    #[test]
    fn the_quick_way_sounds_exactly_the_same() {
        let mut x = 9u32;
        let mut rnd = || {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            x >> 9
        };
        let (mut quick, mut slow) = (Synth::new(), Synth::new());
        let mut heard = 0;
        for i in 0..60_000 {
            if i % 97 == 0 {
                let (reg, val) = (rnd() as u8 % 25, rnd() as u8);
                // Mostly without the bits that tie voices together.
                let val = if reg % 7 == 4 && rnd() % 5 != 0 { val & 0xF1 } else { val };
                quick.set(reg, val);
                slow.set(reg, val);
            }
            for s in [&mut quick, &mut slow] {
                for n in 0..3 {
                    s.voices[n].env.run(SAMPLE >> 4, 0x22, 0xF4);
                }
            }
            let a = quick.steps();
            let b: [i32; 4] = core::array::from_fn(|_| slow.step());
            assert_eq!(a, b, "{i}");
            heard += (a[0] != a[3]) as u32;
        }
        assert!(heard > 10_000, "{heard}");
    }
}
