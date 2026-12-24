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
}

impl Past {
    /// None if there isn't enough memory for it.
    pub fn new() -> Option<Self> {
        let mut spare = Vec::new();
        spare.try_reserve_exact(70_000).ok()?;
        Some(Past { tape: Tape::new(ROOM)?, spare })
    }

    /// Another program, or a saved place: nothing was before.
    pub fn clear(&mut self) { self.tape.clear(); }

    /// The machine is running: keep it, if it is time to.
    pub fn follow(&mut self, m: &mut Machine) {
        if m.frames % EVERY == 0 {
            self.keep(m);
        }
    }

    /// Keep the machine as it is now, unless it is kept already. What came
    /// after the moment that was gone back to is forgotten.
    pub fn keep(&mut self, m: &mut Machine) {
        if self.tape.is_empty() || self.tape.steps().1 > 0 || self.tape.times().1 != time(m) {
            m.photograph(&mut self.spare);
            if self.tape.is_empty() || self.tape.here() != self.spare.as_slice() {
                self.tape.push(&mut self.spare, time(m));
            }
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

    /// The same, with the picture that belongs to it.
    fn go_back_to(&mut self, photo: &[u8]) {
        self.develop(photo);
        // It isn't on the tape: run on until there is a whole one, unseen by
        // disks, by whoever listens and whoever waits for something.
        let aside = (self.disk.take(), core::mem::take(&mut self.files), self.bus.sid.log.take(), core::mem::take(&mut self.eye));
        let seen = (self.bus.trace.take(), self.bus.vic.waits.take(), self.bus.vic.touches.take());
        if self.is_halfway() {
            self.run_frame(true);
        }
        self.run_frame(true);
        (self.disk, self.files, self.bus.sid.log, self.eye) = aside;
        (self.bus.trace, self.bus.vic.waits, self.bus.vic.touches) = seen;
        self.develop(photo);
    }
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
                m.run_frame(true);
                past.follow(&mut m);
                seen.push((m.frames, photo(&mut m), m.whole().to_vec()));
            }
            assert!(past.wind(&mut m, -31), "{id}");
            let at = seen.iter().position(|s| s.0 == m.frames).unwrap();
            assert!((140..=144).contains(&at), "{id}: {at}");
            // The next picture: the tape has the moment before the beam begins it.
            assert!(m.whole() == seen[at + 1].2, "{id}: the picture that belongs to it");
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

    #[test]
    fn keeping_it_changes_nothing() {
        let (mut a, mut b) = (started("edges"), started("edges"));
        let mut past = Past::new().unwrap();
        for _ in 0..60 {
            a.run_frame(true);
            b.run_frame(true);
            past.follow(&mut b);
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
                m.run_frame(false);
                past.follow(&mut m);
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
