//! The tune screen: what is on it, and what the keys do. A tune is a page of the
//! C64's memory for each part, beside the program that plays it (tune.s), so
//! whatever is changed here is heard at the next step.

use crate::easel::Press;
use crate::machine::Machine;
use crate::memory::CHARGEN_AT;
use crate::pages::{Sheet, ROWS, W};
use crate::vic::ROW_BYTES;

/// Where the tune is in memory. See tune.s for the places in it.
const AT: usize = 0x1000;
const SIGN: &[u8] = b"TUNE1";
const ORDERS: usize = 64;
const SPEED: usize = 0x48;
/// Volume and kind of filter, voices that go through it, how far it is open, and how it sways.
const FILTER: usize = 0x49;
const LOOP: usize = 0x4D;
const COUNT: usize = 0x4E;
/// How many parts are in the file: behind them is whatever memory holds.
const HELD: usize = 0x4F;
const COMMAND: usize = 0x50;
const NAME: usize = 0x60;
pub const NAMED: usize = 24;
const PARTS: usize = 0x100;
pub const PART: usize = 16;
pub const STEPS: usize = 32;
/// From a note to its sound.
const SOUND: usize = 96;
const SIZE: usize = PARTS + PART * 256;
const OFF: u8 = 255;
/// In the player's memory: that it plays, and the part and the step that sound.
const PLAYS: usize = 0xC2;
const SOUNDING: usize = 0x17;

pub const SOUNDS: [&str; 12] = ["lead", "soft", "bell", "pluck", "pad", "bass", "tuba", "major", "minor", "kick", "snare", "hat"];
/// The octave that a sound is mostly played in.
const OCTAVES: [u8; 12] = [4, 4, 5, 4, 3, 1, 1, 3, 3, 3, 5, 6];
const NOTES: [&str; 12] = ["C-", "C#", "D-", "D#", "E-", "F-", "F#", "G-", "G#", "A-", "A#", "B-"];
/// Two octaves of a piano, as they lie on the keyboard.
const KEYS: &[u8] = b"zsxdcvgbhnjmq2w3er5t6y7u";
const FILTERS: [(&str, [u8; 4]); 6] = [
    ("none", [0x0F, 0, 0, 0]),
    ("sways on voice 1", [0x1F, 0x61, 40, 1]),
    ("sways on voice 2", [0x1F, 0x62, 40, 1]),
    ("sways on voice 3", [0x1F, 0x64, 30, 1]),
    ("sways on all of them", [0x1F, 0x67, 30, 1]),
    ("dark", [0x1F, 0x07, 60, 0]),
];

#[derive(Clone, PartialEq, Eq)]
pub struct Tune {
    data: Vec<u8>,
}

impl Tune {
    /// The one that is in memory with the program that plays it, if it is there.
    pub fn of(m: &Machine) -> Option<Tune> {
        let data = m.bus.ram.get(AT..AT + SIZE)?.to_vec();
        if data[ORDERS..].get(..SIGN.len()) != Some(SIGN) {
            return None;
        }
        let mut t = Tune { data };
        // Somebody else may have written it.
        t.data[COUNT] = t.data[COUNT].clamp(1, ORDERS as u8);
        t.data[LOOP] = t.data[LOOP].min(t.data[COUNT] - 1);
        t.data[SPEED] = t.data[SPEED].clamp(2, 24);
        let held = t.data[HELD].clamp(1, PART as u8) as usize;
        t.data[PARTS + held * 256..].fill(0);
        t.data[HELD] = PART as u8;
        t.data[..ORDERS].iter_mut().for_each(|p| *p &= PART as u8 - 1);
        for p in t.data[PARTS..].chunks_mut(256) {
            p[..SOUND].iter_mut().for_each(|n| if *n != OFF && *n > 96 { *n = 0 });
            p[SOUND..2 * SOUND].iter_mut().for_each(|s| *s %= SOUNDS.len() as u8);
        }
        Some(t)
    }

