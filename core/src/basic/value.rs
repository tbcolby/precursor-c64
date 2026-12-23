//! Working out what an expression is worth.

use super::store::Kind;
use super::words::*;
use super::Trouble::*;
use super::{float, Done, DEEPEST};
use crate::machine::Machine;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Text(Vec<u8>),
}

impl Value {
    fn number(self) -> Done<f64> { if let Value::Number(n) = self { Ok(n) } else { Err(Mixed) } }

    fn text(self) -> Done<Vec<u8>> { if let Value::Text(t) = self { Ok(t) } else { Err(Mixed) } }
}

fn fit(x: f64) -> Done<Value> { float::fit(x).map(Value::Number).ok_or(TooLarge) }

/// Both ways round for AND and OR: whole numbers of 16 bits.
fn bits(x: f64) -> Done<i16> {
    let n = float::int(x);
    if (-32768.0..=32767.0).contains(&n) { Ok(n as i16) } else { Err(BadNumber) }
}

/// How tightly an operator binds, and how long it takes.
fn strength(op: u8) -> Option<(u8, i32)> {
    Some(match op {
        OR => (1, 400),
        AND => (2, 400),
        MORE | EQUAL | LESS => (4, 500),
        PLUS | MINUS => (5, 700),
        TIMES => (6, 1800),
        DIVIDE => (6, 3500),
        POWER => (8, 40_000),
        _ => return None,
    })
}

impl Machine {
    /// Any value.
    pub(super) fn value(&mut self) -> Done<Value> { self.above(0) }

    pub(super) fn number(&mut self) -> Done<f64> { self.value()?.number() }

    pub(super) fn text(&mut self) -> Done<Vec<u8>> { self.value()?.text() }

    /// 0 to 255.
    pub(super) fn small(&mut self) -> Done<u8> {
        let n = float::int(self.number()?);
        if (0.0..=255.0).contains(&n) { Ok(n as u8) } else { Err(BadNumber) }
    }

    /// 0 to 65535.
    pub(super) fn address(&mut self) -> Done<u16> {
        let n = float::int(self.number()?);
        if (0.0..=65535.0).contains(&n) { Ok(n as u16) } else { Err(BadNumber) }
    }

    /// As much as is held together by operators stronger than `least`.
    fn above(&mut self, least: u8) -> Done<Value> {
        self.basic.depth += 1;
        if self.basic.depth > DEEPEST {
            return Err(TooDeep);
        }
        let mut left = self.one()?;
        while let Some((s, cycles)) = strength(self.look()).filter(|s| s.0 > least) {
            let mut op = self.take();
            if matches!(op, MORE | EQUAL | LESS) {
                // Any mixture of the three, as a set.
                let bit = |c: u8| 1 << (c - MORE);
                let mut set = bit(op);
                while matches!(self.look(), MORE | EQUAL | LESS) {
                    let c = self.take();
                    if set & bit(c) != 0 {
                        return Err(Unreadable);
                    }
                    set |= bit(c);
                }
                op = set;
            }
            let right = self.above(s)?;
            self.owe(cycles);
            left = self.combine(op, left, right)?;
        }
        self.basic.depth -= 1;
        Ok(left)
    }

    fn combine(&mut self, op: u8, a: Value, b: Value) -> Done<Value> {
        use core::cmp::Ordering;
        if op < 8 {
            let order = match (&a, &b) {
                (Value::Number(a), Value::Number(b)) => a.partial_cmp(b).unwrap_or(Ordering::Equal),
                (Value::Text(a), Value::Text(b)) => a.cmp(b),
                _ => return Err(Mixed),
            };
            let yes = op & match order {
                Ordering::Greater => 1,
                Ordering::Equal => 2,
                Ordering::Less => 4,
            };
            return Ok(Value::Number(if yes != 0 { -1.0 } else { 0.0 }));
        }
        if let (PLUS, Value::Text(a)) = (op, &a) {
            let t = [&a[..], &b.text()?].concat();
            return if t.len() > 255 { Err(TextTooLong) } else { Ok(Value::Text(t)) };
        }
        let (a, b) = (a.number()?, b.number()?);
        fit(match op {
            PLUS => a + b,
            MINUS => a - b,
            TIMES => a * b,
            DIVIDE if b == 0.0 => return Err(DividedByZero),
            DIVIDE => a / b,
            POWER => match float::power(a, b) {
                Some(p) => p,
                None if a == 0.0 => return Err(DividedByZero),
                None if a < 0.0 && float::int(b) != b => return Err(BadNumber),
                None => return Err(TooLarge),
            },
            AND => (bits(a)? & bits(b)?) as f64,
            _ => (bits(a)? | bits(b)?) as f64,
        })
    }

