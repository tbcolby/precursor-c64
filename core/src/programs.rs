//! The programs that come with the app: original, tested, and built from
//! `core/programs/build.py`.

use crate::joystick::Feel;

pub struct Builtin {
    pub name: &'static str,
    pub about: &'static str,
    pub keys: &'static str,
    pub prg: &'static [u8],
    /// Where the best score is, to keep between runs.
    pub best: Option<Best>,
    /// The joystick port it reads (0 or 1), or None for the keyboard.
    pub port: Option<usize>,
    /// The best guess of a stick's feel for it.
    pub feel: Feel,
}

/// A best score in a program's memory, one digit a byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Best {
    pub at: u16,
    pub len: usize,
}

impl Best {
    /// Is this a score the program could have written?
    pub fn valid(self, b: &[u8]) -> bool {
        // Snake keeps tens and hundreds, and its last hundred is a 10.
        b.len() == self.len && b.iter().all(|&d| d <= 9) || self.len == 2 && *b == [0, 10]
    }
}

/// The order of the programs on the menu. Their numbers never change.
pub const MENU: &[usize] = &[0, 1, 2, 3];

pub static BUILTINS: &[Builtin] = &[
    Builtin {
        name: "Snake",
        about: "Eat, grow, and don't bump into anything. An apple is 10 points and it gets faster every ten apples. Your best score is kept.",
        keys: "Arrows or w a s d steer",
        prg: include_bytes!("../programs/snake.prg"),
        best: Some(Best { at: 0x02A8, len: 2 }),
        port: None,
        feel: Feel::Hold,
    },
    Builtin {
        name: "Maze",
        about: "Two curved tiles, picked at random, one after the other. They always join up.",
        keys: "Any key swaps curves for diagonals",
        prg: include_bytes!("../programs/maze.prg"),
        best: None,
        port: None,
        feel: Feel::Hold,
    },
    Builtin {
        name: "Plasma",
        about: "Four sine waves added together, in nine greys.",
        keys: "Nothing to press, just watch",
        prg: include_bytes!("../programs/plasma.prg"),
        best: None,
        port: None,
        feel: Feel::Hold,
    },
    Builtin {
        name: "Rain",
        about: "Letters falling down forty columns.",
        keys: "Nothing to press, just watch",
        prg: include_bytes!("../programs/rain.prg"),
        best: None,
        port: None,
        feel: Feel::Hold,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Machine;

    fn start(name: &str) -> Machine {
        let b = BUILTINS.iter().find(|b| b.name == name).unwrap();
        let mut m = Machine::new();
        m.launch_prg(b.prg).unwrap();
        m
    }

    fn wait(m: &mut Machine, frames: u32) {
        for _ in 0..frames {
            m.frame();
        }
    }

    /// Screen row as text (codes 1-26 are letters).
    fn row(m: &Machine, y: usize) -> String {
        (0..40)
            .map(|x| match m.bus.ram[0x0400 + y * 40 + x] {
                c @ 1..=26 => (c + 64) as char,
                c => c as char,
            })
            .collect()
    }

    fn lit(m: &Machine) -> usize { m.framebuffer().iter().map(|b| b.count_ones() as usize).sum() }

    #[test]
    fn every_program_draws_and_keeps_going() {
        for b in BUILTINS {
            let mut m = start(b.name);
            wait(&mut m, 500);
            m.press_char(' ');
            wait(&mut m, 150);
            let before = m.framebuffer().to_vec();
            assert!(lit(&m) > 1500, "{}", b.name);
            wait(&mut m, 50);
            assert!(before != m.framebuffer(), "{} moves", b.name);
            assert_eq!(m.halt_reason(), None, "{}", b.name);
        }
    }

    #[test]
    fn maze_key_swaps_the_tiles() {
        let mut m = start("Maze");
        wait(&mut m, 100);
        let last = |m: &Machine| m.bus.ram[0x0400..0x07E8].iter().filter(|&&c| c < 2).count();
        assert_eq!(last(&m), 0, "starts with curves (tiles 2 and 3)");
        m.press_char(' ');
        wait(&mut m, 100);
        assert!(last(&m) > 20);
    }

    const BEST: Best = Best { at: 0x02A8, len: 2 };

    fn valid_best(b: [u8; 2]) -> bool { BEST.valid(&b) }

    const BODY: u8 = 97;
    const HEAD: u8 = 96;
    const FOOD: u8 = 98;

    fn find(m: &Machine, tile: u8) -> Option<(i32, i32)> {
        (0..1000).find(|&i| m.bus.ram[0x0400 + i] == tile).map(|i| ((i % 40) as i32, (i / 40) as i32))
    }

    fn tile(m: &Machine, x: i32, y: i32) -> u8 { m.bus.ram[0x0400 + (y * 40 + x) as usize] }

    #[test]
    fn snake_waits_then_plays_scores_dies_and_keeps_the_best() {
        let mut m = start("Snake");
        wait(&mut m, 100);
        assert!(row(&m, 11).contains("EAT. GROW. REPEAT."), "{}", row(&m, 11));
        assert!(row(&m, 13).contains("PRESS ANY KEY"));
        let head = find(&m, HEAD);
        assert_eq!(head, Some((10, 13)));
        wait(&mut m, 100);
        assert_eq!(find(&m, HEAD), head, "doesn't move until a key is pressed");
        m.press_char(' ');
        // Chase the food until ten are eaten, with whole runs of keys as a person would.
        let (mut guard, mut last) = (0, (0, 0));
        while m.bus.ram[0x1B] < 5 && m.bus.ram[0x1C] == 0 {
            m.frame();
            guard += 1;
            assert!(guard < 15000, "plays well enough: {}", row(&m, 0));
            let (Some((hx, hy)), Some((fx, fy))) = (find(&m, HEAD), find(&m, FOOD)) else { continue };
            if (hx, hy) == last {
                continue;
            }
            last = (hx, hy);
            // Greedy, but never into something.
            let mut moves = [('\u{2190}', -1, 0), ('\u{2192}', 1, 0), ('\u{2191}', 0, -1), ('\u{2193}', 0, 1)];
            moves.sort_by_key(|&(_, dx, dy)| (hx + dx - fx).abs() + (hy + dy - fy).abs());
            if let Some((k, ..)) = moves.iter().find(|&&(_, dx, dy)| matches!(tile(&m, hx + dx, hy + dy), 32 | FOOD)) {
                m.press_char(*k);
            }
        }
        wait(&mut m, 10);
        let shown = row(&m, 0);
        assert!(shown.contains("SCORE 050"), "{shown}");
        wait(&mut m, 1500); // hands off: into the wall
        assert!(row(&m, 11).contains("A NEW BEST"), "{}", row(&m, 11));
        let best = [m.peek(0x02A8), m.peek(0x02A9)];
        assert!(best[0] >= 5 && valid_best(best));
        m.press_char(' ');
        wait(&mut m, 1000);
        assert!(row(&m, 11).contains("GAME OVER"), "{}", row(&m, 11));
        assert_eq!([m.peek(0x02A8), m.peek(0x02A9)], best);
        assert!(row(&m, 0).contains(&format!("BEST  0{}0", best[0])), "{}", row(&m, 0));
    }

    // Regression: the list of body cells holds 256, and a longer snake used to
    // lose track of its tail.
    #[test]
    fn snake_never_outgrows_its_list_and_a_hundred_apples_win() {
        let mut m = start("Snake");
        wait(&mut m, 100);
        m.press_char(' ');
        m.bus.ram[0x17] = 255; // grow by this much
        // Round and round a 36x20 rectangle, long enough to use up the growth.
        let (mut longest, mut last) = (0, (0, 0));
        for _ in 0..6250 {
            m.frame();
            m.bus.ram[0x17] = 200;
            let Some((x, y)) = find(&m, HEAD) else { continue };
            if (x, y) == last {
                continue;
            }
            last = (x, y);
            // A lawn-mower path that covers the board and comes back along row 2.
            let k = match (x, y) {
                (1, 2) => '\u{2193}',
                (_, 2) => '\u{2190}',
                (38, _) if y % 2 == 1 => '\u{2191}',
                (2, _) if y % 2 == 0 && y > 3 => '\u{2191}',
                (1, 23) => '\u{2192}',
                (1, _) => '\u{2193}',
                _ if y % 2 == 1 => '\u{2192}',
                _ => '\u{2190}',
            };
            m.press_char(k);
            let len = m.bus.ram[0x0400..0x07E8].iter().filter(|&&c| c == HEAD || c == BODY).count();
            longest = longest.max(len);
        }
        assert!((200..=252).contains(&longest), "{longest}");

        let mut m = start("Snake");
        wait(&mut m, 100);
        m.press_char(' ');
        wait(&mut m, 10);
        m.bus.ram[0x1B] = 9; // 99 apples eaten, and the next one straight ahead
        m.bus.ram[0x1C] = 9;
        let (x, y) = find(&m, HEAD).unwrap();
        m.bus.ram[0x0400 + (y * 40 + x + 2) as usize] = FOOD;
        wait(&mut m, 150);
        assert!(row(&m, 11).contains("A PERFECT 1000"), "{}", row(&m, 11));
        assert!(row(&m, 0).contains("SCORE1000"), "{}", row(&m, 0));
        assert!(valid_best([m.peek(0x02A8), m.peek(0x02A9)]));
    }

    #[test]
    fn stored_best_is_checked() {
        assert!(valid_best([3, 9]) && valid_best([0, 10]));
        assert!(!BEST.valid(&[1]) && !Best { at: 0, len: 3 }.valid(&[0, 10]));
        assert!(!valid_best([10, 0]) && !valid_best([255, 255]) && !valid_best([1, 10]));
    }

    #[test]
    fn the_menu_has_every_program_once() {
        let mut m = MENU.to_vec();
        m.sort();
        assert_eq!(m, (0..BUILTINS.len()).collect::<Vec<_>>());
    }
}
