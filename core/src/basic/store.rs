//! Memory: program lines, variables, arrays and texts, laid out as documented.
//!
//! $2B the program, $2D variables of seven bytes, $2F arrays, $31 the end of
//! them; texts from $37 down to $33.

use super::float;
use super::value::Value;
use super::Trouble::*;
use super::{Done, STACK};
use crate::machine::Machine;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Number,
    Whole,
    Text,
}

/// Where a variable's value is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Number(usize),
    Whole(usize),
    Text(usize),
    /// TI$, which sets the clock.
    Clock,
}

impl Place {
    pub fn is_number(self) -> bool { matches!(self, Place::Number(_) | Place::Whole(_)) }

    pub fn address(self) -> usize {
        match self {
            Place::Number(a) | Place::Whole(a) | Place::Text(a) => a,
            Place::Clock => 0,
        }
    }
}

const LINE_MOST: usize = 255;

impl Machine {
    /// A variable's name: two letters count, and what comes after them says of
    /// what kind it is. The kind is in the top bits, as it is in memory.
    pub(super) fn name(&mut self) -> Done<([u8; 2], Kind)> {
        let first = self.take();
        if !first.is_ascii_uppercase() {
            return Err(Unreadable);
        }
        let mut second = 0;
        while matches!(self.look(), b'A'..=b'Z' | b'0'..=b'9') {
            let c = self.take();
            if second == 0 {
                second = c;
            }
        }
        Ok(if self.eat(b'$') {
            ([first, second | 0x80], Kind::Text)
        } else if self.eat(b'%') {
            ([first | 0x80, second | 0x80], Kind::Whole)
        } else {
            ([first, second], Kind::Number)
        })
    }

    /// Where the variables begin, the arrays, and where those end. A program can
    /// write anything there; what comes of it has to be in this order.
    fn areas(&self) -> (usize, usize, usize) {
        let vars = (self.word(0x2D) as usize).min(0xFF00);
        let arrays = (self.word(0x2F) as usize).clamp(vars, 0xFF00);
        (vars, arrays, (self.word(0x31) as usize).clamp(arrays, 0xFF00))
    }

    /// A simple variable that exists: where its value is.
    pub(super) fn known(&self, name: [u8; 2]) -> Option<usize> {
        let (from, to, _) = self.areas();
        (from..to).step_by(7).find(|&a| self.bus.ram[a..a + 2] == name).map(|a| a + 2)
    }

    /// The same, made if it isn't there.
    pub(super) fn variable(&mut self, name: [u8; 2]) -> Done<usize> {
        if let Some(a) = self.known(name) {
            return Ok(a);
        }
        self.room(7)?;
        let (_, at, end) = self.areas();
        self.bus.ram.copy_within(at..end, at + 7);
        self.bus.ram[at..at + 7].copy_from_slice(&[name[0], name[1], 0, 0, 0, 0, 0]);
        self.set_word(0x2F, at as u16 + 7);
        self.set_word(0x31, end as u16 + 7);
        self.owe(500);
        Ok(at + 2)
    }

    /// Make sure of so many bytes between the arrays and the texts.
    fn room(&mut self, n: usize) -> Done {
        for tidy in [true, false] {
            if self.areas().2 + n <= self.word(0x33) as usize {
                return Ok(());
            }
            if tidy {
                self.tidy();
            }
        }
        Err(Full)
    }

    /// The variable, or part of an array, that is named here.
    pub(super) fn place(&mut self) -> Done<Place> {
        let (name, kind) = self.name()?;
        let at = if self.look() == b'(' {
            let index = self.indices()?;
            self.element(name, kind, &index)?
        } else {
            match &name {
                b"TI" | b"ST" => return Err(Unreadable),
                [b'T', 0xC9] => return Ok(Place::Clock),
                _ => self.variable(name)?,
            }
        };
        Ok(match kind {
            Kind::Number => Place::Number(at),
            Kind::Whole => Place::Whole(at),
            Kind::Text => Place::Text(at),
        })
    }

