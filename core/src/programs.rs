//! The programs that come with the app: original, tested, and built from
//! `core/programs/build.py`.

use std::borrow::Cow;

use crate::disk::Disk;
use crate::joystick::{Feel, FIRE};
use crate::lz;
use crate::tones::Style;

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
    /// A game by somebody else: whose, and what it needs.
    pub by: Option<&'static By>,
}

/// Somebody else's game. It is in the app as its makers released it, packed.
pub struct By {
    pub author: &'static str,
    pub copyright: &'static str,
    pub licence: Licence,
    pub web: &'static str,
    /// Keys that the arrows are, up, down, left and right, when they aren't a joystick.
    pub arrows: Option<[char; 4]>,
    /// The name it has on its disk, if it wants one to save to.
    pub disk: Option<&'static [u8]>,
    pub style: Style,
    /// Frames that a tap on fire lasts.
    pub fire: u16,
    /// Frames it spends unpacking itself before there is anything to see.
    pub unpacks: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Licence {
    Mit,
    Unlicense,
}

impl Licence {
    pub fn name(self) -> &'static str {
        match self {
            Licence::Mit => "MIT license",
            Licence::Unlicense => "Unlicense, public domain",
        }
    }
}

/// The licence texts, without the copyright lines that [`By`] has.
pub const MIT: &str = "Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the \"Software\"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:\n\nThe above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.\n\nTHE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.";

/// Something built in, for whoever shows a shelf of them.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub id: &'static str,
    pub title: &'static str,
    pub by: &'static str,
    pub line: &'static str,
    /// "game", "show" or "study".
    pub kind: &'static str,
}

/// Names that never change, in the order of [`BUILTINS`].
const IDS: [&str; 20] =
    ["snake", "maze", "plasma", "rain", "rooftops", "swarm", "raster", "dreadcastle", "gladsheim", "quattro", "2048", "teleporter", "trex", "tunebox", "edges", "tune", "skates", "lamps", "party", "wildwood"];

/// The machine without a program: a BASIC to write one in.
pub const BASIC: Item = Item {
    id: "basic",
    title: "BASIC",
    by: "Tyler Colby",
    line: "Type a program and run it. A BASIC of our own, with six short programs on its disk.",
    kind: "study",
};

/// The same, with programs to change.
pub const LEARN: Item = Item {
    id: "learn",
    title: "Learn BASIC",
    by: "Tyler Colby",
    line: "Thirty short programs to run and change, and what to do next is always on the screen. The first takes a minute.",
    kind: "study",
};

/// Everything built in, in the order of the menu.
pub fn shelf() -> Vec<Item> {
    let item = |&i: &usize| {
        let b = &BUILTINS[i];
        let game = b.by.is_some() || b.best.is_some() || b.walk().is_some();
        Item { id: IDS[i], title: b.name, by: b.by.map_or("Tyler Colby", |b| b.author), line: b.about, kind: if game { "game" } else { "show" } }
    };
    [LEARN, BASIC].into_iter().chain(MENU.iter().chain(GAMES).map(item)).collect()
}

/// Which program an id names.
pub fn find(id: &str) -> Option<usize> { IDS.iter().position(|&i| i == id) }

/// No program is larger.
const MOST: usize = 0x1_0000;

impl Builtin {
    /// The file as it would be loaded from a disk.
    pub fn file(&self) -> Cow<'static, [u8]> {
        match self.by {
            Some(_) => lz::expand(self.prg, MOST).unwrap_or_default().into(),
            None => self.prg.into(),
        }
    }

    /// A disk with the game on it, for a game that saves to its disk.
    pub fn disk(&self, file: &[u8]) -> Option<Disk> { Disk::with(self.name.as_bytes(), self.by?.disk?, file) }

    pub fn style(&self) -> Style {
        match self.by {
            Some(b) => b.style,
            None if self.walk().is_some() => Style::Solid,
            None => Style::Lines,
        }
    }

    /// Sprite colours that stay as dark as they are, a bit each: for a sky that
    /// is drawn with letters, so that its paper says nothing about it.
    pub fn dark(&self) -> u16 { if self.walk().is_some() { 1 << 0 | 1 << 8 } else { 0 } }

    /// Where the program says how far a long walk has come, and the first number
    /// that means it is over. Until then `f` hurries it.
    pub fn walk(&self) -> Option<(u16, u8)> { (self.name == "The wild wood").then_some((0xB7, 8)) }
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
pub const MENU: &[usize] = &[19, 4, 5, 17, 16, 0, 18, 15, 13, 14, 6, 2, 1, 3];
/// The same for the games by others.
pub const GAMES: &[usize] = &[8, 7, 12, 9, 10, 11];

