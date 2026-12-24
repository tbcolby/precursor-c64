//! The drawing screen: what is on it, and what the keys do. The app shows the
//! sheet and the words, and gives the drawings to the program.

use crate::art::{Art, Sprite, CELLS, SHAPE};
use crate::pages::{Sheet, COLOURS};
use crate::tones::LUMA;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Sprites,
    Letters,
    Screen,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Back,
    F(u8),
    Char(char),
}

/// Something to take back.
#[derive(Clone, Copy)]
enum Was {
    Sprite(usize, Sprite),
    Shared([u8; 2]),
    Letter(u8, [u8; 8]),
    /// As many of these as belong together, the last one with how many.
    Cell(usize, u8, u8, usize),
    Paper(u8, u8),
}

/// What was copied: a picture of so many rows and bytes in a row.
#[derive(Clone, Copy)]
enum Clip {
    None,
    Sprite([u8; SHAPE]),
    Letter([u8; 8]),
}

const UNDO: usize = 1200;
/// Dots of a sprite, and of a letter, as large as they are drawn.
const SPRITE_DOT: usize = 11;
const LETTER_DOT: usize = 21;

pub struct Easel {
    pub art: Art,
    before: Art,
    font: Vec<u8>,
    /// Only the shapes of sprites: they are a running program's own.
    pub shapes_only: bool,
    pub page: Page,
    sprite: usize,
    letter: u8,
    /// The dot, and the place on the screen, where the cursor is.
    x: usize,
    y: usize,
    cell: usize,
    /// Moving draws.
    down: bool,
    /// Which of three colours it draws with.
    pen: u8,
    /// The next key is a letter to go to.
    going: bool,
    /// The table of all signs is open.
    table: bool,
    sign: u8,
    ink: u8,
    was: Vec<Was>,
    clip: Clip,
}

impl Easel {
    pub fn new(art: Art, font: &[u8], shapes_only: bool) -> Self {
        // Begin with what is there.
        let sprite = art.sprites.iter().position(|s| !s.is_empty()).unwrap_or(0);
        Easel {
            before: art.clone(),
            art,
            font: font.to_vec(),
            shapes_only,
            page: Page::Sprites,
            sprite,
            letter: 1,
            x: 0,
            y: 0,
            cell: 0,
            down: false,
            pen: 2,
            going: false,
            table: false,
            sign: 81,
            ink: 1,
            was: Vec::new(),
            clip: Clip::None,
        }
    }

    pub fn changed(&self) -> bool { self.art != self.before }