    fn indices(&mut self) -> Done<Vec<usize>> {
        self.need(b'(')?;
        let mut v = Vec::new();
        loop {
            let n = float::int(self.number()?);
            if !(0.0..=32767.0).contains(&n) || v.len() == 40 {
                return Err(BadNumber);
            }
            v.push(n as usize);
            if !self.eat(b',') {
                break;
            }
        }
        self.need(b')')?;
        Ok(v)
    }

    fn array(&self, name: [u8; 2]) -> Option<usize> {
        let (_, mut a, end) = self.areas();
        while a < end {
            if self.bus.ram[a..a + 2] == name {
                return Some(a);
            }
            a += (self.word(a + 2) as usize).max(5);
        }
        None
    }

    /// An array of these sizes: name, length, how many sizes, the sizes with
    /// the last first and their high bytes first, then the elements.
    fn make_array(&mut self, name: [u8; 2], kind: Kind, sizes: &[usize]) -> Done<usize> {
        let each = match kind {
            Kind::Number => 5,
            Kind::Whole => 2,
            Kind::Text => 3,
        };
        let head = 5 + 2 * sizes.len();
        let len = sizes.iter().try_fold(each, |n: usize, &s| n.checked_mul(s)).and_then(|n| n.checked_add(head)).filter(|&n| n < 0xA000).ok_or(Full)?;
        self.room(len)?;
        let at = self.areas().2;
        self.bus.ram[at..at + len].fill(0);
        self.bus.ram[at..at + 2].copy_from_slice(&name);
        self.set_word(at + 2, len as u16);
        self.bus.ram[at + 4] = sizes.len() as u8;
        for (i, &s) in sizes.iter().rev().enumerate() {
            self.bus.ram[at + 5 + i * 2..at + 7 + i * 2].copy_from_slice(&(s as u16).to_be_bytes());
        }
        self.set_word(0x31, (at + len) as u16);
        self.owe(1000 + len as i32 * 6);
        Ok(at)
    }

    fn element(&mut self, name: [u8; 2], kind: Kind, index: &[usize]) -> Done<usize> {
        let at = match self.array(name) {
            Some(a) => a,
            None => self.make_array(name, kind, &vec![11; index.len()])?,
        };
        let n = self.bus.ram[at + 4] as usize;
        if n != index.len() {
            return Err(OutsideArray);
        }
        let each = if kind == Kind::Number { 5 } else if kind == Kind::Whole { 2 } else { 3 };
        let mut i = 0;
        for (d, &x) in index.iter().rev().enumerate() {
            let size = u16::from_be_bytes([self.bus.ram[at + 5 + d * 2], self.bus.ram[at + 6 + d * 2]]) as usize;
            if x >= size {
                return Err(OutsideArray);
            }
            i = (i * size + x).min(0xFFFF);
        }
        let a = at + 5 + 2 * n + i * each;
        if a < 0xFFF0 { Ok(a) } else { Err(Full) }
    }

    pub(super) fn dim(&mut self) -> Done {
        let (name, kind) = self.name()?;
        if self.look() != b'(' {
            return self.variable(name).map(|_| ()); // allowed, and does little
        }
        let sizes: Vec<usize> = self.indices()?.iter().map(|n| n + 1).collect();
        if self.array(name).is_some() {
            return Err(ArrayExists);
        }
        self.make_array(name, kind, &sizes).map(|_| ())
    }

