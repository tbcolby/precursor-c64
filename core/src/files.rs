//! Files on the disk opened with the KERNAL's OPEN and read or written a byte
//! at a time, for programs that run without ROMs. LOAD and SAVE are in
//! [`crate::kernal`].

use crate::disk::{Disk, DiskError};

/// The status byte at $90: the last byte has been read, and reading past it.
const LAST: u8 = 0x40;
const PAST: u8 = 0x42;
/// No file is larger than the disk.
const MOST: usize = 170_000;
const MOST_OPEN: usize = 10;

/// KERNAL errors.
pub const TOO_MANY: u8 = 1;
pub const ALREADY_OPEN: u8 = 2;
pub const NOT_OPEN: u8 = 3;
pub const NO_DEVICE: u8 = 5;

enum Use {
    Read { data: Vec<u8>, at: usize },
    /// With the name it gets, and the kind of file.
    Write { name: Vec<u8>, kind: u8, data: Vec<u8> },
    /// OPEN n,3: the screen.
    Screen,
    /// Channel 15: what was sent, and the answer.
    Command { sent: Vec<u8>, at: usize },
}

struct Channel {
    number: u8,
    file: Use,
}

pub struct Files {
    open: Vec<Channel>,
    /// The channel that CHRIN reads and CHROUT writes, if not keyboard and screen.
    input: Option<u8>,
    output: Option<u8>,
    /// What the drive says about the last thing it did.
    status: &'static str,
}

const OK: &str = "00, OK,00,00\r";

impl Default for Files {
    fn default() -> Self { Files { open: Vec::new(), input: None, output: None, status: OK } }
}

fn says(e: &DiskError) -> &'static str {
    match e {
        DiskError::NotFound => "62, FILE NOT FOUND,00,00\r",
        DiskError::Exists => "63, FILE EXISTS,00,00\r",
        DiskError::Full => "72, DISK FULL,00,00\r",
        DiskError::ReadOnly => "26, WRITE PROTECT ON,00,00\r",
        DiskError::NoName => "33, SYNTAX ERROR,00,00\r",
        _ => "20, READ ERROR,00,00\r",
    }
}

impl Files {
    pub fn count(&self) -> u8 { self.open.len() as u8 }

    pub fn reading(&self) -> bool { self.input.is_some() }

    /// Does the output go to a file, and not the screen by the long way?
    pub fn writing(&self) -> bool {
        self.output.is_some_and(|n| !self.open.iter().any(|c| c.number == n && matches!(c.file, Use::Screen)))
    }

    pub fn open_screen(&mut self, number: u8) -> Result<(), u8> {
        if self.open.iter().any(|c| c.number == number) {
            return Err(ALREADY_OPEN);
        }
        if self.open.len() >= MOST_OPEN {
            return Err(TOO_MANY);
        }
        self.open.push(Channel { number, file: Use::Screen });
        Ok(())
    }

    fn channel(&mut self, n: Option<u8>) -> Option<&mut Channel> { self.open.iter_mut().find(|c| Some(c.number) == n) }

    /// OPEN number,8,secondary,"name". A file that isn't there is only noticed
    /// when it is read, as on a C64.
    pub fn open(&mut self, disk: &mut Disk, number: u8, secondary: u8, name: &[u8]) -> Result<(), u8> {
        if self.open.iter().any(|c| c.number == number) {
            return Err(ALREADY_OPEN);
        }
        if self.open.len() >= MOST_OPEN {
            return Err(TOO_MANY);
        }
        let file = if secondary & 15 == 15 {
            self.command(disk, name);
            Use::Command { sent: Vec::new(), at: 0 }
        } else {
            let mut parts = name.split(|&c| c == b',');
            let plain = parts.next().unwrap_or(name);
            let (mut kind, mut how) = (1, if secondary & 15 == 1 { b'W' } else { b'R' });
            for p in parts {
                match p.first() {
                    Some(b'P') => kind = 2,
                    Some(b'U') => kind = 3,
                    Some(&c @ (b'W' | b'R' | b'A')) => how = c,
                    _ => {}
                }
            }
            if how == b'R' {
                let data = disk.find_any(plain).unwrap_or_else(|e| {
                    self.status = says(&e);
                    Vec::new()
                });
                if !data.is_empty() {
                    self.status = OK;
                }
                Use::Read { data, at: 0 }
            } else if how == b'A' {
                let data = disk.find_any(plain).unwrap_or_default();
                Use::Write { name: [b"@:", plain].concat(), kind, data }
            } else {
                Use::Write { name: plain.to_vec(), kind, data: Vec::new() }
            }
        };
        self.open.push(Channel { number, file });
        Ok(())
    }

