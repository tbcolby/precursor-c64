//! What somebody drew: sprites, letters and a screen. It is kept as lines of the
//! BASIC program in memory, so it runs, lists and is saved with it.
//!
//! Line 0 fetches the drawings, lines from 60000 on hold them: numbers in DATA,
//! and the screen as PRINT. Everything in between is the owner's.

use crate::basic::words::{crunch, DATA};
use crate::machine::Machine;
use crate::memory::CHARGEN_AT;

/// The first line of ours, apart from line 0.
pub const FIRST: u16 = 60000;
const DATA_FROM: u16 = 60100;
const SCREEN_FROM: u16 = 62000;
const ROWS_FROM: u16 = 62010;
/// Line numbers that a row of the screen may take.
const ROW_STEP: u16 = 70;
const LAST_CELL: u16 = 63990;
const START: &[u8] = b"POKE56,48:CLR:GOSUB60001";
/// Where the letters and the sprites go; BASIC keeps below that.
const FONT: usize = 12288;
const SHAPES: usize = 14336;
/// At 828: reads C numbers from where BASIC's DATA pointer is, so that BASIC reads on
/// behind them, and puts them where 251 and 252 point to. In BASIC it takes a
/// hundredth of a second and more for each.
const LOAD: [u8; 67] = [
    0xA0, 0x00, 0xB1, 0x41, 0xF0, 0x03, 0xA9, 0x01, 0x2C, 0xA9, 0x06, 0x18, 0x65, 0x41, 0x85, 0x41, 0x90, 0x02, 0xE6, 0x42, 0x84, 0xFE, 0xB1, 0x41,
    0x38, 0xE9, 0x30, 0x90, 0x17, 0xAA, 0xA5, 0xFE, 0x0A, 0x0A, 0x65, 0xFE, 0x0A, 0x85, 0xFE, 0x8A, 0x65, 0xFE, 0x85, 0xFE, 0xE6, 0x41, 0xD0, 0xE6,
    0xE6, 0x42, 0xD0, 0xE2, 0xA5, 0xFE, 0x91, 0xFB, 0xE6, 0xFB, 0xD0, 0x02, 0xE6, 0xFC, 0xC6, 0xFD, 0xD0, 0xC0, 0x60,
];
/// At 900: copies the font out of the ROM to 12288. At 933: the reversed signs are the
/// first ones turned over.
const FONTS: [u8; 71] = [
    0x78, 0xA9, 0x33, 0x85, 0x01, 0xA2, 0x00, 0xA0, 0x08, 0xBD, 0x00, 0xD0, 0x9D, 0x00, 0x30, 0xE8, 0xD0, 0xF7, 0xEE, 0x8F, 0x03, 0xEE, 0x92, 0x03,
    0x88, 0xD0, 0xEE, 0xA9, 0x37, 0x85, 0x01, 0x58, 0x60, 0xA2, 0x00, 0xBD, 0x00, 0x30, 0x49, 0xFF, 0x9D, 0x00, 0x34, 0xBD, 0x00, 0x31, 0x49, 0xFF,
    0x9D, 0x00, 0x35, 0xBD, 0x00, 0x32, 0x49, 0xFF, 0x9D, 0x00, 0x36, 0xBD, 0x00, 0x33, 0x49, 0xFF, 0x9D, 0x00, 0x37, 0xE8, 0xD0, 0xDD, 0x60,
];
const TURN: usize = 933;
/// So few bytes are read sooner by BASIC than that routine is.
const FEW: usize = 130;
/// The codes that change the colour of what is printed.
const INKS: [u8; 16] = [144, 5, 28, 159, 156, 30, 31, 158, 129, 149, 150, 151, 152, 153, 154, 155];

pub const CELLS: usize = 1000;
pub const SHAPE: usize = 63;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sprite {
    pub bits: [u8; SHAPE],
    pub color: u8,
    /// Three colours, dots twice as wide.
    pub multi: bool,
}

impl Default for Sprite {
    fn default() -> Self { Sprite { bits: [0; SHAPE], color: 1, multi: false } }
}

