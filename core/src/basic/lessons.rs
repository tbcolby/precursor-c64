//! Thirty short programs to change, the disk they are on, and what to do next.

use super::words::program;
use crate::disk::Disk;
use crate::machine::Machine;

const TEXT: &str = include_str!("../../programs/basic/learn.txt");

pub struct Lesson {
    pub title: &'static str,
    /// What there is to see in it.
    pub about: &'static str,
    /// A line to type, and it does something else.
    pub change: &'static str,
    pub listing: String,
}

/// All of them, the easy ones first.
pub fn all() -> Vec<Lesson> {
    let mut v: Vec<Lesson> = Vec::new();
    for l in TEXT.lines() {
        if let Some((title, about)) = l.strip_prefix("= ").and_then(|l| l.split_once(" = ")) {
            v.push(Lesson { title, about, change: "", listing: String::new() });
        } else if let Some(last) = v.last_mut() {
            match l.strip_prefix("> ") {
                Some(c) => last.change = c,
                None => {
                    last.listing.push_str(l);
                    last.listing.push('\n');
                }
            }
        }
    }
    v
}

/// The disk they are on, always the same.
pub fn disk() -> Disk {
    let mut d = Disk::blank(b"LEARN");
    for l in all() {
        if d.write(l.title.as_bytes(), &program(&l.listing)).is_err() {
            break;
        }
    }
    Disk::open(d.image().to_vec()).unwrap_or(d)
}

/// Where somebody is with a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Fresh,
    Runs,
    /// It ran, now change it.
    Change,
    Changed,
    OwnRuns,
    Own,
}

/// Watches a program being changed, and knows what comes next.
pub struct Guide {
    pub number: usize,
    pub lesson: Lesson,
    bytes: Vec<u8>,
    pub step: Step,
}

impl Guide {
    pub fn new(number: usize) -> Option<Self> {
        let lesson = all().into_iter().nth(number)?;
        Some(Self { number, bytes: program(&lesson.listing)[2..].to_vec(), lesson, step: Step::Fresh })
    }

    /// Put the program into a machine that has just started, and list it.
    pub fn begin(&mut self, m: &mut Machine) {
        m.put_program(&self.bytes);
        let end = 0x801 + self.bytes.len();
        self.bytes.copy_from_slice(&m.bus.ram[0x801..end]);
        m.command("LIST");
        // Until it is all there, so that no key comes too early.
        for _ in 0..100 {
            m.frame();
            if m.at_ready() {
                break;
            }
        }
    }

    /// Which program a machine has that was saved earlier, if it is as it was.
    pub fn of(m: &Machine) -> Option<Self> {
        (0..all().len()).find_map(|n| {
            let mut own = Machine::new();
            let mut g = Guide::new(n)?;
            own.put_program(&g.bytes);
            let len = g.bytes.len();
            g.bytes.copy_from_slice(&own.bus.ram[0x801..0x801 + len]);
            (m.bus.ram[0x801..0x801 + len] == g.bytes[..]).then_some(g)
        })
    }

    /// Look at the machine. True if there is something new to say.
    pub fn look(&mut self, m: &Machine) -> bool {
        let own = m.bus.ram[0x801..].get(..self.bytes.len()) != Some(&self.bytes[..]);
        let runs = m.runs_program();
        let next = match (own, runs, self.step) {
            (false, true, _) => Step::Runs,
            (false, false, Step::Fresh) => Step::Fresh,
            (false, false, _) => Step::Change,
            (true, true, _) => Step::OwnRuns,
            (true, false, Step::OwnRuns | Step::Own) => Step::Own,
            (true, false, _) => Step::Changed,
        };
        core::mem::replace(&mut self.step, next) != next
    }