    fn empty() -> Tune {
        let mut data = vec![0; SIZE];
        data[ORDERS..][..SIGN.len()].copy_from_slice(SIGN);
        (data[SPEED], data[COUNT], data[HELD]) = (6, 1, PART as u8);
        data[FILTER..][..4].copy_from_slice(&FILTERS[0].1);
        let mut t = Tune { data };
        t.set_name("MY TUNE");
        t
    }

    /// A program for the C64 that plays it: the player, and as many parts as are used.
    pub fn program(&self, player: &[u8]) -> Vec<u8> {
        let last = (0..PART).rev().find(|&p| self.used(p) || self.order().contains(&(p as u8))).unwrap_or(0);
        let mut out = player[..(AT - 0x801 + 2).min(player.len())].to_vec();
        out.extend_from_slice(&self.data[..PARTS + (last + 1) * 256]);
        out[AT - 0x801 + 2..][COMMAND..COMMAND + 4].fill(0);
        out[AT - 0x801 + 2 + HELD] = last as u8 + 1;
        out
    }

    pub fn name(&self) -> String {
        let t: String = self.data[NAME..NAME + NAMED].iter().map(|&c| if c & 0x3F < 32 { (c & 31 | 64) as char } else { (c & 0x3F) as char }).collect();
        t.trim().to_string()
    }

    fn set_name(&mut self, name: &str) {
        let name = &name[..name.len().min(NAMED)];
        let left = (NAMED - name.len()) / 2;
        self.data[NAME..NAME + NAMED].fill(32);
        for (to, c) in self.data[NAME + left..].iter_mut().zip(name.bytes()) {
            *to = c & 0x3F;
        }
    }

    fn order(&self) -> &[u8] { &self.data[..self.data[COUNT] as usize] }

    fn at(part: usize, voice: usize, step: usize) -> usize { PARTS + part * 256 + voice * STEPS + step }

    fn used(&self, part: usize) -> bool { self.data[PARTS + part * 256..][..SOUND].iter().any(|&n| n != 0) }

    /// Steps in a minute, as musicians count: four to a beat.
    fn beats(&self) -> usize { 50 * 60 / 4 / self.data[SPEED] as usize }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Notes,
    Tune,
}

/// Lines of the page about the whole tune.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Line {
    Name,
    Speed,
    Filter,
    Order,
    New,
}

const LINES: [Line; 5] = [Line::Name, Line::Speed, Line::Filter, Line::Order, Line::New];

pub struct Maker {
    pub tune: Tune,
    before: Tune,
    font: Vec<u8>,
    pub page: Page,
    part: usize,
    voice: usize,
    step: usize,
    sound: u8,
    octave: u8,
    line: usize,
    /// The place in the order that is marked.
    place: usize,
    /// All of it as it was, one for each change.
    was: Vec<(usize, Vec<u8>)>,
    /// Empty it only when asked twice.
    sure: bool,
    /// A space was typed at the end of the name.
    space: bool,
    /// What the player is to do: see tune.s.
    command: Option<[u8; 4]>,
    playing: bool,
    /// The part and step that sound now.
    now: (usize, usize),
}

const UNDO: usize = 200;
/// The first step, and how high one is.
const TOP: usize = 12;
const HIGH: usize = 8;
const PIANO: usize = TOP + STEPS * HIGH + 4;

impl Maker {
    pub fn new(tune: Tune, m: &Machine) -> Self {
        let mut k = Maker {
            before: tune.clone(),
            tune,
            font: m.bus.ram[CHARGEN_AT..CHARGEN_AT + 2048].to_vec(),
            page: Page::Notes,
            part: 0,
            voice: 0,
            step: 0,
            sound: 0,
            octave: 4,
            line: 0,
            place: 0,
            was: Vec::new(),
            sure: false,
            space: false,
            command: None,
            playing: false,
            now: (0, 0),
        };
        k.part = k.tune.order()[0] as usize;
        k.look(m);
        k
    }

    pub fn changed(&self) -> bool { self.tune != self.before }

    pub fn saved(&mut self) { self.before = self.tune.clone(); }