    /// The variables and arrays there are, and what they hold, as text.
    pub fn basic_values(&self) -> Vec<(String, String)> {
        let sign = |c: u8| if c & 0x7F >= 32 { ((c & 0x7F) as char).to_string() } else { String::new() };
        let called = |a: usize| {
            let (x, y) = (self.bus.ram[a], self.bus.ram[a + 1]);
            let (kind, mark) = match (x & 0x80 != 0, y & 0x80 != 0) {
                (false, true) => (Kind::Text, "$"),
                (true, true) => (Kind::Whole, "%"),
                _ => (Kind::Number, ""),
            };
            (format!("{}{}{mark}", sign(x), sign(y)), kind)
        };
        let (vars, arrays, end) = self.areas();
        let mut out = Vec::new();
        for a in (vars..arrays).step_by(7).take_while(|a| a + 7 <= arrays).take(200) {
            let (name, kind) = called(a);
            let value = match self.at(a + 2, kind) {
                Value::Number(n) => float::text(n),
                Value::Text(t) => format!("\"{}\"", t.iter().take(40).map(|&c| if (32..96).contains(&c) { c as char } else { '.' }).collect::<String>()),
            };
            out.push((name, value));
        }
        let mut a = arrays;
        while a + 5 < end && out.len() < 300 {
            let (name, kind) = called(a);
            let n = (self.bus.ram[a + 4] as usize).min(8);
            let sizes: Vec<usize> = (0..n).rev().map(|d| u16::from_be_bytes([self.bus.ram[a + 5 + d * 2], self.bus.ram[a + 6 + d * 2]]) as usize).collect();
            let of = sizes.iter().fold(1usize, |n, &s| n.saturating_mul(s));
            let most: Vec<String> = sizes.iter().map(|s| s.saturating_sub(1).to_string()).collect();
            out.push((format!("{name}({})", most.join(",")), format!("{of} {}", if kind == Kind::Text { "TEXTS" } else { "NUMBERS" })));
            a += (self.word(a + 2) as usize).max(5);
        }
        out
    }

    pub(super) fn at(&self, a: usize, kind: Kind) -> Value {
        let r = &self.bus.ram;
        match kind {
            Kind::Number => Value::Number(float::unpack(r[a..a + 5].try_into().unwrap_or_default())),
            Kind::Whole => Value::Number(i16::from_be_bytes([r[a], r[a + 1]]) as f64),
            Kind::Text => {
                let (len, from) = (r[a] as usize, self.word(a + 1) as usize);
                Value::Text((0..len).map(|i| r[(from + i) & 0xFFFF]).collect())
            }
        }
    }

    pub(super) fn set(&mut self, place: Place, v: Value) -> Done {
        match (place, v) {
            (Place::Number(a), Value::Number(n)) => self.bus.ram[a..a + 5].copy_from_slice(&float::pack(n)),
            (Place::Whole(a), Value::Number(n)) => {
                let n = float::int(n);
                if !(-32768.0..=32767.0).contains(&n) {
                    return Err(BadNumber);
                }
                self.bus.ram[a..a + 2].copy_from_slice(&(n as i16).to_be_bytes());
            }
            (Place::Text(a), Value::Text(t)) => {
                // The old one isn't needed while there is tidying.
                self.bus.ram[a] = 0;
                let at = self.keep_text(&t)?;
                self.bus.ram[a] = t.len() as u8;
                self.set_word(a + 1, at);
                self.owe(300 + t.len() as i32 * 25);
            }
            (Place::Clock, Value::Text(t)) => {
                if t.len() != 6 || !t.iter().all(u8::is_ascii_digit) {
                    return Err(BadNumber);
                }
                let two = |i: usize| (t[i] - b'0') as u32 * 10 + (t[i + 1] - b'0') as u32;
                let j = ((two(0) * 60 + two(2)) * 60 + two(4)) * 60;
                self.bus.ram[0xA0..0xA3].copy_from_slice(&j.to_be_bytes()[1..]);
            }
            _ => return Err(Mixed),
        }
        Ok(())
    }

    /// Put a text below the others.
    pub(super) fn keep_text(&mut self, t: &[u8]) -> Done<u16> {
        self.room(t.len())?;
        let at = self.word(0x33) - t.len() as u16;
        self.set_word(0x33, at);
        self.bus.ram[at as usize..at as usize + t.len()].copy_from_slice(t);
        Ok(at)
    }

