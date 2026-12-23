//! A joystick from a keyboard that only reports presses.
//!
//! Xous tells an app when a key goes down, then nothing for half a second,
//! then a repeat every 50 ms while it is held, and never that it was let go.
//! So the stick has to guess how long to stay pushed; the three feels are three
//! guesses, each right for some games.

use crate::memory::joy;

/// Frames until a held key starts repeating (500 ms), and a bit.
const FIRST_REPEAT: u16 = 27;
/// Longest time between two repeats of a held key, in frames.
const REPEAT: u16 = 5;
/// A tap on fire, unless a game wants a longer one.
pub const FIRE: u16 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feel {
    /// Pushed until just after the key is let go; a tap lasts half a second.
    /// Both axes work at once.
    Hold,
    /// A short push for each press.
    Tap,
    /// Keeps going until another direction is pressed, or the same one again.
    Stay,
}

impl Feel {
    pub const ALL: [Feel; 3] = [Feel::Hold, Feel::Tap, Feel::Stay];

    pub fn name(self) -> &'static str {
        match self {
            Feel::Hold => "Hold",
            Feel::Tap => "Tap",
            Feel::Stay => "Keep going",
        }
    }

    pub fn next(self) -> Feel { Self::ALL[(self as usize + 1) % 3] }

    pub fn from_index(i: u8) -> Feel { Self::ALL[i as usize % 3] }
}

/// One key: how long ago it was last reported, how long to act on it, and
/// whether it has been repeating.
#[derive(Clone, Copy, Default)]
struct Held {
    since: u16,
    left: u16,
    first: bool,
}

#[derive(Clone)]
pub struct Joystick {
    pub feel: Feel,
    /// Fire on and off all the time.
    pub autofire: bool,
    /// Frames that a tap on fire lasts.
    pub fire: u16,
    keys: [Held; 5],
    /// Fire was pressed while it was down: let go for a frame first.
    again: bool,
    clock: u16,
}

impl Default for Joystick {
    fn default() -> Self { Self::new() }
}

const FOREVER: u16 = u16::MAX;

impl Joystick {
    pub fn new() -> Self {
        let idle = Held { since: FOREVER, ..Held::default() };
        Joystick { feel: Feel::Hold, autofire: false, fire: FIRE, keys: [idle; 5], again: false, clock: 0 }
    }

    /// Let go of everything.
    pub fn release(&mut self) {
        *self = Joystick { feel: self.feel, autofire: self.autofire, fire: self.fire, ..Joystick::new() };
    }

    /// A key report for one of [`joy`]'s directions or fire.
    pub fn press(&mut self, what: u8) {
        let i = what.trailing_zeros() as usize;
        let Some(&k) = self.keys.get(i) else { return };
        // Is the key being held, or is this a new press?
        let repeat = k.since <= REPEAT || k.first && (FIRST_REPEAT - 4..=FIRST_REPEAT + 1).contains(&k.since);
        let moving = k.left > 0;
        let mut now = Held { since: 0, left: 0, first: !repeat };
        if what == joy::FIRE {
            now.left = self.fire.max(if repeat { REPEAT + 1 } else { 0 });
            self.again = moving && !repeat;
            self.keys[i] = now;
            return;
        }
        now.left = match self.feel {
            Feel::Hold if repeat => REPEAT + 1,
            Feel::Hold => FIRST_REPEAT + 1,
            Feel::Tap => REPEAT + 1,
            Feel::Stay if moving && !repeat => 0, // the same way again: stop
            Feel::Stay if repeat && !moving => 0,
            Feel::Stay => FOREVER,
        };
        self.keys[i] = now;
        // The other way on the same axis goes at once; in Stay any other way does.
        for j in 0..4 {
            if j != i && (j / 2 == i / 2 || self.feel == Feel::Stay) {
                self.keys[j].left = 0;
            }
        }
    }

    /// One frame on: which lines are pulled during it.
    pub fn tick(&mut self) -> u8 {
        self.clock = self.clock.wrapping_add(1);
        let mut out = 0;
        for (i, k) in self.keys.iter_mut().enumerate() {
            k.since = k.since.saturating_add(1);
            if k.left > 0 {
                if i == 4 && self.again {
                    self.again = false;
                    continue;
                }
                out |= 1 << i;
                if k.left != FOREVER {
                    k.left -= 1;
                }
            }
        }
        if self.autofire && self.clock / 3 % 2 == 0 {
            out |= joy::FIRE;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hold a key for `frames` as Xous would report it, then watch for a while.
    /// Returns for each frame whether the line was pulled.
    fn hold(j: &mut Joystick, what: u8, frames: usize, after: usize) -> Vec<bool> {
        (0..frames + after)
            .map(|f| {
                let ms = f * 20;
                if f == 0 || f < frames && ms >= 500 && (ms / 50 != (ms - 20) / 50) {
                    j.press(what);
                }
                j.tick() & what != 0
            })
            .collect()
    }

    #[test]
    fn hold_has_no_gap_before_the_repeats_and_ends_soon_after_them() {
        let mut j = Joystick::new();
        let t = hold(&mut j, joy::LEFT, 100, 40);
        assert!(t[..100].iter().all(|&x| x), "{t:?}");
        assert!(t[108..].iter().all(|&x| !x));
    }

    #[test]
    fn a_tap_is_short_in_tap_and_half_a_second_in_hold() {
        let count = |feel| {
            let mut j = Joystick { feel, ..Joystick::new() };
            hold(&mut j, joy::UP, 3, 60).iter().filter(|&&x| x).count()
        };
        assert_eq!((count(Feel::Tap), count(Feel::Hold), count(Feel::Stay)), (6, 28, 63));
    }

    #[test]
    fn the_other_way_takes_over_at_once_and_diagonals_work() {
        let mut j = Joystick::new();
        j.press(joy::LEFT);
        j.tick();
        j.press(joy::UP);
        assert_eq!(j.tick(), joy::LEFT | joy::UP);
        j.press(joy::RIGHT);
        assert_eq!(j.tick(), joy::RIGHT | joy::UP);
    }

    #[test]
    fn stay_goes_on_turns_and_stops() {
        let mut j = Joystick { feel: Feel::Stay, ..Joystick::new() };
        assert!(hold(&mut j, joy::LEFT, 60, 200).iter().all(|&x| x), "repeats don't stop it");
        j.press(joy::UP);
        assert_eq!(j.tick(), joy::UP);
        for _ in 0..60 {
            j.tick();
        }
        j.press(joy::UP);
        assert!((0..20).all(|_| j.tick() == 0));
        assert!(hold(&mut j, joy::UP, 60, 20).iter().all(|&x| x), "and starts again");
    }

    #[test]
    fn every_tap_on_fire_is_a_shot() {
        let mut j = Joystick::new();
        let (mut shots, mut was) = (0, false);
        for f in 0..70 {
            if f % 7 == 0 {
                j.press(joy::FIRE);
            }
            let now = j.tick() & joy::FIRE != 0;
            shots += (now && !was) as i32;
            was = now;
        }
        assert_eq!(shots, 10);
        j.autofire = true;
        assert!((0..12).filter(|_| j.tick() & joy::FIRE != 0).count() == 6);
    }
}