    /// Which sprites look different now.
    pub fn changed_shapes(&self) -> impl Iterator<Item = usize> + '_ {
        (0..8).filter(|&i| self.art.sprites[i].bits != self.before.sprites[i].bits)
    }

    /// Letters are typed here, so they can't be commands.
    pub fn types(&self) -> bool { self.page == Page::Screen && !self.table || self.going }

    fn look(&self, code: u8) -> [u8; 8] {
        let at = code as usize * 8;
        let rom = || core::array::from_fn(|i| self.font.get(at + i).copied().unwrap_or(0));
        match self.art.letter(code & 0x7F) {
            Some(l) if code < 128 => *l,
            Some(l) => l.map(|b| !b),
            None => rom(),
        }
    }

    fn remember(&mut self, w: Was) {
        if self.was.len() == UNDO {
            self.was.drain(..UNDO / 4);
        }
        self.was.push(w);
    }

    fn keep(&mut self) {
        let w = match self.page {
            Page::Sprites => Was::Sprite(self.sprite, self.art.sprites[self.sprite]),
            _ => Was::Letter(self.letter, self.look(self.letter)),
        };
        self.remember(w);
    }

    fn undo(&mut self) {
        let Some(w) = self.was.pop() else { return };
        match w {
            Was::Sprite(i, s) => {
                (self.page, self.sprite) = (Page::Sprites, i);
                self.art.sprites[i] = s;
            }
            Was::Shared(s) => self.art.shared = s,
            Was::Letter(c, l) => {
                (self.page, self.letter) = (Page::Letters, c);
                self.art.set_letter(c, l, &self.font);
            }
            Was::Paper(paper, border) => (self.art.screen.paper, self.art.screen.border) = (paper, border),
            Was::Cell(mut i, mut sign, mut ink, n) => {
                for k in 0..n {
                    (self.art.screen.signs[i], self.art.screen.inks[i]) = (sign, ink);
                    if k + 1 < n {
                        let Some(Was::Cell(a, b, c, _)) = self.was.pop() else { break };
                        (i, sign, ink) = (a, b, c);
                    }
                }
                self.cell = i;
            }
        }
    }

    /// Bytes in a row, rows, and dots that one step of the cursor is wide.
    fn size(&self) -> (usize, usize, usize) {
        match self.page {
            Page::Sprites => (3, 21, 1 + self.art.sprites[self.sprite].multi as usize),
            _ => (1, 8, 1),
        }
    }

    /// Do something to the picture that is being drawn.
    fn change(&mut self, f: impl FnOnce(&mut [u8])) {
        if self.page == Page::Sprites {
            let mut s = self.art.sprites[self.sprite];
            f(&mut s.bits);
            if s != self.art.sprites[self.sprite] {
                self.keep();
                self.art.sprites[self.sprite] = s;
            }
        } else {
            let old = self.look(self.letter);
            let mut l = old;
            f(&mut l);
            if l != old {
                self.keep();
                self.art.set_letter(self.letter, l, &self.font);
            }
        }
    }

    /// Set the dot at the cursor. Again: take it away.
    fn dot(&mut self, only_set: bool) {
        let (wide, _, step) = self.size();
        let (x, at, pen) = (self.x, self.y * wide + self.x / 8, self.pen);
        self.change(|b| {
            if step == 2 {
                let shift = 6 - x % 8 / 2 * 2;
                let new = if b[at] >> shift & 3 == pen && !only_set { 0 } else { pen };
                b[at] = b[at] & !(3 << shift) | new << shift;
            } else if only_set {
                b[at] |= 0x80 >> (x % 8);
            } else {
                b[at] ^= 0x80 >> (x % 8);
            }
        });
    }

    fn step(&mut self, p: Press) {
        let (wide, rows, by) = self.size();
        let w = wide * 8;
        match p {
            Press::Left => self.x = (self.x + w - by) % w,
            Press::Right => self.x = (self.x + by) % w,
            Press::Up => self.y = (self.y + rows - 1) % rows,
            _ => self.y = (self.y + 1) % rows,
        }
        if self.down {
            self.dot(true);
        }
    }

    /// Push the whole picture over. What goes out comes in on the other side.
    fn push(&mut self, c: char) {
        let (wide, rows, by) = self.size();
        self.change(|b| {
            let bits = wide * 8;
            match c {
                'w' => b.rotate_left(wide),
                's' => b.rotate_right(wide),
                _ => {
                    for row in b.chunks_exact_mut(wide).take(rows) {
                        let v = row.iter().fold(0u32, |v, &b| v << 8 | b as u32);
                        let n = if c == 'a' { by } else { bits - by };
                        let v = v << n | v >> (bits - n);
                        row.iter_mut().enumerate().for_each(|(i, b)| *b = (v >> (bits - 8 - i * 8)) as u8);
                    }
                }
            }
        });
    }

    fn mirror(&mut self) {
        let (wide, _, by) = self.size();
        self.change(|b| {
            for row in b.chunks_exact_mut(wide) {
                row.reverse();
                for b in row {
                    *b = b.reverse_bits();
                    if by == 2 {
                        *b = *b >> 1 & 0x55 | *b << 1 & 0xAA; // both halves of a wide dot stay in order
                    }
                }
            }
        });
    }

    fn upside_down(&mut self) {
        let (wide, rows, _) = self.size();
        self.change(|b| {
            for y in 0..rows / 2 {
                for x in 0..wide {
                    b.swap(y * wide + x, (rows - 1 - y) * wide + x);
                }
            }
        });
    }

    fn next_color(&mut self) {
        let i = self.sprite;
        let next = |c: u8| (c + 1) & 15;
        if self.art.sprites[i].multi && self.pen != 2 {
            self.remember(Was::Shared(self.art.shared));
            let c = &mut self.art.shared[(self.pen == 3) as usize];
            *c = next(*c);
        } else {
            self.keep();
            let c = &mut self.art.sprites[i].color;
            *c = next(*c);
        }
    }

    fn put(&mut self, at: usize, sign: u8, ink: u8, together: usize) {
        let s = &mut self.art.screen;
        let old = Was::Cell(at, s.signs[at], s.inks[at], together);
        // A blank has no colour of its own.
        (s.signs[at], s.inks[at]) = (sign, if sign == 32 { 1 } else { ink });
        self.remember(old);
    }

    /// A sign on the screen, and on to the next place.
    fn sign(&mut self, sign: u8) {
        self.put(self.cell, sign, self.ink, 1);
        self.cell = (self.cell + 1) % CELLS;
    }

    /// Returns false when it is time to leave.
    pub fn press(&mut self, p: Press) -> bool {
        if core::mem::take(&mut self.going) {
            if let Some(c) = typed(p) {
                self.letter = c & 0x7F;
            }
            return true;
        }
        match (self.page, p) {
            (_, Press::F(4)) => return false,
            (Page::Screen, Press::Back) if self.table => self.table = false,
            (Page::Screen, Press::Back) => {
                self.cell = (self.cell + CELLS - 1) % CELLS;
                self.put(self.cell, 32, 1, 1);
            }
            (_, Press::Back) => return false,
            (_, Press::F(1)) if !self.shapes_only => {
                self.page = match self.page {
                    Page::Sprites => Page::Letters,
                    Page::Letters => Page::Screen,
                    Page::Screen => Page::Sprites,
                };
                (self.x, self.y, self.down, self.table) = (0, 0, false, false);
            }
            (Page::Screen, p) => self.press_screen(p),
            (_, Press::Up | Press::Down | Press::Left | Press::Right) => self.step(p),
            (_, Press::Enter | Press::Char(' ')) => self.dot(false),
            (page, Press::Char(c)) => self.command(page, c),
            _ => {}
        }
        true
    }

    fn command(&mut self, page: Page, c: char) {
        match (page, c) {
            (_, 'p') => {
                self.down = !self.down;
                if self.down {
                    self.dot(true);
                }
            }
            (_, 'w' | 'a' | 's' | 'd') => self.push(c),
            (_, 'f') => self.mirror(),
            (_, 'v') => self.upside_down(),
            (_, 'e') => self.change(|b| b.fill(0)),
            (_, 'u') => self.undo(),
            (Page::Sprites, 'y') => self.clip = Clip::Sprite(self.art.sprites[self.sprite].bits),
            (_, 'y') => self.clip = Clip::Letter(self.look(self.letter)),
            (_, 't') => match (self.clip, page) {
                (Clip::Sprite(s), Page::Sprites) => self.change(|b| b.copy_from_slice(&s)),
                (Clip::Letter(l), Page::Letters) => self.change(|b| b.copy_from_slice(&l)),
                // A letter fits in a corner of a sprite.
                (Clip::Letter(l), _) => self.change(|b| l.iter().enumerate().for_each(|(y, &r)| b[y * 3] = r)),
                _ => {}
            },
            (Page::Sprites, '1'..='8') => {
                self.sprite = c as usize - '1' as usize;
                self.down = false;
                self.x &= !(self.art.sprites[self.sprite].multi as usize);
            }
            (Page::Sprites, 'c') if !self.shapes_only => self.next_color(),
            (Page::Sprites, 'm') if !self.shapes_only => {
                self.keep();
                let s = &mut self.art.sprites[self.sprite];
                s.multi = !s.multi;
                self.x &= !1;
            }
            (Page::Sprites, 'n') => self.pen = self.pen % 3 + 1,
            (Page::Letters, ',' | '.') => {
                self.letter = (self.letter + if c == '.' { 1 } else { 127 }) & 0x7F;
                self.down = false;
            }
            (Page::Letters, 'g') => self.going = true,
            (Page::Letters, 'o') => {
                let rom = core::array::from_fn::<u8, 8, _>(|i| self.font.get(self.letter as usize * 8 + i).copied().unwrap_or(0));
                self.change(|b| b.copy_from_slice(&rom));
            }
            _ => {}
        }
    }

    fn press_screen(&mut self, p: Press) {
        let (width, places) = if self.table { (16, 256) } else { (40, CELLS) };
        let at = if self.table { self.sign as usize } else { self.cell };
        let to = match p {
            Press::Left => at + places - 1,
            Press::Right => at + 1,
            Press::Up => at + places - width,
            Press::Down => at + width,
            _ => at,
        } % places;
        if to != at {
            if self.table { self.sign = to as u8 } else { self.cell = to }
            return;
        }
        match (self.table, p) {
            (true, Press::Enter) => {
                self.table = false;
                self.sign(self.sign);
            }
            (false, Press::Enter) => self.table = true,
            (false, Press::F(2)) => self.ink = (self.ink + 1) & 15,
            (false, Press::F(3)) => self.sign(self.sign),
            (true, Press::F(2 | 3)) => {
                let s = &mut self.art.screen;
                let old = Was::Paper(s.paper, s.border);
                let c = if p == Press::F(2) { &mut s.paper } else { &mut s.border };
                *c = (*c + 1) & 15;
                self.remember(old);
            }
            (true, Press::Char('u')) => self.undo(),
            (true, Press::Char('e')) => {
                let used: Vec<usize> = (0..CELLS).filter(|&i| self.art.screen.signs[i] != 32).collect();
                used.iter().enumerate().for_each(|(k, &i)| self.put(i, 32, 1, k + 1));
            }
            (false, p) => {
                if let Some(c) = typed(p) {
                    self.sign(c);
                }
            }
            _ => {}
        }
    }

    // ---- words -------------------------------------------------------------------

    pub fn title(&self) -> String {
        let name = |c: u8| COLOURS[c as usize & 15];
        let s = &self.art.sprites[self.sprite];
        let pen = if self.down { ", drawing as it moves" } else { "" };
        match self.page {
            Page::Sprites if s.multi => {
                let c = [0, self.art.shared[0], s.color, self.art.shared[1]][self.pen as usize & 3];
                format!("Sprite {}, pen {}: {}{pen}", self.sprite + 1, self.pen, name(c))
            }
            Page::Sprites => format!("Sprite {}, {}{pen}", self.sprite + 1, name(s.color)),
            Page::Letters if self.going => "Press the key of a letter".into(),
            Page::Letters => format!("Letter {}{pen}", self.letter),
            Page::Screen if self.table => format!("Sign {}", self.sign),
            Page::Screen => format!("Row {}, column {}, {}", self.cell / 40, self.cell % 40, name(self.ink)),
        }
    }

    pub fn help(&self) -> String {
        let common = "Space sets or clears a dot, p draws as you move. w a s d push it, f mirrors, v turns it over, e empties, y copies, t puts \
                      the copy down, u undoes.";
        match self.page {
            Page::Sprites if self.shapes_only => {
                format!("1 to 8 pick a sprite. {common}\n\nThese are the program's own, as they are at this moment. It goes on with what you draw.")
            }
            Page::Sprites => {
                let n = self.sprite;
                let multi = if self.art.sprites[n].multi { "one color, n the next pen" } else { "three colors" };
                let (bit, x) = (1 << n, 53248 + 2 * n);
                format!(
                    "1 to 8 pick a sprite. {common} c changes the color, m: {multi}.\n\nIn your program: POKE 53269,{bit} shows it. POKE {x},X: POKE \
                     {},Y moves it. x writes a program that does.",
                    x + 1
                )
            }
            Page::Letters => {
                format!("g, then a key, goes to its letter, comma and period to the one before and after. {common} o: as it was.\n\nYour program has \
                         these letters when it runs.")
            }
            Page::Screen if self.table => {
                "Arrows pick a sign, Enter puts it on the screen. F2 changes the background, F3 the border, e empties the screen, u undoes.".into()
            }
            Page::Screen => {
                "Type on it. Enter: all the signs. F3: the last one from there again. F2: the next color.\n\nYour program begins with this screen. \
                 GOSUB 62000 shows it again, 10 GOTO 10 keeps READY off it."
                    .into()
            }
        }
    }

    pub fn hint(&self) -> &'static str {
        match self.page {
            _ if self.shapes_only => "Backspace: back to the program",
            Page::Screen if self.table => "Enter: put it there · Backspace: back",
            Page::Screen => "F1 sprites · F4 done",
            Page::Sprites => "F1 letters · Backspace done",
            Page::Letters => "F1 screen · Backspace done",
        }
    }

    // ---- the sheet -----------------------------------------------------------------

    pub fn draw(&self, sheet: &mut Sheet) {
        sheet.wipe();
        match self.page {
            Page::Sprites => self.draw_sprites(sheet),
            Page::Letters => self.draw_letters(sheet),
            Page::Screen if self.table => self.draw_table(sheet),
            Page::Screen => self.draw_screen(sheet),
        }
    }

    /// How many rows of the sheet this page needs.
    pub fn rows(&self) -> usize {
        match self.page {
            Page::Sprites => 21 * SPRITE_DOT + 5,
            Page::Letters => 8 * LETTER_DOT + 62,
            Page::Screen if self.table => 16 * 12 + 14,
            Page::Screen => 212,
        }
    }

    fn grid(&self, sheet: &mut Sheet, bits: &[u8], dot: usize) {
        let (wide, rows, by) = self.size();
        let w = wide * 8;
        sheet.frame(2, 2, w * dot + 2, rows * dot + 2, true);
        for y in 0..rows {
            for x in (0..w).step_by(by) {
                let v = bits[y * wide + x / 8] >> (8 - by - x % 8) & ((1 << by) - 1);
                let (left, top, across) = (3 + x * dot, 3 + y * dot, dot * by - 1);
                match if by == 1 { v * 2 } else { v } {
                    0 => {
                        // A dot in the corner, so that rows can be counted.
                        sheet.fill(left + across, top + dot - 1, 1, 1, true);
                    }
                    2 => sheet.fill(left, top, across, dot - 1, true),
                    n => {
                        for i in 0..(dot - 1) * across {
                            let (px, py) = (i % across, i / across);
                            if if n == 1 { (px + py) % 2 == 0 } else { py % 3 == 0 } {
                                sheet.dot(left + px, top + py);
                            }
                        }
                    }
                }
            }
        }
        // The cursor shows on light and on dark.
        let (x, y) = (3 + self.x * dot, 3 + self.y * dot);
        for (d, dark) in [(0, true), (1, false), (2, true)] {
            sheet.frame(x + d, y + d, dot * by - 1 - 2 * d, dot - 1 - 2 * d, dark);
        }
        if self.down {
            sheet.fill(x + 3, y + 3, dot * by - 7, dot - 7, true);
        }
    }

    fn draw_sprites(&self, sheet: &mut Sheet) {
        self.grid(sheet, &self.art.sprites[self.sprite].bits, SPRITE_DOT);
        for (i, s) in self.art.sprites.iter().enumerate() {
            let (x, y) = (300, 4 + i * 29);
            self.letters(sheet, 278, y + 7, &[b'1' + i as u8]);
            for d in 0..24 * 21 {
                let (px, py) = (d % 24, d / 24);
                let b = s.bits[py * 3 + px / 8];
                let on = match s.multi {
                    false => b << (px % 8) & 0x80 != 0,
                    true => match b >> (6 - px % 8 / 2 * 2) & 3 {
                        0 => false,
                        1 => (px + py) % 2 == 0,
                        2 => true,
                        _ => py % 2 == 0,
                    },
                };
                if on {
                    sheet.dot(x + px, y + py);
                }
            }
            if i == self.sprite {
                sheet.frame(x - 3, y - 3, 30, 27, true);
            }
        }
    }

    fn one(&self, sheet: &mut Sheet, x: usize, y: usize, look: [u8; 8], zoom: usize) {
        for d in 0..64 {
            if look[d / 8] << (d % 8) & 0x80 != 0 {
                sheet.fill(x + d % 8 * zoom, y + d / 8 * zoom, zoom, zoom, true);
            }
        }
    }

    /// Numbers of signs, in a row.
    fn letters(&self, sheet: &mut Sheet, x: usize, y: usize, signs: &[u8]) {
        for (i, &c) in signs.iter().enumerate() {
            let at = c as usize * 8;
            let rom = core::array::from_fn(|k| self.font.get(at + k).copied().unwrap_or(0));
            self.one(sheet, x + i * 8, y, rom, 1);
        }
    }

    fn draw_letters(&self, sheet: &mut Sheet) {
        let look = self.look(self.letter);
        self.grid(sheet, &look, LETTER_DOT);
        // As it was, twice as large, and many side by side.
        let rom = core::array::from_fn(|i| self.font.get(self.letter as usize * 8 + i).copied().unwrap_or(0));
        self.one(sheet, 200, 10, rom, 4);
        self.one(sheet, 260, 10, look, 4);
        self.letters(sheet, 202, 48, &[23, 1, 19]);
        self.letters(sheet, 268, 48, &[9, 19]);
        for i in 0..96 {
            self.one(sheet, 200 + i % 12 * 8, 74 + i / 12 * 8, look, 1);
        }
        let top = 8 * LETTER_DOT + 12;
        for c in 0..128u8 {
            let (x, y) = (8 + c as usize % 32 * 10, top + c as usize / 32 * 12);
            self.one(sheet, x + 1, y + 1, self.look(c), 1);
            if self.art.letter(c).is_some() {
                sheet.fill(x + 1, y + 10, 8, 1, true);
            }
            if c == self.letter {
                sheet.frame(x - 1, y - 1, 12, 12, true);
            }
        }
    }

    fn draw_table(&self, sheet: &mut Sheet) {
        for c in 0..=255u8 {
            let (x, y) = (70 + c as usize % 16 * 12, 6 + c as usize / 16 * 12);
            self.one(sheet, x + 2, y + 2, self.look(c), 1);
            if c == self.sign {
                sheet.frame(x, y, 12, 12, true);
                sheet.frame(x - 1, y - 1, 14, 14, true);
            }
        }
    }

    fn draw_screen(&self, sheet: &mut Sheet) {
        let s = &self.art.screen;
        let paper = LUMA[s.paper as usize & 15];
        // What is brighter than the paper is light. On the brightest paper everything is dark.
        let light_paper = paper > LUMA[12];
        sheet.fill(2, 0, 332, 212, LUMA[s.border as usize & 15] <= LUMA[12]);
        sheet.frame(2, 0, 332, 212, true);
        for i in 0..CELLS {
            let (x, y) = (8 + i % 40 * 8, 6 + i / 40 * 8);
            let ink = s.inks[i] & 15;
            let look = if ink == s.paper { [0; 8] } else { self.look(s.signs[i]) };
            for (r, b) in look.into_iter().enumerate() {
                for c in 0..8 {
                    let on = b << c & 0x80 != 0;
                    sheet.fill(x + c, y + r, 1, 1, on == light_paper);
                }
            }
        }
        let (x, y) = (7 + self.cell % 40 * 8, 5 + self.cell / 40 * 8);
        sheet.frame(x, y, 10, 10, true);
        sheet.frame(x - 1, y - 1, 12, 12, false);
        sheet.frame(x - 2, y - 2, 14, 14, true);
    }
}