impl Sprite {
    pub fn is_empty(&self) -> bool { self.bits.iter().all(|&b| b == 0) }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Screen {
    /// Numbers of the signs, and their colours.
    pub signs: Vec<u8>,
    pub inks: Vec<u8>,
    pub paper: u8,
    pub border: u8,
}

impl Default for Screen {
    fn default() -> Self { Screen { signs: vec![32; CELLS], inks: vec![1; CELLS], paper: 0, border: 0 } }
}

impl Screen {
    pub fn is_empty(&self) -> bool { self.signs.iter().all(|&c| c == 32) }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Art {
    pub sprites: [Sprite; 8],
    /// The two colours that all sprites with three share.
    pub shared: [u8; 2],
    /// Letters that look different from the ROM's, by number.
    pub letters: Vec<(u8, [u8; 8])>,
    pub screen: Screen,
}

impl Default for Art {
    fn default() -> Self { Art { sprites: Default::default(), shared: [11, 15], letters: Vec::new(), screen: Screen::default() } }
}

/// Why the drawings can't be put into the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    /// Line 0 is somebody's.
    LineZero,
    /// The program is too long to have them beside it.
    Room,
    /// It isn't our BASIC.
    Basic,
}

impl No {
    pub fn text(self) -> &'static str {
        match self {
            No::LineZero => "Your drawings need line 0, and your program has one. Give yours another number, then draw again.",
            No::Room => "Your program is too long to have drawings beside it.",
            No::Basic => "Drawings go into programs of the BASIC that comes with this app.",
        }
    }
}

fn printed(sign: u8) -> u8 {
    match sign & 0x7F {
        c @ 0..=31 => c + 64,
        c @ 32..=63 => c,
        c @ 64..=95 => c + 128,
        c => c + 64,
    }
}

fn sign_of(printed: u8) -> Option<u8> {
    match printed {
        c @ 64..=95 => Some(c - 64),
        c @ 32..=63 => Some(c),
        c @ 192..=223 => Some(c - 128),
        c @ 160..=191 => Some(c - 64),
        _ => None,
    }
}

impl Art {
    pub fn is_empty(&self) -> bool { self.letters.is_empty() && self.screen.is_empty() && self.sprites.iter().all(Sprite::is_empty) }

    pub fn letter(&self, code: u8) -> Option<&[u8; 8]> { self.letters.iter().find(|l| l.0 == code).map(|l| &l.1) }

    /// A letter's new look. The same as the ROM's: it isn't a drawing any more.
    pub fn set_letter(&mut self, code: u8, look: [u8; 8], rom: &[u8]) {
        self.letters.retain(|l| l.0 != code);
        if rom.get(code as usize * 8..code as usize * 8 + 8) != Some(&look[..]) {
            let at = self.letters.partition_point(|l| l.0 < code);
            self.letters.insert(at, (code, look));
        }
    }

    /// The drawings as lines of a program: their numbers, and what is stored.
    pub fn lines(&self) -> Vec<(u16, Vec<u8>)> {
        let mut out: Vec<(u16, Vec<u8>)> = Vec::new();
        if self.is_empty() {
            return out;
        }
        let mut say = |n: u16, s: &str| out.push((n, crunch(s.as_bytes())));
        let blocks = self.blocks();
        say(0, core::str::from_utf8(START).unwrap_or_default());
        say(FIRST, "END");
        say(60001, "RESTORE");
        if !blocks.is_empty() {
            say(60002, "READA$:IFA$<>\"DRAWN\"THEN60002");
            // Each block is an address, how many, and the bytes. -1: call that address. 0: the end.
            say(60020, "READA,C:IFC<0THENSYSA:GOTO60020");
            let quick = !self.letters.is_empty() || blocks.iter().map(|b| b.1.len()).sum::<usize>() > FEW;
            if quick {
                say(60010, &format!("FORI=828TO{}:READA:POKEI,A:NEXT", 827 + LOAD.len()));
                say(60021, "IFCTHENB=INT(A/256):POKE252,B:POKE251,A-B*256:POKE253,C:SYS828:GOTO60020");
            } else {
                say(60021, "IFCTHENFORI=ATOA+C-1:READB:POKEI,B:NEXT:GOTO60020");
            }
            if !self.letters.is_empty() {
                say(60030, "POKE53272,PEEK(53272)AND240OR12");
            }
            say(60040, "RESTORE");
            say(DATA_FROM - 5, "DATADRAWN");
            let mut n = DATA_FROM;
            let mut data = |b: &[u8], head: &[i32]| {
                let all: Vec<String> = head.iter().copied().chain(b.iter().map(|&b| b as i32)).map(|v| v.to_string()).collect();
                for part in all.chunks(18) {
                    say(n, &format!("DATA{}", part.join(",")));
                    n += 5;
                }
            };
            if quick {
                data(&LOAD, &[]);
            }
            for (at, bytes) in &blocks {
                data(&[], &[*at as i32, if bytes.is_empty() { -1 } else { bytes.len() as i32 }]);
                data(bytes, &[]);
            }
            data(&[], &[0, 0]);
        }
        self.screen_lines(&mut out);
        out.push((63999, crunch(b"RETURN")));
        out.sort_by_key(|l| l.0);
        out
    }