    /// A number, a text, a variable, a function, or something in brackets.
    fn one(&mut self) -> Done<Value> {
        self.owe(150);
        let c = self.look();
        match c {
            b'0'..=b'9' | b'.' => {
                let p = self.basic.p;
                let (n, len) = float::read(|i| self.bus.ram[(p + i) & 0xFFFF]).ok_or(TooLarge)?;
                self.basic.p += len;
                self.owe(len as i32 * 250);
                Ok(Value::Number(n))
            }
            b'"' => {
                self.basic.p += 1;
                let mut t = Vec::new();
                while !matches!(self.byte(), 0 | b'"') {
                    t.push(self.byte());
                    self.basic.p += 1;
                }
                self.basic.p += (self.byte() != 0) as usize;
                Ok(Value::Text(t))
            }
            b'(' => {
                self.basic.p += 1;
                let v = self.value()?;
                self.need(b')')?;
                Ok(v)
            }
            b'A'..=b'Z' => self.variable_value(),
            PI => {
                self.basic.p += 1;
                fit(float::PI)
            }
            MINUS => {
                self.basic.p += 1;
                let n = self.above(7)?.number()?;
                Ok(Value::Number(if n == 0.0 { 0.0 } else { -n }))
            }
            PLUS => {
                self.basic.p += 1;
                self.above(7)
            }
            NOT => {
                self.basic.p += 1;
                let n = self.above(3)?.number()?;
                Ok(Value::Number(!bits(n)? as f64))
            }
            FN => {
                self.basic.p += 1;
                self.call_function()
            }
            SGN..=0xCA => {
                self.basic.p += 1;
                self.function(c)
            }
            _ => Err(Unreadable),
        }
    }

    fn call_function(&mut self) -> Done<Value> {
        let name = self.function_name()?;
        self.need(b'(')?;
        let x = self.number()?;
        self.need(b')')?;
        let at = self.known(name).ok_or(NoFunction)?;
        let (body, var) = (self.word(at) as usize, self.word(at + 2) as usize);
        if body < 0x300 || var < 0x300 {
            return Err(NoFunction);
        }
        let was: Vec<u8> = self.bus.ram[var..var + 5].to_vec();
        self.bus.ram[var..var + 5].copy_from_slice(&float::pack(x));
        let back = core::mem::replace(&mut self.basic.p, body);
        let r = self.value();
        self.basic.p = back;
        self.bus.ram[var..var + 5].copy_from_slice(&was);
        Ok(Value::Number(r?.number()?))
    }