/// The sign that a key types.
fn typed(p: Press) -> Option<u8> {
    let Press::Char(c) = p else { return None };
    match c {
        'a'..='z' => Some(c as u8 - 96),
        'A'..='Z' => Some(c as u8), // with shift: the signs on the front of the keys
        '@' | '[' | ']' => Some(c as u8 - 64),
        ' '..='?' => Some(c as u8),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Machine;

    fn easel() -> Easel { Easel::new(Art::default(), Machine::new().rom_font(), false) }

    fn type_in(e: &mut Easel, s: &str) {
        for c in s.chars() {
            let p = match c {
                '<' => Press::Left,
                '>' => Press::Right,
                '^' => Press::Up,
                '|' => Press::Down,
                '\n' => Press::Enter,
                '\u{8}' => Press::Back,
                '\u{1}'..='\u{4}' => Press::F(c as u8),
                c => Press::Char(c),
            };
            e.press(p);
        }
    }

    #[test]
    fn drawing_and_taking_it_back() {
        let mut e = easel();
        type_in(&mut e, "p>>>|p");
        assert_eq!(&e.art.sprites[0].bits[..6], &[0xF0, 0, 0, 0x10, 0, 0]);
        type_in(&mut e, "f");
        assert_eq!(&e.art.sprites[0].bits[..6], &[0, 0, 0x0F, 0, 0, 0x08]);
        type_in(&mut e, "d");
        assert_eq!(&e.art.sprites[0].bits[..3], &[0x80, 0, 0x07]);
        type_in(&mut e, "aws");
        assert_eq!(&e.art.sprites[0].bits[..6], &[0, 0, 0x0F, 0, 0, 0x08]);
        type_in(&mut e, "v");
        assert_eq!(&e.art.sprites[0].bits[57..], &[0, 0, 0x08, 0, 0, 0x0F]);
        type_in(&mut e, "y3t");
        assert_eq!(e.art.sprites[2].bits, e.art.sprites[0].bits);
        assert!(e.changed() && e.changed_shapes().eq([0, 2]));
        (0..40).for_each(|_| { e.press(Press::Char('u')); });
        assert!(!e.changed());
    }

    #[test]
    fn three_colours() {
        let mut e = easel();
        type_in(&mut e, "m > n ");
        // Pen 2, then a wide dot further on pen 2 again, then pen 3 in its place.
        assert_eq!(e.art.sprites[0].bits[0], 0b1011_0000);
        type_in(&mut e, "f");
        assert_eq!(e.art.sprites[0].bits[2], 0b0000_1110);
        type_in(&mut e, "c");
        assert_eq!((e.art.shared, e.art.sprites[0].color), ([11, 0], 1));
        type_in(&mut e, "nnc");
        assert_eq!((e.art.shared, e.art.sprites[0].color), ([11, 0], 2));
        assert!(e.title().contains("red"));
    }

    #[test]
    fn letters_and_the_screen() {
        let mut e = easel();
        type_in(&mut e, "\u{1}ga");
        assert_eq!(e.letter, 1);
        type_in(&mut e, "e ");
        assert_eq!(e.art.letters, [(1, [0x80, 0, 0, 0, 0, 0, 0, 0])]);
        type_in(&mut e, "o");
        assert!(e.art.letters.is_empty(), "as it was is no drawing");
        type_in(&mut e, "\u{1}hi\u{2}x\n>\n\u{3}");
        assert_eq!((e.page, &e.art.screen.signs[..6]), (Page::Screen, &[8, 9, 24, 82, 82, 32][..]));
        assert_eq!(&e.art.screen.inks[..5], &[1, 1, 2, 2, 2]);
        type_in(&mut e, "\u{8}");
        assert_eq!(e.art.screen.signs[4], 32);
        type_in(&mut e, "\ne");
        assert!(e.art.screen.is_empty());
        type_in(&mut e, "u");
        assert_eq!(&e.art.screen.signs[..5], &[8, 9, 24, 82, 32], "all of it is back at once");
        assert!(!e.press(Press::F(4)));
    }

    #[test]
    fn any_keys_at_all() {
        let mut e = easel();
        let mut sheet = Sheet::new();
        let mut x = 9u32;
        for i in 0..60_000 {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let n = (x >> 10) as usize;
            let p = match n % 12 {
                0 => Press::Up,
                1 => Press::Down,
                2 => Press::Left,
                3 => Press::Right,
                4 => Press::Enter,
                5 => Press::Back,
                6 if n % 7 == 0 => Press::F((n >> 9) as u8 % 5),
                _ => Press::Char((32 + (n >> 5) % 96) as u8 as char),
            };
            e.press(p);
            if i % 50 == 0 {
                e.draw(&mut sheet);
                assert!(!e.title().is_empty() && !e.help().is_empty() && e.was.len() <= UNDO);
            }
        }
        assert!(e.changed());
        let again = Art::from_lines(&e.art.lines());
        assert!(again.letters == e.art.letters && again.screen.signs == e.art.screen.signs);
    }
}