    /// Where the program is. True if that is somewhere else than before.
    pub fn look(&mut self, m: &Machine) -> bool {
        let new = (m.bus.ram[PLAYS] != 0, (m.bus.ram[SOUNDING] as usize % PART, m.bus.ram[SOUNDING + 1] as usize % STEPS));
        let old = (core::mem::replace(&mut self.playing, new.0), core::mem::replace(&mut self.now, new.1));
        old != new
    }

    /// Leaving: the program plays by itself again.
    pub fn leave(&mut self) {
        if !self.playing && self.command.is_none_or(|c| c[0] == 3) {
            self.command = Some([1, 0, 0, 0]);
        }
    }

    /// Give the tune to the program, and tell it what to do.
    pub fn give(&mut self, m: &mut Machine) {
        let c = m.bus.ram[AT + COMMAND..][..4].to_vec();
        m.bus.ram[AT..AT + SIZE].copy_from_slice(&self.tune.data);
        m.bus.ram[AT + COMMAND..][..4].copy_from_slice(&self.command.take().unwrap_or([c[0], c[1], c[2], c[3]]));
    }

    fn change(&mut self, at: usize, new: &[u8]) {
        let old = &mut self.tune.data[at..at + new.len()];
        if old != new {
            if self.was.len() == UNDO {
                self.was.remove(0);
            }
            self.was.push((at, old.to_vec()));
            old.copy_from_slice(new);
        }
    }

    fn undo(&mut self) {
        if let Some((at, old)) = self.was.pop() {
            self.tune.data[at..at + old.len()].copy_from_slice(&old);
            if at >= PARTS {
                self.part = (at - PARTS) / 256;
                let i = (at - PARTS) % 256 % SOUND;
                if old.len() < 256 {
                    (self.voice, self.step) = (i / STEPS, i % STEPS);
                }
            }
            self.place = self.place.min(self.tune.order().len() - 1);
        }
    }

    /// One step of a voice gets a note and a sound.
    fn put(&mut self, note: u8) {
        let at = Tune::at(self.part, self.voice, self.step);
        // Both belong together when it is taken back.
        let mut line = self.tune.data[at..at + SOUND + 1].to_vec();
        (line[0], line[SOUND]) = (note, if matches!(note, 0 | OFF) { 0 } else { self.sound });
        self.change(at, &line);
        self.step = (self.step + 1) % STEPS;
    }

    fn try_out(&mut self, note: u8) {
        if !self.playing {
            self.command = Some([3, self.voice as u8, note - 1, self.sound]);
        }
    }

    fn play(&mut self, whole: bool) {
        self.command = Some(match (self.playing, whole) {
            (true, _) => [2, 0, 0, 0],
            (_, true) => [1, if self.page == Page::Tune { self.place as u8 } else { 0 }, 0, 0],
            _ => [4, self.part as u8, 0, 0],
        });
    }

    fn pick(&mut self, by: isize) {
        self.sound = (self.sound as isize + by).rem_euclid(SOUNDS.len() as isize) as u8;
        self.octave = OCTAVES[self.sound as usize];
        self.try_out(self.octave * 12 + 1);
    }

    /// Letters are typed here, so they can't be commands.
    pub fn types(&self) -> bool { self.page == Page::Tune && LINES[self.line] == Line::Name }

    /// Returns false when it is time to leave.
    pub fn press(&mut self, p: Press) -> bool {
        let sure = core::mem::take(&mut self.sure);
        match (self.page, p) {
            (_, Press::F(4)) => return false,
            (_, Press::F(1)) => self.page = if self.page == Page::Notes { Page::Tune } else { Page::Notes },
            (_, Press::F(2)) => self.play(true),
            (Page::Notes, p) => self.press_notes(p),
            (Page::Tune, p) => self.press_tune(p, sure),
        }
        true
    }