    fn function(&mut self, f: u8) -> Done<Value> {
        let name = WORDS[f as usize - 0x80];
        self.need(b'(')?;
        if matches!(name, "LEFT$" | "RIGHT$" | "MID$") {
            let t = self.text()?;
            self.need(b',')?;
            let n = self.small()? as usize;
            let part = match name {
                "LEFT$" => t[..n.min(t.len())].to_vec(),
                "RIGHT$" => t[t.len().saturating_sub(n)..].to_vec(),
                _ => {
                    let len = if self.eat(b',') { self.small()? as usize } else { 255 };
                    let from = n.checked_sub(1).ok_or(BadNumber)?;
                    t.iter().skip(from).take(len).copied().collect()
                }
            };
            self.need(b')')?;
            self.owe(800);
            return Ok(Value::Text(part));
        }
        let v = self.value()?;
        self.need(b')')?;
        if matches!(name, "LEN" | "VAL" | "ASC") {
            let t = v.text()?;
            self.owe(600);
            return Ok(Value::Number(match name {
                "LEN" => t.len() as f64,
                "ASC" => *t.first().ok_or(BadNumber)? as f64,
                _ => {
                    // A sign, then as much as looks like a number.
                    let at = t.iter().position(|&c| c != b' ').unwrap_or(t.len());
                    let (sign, at) = match t.get(at) {
                        Some(b'-') => (-1.0, at + 1),
                        Some(b'+') => (1.0, at + 1),
                        _ => (1.0, at),
                    };
                    sign * float::read(|i| t.get(at + i).copied().unwrap_or(0)).ok_or(TooLarge)?.0
                }
            }));
        }
        if let ("FRE", Value::Text(_)) = (name, &v) {
            return self.free().map(Value::Number);
        }
        let x = v.number()?;
        let whole = |low: f64, high: f64| {
            let n = float::int(x);
            if (low..=high).contains(&n) { Ok(n) } else { Err(BadNumber) }
        };
        let (n, cycles) = match name {
            "SGN" => (if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }, 300),
            "INT" => (float::int(x), 700),
            "ABS" => (x.abs(), 200),
            "SQR" if x < 0.0 => return Err(BadNumber),
            "SQR" => (float::sqrt(x), 45_000),
            "LOG" if x <= 0.0 => return Err(BadNumber),
            "LOG" => (float::ln(x), 20_000),
            "EXP" => (float::exp(x).ok_or(TooLarge)?, 25_000),
            "SIN" => (float::sin(x), 22_000),
            "COS" => (float::cos(x), 23_000),
            "TAN" => {
                let c = float::cos(x);
                if c.abs() < 1e-16 {
                    return Err(DividedByZero);
                }
                (float::sin(x) / c, 48_000)
            }
            "ATN" => (float::atan(x), 40_000),
            "RND" => (self.random(x), 3000),
            "PEEK" => (self.peek_at(whole(0.0, 65535.0)? as u16) as f64, 800),
            "POS" => (self.column() as f64, 200),
            "FRE" => (self.free()?, 1000),
            "CHR$" => {
                self.owe(500);
                return Ok(Value::Text(vec![whole(0.0, 255.0)? as u8]));
            }
            "STR$" => {
                self.owe(3000);
                let t = float::text(x);
                return Ok(Value::Text(if x < 0.0 { t } else { format!(" {t}") }.into_bytes()));
            }
            "USR" => (self.call_usr(x)?, 500),
            _ => return Err(Unreadable),
        };
        self.owe(cycles);
        fit(n)
    }

    /// What the processor would read there, the chips included.
    pub(super) fn peek_at(&mut self, at: u16) -> u8 {
        use crate::cpu::MemAccess;
        self.bus.read(at, self.cpu.clock)
    }

    /// Our own dice: a 32-bit shift register in the seed's place. Less than 0
    /// begins a row that is always the same, 0 depends on the time.
    fn random(&mut self, x: f64) -> f64 {
        let mut s = u32::from_be_bytes(self.bus.ram[0x8C..0x90].try_into().unwrap_or_default());
        if x < 0.0 {
            let b = float::pack(x);
            s = b.iter().fold(0x9E37_79B9, |h: u32, &b| (h ^ b as u32).wrapping_mul(0x0100_0193).rotate_left(7));
        } else if x == 0.0 {
            let t = u32::from_be_bytes([0, self.bus.ram[0xA0], self.bus.ram[0xA1], self.bus.ram[0xA2]]);
            s ^= t.wrapping_mul(0x9E37_79B9) ^ (self.cpu.clock as u32).wrapping_mul(0x85EB_CA77);
        }
        s = if s == 0 { 0x2545_F491 } else { s };
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        self.bus.ram[0x8C..0x90].copy_from_slice(&s.to_be_bytes());
        s as f64 / 4_294_967_296.0
    }

    /// USR: the number goes to $61, a routine of the user's does something to it.
    fn call_usr(&mut self, x: f64) -> Done<f64> {
        let at = self.word(0x311);
        if at < 0x200 || self.bus.is_rom(at) {
            return Err(BadNumber);
        }
        self.set_fac(x);
        let (pc, p) = (self.cpu.pc, self.basic.p);
        let depth = self.basic.depth;
        self.set_word(0x7A, p as u16);
        for b in (SYS_USR - 1).to_be_bytes() {
            self.push(b);
        }
        self.cpu.pc = at;
        let mut left = 3_000_000i32;
        while self.cpu.pc != SYS_USR {
            let before = self.cpu.clock;
            self.step();
            left -= (self.cpu.clock - before).max(1);
            if self.cpu.halted || left < 0 {
                self.cpu.halted = false;
                return Err(CantGoOn);
            }
        }
        (self.cpu.pc, self.basic.p, self.basic.depth) = (pc, p, depth);
        self.basic.since = self.cpu.clock;
        Ok(self.fac())
    }

    /// The accumulator at $61: exponent, four bytes with the first bit set, sign.
    pub(crate) fn set_fac(&mut self, x: f64) {
        let b = float::pack(x);
        self.bus.ram[0x61] = b[0];
        self.bus.ram[0x62..0x66].copy_from_slice(&[b[1] | if x == 0.0 { 0 } else { 0x80 }, b[2], b[3], b[4]]);
        self.bus.ram[0x66] = if x < 0.0 { 0xFF } else { 0 };
    }

    pub(crate) fn fac(&self) -> f64 {
        let r = &self.bus.ram;
        float::unpack([r[0x61], r[0x62] & 0x7F | r[0x66] & 0x80, r[0x63], r[0x64], r[0x65]])
    }

    fn variable_value(&mut self) -> Done<Value> {
        let from = self.basic.p;
        let (name, kind) = self.name()?;
        if self.look() != b'(' {
            // Two that aren't variables.
            match (&name, kind) {
                (b"TI", Kind::Number) => {
                    let r = &self.bus.ram;
                    return Ok(Value::Number(u32::from_be_bytes([0, r[0xA0], r[0xA1], r[0xA2]]) as f64));
                }
                ([b'T', 0xC9], Kind::Text) => {
                    let r = &self.bus.ram;
                    let s = u32::from_be_bytes([0, r[0xA0], r[0xA1], r[0xA2]]) / 60;
                    return Ok(Value::Text(format!("{:02}{:02}{:02}", s / 3600 % 24, s / 60 % 60, s % 60).into_bytes()));
                }
                (b"ST", Kind::Number) => return Ok(Value::Number(self.bus.ram[0x90] as i8 as f64)),
                _ => {}
            }
            self.owe(300);
            return Ok(match self.known(name) {
                Some(at) => self.at(at, kind),
                None if kind == Kind::Text => Value::Text(Vec::new()),
                None => Value::Number(0.0),
            });
        }
        self.basic.p = from;
        let place = self.place()?;
        self.owe(900);
        Ok(self.at(place.address(), kind))
    }
}

/// Where a routine called with USR comes back to.
pub(crate) const SYS_USR: u16 = 0xE394;
