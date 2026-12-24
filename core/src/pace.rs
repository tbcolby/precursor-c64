//! How much C64 time is due, and whether the machine is held.

/// How far the C64 may fall behind before it runs slower instead.
const MOST_OWED_US: u64 = 400_000;

#[derive(Default)]
pub struct Pace {
    /// C64 time still to be run, in microseconds, and when that was worked out.
    owed: u64,
    then: u64,
    held: bool,
    /// A long walk goes this many times as fast, if it isn't 0.
    pub times: u64,
}

impl Pace {
    /// Stopped to be looked at. Only [`Pace::go`] ends it.
    pub fn held(&self) -> bool { self.held }

    pub fn hold(&mut self) { self.held = true; }

    /// Go on after a hold, or with another program.
    pub fn go(&mut self, now_ms: u64) {
        self.held = false;
        self.rewind(now_ms);
    }

    /// Time was spent on something else, like painting a page: it isn't owed.
    /// A machine that is held stays held.
    pub fn rewind(&mut self, now_ms: u64) { (self.then, self.owed) = (now_ms, 0); }

    /// When time was last looked at.
    pub fn then(&self) -> u64 { self.then }

    pub fn tick(&mut self, now_ms: u64) {
        self.owed = (self.owed + now_ms.saturating_sub(self.then) * 1000 * self.times.max(1)).min(MOST_OWED_US);
        self.then = now_ms;
    }

    /// Whole frames that are due.
    pub fn frames(&self, frame_us: u32) -> u64 { if self.held { 0 } else { self.owed / frame_us as u64 } }

    /// Will a frame be due at this time?
    pub fn due(&self, now_ms: u64, frame_us: u32) -> bool {
        !self.held && self.owed + now_ms.saturating_sub(self.then) * 1000 * self.times.max(1) >= frame_us as u64
    }

    pub fn done(&mut self, frame_us: u32) { self.owed = self.owed.saturating_sub(frame_us as u64); }

    /// Nothing is owed: it runs as fast as it can anyway.
    pub fn forgive(&mut self) { self.owed = 0; }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Regression: painting the page again let go of a machine that was held.
    #[test]
    fn a_page_that_is_painted_again_leaves_a_held_machine_held() {
        let mut p = Pace::default();
        p.go(1000);
        p.hold();
        for now in [1100, 1200, 5000] {
            p.tick(now);
            p.rewind(now + 40);
            assert!(p.held() && p.frames(20_000) == 0);
        }
        p.go(5100);
        p.tick(5160);
        assert!(!p.held() && p.frames(20_000) == 3);
        (0..3).for_each(|_| p.done(20_000));
        assert!(!p.due(5179, 20_000) && p.due(5180, 20_000));
    }

    #[test]
    fn time_is_neither_lost_nor_owed_for_ever() {
        let mut p = Pace::default();
        p.go(0);
        let mut ran = 0;
        for now in (7..=10_000).step_by(7) {
            p.tick(now);
            for _ in 0..p.frames(19_950) {
                p.done(19_950);
                ran += 1;
            }
        }
        assert!((499..=501).contains(&ran), "{ran}");
        p.tick(60_000);
        assert_eq!(p.frames(20_000), 20, "after a long wait it runs slower instead");
        p.rewind(70_000);
        p.tick(70_010);
        assert_eq!(p.frames(20_000), 0);
    }
}
