//! Going back. Every tenth of a second the whole machine is kept on a tape, and
//! so is every step that is taken by hand while it is stopped.
//!
//! What a saved place leaves out, because it makes no difference on the next
//! line, is in here: played on without a key, a program does precisely what it
//! did before. Disks are not on the tape: what was written to one stays.

use crate::machine::Machine;
use crate::state::State;
use crate::tape::Tape;
use crate::vic::{FRAME_CYCLES, ROW_BYTES};

/// The machine is kept every so many pictures: a tenth of a second.
pub const EVERY: u64 = 5;
/// Bytes for the past. How long that lasts depends on how much a program changes.
pub const ROOM: usize = 448 * 1024;
/// Moments in a second.
pub const SECOND: isize = 50 / EVERY as isize;

pub struct Past {
    tape: Tape,
    spare: Vec<u8>,
    /// A sum over the machine that was gone back to.
    came: u64,
}

impl Past {
    /// None if there isn't enough memory for it.
    pub fn new() -> Option<Self> {
        let mut spare = Vec::new();
        spare.try_reserve_exact(82_000).ok()?;
        Some(Past { tape: Tape::new(ROOM)?, spare, came: 0 })
    }

    /// Another program, or a saved place: nothing was before.
    pub fn clear(&mut self) { self.tape.clear(); }

    /// [`Machine::run_frame`], and keep where it leads to if it is time to.
    pub fn run_frame(&mut self, m: &mut Machine, draw: bool) -> bool {
        if (m.frames + 1) % EVERY != 0 || m.is_halfway() {
            return m.run_frame(draw);
        }
        // While a program runs, a moment is the machine as it was one picture
        // earlier, with its keys: that picture, run again, ends exactly here
        // and has been drawn on the way. Its own pictures would take too much room.
        m.begin();
        m.photograph(&mut self.spare);
        m.note_keys(&mut self.spare, self.tape.here());
        self.tape.push(&mut self.spare, 0);
        m.disk_used = m.files.count() > 0;
        let whole = m.run_frame(draw);
        self.tape.set_time(time(m));
        if !whole || m.disk_used {
            self.tape.take_back(); // it can't be run again
        }
        if whole && m.disk_used {
            self.keep(m);
        }
        whole
    }

    /// Keep the machine as it is now with the picture on the screen, unless it
    /// is kept already. What came after the moment that was gone back to is forgotten.
    pub fn keep(&mut self, m: &mut Machine) {
        if !self.tape.is_empty() && self.tape.steps().1 == 0 && self.tape.times().1 == time(m) {
            if self.tape.here().last() == Some(&STANDS) && same_picture(m, self.tape.here()) {
                m.photograph(&mut self.spare);
                if self.tape.here().starts_with(&self.spare) {
                    return;
                }
            } else {
                self.tape.take_back(); // the screen may show an older picture than that
            }
        }
        m.photograph(&mut self.spare);
        if !self.tape.is_empty() && self.tape.steps().1 > 0 && sum(&self.spare) == self.came {
            return; // nothing has happened since
        }
        m.note_picture(&mut self.spare);
        if self.tape.is_empty() || self.tape.here() != self.spare.as_slice() {
            self.tape.push(&mut self.spare, time(m));
        }
    }

    /// So many moments back (less than 0) or forth. False if there are none.
    pub fn wind(&mut self, m: &mut Machine, moments: isize) -> bool {
        let mut any = false;
        for _ in 0..moments.unsigned_abs().min(self.tape.steps().0 + self.tape.steps().1) {
            if (if moments < 0 { self.tape.back() } else { self.tape.forth() }).is_none() {
                break;
            }
            any = true;
        }
        if any {
            m.go_back_to(self.tape.here());
            m.photograph(&mut self.spare);
            self.came = sum(&self.spare);
        }
        any
    }

    /// Hundredths of a second from the oldest moment to this one, and to the newest.
    pub fn times(&self) -> (u32, u32) {
        let (first, here, last) = self.tape.times();
        let t = |c: u64| (c.saturating_sub(first) * 100 / crate::sid::CLOCK as u64) as u32;
        (t(here), t(last))
    }

    /// Moments before and after this one.
    pub fn moments(&self) -> (usize, usize) { self.tape.steps() }
}