    /// CHKIN and CHKOUT.
    pub fn select(&mut self, number: u8, write: bool) -> Result<(), u8> {
        self.channel(Some(number)).ok_or(NOT_OPEN)?;
        *(if write { &mut self.output } else { &mut self.input }) = Some(number);
        Ok(())
    }

    /// CLRCHN: back to keyboard and screen.
    pub fn deselect(&mut self, disk: Option<&mut Disk>) {
        let was = self.output.take();
        self.input = None;
        if let Some(Channel { file: Use::Command { sent, at }, .. }) = self.channel(was) {
            let command = core::mem::take(sent);
            *at = 0;
            if let (Some(d), false) = (disk, command.is_empty()) {
                self.command(d, &command);
            }
        }
    }

    /// The next byte of the input channel, and the status that goes with it.
    pub fn read(&mut self) -> (u8, u8) {
        let status = self.status.as_bytes();
        let n = self.input;
        let next = |data: &[u8], at: &mut usize| {
            let Some(&b) = data.get(*at) else { return (13, PAST) };
            *at += 1;
            (b, if *at == data.len() { LAST } else { 0 })
        };
        let Some(c) = self.open.iter_mut().find(|c| Some(c.number) == n) else { return (13, PAST) };
        match &mut c.file {
            Use::Read { data, at } => next(data, at),
            Use::Command { at, .. } => {
                let r = next(status, at);
                if r.1 != 0 {
                    // Once read, it is forgotten.
                    (self.status, *at) = (OK, 0);
                }
                r
            }
            Use::Write { .. } | Use::Screen => (13, PAST),
        }
    }

    pub fn write(&mut self, b: u8) {
        match self.channel(self.output).map(|c| &mut c.file) {
            Some(Use::Write { data, .. }) if data.len() < MOST => data.push(b),
            Some(Use::Command { sent, .. }) if sent.len() < 64 => sent.push(b),
            _ => {}
        }
    }

    /// CLOSE. A file that was written is on the disk from here on.
    pub fn close(&mut self, disk: Option<&mut Disk>, number: u8) {
        for way in [&mut self.input, &mut self.output] {
            if *way == Some(number) {
                *way = None;
            }
        }
        let Some(i) = self.open.iter().position(|c| c.number == number) else { return };
        let (file, Some(disk)) = (self.open.remove(i).file, disk) else { return };
        match file {
            Use::Write { name, kind, mut data } => {
                if data.is_empty() {
                    data.push(13); // the drive does that too
                }
                self.status = disk.write_as(&name, kind, &data).map_or_else(|e| says(&e), |_| OK);
            }
            Use::Command { sent, .. } if !sent.is_empty() => self.command(disk, &sent),
            _ => {}
        }
    }

    /// CLALL.
    pub fn close_all(&mut self, mut disk: Option<&mut Disk>) {
        while let Some(c) = self.open.first() {
            let n = c.number;
            self.close(disk.as_deref_mut(), n);
        }
    }