    fn press_notes(&mut self, p: Press) {
        match p {
            Press::Up => self.step = (self.step + STEPS - 1) % STEPS,
            Press::Down => self.step = (self.step + 1) % STEPS,
            Press::Left | Press::Right => {
                self.voice = (self.voice + if p == Press::Left { 2 } else { 1 }) % 3;
                // Go on with what this voice plays here.
                let at = |s| Tune::at(self.part, self.voice, s);
                if let Some(s) = (0..=self.step).rev().chain(self.step..STEPS).find(|&s| !matches!(self.tune.data[at(s)], 0 | OFF)) {
                    self.sound = self.tune.data[at(s) + SOUND];
                    self.octave = OCTAVES[self.sound as usize];
                }
            }
            Press::Enter => self.play(false),
            Press::Back => self.put(0),
            Press::Char(' ') => self.put(OFF),
            Press::Char(c) => match c {
                ',' | '.' => self.pick(if c == ',' { -1 } else { 1 }),
                'o' => self.octave = self.octave.saturating_sub(1),
                'p' => self.octave = (self.octave + 1).min(6),
                'k' | 'l' => self.part = (self.part + if c == 'k' { PART - 1 } else { 1 }) % PART,
                'a' => self.undo(),
                'f' => {
                    // A copy, to make something a little different of.
                    if let Some(to) = (0..PART).find(|&p| !self.tune.used(p) && !self.tune.order().contains(&(p as u8))) {
                        let part = self.tune.data[PARTS + self.part * 256..][..256].to_vec();
                        self.change(PARTS + to * 256, &part);
                        self.part = to;
                    }
                }
                'i' => {
                    let at = Tune::at(self.part, self.voice, self.step);
                    if !matches!(self.tune.data[at], 0 | OFF) {
                        let note = self.tune.data[at];
                        self.put(note);
                        self.try_out(note);
                    }
                }
                c => {
                    if let Some(k) = KEYS.iter().position(|&k| k == c as u8) {
                        let note = self.octave as usize * 12 + k + 1;
                        if note <= 96 {
                            self.try_out(note as u8);
                            self.put(note as u8);
                        }
                    }
                }
            },
            _ => {}
        }
    }

    fn press_tune(&mut self, p: Press, sure: bool) {
        let line = LINES[self.line];
        let (n, place) = (self.tune.order().len(), self.place);
        match (line, p) {
            (_, Press::Up) => self.line = (self.line + LINES.len() - 1) % LINES.len(),
            (_, Press::Down) => self.line = (self.line + 1) % LINES.len(),
            (Line::Name, Press::Char(c)) => {
                let c = c.to_ascii_uppercase();
                let mut name = self.tune.name();
                if name.len() < NAMED - 1 && (c.is_ascii_uppercase() || c.is_ascii_digit() || " -.!'".contains(c)) {
                    // A space at the end is kept until the next letter.
                    let mut t = self.tune.clone();
                    if self.space && !name.is_empty() {
                        name.push(' ');
                    }
                    self.space = c == ' ';
                    if c != ' ' {
                        name.push(c);
                    }
                    t.set_name(&name);
                    self.change(NAME, &t.data[NAME..NAME + NAMED]);
                }
            }
            (Line::Name, Press::Back) => {
                let mut t = self.tune.clone();
                let mut name = t.name();
                if !core::mem::take(&mut self.space) {
                    name.pop();
                }
                t.set_name(&name);
                self.change(NAME, &t.data[NAME..NAME + NAMED]);
            }
            (Line::Speed, Press::Left | Press::Right) => {
                let s = self.tune.data[SPEED];
                self.change(SPEED, &[if p == Press::Right { (s - 1).max(2) } else { (s + 1).min(24) }]);
            }
            (Line::Filter, Press::Left | Press::Right) => {
                let k = self.filter().map_or(0, |k| (k + if p == Press::Left { FILTERS.len() - 1 } else { 1 }) % FILTERS.len());
                self.change(FILTER, &FILTERS[k].1);
            }
            (Line::Order, Press::Left) => self.place = (place + n - 1) % n,
            (Line::Order, Press::Right) => self.place = (place + 1) % n,
            (Line::Order, Press::Char(c @ (',' | '.'))) => {
                let part = (self.tune.data[place] as usize + if c == ',' { PART - 1 } else { 1 }) % PART;
                self.change(place, &[part as u8]);
            }
            (Line::Order, Press::Char('m')) if n < ORDERS => {
                let mut d = self.tune.data[..PARTS].to_vec();
                d.copy_within(place..n, place + 1);
                d[COUNT] += 1;
                d[LOOP] += (d[LOOP] as usize > place) as u8;
                self.change(0, &d);
                self.place += 1;
            }
            (Line::Order, Press::Char('d') | Press::Back) if n > 1 => {
                let mut d = self.tune.data[..PARTS].to_vec();
                d.copy_within(place + 1..n, place);
                d[COUNT] -= 1;
                d[LOOP] = (d[LOOP] - (d[LOOP] as usize > place) as u8).min(d[COUNT] - 1);
                self.change(0, &d);
                self.place = place.min(n - 2);
            }
            (Line::Order, Press::Char('r')) => self.change(LOOP, &[place as u8]),
            (Line::Order, Press::Enter) => {
                self.part = self.tune.data[place] as usize;
                self.page = Page::Notes;
            }
            (Line::New, Press::Enter) if sure => {
                let new = Tune::empty();
                self.change(0, &new.data);
                (self.part, self.place, self.step, self.voice, self.line) = (0, 0, 0, 0, 0);
                self.command = Some([2, 0, 0, 0]);
                self.page = Page::Notes;
            }
            (Line::New, Press::Enter) => self.sure = true,
            (l, Press::Char('a')) if l != Line::Name => self.undo(),
            _ => {}
        }
    }