    /// What goes where, apart from the screen. An empty one is a routine to call.
    fn blocks(&self) -> Vec<(usize, Vec<u8>)> {
        let mut out: Vec<(usize, Vec<u8>)> = Vec::new();
        if !self.letters.is_empty() {
            out.extend([(900, FONTS.to_vec()), (900, Vec::new())]);
            let mut last = None;
            for (code, look) in &self.letters {
                match out.last_mut() {
                    Some((_, b)) if last == code.checked_sub(1) && last.is_some() && b.len() < 248 => b.extend(look),
                    _ => out.push((FONT + *code as usize * 8, look.to_vec())),
                }
                last = Some(*code);
            }
            out.push((TURN, Vec::new()));
        }
        let Some(end) = self.sprites.iter().rposition(|s| !s.is_empty()).map(|i| i + 1) else { return out };
        for (i, s) in self.sprites.iter().enumerate().filter(|s| !s.1.is_empty()) {
            let at = SHAPES + i * 64;
            match out.last_mut() {
                // One byte between two of them is not used.
                Some((from, b)) if *from >= SHAPES && *from + b.len() + 1 == at && b.len() < 190 => {
                    b.push(0);
                    b.extend(s.bits);
                }
                _ => out.push((at, s.bits.to_vec())),
            }
        }
        let used = &self.sprites[..end];
        out.push((2040, (0..end as u8).map(|i| 224 + i).collect()));
        out.push((53276, vec![used.iter().enumerate().map(|(i, s)| (s.multi as u8) << i).sum()]));
        out.push((53285, self.shared.into_iter().chain(used.iter().map(|s| s.color)).collect()));
        out
    }

    fn screen_lines(&self, out: &mut Vec<(u16, Vec<u8>)>) {
        let s = &self.screen;
        if s.is_empty() {
            return;
        }
        let text = format!("POKE53280,{}:POKE53281,{}:PRINTCHR$(147);", s.border, s.paper);
        out.push((SCREEN_FROM, crunch(text.as_bytes())));
        let mut ink = None;
        let last = s.signs.iter().rposition(|&c| c != 32).unwrap_or(0) / 40;
        for (y, row) in s.signs.chunks(40).enumerate().take(last + 1) {
            let used = 40 - row.iter().rev().take_while(|&&c| c == 32).count();
            // The very last place can't be printed: the screen would move up.
            let used = if y == 24 { used.min(39) } else { used };
            let (mut turned, mut n, mut open) = (false, ROWS_FROM + y as u16 * ROW_STEP, false);
            let mut line = crunch(b"PRINT");
            for (x, &c) in row[..used].iter().enumerate() {
                if line.len() > 180 {
                    if core::mem::take(&mut open) {
                        line.push(b'"');
                    }
                    line.push(b';');
                    out.push((n, core::mem::replace(&mut line, crunch(b"PRINT"))));
                    n += 1;
                }
                let mut before = Vec::new();
                if (c & 0x80 != 0) != turned {
                    turned = !turned;
                    before.push(if turned { 18 } else { 146 });
                }
                let color = s.inks[y * 40 + x] & 15;
                if c != 32 && ink != Some(color) {
                    ink = Some(color);
                    before.push(INKS[color as usize]);
                }
                let quote = c & 0x7F == 34;
                if !quote {
                    before.push(printed(c));
                }
                if !before.is_empty() {
                    if !core::mem::replace(&mut open, true) {
                        line.push(b'"');
                    }
                    line.extend(before);
                }
                if quote {
                    if core::mem::take(&mut open) {
                        line.push(b'"');
                    }
                    // After a quotation mark colours would be printed as signs.
                    line.extend(crunch(b"CHR$(34);:POKE212,0"));
                    out.push((n, core::mem::replace(&mut line, crunch(b"PRINT"))));
                    n += 1;
                }
            }
            if turned {
                if !open {
                    line.push(b'"');
                }
                line.push(146);
                open = true;
            }
            if open {
                line.push(b'"');
            }
            if used == 40 || y == 24 {
                line.push(b';');
            }
            out.push((n, line));
        }
        let c = s.signs[CELLS - 1];
        if c != 32 {
            out.push((LAST_CELL, crunch(format!("POKE2023,{c}:POKE56295,{}", s.inks[CELLS - 1]).as_bytes())));
        }
        out.push((LAST_CELL + 1, crunch(b"PRINTCHR$(19);")));
    }