    /// Only S (scratch) does something: the others tidy up a disk that is tidy.
    fn command(&mut self, disk: &mut Disk, text: &[u8]) {
        let text = text.strip_suffix(b"\r").unwrap_or(text);
        self.status = match (text.first(), text.iter().position(|&c| c == b':')) {
            (None | Some(b'I' | b'U' | b'V'), _) => OK,
            (Some(b'S'), Some(i)) => match disk.scratch(&text[i + 1..]) {
                Ok(_) => "01, FILES SCRATCHED,01,00\r",
                Err(e) => says(&e),
            },
            _ => "31, SYNTAX ERROR,00,00\r",
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(f: &mut Files) -> Vec<u8> {
        let mut v = Vec::new();
        while v.len() < 1000 {
            let (b, st) = f.read();
            if st == PAST {
                break;
            }
            v.push(b);
            if st != 0 {
                break;
            }
        }
        v
    }

    fn put(f: &mut Files, d: &mut Disk, name: &[u8], text: &[u8]) {
        f.open(d, 2, 2, name).unwrap();
        f.select(2, true).unwrap();
        text.iter().for_each(|&b| f.write(b));
        f.deselect(Some(d));
        f.close(Some(d), 2);
    }

    #[test]
    fn files_are_written_read_replaced_and_scratched() {
        let (mut d, mut f) = (Disk::blank(b"D"), Files::default());
        put(&mut f, &mut d, b"SCORES,S,W", b"12345");
        assert!(d.take_dirty());
        let e = &d.entries()[0];
        assert_eq!((e.label().as_str(), e.kind), ("SCORES", 1));
        f.open(&mut d, 3, 3, b"0:SCORES,S,R").unwrap();
        assert_eq!(f.open(&mut d, 3, 3, b"X"), Err(ALREADY_OPEN));
        f.select(3, false).unwrap();
        assert_eq!(all(&mut f), b"12345");
        assert_eq!(f.read(), (13, PAST));
        f.close(Some(&mut d), 3);
        assert!(!f.reading());
        put(&mut f, &mut d, b"SCORES,S,W", b"no");
        assert!(f.status.starts_with("63"));
        put(&mut f, &mut d, b"SCORES,S,A", b"67");
        assert_eq!(d.find_any(b"SCORES").unwrap(), b"1234567");
        put(&mut f, &mut d, b"@0:SCORES,S,W", b"new");
        assert_eq!(d.find_any(b"SCORES").unwrap(), b"new");
        // Scratch through channel 15, and read what the drive says.
        f.open(&mut d, 15, 15, b"").unwrap();
        f.select(15, true).unwrap();
        b"S0:SC*".iter().for_each(|&b| f.write(b));
        f.deselect(Some(&mut d));
        assert!(d.entries().is_empty());
        f.select(15, false).unwrap();
        assert!(all(&mut f).starts_with(b"01"));
        assert_eq!(all(&mut f), OK.as_bytes());
        // A missing file: opening is fine, reading isn't.
        f.open(&mut d, 4, 4, b"NONE").unwrap();
        f.select(4, false).unwrap();
        assert_eq!(f.read(), (13, PAST));
        assert_eq!(f.select(9, true), Err(NOT_OPEN));
        f.close_all(Some(&mut d));
        assert_eq!((f.count(), f.reading()), (0, false));
        for n in 0..10 {
            f.open(&mut d, n, 2, b"X").unwrap();
        }
        assert_eq!(f.open(&mut d, 11, 2, b"X"), Err(TOO_MANY));
    }

    #[test]
    fn random_use_does_no_harm() {
        let (mut d, mut f, mut n) = (Disk::blank(b"D"), Files::default(), 7u32);
        let mut rnd = move |m: u32| {
            n = n.wrapping_mul(1664525).wrapping_add(1013904223);
            (n >> 13) % m
        };
        for _ in 0..40_000 {
            let number = rnd(5) as u8;
            let names: [&[u8]; 9] = [b"A,S,W", b"@:A,P,W", b"B,S,A", b"A", b"*", b"", b"S:A", b"S0:*", b",,W"];
            match rnd(7) {
                0 => drop(f.open(&mut d, number, [2, 1, 15][rnd(3) as usize], names[rnd(9) as usize])),
                1 => f.close(Some(&mut d), number),
                2 => drop(f.select(number, rnd(2) == 0)),
                3 => f.deselect(Some(&mut d)),
                4 => drop(f.read()),
                _ => (0..rnd(300)).for_each(|b| f.write(b as u8)),
            }
        }
        f.close_all(Some(&mut d));
        for e in d.entries() {
            assert!(d.read(&e).is_ok());
        }
    }
}