    pub fn text(&self) -> String {
        let l = &self.lesson;
        match self.step {
            Step::Fresh => format!("{} F2 runs it.", l.about),
            Step::Runs => format!("{} ` stops it.", l.about),
            Step::Change => format!("Now change it. Type this line and press Enter:\n{}", l.change),
            Step::Changed => "It is changed. F2 runs it.".into(),
            Step::OwnRuns => "You have changed a program, and it does what you say. ` stops it.".into(),
            Step::Own => "Change what you like: arrows go to a line, type over it, press Enter. F4 has the next program.".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::basic::tests::{screen, settle, type_in};

    fn begin(n: usize) -> (Machine, Guide) {
        let mut m = Machine::new();
        m.boot();
        m.disk = Some(disk());
        let mut g = Guide::new(n).unwrap();
        g.begin(&mut m);
        settle(&mut m, 200);
        assert_eq!(Guide::of(&m).map(|g| g.number), Some(n));
        (m, g)
    }

    #[test]
    fn there_are_thirty_and_each_line_fits() {
        let all = all();
        assert_eq!(all.len(), 30);
        for l in &all {
            assert!(l.title.len() <= 16 && l.about.len() < 130 && l.about.ends_with('.'), "{}", l.title);
            for t in l.listing.lines().chain([l.change]) {
                assert!(t.len() < 80 && crate::basic::petscii(t).len() == t.len(), "{}: {t}", l.title);
            }
            assert!((2..=10).contains(&l.listing.lines().count()), "{}", l.title);
            // The change is for a line that is there, and not that line itself.
            let number = l.change.split(' ').next().unwrap();
            let old = l.listing.lines().find(|t| t.split(' ').next() == Some(number)).unwrap_or_else(|| panic!("{}", l.title));
            assert_ne!(old, l.change);
        }
        assert_eq!(disk().entries().len(), 30);
        let sum = disk().image().iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3));
        assert_eq!(sum, 7538355372579786186, "people's own programs are kept as changes to this very disk");
    }

    /// What it shows and plays in fifteen seconds, with somebody at the keys.
    fn watch(m: &mut Machine, title: &str) -> (Vec<Vec<u8>>, bool) {
        let mut seen = Vec::new();
        let mut runs = false;
        for i in 0..750 {
            m.frame();
            runs |= m.runs_program();
            if m.at_editor() && !m.at_ready() && i % 100 == 99 {
                type_in(m, if title == "WEIGHT" { "70\n" } else { "anna b\n" });
            } else if !m.at_editor() && i % 60 == 59 {
                m.press_char(['d', 's', 'c', 'z'][i / 60 % 4]);
            }
            if i % 10 == 0 {
                let mut s = m.framebuffer().to_vec();
                s.extend_from_slice(&m.bus.sid.regs);
                seen.push(s);
            }
        }
        assert!(m.trouble().is_none(), "{title}: {:?}\n{}", m.trouble(), screen(m));
        assert_eq!(m.halt_reason(), None, "{title}");
        (seen, runs)
    }

    #[test]
    fn every_one_runs_and_the_change_changes_it() {
        for (n, l) in all().iter().enumerate() {
            let (mut m, _) = begin(n);
            let listed = screen(&m);
            assert!(listed.contains(l.listing.lines().next().unwrap().get(..20.min(l.listing.lines().next().unwrap().len())).unwrap()), "{listed}");
            assert!(m.command("RUN"));
            let (first, ran) = watch(&mut m, l.title);
            let (mut m, _) = begin(n);
            type_in(&mut m, &format!("{}\n", l.change.to_lowercase()));
            settle(&mut m, 200);
            assert!(m.trouble().is_none(), "{}", screen(&m));
            assert!(m.command("RUN"));
            let (second, again) = watch(&mut m, l.title);
            assert!(ran && again, "{}", l.title);
            let other = first.iter().zip(&second).filter(|(a, b)| a != b).count();
            assert!(other > 25, "{}: {other} of 75 pictures and sounds are different", l.title);
        }
    }

    /// Somebody who has never seen a C64 does what the words say, at three keys a
    /// second and with five seconds to read each time.
    #[test]
    fn the_first_change_takes_less_than_a_minute() {
        let (mut m, mut g) = begin(0);
        let mut frames = 0;
        let mut go = |m: &mut Machine, g: &mut Guide, n: u32| (0..n).for_each(|_| { m.frame(); frames += 1; g.look(m); });
        go(&mut m, &mut g, 250);
        assert!(g.step == Step::Fresh && g.text().contains("F2 runs it"));
        assert!(m.command("RUN"));
        go(&mut m, &mut g, 250);
        assert!(g.step == Step::Runs && g.text().contains("` stops it") && screen(&m).contains("HELLO HELLO"));
        m.press_char('`');
        go(&mut m, &mut g, 250);
        assert!(g.step == Step::Change && g.text().ends_with(g.lesson.change), "{:?}", g.step);
        for c in format!("{}\n", g.lesson.change.to_lowercase()).chars() {
            m.press_char(if c == '\n' { '\r' } else { c });
            go(&mut m, &mut g, 17);
        }
        go(&mut m, &mut g, 100);
        assert_eq!(g.step, Step::Changed);
        assert!(m.command("RUN"));
        go(&mut m, &mut g, 100);
        assert_eq!(g.step, Step::OwnRuns);
        assert!(screen(&m).contains("ANA ANA"), "{}", screen(&m));
        m.press_char('`');
        go(&mut m, &mut g, 50);
        assert_eq!(g.step, Step::Own);
        assert!(frames < 50 * 50, "{} seconds", frames / 50);
    }
}