    fn filter(&self) -> Option<usize> { FILTERS.iter().position(|f| f.1 == self.tune.data[FILTER..FILTER + 4]) }

    // ---- words -------------------------------------------------------------------

    pub fn title(&self) -> String {
        let name = self.tune.name();
        match self.page {
            Page::Notes => format!("Part {}, voice {}: {}, octave {}", self.part + 1, self.voice + 1, SOUNDS[self.sound as usize], self.octave),
            Page::Tune => if name.is_empty() { "A tune without a name".into() } else { name },
        }
    }

    pub fn help(&self) -> String {
        match (self.page, LINES[self.line]) {
            (Page::Notes, _) => format!(
                "{} F2 plays the whole tune. The letters on the piano write a note and go on. Space lets go, Backspace clears. Comma and period: \
                 another sound, i puts it on the note here. o p octave, k l part, f copies this part, a undoes.",
                if self.playing { "Enter stops." } else { "Enter plays this part." }
            ),
            (_, Line::Name) => "Type its name. That is how you find it in the list of programs: leave with F4, and it is saved as a program that plays by itself.".into(),
            (_, Line::Speed) => "Left and right: slower and faster. Four steps are a beat.".into(),
            (_, Line::Filter) => "Left and right. The filter takes the bright part of a sound away, and gives it back slowly.".into(),
            (_, Line::Order) => "The parts, one after the other. Left and right move, comma and period put another part there, m makes the tune longer, d takes a part away. \
                                 After the last it goes on at the arrow: r puts that here. Enter opens the part.".into(),
            (_, Line::New) if self.sure => "Enter once more empties it. Leave first with F4 if you want to keep the tune you have.".into(),
            (_, Line::New) => "An empty tune, to fill with your own notes. The one you have is saved already if you left this screen after your last change.".into(),
        }
    }

