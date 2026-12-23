//! The disk that is in the drive when BASIC starts: a few short programs to
//! read, change and run.

use super::words::program;
use crate::disk::Disk;

/// Name and listing of each.
pub const SAMPLES: [(&str, &str); 6] = [
    ("GUESS", include_str!("../../programs/basic/guess.bas")),
    ("WAVES", include_str!("../../programs/basic/waves.bas")),
    ("PIANO", include_str!("../../programs/basic/piano.bas")),
    ("BALL", include_str!("../../programs/basic/ball.bas")),
    ("TILES", include_str!("../../programs/basic/tiles.bas")),
    ("LANDER", include_str!("../../programs/basic/lander.bas")),
];

/// Always the same, byte for byte: what somebody saved on it is kept as the
/// difference to this.
pub fn disk() -> Disk {
    let mut d = Disk::blank(b"PROGRAMS");
    for (name, text) in SAMPLES {
        if d.write(name.as_bytes(), &program(text)).is_err() {
            break;
        }
    }
    Disk::open(d.image().to_vec()).unwrap_or(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::basic::tests::{screen, settle, type_in};
    use crate::machine::Machine;

    #[test]
    fn the_disk_never_changes() {
        let sum = disk().image().iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3));
        assert_eq!(sum, 3402189464931496458, "people's own programs are kept as changes to this very disk: add another one instead");
        assert!(!disk().is_changed());
    }

    fn start(name: &str) -> Machine {
        let mut m = Machine::new();
        m.boot();
        m.disk = Some(disk());
        type_in(&mut m, &format!("load\"{}\",8\n", name.to_lowercase()));
        settle(&mut m, 200);
        type_in(&mut m, "run\n");
        m
    }

    fn wait(m: &mut Machine, n: u32) { (0..n).for_each(|_| m.frame()) }

    #[test]
    fn every_line_fits_the_editor() {
        for (name, text) in SAMPLES {
            for l in text.lines() {
                assert!(l.len() < 80 && crate::basic::petscii(l).len() == l.len(), "{name}: {l}");
            }
        }
    }

    #[test]
    fn guess_can_be_won() {
        let mut m = start("GUESS");
        let (mut low, mut high) = (1, 100);
        for _ in 0..8 {
            settle(&mut m, 200);
            let g = (low + high) / 2;
            type_in(&mut m, &format!("{g}\n"));
            settle(&mut m, 200);
            let s = screen(&m);
            if s.contains("YES!") {
                type_in(&mut m, "n\n");
                settle(&mut m, 100);
                assert!(screen(&m).trim_end().ends_with("READY"));
                return;
            }
            let last = s.trim_end().lines().rev().nth(1).unwrap_or_default().to_string();
            (low, high) = if last == "MORE." { (g + 1, high) } else { (low, g - 1) };
        }
        panic!("{}", screen(&m));
    }

    #[test]
    fn lander_can_be_landed() {
        let mut m = start("LANDER");
        for _ in 0..60 {
            settle(&mut m, 200);
            let s = screen(&m);
            if s.contains("YOURS") {
                return;
            }
            assert!(!s.contains("CRATER"), "{s}");
            let l = s.lines().rev().find(|l| l.starts_with("HEIGHT")).unwrap().to_string();
            let n: Vec<f64> = l.split_whitespace().filter_map(|w| w.parse().ok()).collect();
            let want = (n[0] / 4.0).clamp(4.0, 60.0);
            type_in(&mut m, &format!("{}\n", ((n[1] + 5.0 - want) * 2.0).clamp(0.0, 30.0) as i32));
        }
        panic!("{}", screen(&m));
    }

    #[test]
    fn the_others_run_and_show_something() {
        for name in ["WAVES", "BALL", "TILES", "PIANO"] {
            let mut m = start(name);
            wait(&mut m, 500);
            m.press_char('a');
            m.press_char('t');
            wait(&mut m, 200);
            assert!(m.trouble().is_none() && !m.at_editor(), "{name}: {}", screen(&m));
            match name {
                "WAVES" => assert!(screen(&m).matches('*').count() > 15, "{}", screen(&m)),
                "BALL" => assert!(m.peek(0xD015) == 1 && m.bus.ram[832..895].iter().any(|&b| b != 0)),
                "TILES" => {
                    let s = &m.bus.ram[1024..2024];
                    let same = (0..12 * 40).filter(|i| s[*i] == s[(23 - i / 40) * 40 + i % 40]).count();
                    assert!(same > 470 && s.iter().filter(|&&c| c == 160).count() > 20, "{same}");
                }
                _ => assert!(screen(&m).contains("C  F#"), "{}", screen(&m)),
            }
        }
    }
}