    /// The other way round. What can't be read is left out.
    pub fn from_lines(lines: &[(u16, Vec<u8>)]) -> Art {
        let mut art = Art::default();
        let has = |n: u16| lines.iter().any(|l| l.0 == n);
        let mut numbers = lines
            .iter()
            .filter(|l| (DATA_FROM..SCREEN_FROM).contains(&l.0) && l.1.first() == Some(&DATA))
            .flat_map(|l| l.1[1..].split(|&c| c == b','))
            .map(|t| core::str::from_utf8(t).ok().and_then(|t| t.trim().parse::<i32>().ok()).unwrap_or(0));
        let mut next = move || numbers.next();
        if has(60020) {
            if has(60010) {
                (0..LOAD.len()).for_each(|_| { next(); });
            }
            while let (Some(at), Some(n)) = (next(), next()) {
                if n == 0 {
                    break;
                }
                let bytes: Vec<u8> = (0..n).map_while(|_| next()).map(|b| b as u8).collect();
                art.put_block(at as u16 as usize, &bytes);
            }
        }
        // Before 0.8 each sprite and letter came on its own.
        if has(60003) {
            (0..33).for_each(|_| { next(); });
            while let Some(code @ 0..) = next() {
                let look = [0; 8].map(|_: u8| next().unwrap_or(0) as u8);
                art.set_letter(code as u8 & 0x7F, look, &[]);
            }
        }
        if has(60007) {
            while let Some(i @ 0..) = next() {
                let s = &mut art.sprites[i as usize & 7];
                s.color = next().unwrap_or(1) as u8 & 15;
                s.bits = [0; SHAPE].map(|_: u8| next().unwrap_or(0) as u8);
            }
            let multi = next().unwrap_or(0);
            art.sprites.iter_mut().enumerate().for_each(|(i, s)| s.multi = multi >> i & 1 != 0);
            art.shared = art.shared.map(|old| next().map_or(old, |c| c as u8 & 15));
        }
        art.read_screen(lines);
        art
    }

    fn put_block(&mut self, at: usize, bytes: &[u8]) {
        match at {
            FONT..SHAPES if at < FONT + 1024 => {
                for (i, b) in bytes.chunks_exact(8).enumerate() {
                    self.set_letter(((at - FONT) / 8 + i) as u8 & 0x7F, core::array::from_fn(|k| b[k]), &[]);
                }
            }
            SHAPES..=14847 => {
                for (s, b) in self.sprites.iter_mut().skip((at - SHAPES) / 64).zip(bytes.chunks(64)) {
                    s.bits.iter_mut().zip(b).for_each(|(s, b)| *s = *b);
                }
            }
            53276 => self.sprites.iter_mut().enumerate().for_each(|(i, s)| s.multi = bytes.first().is_some_and(|m| m >> i & 1 != 0)),
            53285 => {
                self.shared.iter_mut().zip(bytes).for_each(|(s, b)| *s = b & 15);
                self.sprites.iter_mut().zip(bytes.iter().skip(2)).for_each(|(s, b)| s.color = b & 15);
            }
            _ => {}
        }
    }