/// Cycles since the program was started.
fn time(m: &Machine) -> u64 { m.frames * FRAME_CYCLES as u64 + m.cpu.clock.max(0) as u64 }

impl Machine {
    /// Everything, to the cycle.
    fn exact(&mut self, s: &mut State) {
        let c = &mut self.cpu;
        for r in [&mut c.a, &mut c.x, &mut c.y, &mut c.sp, &mut c.p, &mut c.last_opcode] {
            s.u8(r);
        }
        s.u16(&mut c.pc);
        s.i32(&mut c.clock);
        s.bool(&mut c.halted);
        s.u16(&mut c.halt_pc);
        s.bool(&mut c.irq_due);
        self.exact_rest(s);
        self.bus.exact(s);
    }

    /// Write all of it to a buffer.
    pub fn photograph(&mut self, out: &mut Vec<u8>) {
        let mut s = State::over(core::mem::take(out));
        self.exact(&mut s);
        *out = s.finish();
    }

    /// Be what was photographed, with every key let go.
    fn develop(&mut self, photo: &[u8]) {
        self.exact(&mut State::reader(photo));
        self.release_all();
        self.look_again();
    }

    /// Bytes of its picture: the dots, and two colors to a byte if there are any.
    fn picture_len(&self) -> usize {
        self.bus.vic.framebuffer.len() + self.bus.vic.colours.as_ref().map_or(0, |c| c.len() / 2)
    }

    /// After the machine: the keys that are down, in the place of a picture.
    /// The rest is that of the moment before, so that it is no difference.
    fn note_keys(&self, out: &mut Vec<u8>, before: &[u8]) {
        let len = self.picture_len();
        match before.len().checked_sub(len + TAIL).filter(|&n| n == out.len()) {
            Some(n) => out.extend_from_slice(&before[n..n + len]),
            None => out.resize(out.len() + len, 0),
        }
        out.extend(self.bus.keys);
        out.extend(self.bus.joystick);
        out.push(RUNS);
    }

    /// After the machine: the picture as it is, half drawn or not.
    fn note_picture(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.bus.vic.framebuffer);
        if let Some(c) = &self.bus.vic.colours {
            out.extend(c.chunks_exact(2).map(|c| c[0] << 4 | c[1]));
        }
        out.extend([0; TAIL - 1]);
        out.push(STANDS);
    }

    /// Be that moment again, picture included, with every key let go.
    fn go_back_to(&mut self, photo: &[u8]) {
        let (len, body) = (self.picture_len(), photo.len());
        let Some(body) = body.checked_sub(len + TAIL) else { return };
        let (picture, tail) = photo[body..].split_at(len);
        self.develop(&photo[..body]);
        if tail.last() == Some(&STANDS) {
            let (dots, colors) = picture.split_at(self.bus.vic.framebuffer.len());
            self.bus.vic.framebuffer.copy_from_slice(dots);
            if let Some(c) = &mut self.bus.vic.colours {
                for (to, b) in c.chunks_exact_mut(2).zip(colors) {
                    to.copy_from_slice(&[b >> 4, b & 15]);
                }
            }
            return;
        }
        // Run that one picture, unseen by disks, by whoever listens and whoever waits for something.
        let aside = (self.disk.take(), core::mem::take(&mut self.files), self.bus.sid.log.take(), core::mem::take(&mut self.eye));
        let seen = (self.bus.trace.take(), self.bus.vic.waits.take(), self.bus.vic.touches.take());
        self.bus.keys.copy_from_slice(&tail[..8]);
        self.bus.joystick.copy_from_slice(&tail[8..10]);
        self.run_frame(true);
        (self.disk, self.files, self.bus.sid.log, self.eye) = aside;
        (self.bus.trace, self.bus.vic.waits, self.bus.vic.touches) = seen;
        self.release_all();
        self.look_again();
    }
}

/// Behind the picture: 8 rows of keys, two joysticks, and what kind of moment it is.
const TAIL: usize = 11;
const RUNS: u8 = 1;
const STANDS: u8 = 2;

fn sum(photo: &[u8]) -> u64 {
    photo.chunks(4).fold(0, |h: u64, c| (h ^ c.iter().fold(0, |n, &b| n << 8 | b as u64)).wrapping_mul(0x100_0000_01B3).rotate_left(23))
}