pub static BUILTINS: &[Builtin] = &[
    Builtin {
        name: "Snake",
        about: "Eat, grow, and don't bump into anything. An apple is 10 points and it gets faster every ten apples. Your best score is kept.",
        keys: "Arrows or w a s d steer",
        prg: include_bytes!("../programs/snake.prg"),
        best: Some(Best { at: 0x02A8, len: 2 }),
        port: None,
        feel: Feel::Hold,
        by: None,
    },
    Builtin {
        name: "Maze",
        about: "Two curved tiles, picked at random, one after the other. They always join up. The same dice pick the notes.",
        keys: "Any key swaps curves for diagonals",
        prg: include_bytes!("../programs/maze.prg"),
        best: None,
        port: None,
        feel: Feel::Hold,
        by: None,
    },
    Builtin {
        name: "Plasma",
        about: "Four sine waves added together, and slow chords to go with them.",
        keys: "Nothing to press, just watch",
        prg: include_bytes!("../programs/plasma.prg"),
        best: None,
        port: None,
        feel: Feel::Hold,
        by: None,
    },
    Builtin {
        name: "Rain",
        about: "Letters falling down forty columns. Each one that lands sounds a note.",
        keys: "Nothing to press, just watch",
        prg: include_bytes!("../programs/rain.prg"),
        best: None,
        port: None,
        feel: Feel::Hold,
        by: None,
    },
    Builtin {
        name: "Rooftops",
        about: "Run across the town at night. Jump the gaps, and once more in the air if you have to. Mind the chimneys and the birds, and catch the parcels. Each night is faster.",
        keys: "Space or the up arrow jumps",
        prg: include_bytes!("../programs/rooftops.prg"),
        best: Some(Best { at: 0x02A8, len: 5 }),
        port: Some(1),
        feel: Feel::Tap,
        by: None,
    },
    Builtin {
        name: "Swarm",
        about: "Thirty of them come down, and from the second wave on some dive at you. The upper ones are worth more. One shot at a time, so aim.",
        keys: "Left and right set the ship moving, the same key again stops it. Space fires",
        prg: include_bytes!("../programs/swarm.prg"),
        best: Some(Best { at: 0x02A8, len: 5 }),
        port: Some(1),
        feel: Feel::Stay,
        by: None,
    },
    Builtin {
        name: "Raster show",
        about: "Color bars, twenty-four sprites from a chip that has eight, and a line of text that glides by.",
        keys: "Nothing to press, just watch",
        prg: include_bytes!("../programs/raster.prg"),
        best: None,
        port: None,
        feel: Feel::Hold,
        by: None,
    },
    Builtin {
        name: "Dreadcastle",
        about: "A vampire's night out. There are three chalices to find in each place, and the sun is on its way.",
        keys: "Space or Enter starts. Left and right walk, up jumps, Space strikes",
        prg: include_bytes!("../games/dreadcastle.lz"),
        best: None,
        port: Some(1),
        feel: Feel::Hold,
        by: Some(&By {
            author: "Eric A. Norton",
            copyright: "Copyright (c) 2026 Eric A. Norton",
            licence: Licence::Mit,
            web: "github.com/codeEbooks/Dreadcastle_C64",
            arrows: None,
            disk: None,
            style: Style::Dots,
            fire: FIRE,
            unpacks: 0,
        }),
    },
    Builtin {
        name: "Gladsheim",
        about: "A role playing game: four heroes, a dying world tree, towns, crypts and turn by turn fights.",
        keys: "n starts, l loads. Arrows walk, e enters, v saves, ? has more keys",
        prg: include_bytes!("../games/gladsheim.lz"),
        best: None,
        port: None,
        feel: Feel::Hold,
        by: Some(&By {
            author: "troydtaylor",
            copyright: "Copyright (c) 2026 troydtaylor",
            licence: Licence::Mit,
            web: "github.com/troydtaylor/gladsheim",
            arrows: Some(['w', 's', 'a', 'd']),
            disk: Some(b"GLADSHEIM"),
            style: Style::Dots,
            fire: FIRE,
            unpacks: 315,
        }),
    },
    Builtin {
        name: "Quattro",
        about: "Falling pieces. Fill a line and it goes. Pick a level from 0 to 9 first.",
        keys: "Left and right move, up and z turn, hold down or Space to drop",
        prg: include_bytes!("../games/quattro.lz"),
        best: None,
        port: None,
        feel: Feel::Hold,
        by: Some(&By {
            author: "Jacopo Lorenzetti",
            copyright: "Copyright (c) 2026 Jacopo Lorenzetti",
            licence: Licence::Mit,
            web: "github.com/jlorenzetti/quattro",
            arrows: Some(['x', ' ', 'a', 'd']),
            disk: None,
            style: Style::Lines,
            fire: FIRE,
            unpacks: 0,
        }),
    },
    Builtin {
        name: "2048",
        about: "Slide the tiles. Two of the same become one of twice as much. How far do you get?",
        keys: "F1 starts. Arrows slide, u takes back, k ends. Answer n at the end to keep the best results",
        prg: include_bytes!("../games/2048.lz"),
        best: None,
        port: None,
        feel: Feel::Hold,
        by: Some(&By {
            author: "Martin Grap",
            copyright: "Copyright (c) 2025 Martin Grap",
            licence: Licence::Mit,
            web: "github.com/rmsk2/c64_2048",
            arrows: Some(['w', 's', 'a', 'd']),
            disk: Some(b"T2048"),
            style: Style::Lines,
            fire: FIRE,
            unpacks: 0,
        }),
    },
    Builtin {
        name: "Teleporter",
        about: "You are the teleporter. Remember the path you are shown, then repeat it before the traveller comes apart.",
        keys: "Space goes on. Arrows, one press for each part of the path",
        prg: include_bytes!("../games/teleporter.lz"),
        best: None,
        port: Some(1),
        feel: Feel::Tap,
        by: Some(&By {
            author: "zeha/drwuro",
            copyright: "Written by zeha/drwuro, 2020",
            licence: Licence::Unlicense,
            web: "github.com/drwuro/teleporter64",
            arrows: None,
            disk: None,
            style: Style::Lines,
            fire: FIRE,
            unpacks: 0,
        }),
    },
    Builtin {
        name: "T-Rex 64",
        about: "Run through the desert. Jump over what stands in the way, duck under what flies.",
        keys: "Space jumps, down ducks. F2 turns the music into effects",
        prg: include_bytes!("../games/trex.lz"),
        best: None,
        port: Some(1),
        feel: Feel::Tap,
        by: Some(&By {
            author: "Maciej Malecki",
            copyright: "Copyright (c) 2021 Maciej Malecki",
            licence: Licence::Mit,
            web: "github.com/maciejmalecki/trex64",
            arrows: None,
            disk: None,
            style: Style::Lines,
            fire: 12, // a short tap is a hop that clears nothing
            unpacks: 255,
        }),
    },
    Builtin {
        name: "Tune box",
        about: "Seven tunes for the C64's sound chip, and a piano that shows what its three voices play. Turn the sound up from the pause menu.",
        keys: "1 to 7 pick a tune, Space the next one",
        prg: include_bytes!("../programs/tunebox.prg"),
        best: None,
        port: None,
        feel: Feel::Hold,
        by: None,
    },
    Builtin {
        name: "No edges",
        about: "A sunset over the sea with no border around it. A border can only be left out by a write in one cycle of each line, so this shows how exact the machine is.",
        keys: "Space puts the border back, and takes it away again",
        prg: include_bytes!("../programs/edges.prg"),
        best: None,
        port: None,
        feel: Feel::Hold,
        by: None,
    },
    Builtin {
        name: "Make a tune",
        about: "Three voices, twelve sounds, and a tune to begin with. Change a note and you hear it at once. Your tune becomes a program that plays by itself.",
        keys: "F4, then t, opens the tune",
        prg: include_bytes!("../programs/tune.prg"),
        best: None,
        port: None,
        feel: Feel::Hold,
        by: None,
    },
    Builtin {
        name: "Skates",
        about: "Catch all the stars on the ice. You slide until something is in the way, so think first. Thirty levels, and each says in how few moves it can be done.",
        keys: "Arrows slide, Space takes a move back",
        prg: include_bytes!("../programs/skates.prg"),
        best: Some(Best { at: 0x02A8, len: 2 }),
        port: Some(1),
        feel: Feel::Tap,
        by: None,
    },
    Builtin {
        name: "Lamplighter",
        about: "Walk the town at dusk and light every lamp. Gusts of wind go about and blow them out again, and you too if they catch you. Then comes the next town.",
        keys: "Arrows walk, Space turns round",
        prg: include_bytes!("../programs/lamps.prg"),
        best: Some(Best { at: 0x02A8, len: 5 }),
        port: Some(1),
        feel: Feel::Tap,
        by: None,
    },
    Builtin {
        name: "Party",
        about: "Eight balls that make shapes, two dancers who keep time with the tune, and letters a third of the screen high. Type a name, and they say that instead.",
        keys: "Type something. Return brings the first words back",
        prg: include_bytes!("../programs/party.prg"),
        best: None,
        port: None,
        feel: Feel::Hold,
        by: None,
    },
    Builtin {
        name: "The wild wood",
        about: "A record shop made you an offer for your records. Is it really from them? Seven bridges in the woods will tell: at the end of an honest offer stands the shop, and you can go in. This is a true signature check, 2,396 hashes long.",
        keys: "f walks faster. At the shop, Enter goes in, and t fakes the offer",
        prg: include_bytes!("../programs/wildwood.prg"),
        best: None,
        port: Some(1),
        feel: Feel::Tap,
        by: None,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Machine;

    fn start(name: &str) -> Machine {
        let b = BUILTINS.iter().find(|b| b.name == name).unwrap();
        let mut m = Machine::new();
        m.launch_prg(&b.file()).unwrap();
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
        for b in MENU.iter().map(|&i| &BUILTINS[i]) {
            let mut m = start(b.name);
            wait(&mut m, 500);
            if b.name != "Make a tune" { m.press_char(' '); } // there it stops the tune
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
    fn the_shelf_has_every_program_once_under_its_own_id() {
        let shelf = shelf();
        assert_eq!(shelf.len(), BUILTINS.len() + 2);
        assert!(shelf[0].id == LEARN.id && shelf[1].id == BASIC.id);
        assert!(super::find(LEARN.id).is_none() && super::find(BASIC.id).is_none());
        for i in &shelf[2..] {
            assert_eq!(BUILTINS[super::find(i.id).unwrap()].name, i.title);
            assert!(!i.line.is_empty() && matches!(i.kind, "game" | "show" | "study"));
        }
        assert_eq!(super::find("nothing"), None);
    }

    #[test]
    fn the_menu_has_every_program_once() {
        let mut m = [MENU, GAMES].concat();
        m.sort();
        assert_eq!(m, (0..BUILTINS.len()).collect::<Vec<_>>());
    }

    /// Plays by looking a little ahead. Returns the night it got to.
    #[test]
    fn rooftops_can_be_played_well_and_keeps_the_best() {
        use crate::memory::joy::FIRE;
        let mut m = start("Rooftops");
        m.port = Some(1);
        wait(&mut m, 30);
        assert!(row(&m, 2).contains("R O O F T O P S"), "{}", row(&m, 2));
        m.push_stick(FIRE);
        wait(&mut m, 30);
        assert!(row(&m, 2).contains("NIGHT 1"));
        let (mut night, mut frames, mut quiet) = (0, 0, 0);
        while m.peek(0x34) != 0 && frames < 60_000 && !row(&m, 2).contains("GAME") && !row(&m, 2).contains("NEW") {
            m.frame();
            frames += 1;
            quiet -= 1;
            night = night.max(m.bus.ram[0x21]);
            let z = |a: usize| m.bus.ram[a] as i32;
            let column = |px: i32| (z(0x1E) + (z(0x12) + px) / 8) as usize & 63;
            let roof = |px: i32| z(0xC000 + column(px));
            let speed = z(0x15) + 1;
            let ahead = |n: i32| roof(86 + n);
            let jump = if z(0x1A) == 0 {
                let edge = ahead(speed * 3) == 255 || ahead(speed * 3) < z(0x16) - 4;
                edge || (0..4).any(|i| m.bus.ram[0xC040 + column(84 + 14 + i * 4)] == 1)
            } else {
                // Coming down short of the next roof, or level with something.
                let falling = (1..0x80).contains(&m.bus.ram[0x19]);
                let below = (0..3).map(|i| ahead(i * speed * 3)).min().unwrap();
                falling && z(0x1B) == 1 && (below == 255 && z(0x16) > 120 || below != 255 && z(0x16) + 14 > below && ahead(0) == 255)
            };
            if jump && quiet <= 0 {
                m.push_stick(FIRE);
                quiet = 8;
            }
        }
        let score = |m: &Machine, at: usize| (0..5).fold(0u32, |v, i| v * 10 + m.bus.ram[at + i] as u32);
        eprintln!("night {night}, {frames} frames, score {}", score(&m, 0x02B0));
        assert!(night >= 2 && frames > 3000, "night {night} after {frames}");
        wait(&mut m, 60);
        assert!(row(&m, 2).contains("A NEW BEST"), "{}", row(&m, 2));
        assert_eq!(score(&m, 0x02A8), score(&m, 0x02B0));
        assert_eq!(m.halt_reason(), None);
    }

    #[test]
    fn swarm_can_be_played_for_minutes_and_keeps_the_best() {
        use crate::memory::joy::{FIRE, LEFT, RIGHT};
        let mut m = start("Swarm");
        m.port = Some(1);
        m.joystick.feel = Feel::Tap;
        wait(&mut m, 30);
        m.push_stick(FIRE);
        wait(&mut m, 10);
        let (mut frames, mut wave) = (0, 0);
        while m.bus.ram[0x15] > 0 && frames < 40_000 {
            m.frame();
            frames += 1;
            let r = &m.bus.ram;
            wave = wave.max(r[0x14]);
            let ship = r[0x16] as i32 + 6;
            // Out of the way of the lowest bomb near by, else under the nearest one.
            let bomb = (1..5).filter(|&i| (110..185).contains(&r[0x48 + i])).map(|i| r[0x40 + i] as i32 - ship).find(|d| d.abs() < 11);
            let diver = (r[0x29] == 1 && r[0x2B] > 130).then(|| r[0x2A] as i32 + 6 - ship).filter(|d| d.abs() < 16);
            let target = (0..30)
                .filter(|&i| (1..4).contains(&r[0x340 + i]))
                .map(|i| r[0x18] as i32 + (i as i32 % 6) * 17 + 6 - ship + if r[0x1A] < 128 { 3 } else { -3 })
                .min_by_key(|d| d.abs());
            let go = match bomb.or(diver) {
                Some(d) if ship < 30 && d > 0 || d <= 0 && ship < 150 => 1,
                Some(_) => -1,
                None => target.map_or(0, |d| if d.abs() > 3 { d.signum() } else { 0 }),
            };
            if go != 0 && frames % 3 == 0 {
                m.push_stick(if go > 0 { RIGHT } else { LEFT });
            }
            if frames % 8 == 0 && target.is_some_and(|d| d.abs() < 6) {
                m.push_stick(FIRE);
            }
        }
        let score = |m: &Machine, at: usize| (0..5).fold(0u32, |v, i| v * 10 + m.bus.ram[at + i] as u32);
        eprintln!("wave {wave}, {frames} frames, score {}", score(&m, 0x02B0));
        assert!(wave >= 2 && frames > 3000 && score(&m, 0x02B0) > 1000, "wave {wave}");
        wait(&mut m, 20);
        assert_eq!(score(&m, 0x02A8), score(&m, 0x02B0));
        assert_eq!(m.halt_reason(), None);
    }

    /// The fewest moves that catch every star of the level in memory, worked out here once more.
    fn fewest(m: &Machine) -> usize {
        let map = &m.bus.ram[0xC000..0xC000 + 198];
        let stars: Vec<usize> = (0..198).filter(|&i| map[i] == 3).collect();
        let slide = |mut p: usize, d: isize| {
            let mut mask = 0u32;
            while map[p.wrapping_add_signed(d)] < 4 {
                p = p.wrapping_add_signed(d);
                mask |= stars.iter().position(|&s| s == p).map_or(0, |i| 1 << i);
                if map[p] == 2 { break; }
            }
            (p, mask)
        };
        let mut seen = std::collections::HashSet::from([(m.bus.ram[0x14] as usize, 0u32)]);
        let mut now: Vec<_> = seen.iter().copied().collect();
        for n in 1.. {
            let mut next = Vec::new();
            for &(p, mask) in &now {
                for d in [-18, 18, -1, 1] {
                    let (q, more) = slide(p, d);
                    if mask | more == (1 << stars.len()) - 1 { return n; }
                    if seen.insert((q, mask | more)) { next.push((q, mask | more)); }
                }
            }
            assert!(!next.is_empty(), "it can't be done");
            now = next;
        }
        unreachable!()
    }

    /// Every level of Skates is played to its end in as few moves as it says, and no way is shorter.
    #[test]
    fn skates_can_be_done_in_as_few_moves_as_it_says() {
        use crate::memory::joy::{DOWN, FIRE, LEFT, RIGHT, UP};
        let mut m = start("Skates");
        m.port = Some(1);
        m.joystick.feel = Feel::Tap;
        wait(&mut m, 60);
        m.push_stick(FIRE);
        wait(&mut m, 30);
        let ways = include_str!("../programs/levels.txt").lines().filter(|l| l.split(' ').count() == 3 && l.as_bytes()[0].is_ascii_digit());
        let mut done = 0;
        for (i, l) in ways.enumerate() {
            let mut l = l.split(' ').skip(1);
            let (few, way) = (l.next().unwrap().parse::<usize>().unwrap(), l.next().unwrap());
            assert_eq!((m.bus.ram[0x12], m.bus.ram[0x13]), (1, i as u8), "level {}", i + 1);
            assert_eq!(fewest(&m), few, "level {}", i + 1);
            for (n, c) in way.chars().enumerate() {
                let (at, map) = (m.bus.ram[0x14], m.bus.ram[0xC000..0xC0C6].to_vec());
                let stick = match c { 'U' => UP, 'D' => DOWN, 'L' => LEFT, _ => RIGHT };
                m.push_stick(stick);
                wait(&mut m, 90);
                assert!(m.bus.ram[0x14] != at, "level {}, move {n} {c}", i + 1);
                // Taken back, all is as it was, and it can be done again.
                if n + 1 < few && n % 3 == 0 {
                    m.push_stick(FIRE);
                    wait(&mut m, 30);
                    assert!(m.bus.ram[0x14] == at && m.bus.ram[0xC000..0xC0C6] == map[..], "level {} back", i + 1);
                    m.push_stick(stick);
                    wait(&mut m, 90);
                }
            }
            assert!(row(&m, 24).contains("NOBODY CAN DO IT IN FEWER"), "level {}: {}", i + 1, row(&m, 24));
            assert_eq!([m.bus.ram[0x2A8], m.bus.ram[0x2A9]], [(i as u8 + 1) / 10, (i as u8 + 1) % 10]);
            m.push_stick(RIGHT);
            wait(&mut m, 40);
            done += 1;
        }
        assert_eq!(done, 30);
        assert!(row(&m, 24).contains("ALL THIRTY"), "{}", row(&m, 24));
        m.push_stick(FIRE);
        wait(&mut m, 40);
        assert_eq!((m.bus.ram[0x12], m.halt_reason()), (0, None));
    }

    #[test]
    fn lamplighter_can_be_played_for_minutes_and_keeps_the_best() {
        use crate::memory::joy::{DOWN, FIRE, LEFT, RIGHT, UP};
        let mut m = start("Lamplighter");
        m.port = Some(1);
        m.joystick.feel = Feel::Tap;
        wait(&mut m, 60);
        m.push_stick(FIRE);
        wait(&mut m, 30);
        const D: [isize; 4] = [-18, 18, -1, 1];
        let (mut frames, mut night, mut out) = (0, 0, 0);
        while m.bus.ram[0x12] != 4 && frames < 60_000 {
            m.frame();
            frames += 1;
            let r = &m.bus.ram;
            if r[0x12] == 1 {
                // The count and the town, but for the one that is being lit at this moment.
                let lit = r[0xC000..0xC0C6].iter().filter(|&&k| k == 2).count();
                assert!(lit.abs_diff(r[0x15] as usize) < 2, "{lit} lit, not {}", r[0x15]);
                assert_eq!(r[0xC000..0xC0C6].iter().filter(|&&k| k == 1 || k == 2).count(), r[0x14] as usize);
            }
            for s in 0..=r[0x17] as usize { assert!(r[0x12] == 3 || r[0xC000 + r[0x30 + s] as usize] < 4, "{s} is in a house"); }
            night = night.max(r[0x13]);
            out += (r[0x12] == 2 && r[0x1D] == 69) as u32;
            if r[0x12] != 1 || frames % 3 != 0 { continue; }
            // How far a gust is, in pixels, from half X and line.
            let far = |x: i32, y: i32| (1..=r[0x17] as usize).map(|g| ((r[0x36 + g] as i32 - x) * 2).abs() + (r[0x3C + g] as i32 - y).abs()).min().unwrap();
            if r[0x48] > 8 {
                let (x, y, d) = (r[0x36] as i32, r[0x3C] as i32, D[r[0x42] as usize]);
                let (dx, dy) = if d.abs() == 1 { (d as i32 * 8, 0) } else { (0, d.signum() as i32 * 16) };
                if far(x, y) < 48 && far(x + dx, y + dy) < far(x, y) { m.push_stick(FIRE); wait(&mut m, 4); }
                continue;
            }
            // To the nearest dark lamp by the shortest way that no gust is near.
            let mut at = r[0x30] as usize;
            if r[0x48] != 0 { at = at.wrapping_add_signed(D[r[0x42] as usize]); }
            let near = |p: usize| (1..=r[0x17] as usize).map(|g| {
                let q = r[0x30 + g] as usize;
                (p % 18).abs_diff(q % 18) + (p / 18).abs_diff(q / 18)
            }).min().unwrap();
            // If there is none, to where the gusts are farthest.
            let (mut goal, mut from) = (None, [None; 198]);
            for keep in [3, 2] {
                from = [None; 198];
                let mut now = std::collections::VecDeque::from([(at, 0)]);
                let mut safe = (0, None);
                while let Some((p, n)) = now.pop_front() {
                    if p != at {
                        if r[0xC000 + p] == 1 { goal = Some(p); break; }
                        if near(p) * 3 > safe.0 + n && n < 9 { safe = (near(p) * 3 - n, Some(p)); }
                    }
                    for (d, by) in D.iter().enumerate() {
                        let q = p.wrapping_add_signed(*by);
                        if r[0xC000 + q] < 4 && q != at && from[q].is_none() && near(q) >= keep {
                            from[q] = Some((p, d));
                            now.push_back((q, n + 1));
                        }
                    }
                }
                goal = goal.or(safe.1);
                if goal.is_some() { break; }
            }
            let way = goal.map(|mut p| loop {
                let (q, d) = from[p].unwrap();
                if q == at { break d }
                p = q;
            });
            if let Some(d) = way.filter(|&d| d as u8 != r[0x42]) { m.push_stick([UP, DOWN, LEFT, RIGHT][d]); }
        }
        let score = |m: &Machine, at: usize| (0..5).fold(0u32, |v, i| v * 10 + m.bus.ram[at + i] as u32);
        eprintln!("night {night}, {frames} frames, blown out {out} times, score {}", score(&m, 0x2B0));
        assert!(night >= 3 && score(&m, 0x2B0) > 1000, "night {night}");
        while m.bus.ram[0x12] == 1 { m.frame(); }
        wait(&mut m, 20);
        if m.bus.ram[0x12] == 4 { assert_eq!(score(&m, 0x2A8), score(&m, 0x2B0)); }
        assert_eq!(m.halt_reason(), None);
    }

    /// The large letters, read off the screen as they come in: eight columns of the font each.
    #[test]
    fn the_party_says_what_is_typed() {
        let mut m = start("Party");
        wait(&mut m, 5);
        let font = m.bus.ram[0x2000..0x2200].to_vec();
        let said = |m: &mut Machine, frames: u32| {
            let (mut columns, mut last) = (Vec::new(), m.bus.ram[0x15]);
            for _ in 0..frames {
                m.frame();
                // The fine place goes back up when a new column has come in.
                if m.bus.ram[0x15] > last {
                    columns.push((0..8).fold(0u8, |v, y| v << 1 | (m.bus.ram[0x658 + y * 40 + 39] == 65) as u8));
                }
                last = m.bus.ram[0x15];
            }
            let shape = |c: usize| (0..8).map(|x| (0..8).fold(0u8, |v, y| v << 1 | font[c * 8 + y] >> (7 - x) & 1)).collect::<Vec<_>>();
            let mut text = String::new();
            let mut at = 0;
            while at + 8 <= columns.len() {
                match (0..64).find(|&c| c != 32 && shape(c) == columns[at..at + 8]) {
                    Some(c) => { text.push(if c < 27 { (c as u8 + 64) as char } else { c as u8 as char }); at += 8; }
                    None => { if !text.ends_with(' ') { text.push(' '); } at += 1; }
                }
            }
            text
        };
        let first = said(&mut m, 700);
        assert!(first.contains("TONIGHT:"), "{first}");
        typed(&mut m, "hi bo x7");
        let own = said(&mut m, 700);
        assert!(own.contains("HI BO X7 HI BO X7"), "{own}");
        m.press_char('\u{8}');
        let less = said(&mut m, 700);
        assert!(less.trim_end().ends_with("HI BO X") || less.contains("HI BO X HI"), "{less}");
        m.press_char('\r');
        let again = said(&mut m, 900);
        assert!(again.contains("TONIGHT:"), "{again}");
        assert_eq!(m.halt_reason(), None);
    }

    #[test]
    fn no_edges_opens_the_border_on_every_line_of_every_picture() {
        let mut m = start("No edges");
        m.bus.vic.keep_colours();
        wait(&mut m, 60);
        assert!(m.wide() && m.shown().len() == crate::vic::WHOLE * crate::vic::ROW_BYTES);
        // What is on lines 56 to 265 at the very left and right.
        let edges = |m: &Machine| -> Vec<(u8, u8)> {
            let c = m.bus.vic.colours.as_ref().unwrap();
            c.chunks_exact(crate::vic::WIDE).skip(56 - 15).take(210).map(|r| (r[20], r[383])).collect()
        };
        let mut seen = std::collections::HashSet::new();
        for f in 0..1500 {
            let before = m.bus.vic.opened;
            m.frame();
            assert!(m.bus.vic.opened - before >= 210, "picture {f}");
            let e = edges(&m);
            seen.insert(e.clone());
            // The border is blue at the top: between the colours of the sunset it would show.
            assert!(e[60..68].iter().all(|&(a, b)| a != 6 && b != 6), "picture {f}: {:?}", &e[60..68]);
        }
        assert!(seen.len() > 200, "and things pass there: {}", seen.len());
        m.press_char(' ');
        wait(&mut m, 20);
        assert!(edges(&m).iter().all(|&e| e == (0, 0)), "Space puts it back");
        assert!(m.wide(), "the size stays");
        wait(&mut m, 20);
        m.press_char(' ');
        wait(&mut m, 20);
        assert!(edges(&m)[60..68].iter().all(|&(a, b)| a != 0 && b != 0));
    }

    #[test]
    fn only_a_program_that_opens_the_border_gets_the_larger_picture() {
        for i in MENU.iter().chain(GAMES) {
            let b = &BUILTINS[*i];
            let mut m = if b.by.is_some() { game(b.name) } else { start(b.name) };
            wait(&mut m, 600);
            assert_eq!(m.wide(), b.name == "No edges", "{}", b.name);
            let mut c = Vec::new();
            let (w, h) = m.in_colour(&mut c);
            assert_eq!((c.len(), h * crate::vic::ROW_BYTES), (w * h, m.shown().len()));
            m.reset();
            assert!(!m.wide());
        }
    }

    #[test]
    fn the_bars_of_the_raster_show_go_all_the_way_across() {
        let mut m = start("Raster show");
        m.bus.vic.keep_colours();
        wait(&mut m, 200);
        for f in 0..300 {
            m.frame();
            let c = m.bus.vic.colours.as_ref().unwrap();
            for line in 57..124 {
                let row = &c[(line - 15) * crate::vic::WIDE..][40..340];
                assert!(row.iter().all(|&p| p == row[0]), "picture {f}, line {line}: {row:?}");
            }
        }
    }

    #[test]
    fn the_raster_show_shows_24_sprites() {
        let mut m = start("Raster show");
        wait(&mut m, 200);
        for _ in 0..200 {
            m.frame();
            // Balls are at least 14 pixels of light in the rows where they are widest.
            let fb = m.framebuffer();
            let lit = |y: usize| fb[y * 42..y * 42 + 42].iter().map(|b| b.count_ones()).sum::<u32>();
            for top in [130, 159, 188] {
                let most = (top..top + 24).map(|l| lit(l - 39)).max().unwrap();
                assert!(most > 8 * 13, "row at {top}: {most}");
            }
        }
    }

    /// A game by others as the app starts it.
    fn game(name: &str) -> Machine {
        let b = GAMES.iter().map(|&i| &BUILTINS[i]).find(|b| b.name == name).unwrap();
        let file = b.file();
        let mut m = Machine::new();
        m.disk = b.disk(&file);
        assert_eq!(m.disk.is_some(), b.by.unwrap().disk.is_some());
        m.launch_prg(&file).unwrap();
        m.port = b.port;
        m.joystick.feel = b.feel;
        m.joystick.fire = b.by.unwrap().fire;
        m.bus.vic.set_style(b.style());
        m
    }

    fn typed(m: &mut Machine, keys: &str) {
        for c in keys.chars() {
            m.press_char(c);
            wait(m, 10);
        }
    }

    fn pushed(m: &mut Machine, what: u8, frames: u32) {
        for i in 0..frames {
            if i % 3 == 0 {
                (0..5).filter(|b| what >> b & 1 != 0).for_each(|b| m.push_stick(1 << b));
            }
            m.frame();
        }
    }

    #[test]
    fn packed_games_are_what_their_makers_released() {
        for (name, file) in [
            ("Dreadcastle", &include_bytes!("../games/dreadcastle.prg")[..]),
            ("Gladsheim", include_bytes!("../games/gladsheim.prg")),
            ("Quattro", include_bytes!("../games/quattro.prg")),
            ("2048", include_bytes!("../games/2048.prg")),
            ("Teleporter", include_bytes!("../games/teleporter.prg")),
            ("T-Rex 64", include_bytes!("../games/trex.prg")),
        ] {
            let b = BUILTINS.iter().find(|b| b.name == name).unwrap();
            assert!(b.file() == file, "{name}: run the pack example");
        }
        let text = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(text(include_str!("../games/quattro.LICENSE")).ends_with(&text(MIT)));
    }

    #[test]
    fn dreadcastle_starts_and_the_player_walks() {
        use crate::memory::joy::{FIRE, LEFT};
        let mut m = game("Dreadcastle");
        wait(&mut m, 400);
        m.push_stick(FIRE);
        wait(&mut m, 100);
        m.push_stick(FIRE);
        wait(&mut m, 200);
        let x = m.peek(0xD000);
        pushed(&mut m, LEFT, 30);
        assert!(m.peek(0xD000) < x, "{x} {}", m.peek(0xD000));
        assert_eq!(m.halt_reason(), None);
    }

    #[test]
    fn gladsheim_saves_to_its_disk_and_loads_from_it() {
        // Text on its bitmap can't be read here, so pictures are compared.
        let mut m = game("Gladsheim");
        wait(&mut m, 300);
        typed(&mut m, "n");
        wait(&mut m, 60);
        for _ in 0..13 {
            typed(&mut m, "\r");
        }
        wait(&mut m, 100);
        let start = m.framebuffer().to_vec();
        typed(&mut m, "w");
        wait(&mut m, 60);
        assert!(m.framebuffer() != &start[..], "walks");
        typed(&mut m, "v");
        wait(&mut m, 100);
        let changes = m.disk.as_ref().unwrap().changes();
        assert!((258..20_000).contains(&changes.len()), "saved: {}", changes.len());
        let mut again = game("Gladsheim");
        assert!(again.disk.as_mut().unwrap().apply(&changes));
        wait(&mut again, 300);
        let title = again.framebuffer().to_vec();
        typed(&mut again, "l");
        wait(&mut again, 150);
        let differ = again.framebuffer().iter().zip(&title).filter(|(a, b)| a != b).count();
        assert!(differ > 2000, "the map is there: {differ}");
        assert_eq!((m.halt_reason(), again.halt_reason()), (None, None));
    }

    #[test]
    fn quattro_drops_pieces() {
        let mut m = game("Quattro");
        wait(&mut m, 200);
        typed(&mut m, " ");
        wait(&mut m, 50);
        typed(&mut m, "0\r");
        wait(&mut m, 100);
        assert!((0..25).any(|y| row(&m, y).contains("SCORE 000000")));
        let empty = lit(&m);
        for _ in 0..12 {
            typed(&mut m, "ad z x ");
            wait(&mut m, 60);
        }
        // A piece is 256 pixels.
        assert!(lit(&m) > empty + 700, "pieces pile up: {empty} {}", lit(&m));
        assert_eq!(m.halt_reason(), None);
    }

    #[test]
    fn game_2048_slides_and_counts() {
        let mut m = game("2048");
        wait(&mut m, 50);
        m.press_function(1);
        wait(&mut m, 50);
        let before = m.framebuffer().to_vec();
        for _ in 0..10 {
            typed(&mut m, "asd");
        }
        assert!(m.framebuffer() != &before[..]);
        // Until no move is left, and no other game: the best results are saved.
        for _ in 0..200 {
            typed(&mut m, "asdw");
        }
        typed(&mut m, "n");
        wait(&mut m, 100);
        let e = m.disk.as_ref().unwrap().entries();
        assert_eq!((e.len(), e[1].label().as_str(), e[1].kind), (2, "HISCORE.DAT", 1));
        assert_eq!(m.halt_reason(), None);
    }

    #[test]
    fn teleporter_shows_a_path() {
        use crate::memory::joy::FIRE;
        let mut m = game("Teleporter");
        wait(&mut m, 200);
        for _ in 0..4 {
            m.push_stick(FIRE);
            wait(&mut m, 60);
        }
        let path = lit(&m);
        wait(&mut m, 120);
        let hidden = lit(&m);
        assert!(hidden + 300 < path, "the path is hidden again");
        wait(&mut m, 60);
        assert!(lit(&m) > hidden + 100, "too late: it says so");
        assert_eq!(m.halt_reason(), None);
    }

    #[test]
    fn t_rex_runs_and_jumps() {
        use crate::memory::joy::FIRE;
        let mut m = game("T-Rex 64");
        wait(&mut m, 400);
        m.push_stick(FIRE);
        wait(&mut m, 100);
        m.push_stick(FIRE);
        wait(&mut m, 60);
        let before = m.framebuffer().to_vec();
        let y = m.peek(0xD001);
        m.push_stick(FIRE);
        let top = (0..30).map(|_| { m.frame(); m.peek(0xD001) }).min().unwrap();
        assert!(m.framebuffer() != &before[..], "the desert moves");
        assert!(top + 30 < y, "jumps: {y} {top}");
    }

    /// Run for some frames with somebody listening: how loud each second was.
    fn listen(m: &mut Machine, seconds: u32, mut look: impl FnMut(&Machine)) -> Vec<f64> {
        let mut synth = crate::sound::Synth::default();
        m.bus.sid.watched = true;
        m.bus.sid.log = Some(Vec::new());
        synth.begin(&m.bus.sid.regs);
        synth.play(true);
        let mut out = Vec::new();
        for _ in 0..seconds {
            let mut sum = 0.0;
            for _ in 0..50 {
                m.frame();
                look(m);
                synth.frame(m.bus.sid.log.as_mut().unwrap());
                let mut s = [0i16; 160];
                synth.render(&mut s);
                assert!(s.iter().all(|s| s.unsigned_abs() <= crate::sound::LIMIT as u16));
                sum += s.iter().map(|&s| (s as f64).powi(2)).sum::<f64>();
            }
            out.push((sum / 8000.0).sqrt());
        }
        out
    }

    #[test]
    fn the_tune_box_plays_seven_tunes_on_three_voices_in_tune() {
        let mut m = start("Tune box");
        for (n, title) in ["NIGHT TRAIN", "COPPER WIRE", "PAPER BOATS", "LOW SUN", "ROOFTOPS", "SLOW GLASS", "GRASS"].iter().enumerate() {
            m.press_char((b'1' + n as u8) as char);
            wait(&mut m, 30);
            assert!(row(&m, 2).contains(title), "{title}: {}", row(&m, 2));
            let (mut heard, mut off) = ([false; 3], 0);
            let loud = listen(&mut m, 22, |m| {
                for (v, heard) in heard.iter_mut().enumerate() {
                    let look = m.bus.sid.look(v);
                    if look.level > 40 && look.on {
                        *heard = true;
                        // Within a third of a semitone of a note, but for clicks and drums.
                        let note = 12.0 * (look.hz as f64 / 440.0).log2();
                        off += (look.shape != "noise" && look.hz > 60.0 && (note - note.round()).abs() > 0.33) as u32;
                    }
                }
            });
            eprintln!("{title}: {:?}, {off} off", loud.iter().map(|l| *l as u32).collect::<Vec<_>>());
            assert_eq!(heard[1..], [true; 2], "{title}");
            assert!(heard[0] || matches!(*title, "ROOFTOPS" | "GRASS"), "{title}: those leave room for effects");
            assert!(off < 120, "{title}: {off} frames out of tune");
            assert!(loud[1..].iter().all(|&l| l > 150.0), "{title} doesn't stop: {loud:?}");
        }
    }

    #[test]
    fn every_program_of_ours_can_be_heard() {
        // It is quiet in the wild wood: every cycle goes to the signature.
        for b in MENU.iter().map(|&i| &BUILTINS[i]).filter(|b| b.walk().is_none()) {
            let mut m = start(b.name);
            m.port = b.port;
            wait(&mut m, 100);
            match b.port {
                Some(_) => m.push_stick(crate::memory::joy::FIRE),
                None if b.name == "Make a tune" => {} // Space stops it
                None => { m.press_char(' '); }
            }
            let loud = listen(&mut m, 8, |_| {});
            eprintln!("{}: {:?}", b.name, loud.iter().map(|l| *l as u32).collect::<Vec<_>>());
            assert!(loud.iter().filter(|&&l| l > 100.0).count() >= 6, "{}: {loud:?}", b.name);
        }
    }

    /// No program here makes `calm` hold anything back, played or watched.
    #[test]
    fn nothing_here_flashes() {
        for i in MENU.iter().chain(GAMES) {
            let b = &BUILTINS[*i];
            let mut m = if b.by.is_some() { game(b.name) } else { start(b.name) };
            m.port = b.port;
            let mut calm = crate::calm::Calm::new();
            let mut seed = 77u32;
            for f in 0..4000u64 {
                m.frame();
                if f % 2 == 0 {
                    assert!(calm.allow(m.shown(), f * 20), "{} at {f}", b.name);
                }
                if f > 200 && f % 9 == 0 {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    match b.port {
                        Some(_) => m.push_stick(1 << (seed % 5)),
                        None => drop(m.press_char(['w', 'a', 's', 'd', ' ', '\r', 'n'][seed as usize % 7])),
                    }
                }
            }
        }
    }

    /// Walk until the woods are behind us.
    fn cross(m: &mut Machine) -> u8 {
        let (at, over) = BUILTINS[super::find("wildwood").unwrap()].walk().unwrap();
        for _ in 0..9000 {
            m.frame();
            if m.peek(at) >= over {
                wait(m, 250); // up to the door
                return m.peek(at);
            }
        }
        panic!("still walking at {}", m.peek(at));
    }

    fn says(m: &Machine, row: u16) -> String { (0..40).map(|x| m.peek(0x8400 + row * 40 + x)).map(|c| if (32..96).contains(&c) { c as char } else { '#' }).collect() }

    #[test]
    fn the_wild_wood_ends_at_the_shop_only_for_an_honest_offer() {
        let mut m = start("The wild wood");
        m.port = Some(1);
        assert_eq!(cross(&mut m), 8);
        let all = |m: &Machine| (0..25).map(|r| says(m, r)).collect::<String>();
        assert!(all(&m).contains("SIGNED BY 7 BRIDGES RECORDS") && all(&m).contains("$140"), "{}", all(&m));
        m.press_char('t');
        wait(&mut m, 30);
        assert_eq!(cross(&mut m), 9);
        assert!(all(&m).contains("NOT OURS") && !all(&m).contains("SIGNED BY"), "{}", all(&m));
        m.press_char('t');
        wait(&mut m, 30);
        assert_eq!(cross(&mut m), 8);
        // Inside: take the first of the records home, and the sum is another.
        m.press_char('\r');
        wait(&mut m, 30);
        assert!(all(&m).contains("RECORD 1 OF 24") && all(&m).contains("PAY YOU $140"), "{}", all(&m));
        m.push_stick(crate::memory::joy::DOWN);
        wait(&mut m, 30);
        assert!(all(&m).contains("PAY YOU $132"), "{}", all(&m));
    }

    // Regression: the sky is drawn with letters on dark paper, so a black figure
    // before it was made light, and could not be seen.
    #[test]
    fn who_walks_in_the_wild_wood_is_dark_against_the_sky() {
        let b = &BUILTINS[super::find("wildwood").unwrap()];
        let mut m = start(b.name);
        m.bus.vic.set_style(b.style());
        m.bus.vic.set_crisp(true);
        m.bus.vic.set_dark(b.dark());
        wait(&mut m, 1000);
        let (x, y) = (m.peek(0xD000) as usize - 24 + 8, m.peek(0xD001) as usize - 39);
        let fb = m.framebuffer();
        let dark = (y..y + 14).map(|y| (x..x + 24).filter(|x| fb[y * 42 + x / 8] >> (7 - x % 8) & 1 == 0).count()).sum::<usize>();
        assert!((60..250).contains(&dark), "{dark} dark dots");
    }

}