    fn read_screen(&mut self, lines: &[(u16, Vec<u8>)]) {
        let s = &mut self.screen;
        // The numbers in a line's text, one after the other.
        let digits = |l: &[u8]| -> Vec<u16> {
            l.split(|c| !c.is_ascii_digit()).filter_map(|t| core::str::from_utf8(t).ok()?.parse().ok()).collect()
        };
        let (mut ink, mut turned, mut at) = (1, false, 0);
        for (n, l) in lines {
            match *n {
                SCREEN_FROM => {
                    if let [_, border, _, paper, ..] = digits(l)[..] {
                        (s.border, s.paper) = (border as u8 & 15, paper as u8 & 15);
                    }
                }
                LAST_CELL => {
                    if let [_, sign, _, ink, ..] = digits(l)[..] {
                        (s.signs[CELLS - 1], s.inks[CELLS - 1]) = (sign as u8, ink as u8 & 15);
                    }
                }
                ROWS_FROM..LAST_CELL => {
                    let n = n - ROWS_FROM;
                    if n % ROW_STEP == 0 {
                        (at, turned) = ((n / ROW_STEP) as usize * 40, false);
                    }
                    let quote = crunch(b"CHR$(34)");
                    let (mut quoted, mut i) = (false, 0);
                    while i < l.len() {
                        let c = l[i];
                        let mut sign = None;
                        if c == b'"' {
                            quoted = !quoted;
                        } else if quoted {
                            match c {
                                18 | 146 => turned = c == 18,
                                _ => match INKS.iter().position(|&k| k == c) {
                                    Some(k) => ink = k as u8,
                                    None => sign = sign_of(c),
                                },
                            }
                        } else if l[i..].starts_with(&quote) {
                            sign = Some(34);
                            i += quote.len() - 1;
                        }
                        if let Some(c) = sign.filter(|_| at < CELLS) {
                            s.signs[at] = c | (turned as u8) << 7;
                            s.inks[at] = if s.signs[at] == 32 { 1 } else { ink };
                            at += 1;
                        }
                        i += 1;
                    }
                }
                _ => {}
            }
        }
    }
}

impl Machine {
    /// Can drawings go into the program? In our own BASIC, whether it runs or waits.
    pub fn takes_drawings(&self) -> bool {
        self.has_our_basic() && self.halt_reason().is_none() && (self.at_ready() || self.has_program())
    }

    fn stored(&self) -> Vec<(u16, Vec<u8>)> {
        let mut out = Vec::new();
        let mut at = self.word(0x2B) as usize;
        while at < 0xFF00 && out.len() < 4000 {
            let next = self.word(at) as usize;
            if next <= at + 4 || next > at + 300 {
                break;
            }
            out.push((self.word(at + 2), self.bus.ram[at + 4..next - 1].to_vec()));
            at = next;
        }
        out
    }

    /// What was drawn for the program in memory.
    pub fn drawings(&self) -> Art { Art::from_lines(&self.stored()) }

    /// Does the program have lines that aren't drawings?
    pub fn has_own_lines(&self) -> bool { self.stored().iter().any(|(n, l)| *n < FIRST && (*n > 0 || *l != crunch(START))) }

    /// The font in the ROM: 256 signs of eight bytes.
    pub fn rom_font(&self) -> &[u8] { &self.bus.ram[CHARGEN_AT..CHARGEN_AT + 2048] }