    /// Push the texts that are still in use together at the top of the memory.
    fn tidy(&mut self) {
        let mut all = Vec::new();
        let (vars, arrays, end) = self.areas();
        let is_text = |r: &[u8], a: usize| r[a] < 0x80 && r[a + 1] >= 0x80;
        let r = &self.bus.ram[..];
        all.extend((vars..arrays).step_by(7).filter(|&a| is_text(r, a)).map(|a| a + 2));
        let mut a = arrays;
        while a < end {
            let len = (self.word(a + 2) as usize).max(5);
            if is_text(r, a) {
                all.extend((a + 5 + 2 * r[a + 4] as usize..(a + len).min(end)).step_by(3));
            }
            a += len;
        }
        let top = self.word(0x37) as usize;
        let from = self.word(0x33) as usize;
        let mut all: Vec<(usize, usize)> =
            all.into_iter().map(|a| (self.word(a + 1) as usize, a)).filter(|&(p, a)| r[a] != 0 && (from..top).contains(&p)).collect();
        // From the highest down, so that nothing is written over before it has moved.
        all.sort_unstable_by(|a, b| b.cmp(a));
        let mut to = top.max(from);
        self.owe(all.len() as i32 * 1500);
        for (p, a) in all {
            let len = self.bus.ram[a] as usize;
            if p + len > top {
                continue;
            }
            to = to.saturating_sub(len).max(from);
            self.bus.ram.copy_within(p..p + len, to);
            self.set_word(a + 1, to as u16);
        }
        self.set_word(0x33, to as u16);
    }

    /// FRE: what is left, as a number that turns negative above 32767, as documented.
    pub(super) fn free(&mut self) -> Done<f64> {
        self.tidy();
        Ok((self.word(0x33).wrapping_sub(self.word(0x31)) as i16) as f64)
    }

    /// CLR.
    pub(super) fn clear(&mut self) {
        self.set_word(0x33, self.word(0x37));
        self.set_word(0x2F, self.word(0x2D));
        self.set_word(0x31, self.word(0x2D));
        self.set_word(0x41, self.word(0x2B).wrapping_sub(1));
        self.files.close_all(self.disk.as_mut());
        self.bus.ram[0x98] = 0;
        self.cpu.sp = STACK;
    }

    // ---- lines ---------------------------------------------------------------

    /// Where a line is, or the one after it if it isn't there.
    pub(super) fn find_line(&self, n: u16) -> (usize, bool) {
        let mut at = self.word(0x2B) as usize;
        loop {
            let next = self.word(at) as usize;
            if next >> 8 == 0 {
                return (at, false);
            }
            let have = self.word(at + 2);
            if have >= n {
                return (at, have == n);
            }
            if next <= at || next > 0xFFF0 {
                return (at, false);
            }
            at = next;
        }
    }

    /// Put a line in the program, in place of the one with that number. An
    /// empty one only takes it away.
    pub(super) fn store_line(&mut self, n: u16, code: &[u8]) -> Done {
        if code.len() + 5 > LINE_MOST {
            return Err(TextTooLong);
        }
        let (at, there) = self.find_line(n);
        let end = self.areas().0.max(at);
        let old = if there { (self.word(at) as usize).clamp(at, end) - at } else { 0 };
        let new = if code.is_empty() { 0 } else { code.len() + 5 };
        if end - old + new + 50 > self.word(0x37) as usize {
            return Err(Full);
        }
        self.bus.ram.copy_within(at + old..end, at + new);
        if new > 0 {
            self.bus.ram[at..at + 2].fill(1); // set right below
            self.set_word(at + 2, n);
            self.bus.ram[at + 4..at + 4 + code.len()].copy_from_slice(code);
            self.bus.ram[at + 4 + code.len()] = 0;
        }
        self.set_word(0x2D, (end - old + new) as u16);
        self.relink();
        self.clear();
        self.set_word(0x3D, 0);
        self.owe(1000 + (end - at) as i32 * 10);
        Ok(())
    }

    /// Work out again where each line's next one is.
    pub(super) fn relink(&mut self) {
        let mut at = self.word(0x2B) as usize;
        self.bus.ram[at - 1] = 0;
        while at < 0xFF00 && self.word(at) >> 8 != 0 {
            let Some(len) = self.bus.ram[at + 4..].iter().take(300).position(|&c| c == 0) else { return };
            self.set_word(at, (at + 5 + len) as u16);
            at += 5 + len;
        }
    }
}