    pub fn hint(&self) -> &'static str {
        if self.page == Page::Notes { "F1 the whole tune · F4 done" } else { "F1 notes · F2 play · F4 done" }
    }

    // ---- the sheet -----------------------------------------------------------------

    pub fn rows(&self) -> usize { if self.page == Page::Notes { ROWS } else { 170 } }

    fn text(&self, sheet: &mut Sheet, x: usize, y: usize, text: &str, turned: bool) {
        for (i, c) in text.bytes().enumerate() {
            let code = match c {
                b'a'..=b'z' => c - 96,
                b'@'..=b'_' => c - 64,
                _ => c & 63,
            } as usize;
            let x = x + i * 8;
            if x + 8 > W || y + 8 > ROWS {
                return;
            }
            for r in 0..8 {
                let b = self.font.get(code * 8 + r).copied().unwrap_or(0);
                // Dark is 0. Most of it lies on whole bytes, and has to be quick.
                let light = if turned { b as u16 } else { !b as u16 & 0xFF };
                let (at, by) = ((y + r) * ROW_BYTES + x / 8, x % 8);
                let mask = 0xFF00u16 >> by;
                let light = (light << 8) >> by;
                sheet.bits[at] = sheet.bits[at] & !(mask >> 8) as u8 | (light >> 8) as u8;
                if by > 0 {
                    sheet.bits[at + 1] = sheet.bits[at + 1] & !mask as u8 | light as u8;
                }
            }
        }
    }

    pub fn draw(&self, sheet: &mut Sheet) {
        sheet.wipe();
        if self.page == Page::Notes { self.draw_notes(sheet) } else { self.draw_tune(sheet) }
    }

    fn draw_notes(&self, sheet: &mut Sheet) {
        const X: [usize; 3] = [32, 136, 240];
        for (v, x) in X.iter().enumerate() {
            self.text(sheet, x + 8, 1, &format!("VOICE {}", v + 1), false);
            sheet.fill(x - 6, 0, 1, TOP + STEPS * HIGH, true);
        }
        sheet.fill(0, TOP - 2, W, 1, true);
        for s in 0..STEPS {
            let y = TOP + s * HIGH;
            if s % 4 == 0 {
                self.text(sheet, 0, y, &format!("{:2}", s + 1), false);
                if s > 0 {
                    (0..W).step_by(4).for_each(|x| sheet.dot(x, y - 1));
                }
            }
            for (v, x) in X.iter().enumerate() {
                let at = Tune::at(self.part, v, s);
                let here = (v, s) == (self.voice, self.step);
                let text = match self.tune.data[at] {
                    0 if here => "...       ".into(),
                    0 => continue,
                    OFF => "off       ".into(),
                    n => format!("{}{} {:<6}", NOTES[(n as usize - 1) % 12], (n - 1) / 12, SOUNDS[self.tune.data[at + SOUND] as usize]),
                };
                self.text(sheet, *x, y, &text, here);
            }
            if self.playing && self.now == (self.part, s) {
                for d in 0..7 {
                    sheet.fill(18, y + d, 1 + d.min(6 - d) * 2, 1, true);
                }
            }
        }
        // The piano, with the letters that play it.
        let high = ROWS - PIANO - 1;
        sheet.fill(0, PIANO - 3, W, 1, true);
        let (mut white, wide) = (0, 24);
        for (k, &c) in KEYS.iter().enumerate() {
            if !matches!(k % 12, 1 | 3 | 6 | 8 | 10) {
                sheet.frame(white * wide, PIANO, wide + 1, high, true);
                self.text(sheet, white * wide + 9, PIANO + high - 10, &(c as char).to_string(), false);
                white += 1;
            }
        }
        white = 0;
        for (k, &c) in KEYS.iter().enumerate() {
            if matches!(k % 12, 1 | 3 | 6 | 8 | 10) {
                let x = white * wide - 7;
                sheet.fill(x, PIANO, 15, high - 13, true);
                self.text(sheet, x + 4, PIANO + high - 23, &(c as char).to_string(), true);
            } else {
                white += 1;
            }
        }
    }

    fn draw_tune(&self, sheet: &mut Sheet) {
        for (i, l) in LINES.iter().enumerate() {
            let y = 6 + i * 18 + if *l == Line::New { 74 } else { 0 };
            let (name, value) = match l {
                Line::Name => ("NAME", format!("{}{}", self.tune.name(), if i == self.line { "_" } else { "" })),
                Line::Speed => ("SPEED", format!("{} beats a minute", self.tune.beats())),
                Line::Filter => ("FILTER", self.filter().map_or("its own", |k| FILTERS[k].0).into()),
                Line::Order => ("PARTS", String::new()),
                Line::New => ("NEW", "an empty tune".into()),
            };
            self.text(sheet, 4, y, &format!("{name:<7}"), i == self.line);
            let value: String = value.chars().map(|c| if c == '_' { '-' } else { c }).collect();
            self.text(sheet, 72, y, &value, false);
        }
        let top = 6 + 3 * 18 - 2;
        for (i, &p) in self.tune.order().iter().enumerate() {
            let (x, y) = (72 + i % 11 * 24, top + i / 11 * 15);
            let here = i == self.place && LINES[self.line] == Line::Order;
            if here {
                sheet.fill(x - 1, y - 1, 20, 12, true);
            }
            self.text(sheet, x + 1, y + 1, &format!("{:2}", p + 1), here);
            if i == self.tune.data[LOOP] as usize {
                for d in 0..5 {
                    sheet.fill(x - 5, y + 3 + d, 1 + d.min(4 - d), 1, true);
                }
            }
            if self.playing && p as usize == self.now.0 {
                sheet.fill(x + 1, y + 11, 16, 2, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::programs::{find, BUILTINS};

    fn player() -> &'static [u8] { BUILTINS[find("tune").unwrap()].prg }

    fn started(file: &[u8]) -> Machine {
        let mut m = Machine::new();
        m.launch_prg(file).ok().unwrap();
        (0..10).for_each(|_| m.frame());
        m
    }

    fn keys(k: &mut Maker, m: &mut Machine, text: &str) {
        for c in text.chars() {
            assert!(k.press(match c { '>' => Press::Right, '<' => Press::Left, '^' => Press::Up, '|' => Press::Down, '\n' => Press::Enter, '~' => Press::Back, c => Press::Char(c) }));
            k.give(m);
            m.frame();
            k.look(m);
        }
    }

    /// Notes that begin in each voice while it runs: the step that shows, and the pitch.
    fn heard(m: &mut Machine, frames: u32) -> Vec<(u8, u8, usize, u8)> {
        let mut out = Vec::new();
        let mut old = 99;
        for _ in 0..frames {
            m.frame();
            let r = &m.bus.ram;
            if r[0x18] != old {
                old = r[0x18];
                for v in 0..3 {
                    // Its age is one when it began in this frame.
                    if r[0xEA + v] == 1 && r[0xED + v] == 0 {
                        out.push((r[0x17], old, v, r[0xE4 + v]));
                    }
                }
            }
        }
        out
    }

    #[test]
    fn the_first_tune_plays_what_is_written() {
        let mut m = started(player());
        let t = Tune::of(&m).unwrap();
        assert_eq!((t.name().as_str(), t.order().len()), ("LANTERNS", 6));
        let got = heard(&mut m, 6 * 32 * 7);
        for &(p, s, v, n) in &got {
            assert_eq!(t.data[Tune::at(p as usize, v, s as usize)], n + 1, "part {p} step {s} voice {v}");
        }
        assert!(got.len() > 200, "{}", got.len());
        let parts: Vec<u8> = got.iter().map(|g| g.0).fold(Vec::new(), |mut v, p| { if v.last() != Some(&p) { v.push(p) } v });
        assert!(parts.starts_with(&[0, 1, 0, 2, 1, 0]), "{parts:?}");
    }

    #[test]
    fn a_new_tune_is_heard_saved_and_opened_again() {
        let mut m = started(player());
        let mut k = Maker::new(Tune::of(&m).unwrap(), &m);
        k.press(Press::F(1));
        keys(&mut k, &mut m, "||||\n\n");
        assert!(k.page == Page::Notes && !k.tune.used(0) && k.tune.name() == "MY TUNE");
        (0..30).for_each(|_| m.frame());
        assert!(!{ k.look(&m); k.playing }, "it is quiet");
        // C, D, E and let go, then a bass on the second voice.
        keys(&mut k, &mut m, "zxc >");
        (0..k.step).for_each(|_| { k.press(Press::Up); });
        for _ in 0..5 { k.press(Press::Char('.')); }
        assert_eq!((k.sound, k.octave), (5, 1));
        keys(&mut k, &mut m, "z");
        let t = &k.tune.data;
        assert_eq!((t[PARTS..PARTS + 5].to_vec(), t[PARTS + 32], t[PARTS + 128]), (vec![49, 51, 53, 255, 0], 13, 5));
        k.press(Press::F(1));
        assert!(k.types());
        keys(&mut k, &mut m, "~~~~~~~kite 2");
        assert_eq!(k.tune.name(), "KITE 2");
        let file = k.tune.program(player());
        assert!(file.len() < 2600 && k.changed(), "{}", file.len());
        // On its own, it plays without being asked.
        let mut n = started(&file);
        let again = Tune::of(&n).unwrap();
        assert!(again == k.tune);
        let got = heard(&mut n, 32 * 6 * 2);
        assert!(got.contains(&(0, 1, 0, 50)) && got.contains(&(0, 0, 1, 12)), "{got:?}");
        assert!(got.iter().all(|g| g.1 < 3));
    }

    #[test]
    fn a_change_is_heard_while_it_plays() {
        let mut m = started(player());
        let mut k = Maker::new(Tune::of(&m).unwrap(), &m);
        k.press(Press::F(2)); // it plays already: this stops it
        k.give(&mut m);
        (0..3).for_each(|_| m.frame());
        k.look(&m);
        assert!(!k.playing);
        k.press(Press::Enter);
        k.give(&mut m);
        m.frame();
        k.look(&m);
        assert!(k.playing);
        keys(&mut k, &mut m, "u");
        assert!(heard(&mut m, 32 * 6 + 10).contains(&(0, 0, 0, 4 * 12 + 23)));
        // One part goes round, and undoing brings the old note back.
        assert!(heard(&mut m, 32 * 18).iter().all(|g| g.0 == 0));
        k.press(Press::Char('a'));
        assert!(!k.changed());
    }

    #[test]
    fn the_order_can_be_changed() {
        let m = started(player());
        let mut k = Maker::new(Tune::of(&m).unwrap(), &m);
        k.press(Press::F(1));
        (0..3).for_each(|_| { k.press(Press::Down); });
        for c in ">m.r".chars() {
            k.press(if c == '>' { Press::Right } else { Press::Char(c) });
        }
        assert_eq!((k.tune.order(), k.tune.data[LOOP]), (&[0, 0, 1, 1, 0, 2, 1][..], 2));
        k.press(Press::Char('d'));
        assert_eq!((k.tune.order(), k.tune.data[LOOP]), (&[0, 0, 1, 0, 2, 1][..], 2));
        for _ in 0..80 { k.press(Press::Char('m')); }
        assert_eq!(k.tune.order().len(), ORDERS);
        for _ in 0..80 { k.press(Press::Back); }
        assert_eq!((k.tune.order().len(), k.tune.data[LOOP], k.place), (1, 0, 0));
        while !k.was.is_empty() { k.undo(); }
        assert!(!k.changed());
    }

    #[test]
    fn any_key_and_any_memory_is_fine() {
        let mut m = started(player());
        let mut x = 5u32;
        let mut rnd = |n: u32| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x % n };
        for round in 0..30 {
            for _ in 0..400 {
                m.bus.ram[AT + rnd(SIZE as u32) as usize] = rnd(256) as u8;
            }
            m.bus.ram[AT + ORDERS..][..5].copy_from_slice(SIGN);
            let mut k = Maker::new(Tune::of(&m).unwrap(), &m);
            let mut sheet = Sheet::new();
            for i in 0..400 {
                let p = match rnd(10) {
                    0 => Press::Up,
                    1 => Press::Down,
                    2 => Press::Left,
                    3 => Press::Right,
                    4 => Press::Enter,
                    5 => Press::Back,
                    6 => Press::F(1 + rnd(3) as u8),
                    _ => Press::Char((32 + rnd(95) as u8) as char),
                };
                assert!(k.press(p), "{round}");
                if i % 8 == 0 {
                    k.give(&mut m);
                    m.run_frame(false);
                    k.look(&m);
                    k.draw(&mut sheet);
                    assert!(k.title().len() < 60 && k.help().len() < 420 && k.rows() <= ROWS);
                }
            }
            assert_eq!(m.halt_reason(), None);
        }
    }
}