    /// Put drawings into the program in place of the ones that are there. One
    /// that runs is started again with them.
    pub fn put_drawings(&mut self, art: &Art) -> Result<(), No> {
        if !self.takes_drawings() {
            return Err(No::Basic);
        }
        let old = self.stored();
        let (start, lines) = (crunch(START), art.lines());
        if old.iter().any(|(n, l)| *n == 0 && *l != start) {
            return Err(No::LineZero);
        }
        let size = |l: &(u16, Vec<u8>)| l.1.len() + 5;
        let ours = |n: u16| n == 0 || n >= FIRST;
        let own: usize = old.iter().filter(|l| !ours(l.0)).map(size).sum();
        // With a little for variables.
        if 0x803 + own + lines.iter().map(size).sum::<usize>() + 256 > FONT {
            return Err(No::Room);
        }
        let ran = !self.at_ready();
        if ran {
            self.stop_basic();
        }
        for (n, _) in old.iter().filter(|l| ours(l.0)) {
            self.store_line(*n, &[]).map_err(|_| No::Room)?;
        }
        for (n, l) in &lines {
            self.store_line(*n, l).map_err(|_| No::Room)?;
        }
        if ran {
            self.command("RUN");
        }
        Ok(())
    }

    /// A program that moves the first sprite with the joystick, for somebody who
    /// has none yet. Only when there is nothing it could spoil.
    pub fn put_example(&mut self, art: &Art) -> bool {
        if !self.at_ready() || self.has_own_lines() {
            return false;
        }
        let Some(k) = art.sprites.iter().position(|s| !s.is_empty()) else { return false };
        let (x, y) = (53248 + 2 * k, 53249 + 2 * k);
        let text = format!(
            "10 X=160:Y=130:POKE 53269,{}\n20 J=PEEK(56320)\n30 IF (J AND 1)=0 AND Y>50 THEN Y=Y-4\n40 IF (J AND 2)=0 AND Y<229 THEN Y=Y+4\n\
             50 IF (J AND 4)=0 AND X>24 THEN X=X-4\n60 IF (J AND 8)=0 AND X<252 THEN X=X+4\n70 POKE {x},X:POKE {y},Y\n80 GOTO 20",
            1 << k
        );
        for l in text.lines() {
            let (n, body) = l.split_once(' ').unwrap_or(("", ""));
            if n.parse().is_ok_and(|n| self.store_line(n, &crunch(body.as_bytes())).is_err()) {
                return false;
            }
        }
        true
    }

    /// Where the shape of each sprite is, if it can be changed there.
    pub fn shapes(&self) -> [Option<usize>; 8] {
        let v = &self.bus.vic;
        let screen = v.bank + ((v.registers[0x18] >> 4) as usize) * 1024;
        core::array::from_fn(|i| {
            let block = self.bus.ram[screen + 0x3F8 + i] as usize * 64;
            let rom = v.bank & 0x4000 == 0 && (0x1000..0x2000).contains(&block);
            (!rom && v.bank + block >= 0x200).then_some(v.bank + block)
        })
    }

    /// The sprites of a program that isn't in our BASIC, as they are now.
    pub fn sprites_now(&self) -> Art {
        let r = &self.bus.vic.registers;
        let mut art = Art { shared: [r[0x25] & 15, r[0x26] & 15], ..Art::default() };
        for (i, at) in self.shapes().into_iter().enumerate() {
            let s = &mut art.sprites[i];
            (s.color, s.multi) = (r[0x27 + i] & 15, r[0x1C] >> i & 1 != 0);
            if let Some(at) = at {
                s.bits.copy_from_slice(&self.bus.ram[at..at + SHAPE]);
            }
        }
        art
    }