/// Is this the picture that is on the screen?
fn same_picture(m: &Machine, photo: &[u8]) -> bool {
    photo.len().checked_sub(m.picture_len() + TAIL).is_some_and(|n| photo[n..].starts_with(&m.bus.vic.framebuffer))
}

/// Size of a small picture: a third of the C64's.
pub const SMALL_W: usize = 112;
pub const SMALL_H: usize = 74;
/// Its bytes, one bit a dot, a set one is light.
pub const SMALL: usize = SMALL_W / 8 * SMALL_H;

/// A small copy of a picture, for the list of saved moments.
pub fn small(picture: &[u8]) -> Vec<u8> {
    const LEVEL: [[u32; 3]; 3] = [[1, 7, 4], [5, 3, 8], [6, 2, 5]];
    let light = |x: usize, y: usize| picture.get(y * ROW_BYTES + x / 8).is_some_and(|b| b << (x % 8) & 0x80 != 0);
    let mut out = vec![0; SMALL];
    for y in 0..SMALL_H {
        for x in 0..SMALL_W {
            let lit: u32 = (0..9).map(|k| light(3 * x + k % 3, 3 * y + k / 3) as u32).sum();
            if lit >= LEVEL[y % 3][x % 3] {
                out[y * SMALL_W / 8 + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::programs::{find, BUILTINS};

    fn started(id: &str) -> Machine { ready(&BUILTINS[find(id).unwrap()]) }

    fn ready(b: &crate::programs::Builtin) -> Machine {
        let mut m = Machine::new();
        m.launch_prg(&b.file()).ok().unwrap();
        m.port = b.port;
        m
    }

    fn photo(m: &mut Machine) -> Vec<u8> {
        let mut v = Vec::new();
        m.photograph(&mut v);
        v
    }

    // The promise: what comes after going back is what came the first time.
    #[test]
    fn played_on_it_does_what_it_did_before() {
        for id in ["edges", "raster", "swarm", "rooftops", "tunebox", "maze", "basic"] {
            let mut m = if id == "basic" {
                let mut m = Machine::new();
                let p = "10 X=RND(1)*9:PRINT X;:A$=A$+\"X\":IF LEN(A$)>50 THEN A$=\"\"\n20 GOTO 10";
                m.launch_prg(&crate::basic::words::program(p)).ok().unwrap();
                m
            } else {
                started(id)
            };
            let mut past = Past::new().unwrap();
            let mut seen = Vec::new();
            for _ in 0..300 {
                past.run_frame(&mut m, true);
                seen.push((m.frames, photo(&mut m), m.whole().to_vec()));
            }
            assert!(past.wind(&mut m, -31), "{id}");
            let at = seen.iter().position(|s| s.0 == m.frames).unwrap();
            assert!((140..=144).contains(&at), "{id}: {at}");
            assert!(m.whole() == seen[at].2, "{id}: the picture that belongs to it");
            assert!(photo(&mut m) == seen[at].1, "{id}");
            for s in &seen[at + 1..] {
                m.run_frame(true);
                assert!(photo(&mut m) == s.1, "{id} differs at {}", s.0);
                assert!(m.whole() == s.2, "{id} looks different at {}", s.0);
            }
        }
    }

    #[test]
    fn single_steps_can_be_taken_back() {
        let mut m = started("edges");
        (0..80).for_each(|_| { m.run_frame(true); });
        let mut past = Past::new().unwrap();
        let mut seen = Vec::new();
        for _ in 0..500 {
            past.keep(&mut m);
            seen.push(photo(&mut m));
            m.step();
        }
        past.keep(&mut m);
        for want in seen.iter().rev() {
            assert!(past.wind(&mut m, -1));
            assert!(photo(&mut m) == *want);
        }
        assert!(!past.wind(&mut m, -1) && past.wind(&mut m, 3) && photo(&mut m) == seen[3]);
        // From here another way: what came after is gone.
        m.bus.ram[0x9000] ^= 1;
        past.keep(&mut m);
        assert_eq!(past.moments(), (4, 0));
    }

    // Regression: after going back, the picture was that of the next moment.
    #[test]
    fn going_back_shows_what_was_shown() {
        for id in ["edges", "raster", "plasma", "rooftops"] {
            for color in [false, true] {
                let mut m = started(id);
                if color {
                    m.bus.vic.keep_colours();
                }
                let mut past = Past::new().unwrap();
                // Running, with a button held now and then, and only some pictures drawn.
                for f in 0..203 {
                    if f % 40 == 0 {
                        m.push_stick(16);
                    }
                    past.run_frame(&mut m, f % 3 == 0);
                }
                past.keep(&mut m);
                let look = |m: &mut Machine| {
                    let mut c = Vec::new();
                    m.in_colour(&mut c);
                    (photo(m), m.whole().to_vec(), if color { c } else { Vec::new() })
                };
                let mut seen = vec![look(&mut m)];
                // Whole pictures, single steps, and pictures from the middle of one.
                for k in 0..40 {
                    if !(4..=30).contains(&k) { m.run_frame(true); } else { (0..k * 9).for_each(|_| m.step()); }
                    past.keep(&mut m);
                    seen.push(look(&mut m));
                }
                for (n, want) in seen.iter().enumerate().rev().skip(1) {
                    past.keep(&mut m); // as the app does
                    assert!(past.wind(&mut m, -1), "{id} {n}");
                    let got = look(&mut m);
                    assert!(got.0 == want.0, "{id} {n}: the machine");
                    assert!(got.1 == want.1 && got.2 == want.2, "{id} {n}: the picture");
                }
                // And on, into what ran by itself.
                let mut before = m.frames + 1;
                while past.moments().0 > 0 {
                    past.keep(&mut m);
                    assert!(past.wind(&mut m, -1) && m.frames < before, "{id}: stuck at {}", m.frames);
                    before = m.frames;
                }
            }
        }
    }

    // A program that is loading can't be run again without its disk.
    #[test]
    fn a_moment_with_a_disk_in_it_is_right_too() {
        let mut m = Machine::new();
        m.disk = Some(crate::disk::Disk::blank(b"FILES"));
        m.launch_prg(&crate::basic::words::program("10 N=N+1:SAVE \"@0:A\",8:PRINT N\n20 GOTO 10")).ok().unwrap();
        let mut past = Past::new().unwrap();
        let mut seen = Vec::new();
        for _ in 0..200 {
            past.run_frame(&mut m, true);
            seen.push((m.frames, photo(&mut m), m.whole().to_vec()));
        }
        for _ in 0..20 {
            assert!(past.wind(&mut m, -1));
            let s = seen.iter().find(|s| s.0 == m.frames).unwrap();
            assert!(photo(&mut m) == s.1 && m.whole() == s.2, "{}", s.0);
        }
    }

    #[test]
    fn keeping_it_changes_nothing() {
        let (mut a, mut b) = (started("edges"), started("edges"));
        let mut past = Past::new().unwrap();
        for _ in 0..60 {
            a.run_frame(true);
            past.run_frame(&mut b, true);
            for m in [&mut a, &mut b] {
                (0..7).for_each(|_| m.step());
            }
            past.keep(&mut b);
            assert!(a.whole() == b.whole() && a.save_state() == b.save_state());
        }
    }

    #[test]
    fn it_goes_back_far_enough() {
        for b in BUILTINS.iter().filter(|b| b.by.is_none()) {
            let mut m = ready(b);
            let mut past = Past::new().unwrap();
            for f in 0..2600u32 {
                if f % 37 == 0 {
                    m.push_stick([16, 4, 8, 1, 2][(f / 37 % 5) as usize]);
                }
                past.run_frame(&mut m, false);
            }
            let (here, _) = past.times();
            println!("{}: {} s", b.name, here / 100);
            assert!(here > 1500, "{}: only {} hundredths", b.name, here);
        }
    }

    #[test]
    fn small_pictures_keep_their_shape() {
        let mut p = vec![0u8; ROW_BYTES * 224];
        p[ROW_BYTES * 111..].fill(0xFF);
        let s = small(&p);
        assert!(s[..14 * 37].iter().all(|&b| b == 0) && s[14 * 37..].iter().all(|&b| b == 0xFF));
        assert_eq!(small(&[]).len(), SMALL);
    }
}