    /// Put a shape in the memory of the program that is running.
    pub fn put_shape(&mut self, at: usize, bits: &[u8; SHAPE]) { self.bus.ram[at..at + SHAPE].copy_from_slice(bits); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::basic::words::program;

    fn at_prompt() -> Machine {
        let mut m = Machine::new();
        m.boot();
        (0..20).for_each(|_| m.frame());
        assert!(m.at_ready());
        m
    }

    fn random(x: &mut u32) -> Art {
        let mut rnd = |n: u32| {
            *x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (*x >> 8) % n
        };
        let mut a = Art { shared: [rnd(16) as u8, rnd(16) as u8], ..Art::default() };
        for s in &mut a.sprites {
            if rnd(3) > 0 {
                s.bits = s.bits.map(|_| rnd(256) as u8);
                (s.color, s.multi) = (rnd(16) as u8, rnd(2) == 1);
            }
        }
        for _ in 0..rnd(12) {
            a.set_letter(rnd(128) as u8, [0; 8].map(|_: u8| rnd(256) as u8), &[]);
        }
        (a.screen.paper, a.screen.border) = (rnd(16) as u8, rnd(16) as u8);
        for i in 0..CELLS {
            if rnd(4) == 0 {
                a.screen.signs[i] = [rnd(256) as u8, 34, 162, 160][rnd(4) as usize];
                a.screen.inks[i] = if a.screen.signs[i] == 32 { 1 } else { rnd(16) as u8 };
            }
        }
        a
    }

    #[test]
    fn it_is_read_back_from_the_lines() {
        let mut x = 3;
        for _ in 0..200 {
            let a = random(&mut x);
            let lines = a.lines();
            assert!(lines.windows(2).all(|w| w[0].0 < w[1].0), "each number once");
            assert!(lines.iter().all(|l| l.1.len() < 245 && !l.1.contains(&0)));
            let mut b = Art::from_lines(&lines);
            for (s, t) in b.sprites.iter_mut().zip(&a.sprites) {
                if t.is_empty() {
                    *s = *t;
                }
            }
            if a.sprites.iter().all(Sprite::is_empty) {
                b.shared = a.shared;
            }
            assert!(a == b);
        }
        // Nonsense in our lines is no trouble.
        for n in 0..3000u32 {
            let mut lines = random(&mut x).lines();
            let k = n as usize % lines.len();
            let at = x as usize % lines[k].1.len();
            lines[k].1[at] = (x >> 9) as u8;
            lines.remove(x as usize / 7 % lines.len());
            Art::from_lines(&lines);
        }
    }

    // The program itself, run by the C64, has to bring every dot where it belongs.
    #[test]
    fn a_program_with_drawings_shows_them() {
        let mut x = 77;
        for round in 0..6 {
            let mut a = random(&mut x);
            if round == 1 {
                a.letters.clear();
            }
            if round == 2 {
                a.sprites = Default::default();
            }
            // So much of a screen as fits with everything else.
            for i in 0..CELLS {
                if i % 40 > 12 && i % 40 < 39 {
                    a.screen.signs[i] = 32;
                    a.screen.inks[i] = 1;
                }
            }
            let mut m = at_prompt();
            m.command("10 READ A:PRINT CHR$(19)A:END");
            m.command("20 DATA 7");
            m.put_drawings(&a).unwrap();
            assert!(m.has_own_lines());
            m.command("RUN");
            (0..2500).for_each(|_| { m.run_frame(false); });
            assert!(m.at_ready() && m.trouble().is_none(), "{:?}", m.trouble());
            let r = &m.bus.ram;
            // The owner's own READ began at the owner's own DATA.
            assert_eq!(r[0x401], 55, "round {round}");
            for (i, s) in a.sprites.iter().enumerate().filter(|s| !s.1.is_empty()) {
                assert_eq!(r[0x7F8 + i] as usize * 64, 14336 + i * 64);
                assert!(r[14336 + i * 64..][..63] == s.bits, "round {round} sprite {i}");
                assert_eq!(m.peek(0xD027 + i as u16) & 15, s.color);
                assert_eq!(m.peek(0xD01C) >> i & 1 != 0, s.multi);
            }
            for (c, look) in &a.letters {
                assert!(r[FONT + *c as usize * 8..][..8] == *look);
                assert!(r[FONT + 1024 + *c as usize * 8..][..8] == look.map(|b| !b));
            }
            if !a.letters.is_empty() {
                assert_eq!(m.peek(0xD018) & 0x0E, 12);
                let c = (0..128).find(|&c| a.letter(c).is_none()).unwrap() as usize * 8;
                assert!(r[FONT + c..][..8] == m.rom_font()[c..][..8]);
            }
            // READY and the 7 are in the first lines.
            for i in 200..CELLS {
                assert_eq!(r[0x400 + i], a.screen.signs[i], "round {round} place {i}");
                if a.screen.signs[i] != 32 {
                    assert_eq!(m.bus.vic.color_ram[i] & 15, a.screen.inks[i], "round {round} place {i}");
                }
            }
            assert_eq!((m.peek(0xD020) & 15, m.peek(0xD021) & 15), (a.screen.border, a.screen.paper));
        }
    }

    #[test]
    fn the_owners_lines_stay() {
        let mut m = at_prompt();
        m.command("10 PRINT \"MINE\"");
        let bare = m.stored();
        let mut a = Art::default();
        a.sprites[2].bits[5] = 9;
        m.put_drawings(&a).unwrap();
        assert!(m.drawings() == a && m.stored().contains(&bare[0]));
        assert!(!m.put_example(&a), "there is a program already");
        a.sprites[2].bits[5] = 7;
        m.put_drawings(&a).unwrap();
        assert!(m.drawings() == a);
        m.put_drawings(&Art::default()).unwrap();
        assert!(m.stored() == bare);
        m.command("0 REM MINE TOO");
        let before = m.stored();
        assert_eq!(m.put_drawings(&a), Err(No::LineZero));
        assert!(m.stored() == before);
        let mut big = at_prompt();
        for n in 1..140 {
            big.command(&format!("{n} REM {}", "X".repeat(70)));
        }
        let before = big.stored();
        assert_eq!(big.put_drawings(&a), Err(No::Room));
        assert!(big.stored() == before);
    }

    #[test]
    fn the_example_flies_and_a_running_program_starts_again() {
        let mut m = at_prompt();
        let mut a = Art::default();
        a.sprites[0].bits = [0xFF; 63];
        m.put_drawings(&a).unwrap();
        assert!(!m.has_own_lines() && m.put_example(&a));
        m.port = Some(1);
        m.command("RUN");
        (0..120).for_each(|_| m.frame());
        assert_eq!((m.peek(0xD015), m.peek(0xD000), m.trouble()), (1, 160, None));
        let before = m.framebuffer().to_vec();
        m.push_stick(8);
        (0..60).for_each(|_| m.frame());
        assert!(m.peek(0xD000) > 160 && m.framebuffer() != before.as_slice());
        // Drawn on while it runs.
        a.sprites[0].bits = [0x81; 63];
        m.put_drawings(&a).unwrap();
        (0..120).for_each(|_| m.frame());
        assert!(!m.at_ready() && m.bus.ram[14336] == 0x81);
    }

    #[test]
    fn a_saved_program_takes_its_drawings_along() {
        let mut m = at_prompt();
        let mut a = Art::default();
        a.sprites[0].bits[0] = 1;
        a.set_letter(1, [1; 8], m.rom_font().to_vec().as_slice());
        m.put_drawings(&a).unwrap();
        let end = m.word(0x2D) as usize;
        let file = [&[1, 8], &m.bus.ram[0x801..end]].concat();
        let mut n = Machine::new();
        n.launch_prg(&file).ok().unwrap();
        (0..200).for_each(|_| n.frame());
        assert!(n.drawings() == a && n.bus.ram[FONT + 8] == 1);
        // Listed, its lines are what somebody could type.
        for (no, l) in m.stored() {
            let text: Vec<u8> = crate::basic::words::spell(&l);
            assert!(crunch(&text) == l, "{no}");
        }
        assert!(program("10 END").len() > 5);
    }

    #[test]
    fn the_sprites_of_a_running_game() {
        let b = &crate::programs::BUILTINS[crate::programs::find("rooftops").unwrap()];
        let mut m = Machine::new();
        m.launch_prg(&b.file()).ok().unwrap();
        m.port = b.port;
        (0..100).for_each(|_| m.frame());
        assert!(!m.takes_drawings() && m.put_drawings(&Art::default()) == Err(No::Basic));
        let art = m.sprites_now();
        let k = art.sprites.iter().position(|s| !s.is_empty()).unwrap();
        let before = m.framebuffer().to_vec();
        m.put_shape(m.shapes()[k].unwrap(), &[0xFF; 63]);
        m.run_frame(true);
        assert!(m.framebuffer() != before.as_slice());
        assert!(m.sprites_now().sprites.iter().any(|s| s.bits == [0xFF; 63]));
    }
}
