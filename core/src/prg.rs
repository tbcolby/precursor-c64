//! .PRG parsing, telling file types apart, and the TCP import wire format.
//!
//! Import protocol (unchanged from earlier versions): one line with a name,
//! `\n`, then the raw bytes. Names are validated; ROM images are accepted
//! under the reserved names `rom:basic`, `rom:kernal` and `rom:chargen` and
//! must have the exact size.

use crate::disk::{Disk, DiskError, MAX_IMAGE};
use crate::memory::{BASIC_LEN, CHARGEN_LEN, KERNAL_LEN};

/// Largest PRG accepted (the whole address space).
pub const MAX_PRG: usize = 65536 + 2;
/// Longest name line accepted.
pub const MAX_NAME: usize = 32;
/// Largest total import payload (name line + data): a disk image.
pub const MAX_IMPORT: usize = MAX_IMAGE + MAX_NAME + 2;
/// Lowest load address accepted: below this are the zero page and the stack.
pub const MIN_LOAD: u16 = 0x0200;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum FileKind {
    Prg,
    /// A .d64 or .t64: something with a directory.
    Disk,
}

/// What a file is, by what's in it. A .p00 is a .prg with a header.
pub fn file_kind(file: &[u8]) -> FileKind {
    let tape = file.len() >= 96 && file.starts_with(b"C64") && matches!(file[3], b' ' | b'S' | b'-');
    if tape || file.len() > MAX_PRG { FileKind::Disk } else { FileKind::Prg }
}

/// The program in a .prg or .p00 file.
fn without_header(file: &[u8]) -> &[u8] {
    if file.starts_with(b"C64File\0") { file.get(26..).unwrap_or(&[]) } else { file }
}

#[derive(Debug, PartialEq, Eq)]
pub enum PrgError {
    TooShort,
    TooLarge,
    /// Load address is in the zero page or stack.
    BadLoadAddress(u16),
}

impl PrgError {
    /// What to tell the person who picked the file.
    pub fn text(&self) -> String {
        match self {
            PrgError::TooShort => "The file is empty or cut short. A .prg has two bytes for the address, then the program.".into(),
            PrgError::TooLarge => "The program doesn't fit: it would run past the end of the C64's memory.".into(),
            PrgError::BadLoadAddress(a) => format!(
                "This doesn't look like a .prg file: it asks to be loaded at ${a:04X}, where the C64 keeps its own workings."
            ),
        }
    }
}

/// A parsed .PRG: load address and payload.
#[derive(Debug, PartialEq, Eq)]
pub struct Prg<'a> {
    pub load: u16,
    pub data: &'a [u8],
}

impl<'a> Prg<'a> {
    pub fn parse(file: &'a [u8]) -> Result<Prg<'a>, PrgError> {
        let file = without_header(file);
        if file.len() < 3 {
            return Err(PrgError::TooShort);
        }
        let load = u16::from_le_bytes([file[0], file[1]]);
        let data = &file[2..];
        if load < MIN_LOAD {
            return Err(PrgError::BadLoadAddress(load));
        }
        // The program must fit below $10000 (no silent wrap or truncation).
        if load as usize + data.len() > 0x1_0000 {
            return Err(PrgError::TooLarge);
        }
        Ok(Prg { load, data })
    }

    /// First address after the program.
    pub fn end(&self) -> u32 { self.load as u32 + self.data.len() as u32 }

    /// The target of a BASIC `SYS nnnn` stub at $0801, if the program starts with one.
    /// Layout: next-line pointer, line number, token $9E (SYS), spaces, decimal digits.
    pub fn sys_target(&self) -> Option<u16> {
        if self.load != 0x0801 || self.data.len() < 6 {
            return None;
        }
        let d = self.data;
        if u16::from_le_bytes([d[0], d[1]]) == 0 || d[4] != 0x9E {
            return None;
        }
        let mut i = 5;
        while d.get(i) == Some(&b' ') {
            i += 1;
        }
        let mut value: u32 = 0;
        let mut digits = 0;
        while let Some(&b) = d.get(i) {
            if !b.is_ascii_digit() {
                break;
            }
            value = value * 10 + (b - b'0') as u32;
            digits += 1;
            if digits > 5 || value > 0xFFFF {
                return None;
            }
            i += 1;
        }
        (digits > 0).then_some(value as u16)
    }

    /// A BASIC program that only sets a few bytes and then starts machine code:
    /// nothing but `POKE n,n` and `REM` before a `SYS n`. The bytes to set, and
    /// where to start.
    pub fn loader(&self) -> Option<(Vec<(u16, u8)>, u16)> {
        const MOST_LINES: usize = 64;
        if self.load != 0x0801 {
            return None;
        }
        let (mut pokes, mut at) = (Vec::new(), 0);
        for _ in 0..MOST_LINES {
            // Where the next line is, its number, then tokens up to a zero.
            let line = self.data.get(at + 4..)?;
            let next = u16::from_le_bytes([self.data[at], self.data[at + 1]]);
            let end = line.iter().take(256).position(|&c| c == 0)?;
            for s in line[..end].split(|&c| c == b':') {
                let s = s.trim_ascii();
                let Some((&token, rest)) = s.split_first() else { continue };
                match token {
                    0x8F => break, // REM
                    0x97 => {
                        let comma = rest.iter().position(|&c| c == b',')?;
                        pokes.push((number(&rest[..comma])?, number(&rest[comma + 1..])?.try_into().ok()?));
                    }
                    0x9E => return Some((pokes, number(rest)?)),
                    _ => return None,
                }
            }
            at = (next as usize).checked_sub(0x0801).filter(|&n| n > at)?;
        }
        None
    }
}

/// Digits of BASIC, spaces ignored.
fn number(s: &[u8]) -> Option<u16> {
    let digits: Vec<u8> = s.iter().copied().filter(|&c| c != b' ').collect();
    // `parse` would take a sign.
    if !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    core::str::from_utf8(&digits).ok()?.parse().ok()
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum RomKind {
    Basic,
    Kernal,
    Chargen,
}

impl RomKind {
    pub fn expected_len(self) -> usize {
        match self {
            RomKind::Basic => BASIC_LEN,
            RomKind::Kernal => KERNAL_LEN,
            RomKind::Chargen => CHARGEN_LEN,
        }
    }

    /// PDDB key name in `c64.roms`.
    pub fn key(self) -> &'static str {
        match self {
            RomKind::Basic => "basic",
            RomKind::Kernal => "kernal",
            RomKind::Chargen => "chargen",
        }
    }
}

/// A validated import.
#[derive(Debug, PartialEq, Eq)]
pub enum Import {
    Game { name: String, file: Vec<u8> },
    Rom { kind: RomKind, data: Vec<u8> },
}

#[derive(Debug, PartialEq, Eq)]
pub enum ImportError {
    Empty,
    TooLarge,
    NoName,
    BadName,
    BadPrg(PrgError),
    BadDisk(DiskError),
    BadRomSize { kind: RomKind, got: usize },
}

impl ImportError {
    /// What to tell the person who sent the file.
    pub fn text(&self) -> String {
        match self {
            ImportError::Empty => "Nothing arrived.".into(),
            ImportError::TooLarge => "The file is bigger than any .prg, .t64 or .d64 this app can use.".into(),
            ImportError::NoName => {
                "The name is missing. Send one line with a name first, then the file, as on the import screen.".into()
            }
            ImportError::BadName => {
                "That name can't be used. Use up to 32 letters, digits, spaces, dots, dashes or underscores, starting \
                 with a letter or digit."
                    .into()
            }
            ImportError::BadPrg(e) => e.text(),
            ImportError::BadDisk(e) => e.text(),
            ImportError::BadRomSize { kind, got } => {
                format!("A {} ROM is exactly {} bytes. This file has {got}.", kind.key().to_uppercase(), kind.expected_len())
            }
        }
    }
}

/// A game name: 1-32 characters from `[A-Za-z0-9 ._-]`, not starting with
/// `_` or a space, no trailing space. A trailing `\r` (CRLF senders) is trimmed first.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with(['_', ' ', '.'])
        && !name.ends_with(' ')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-'))
}

/// Parse the raw bytes received on the import socket.
pub fn parse_import(buf: &[u8]) -> Result<Import, ImportError> {
    if buf.is_empty() {
        return Err(ImportError::Empty);
    }
    if buf.len() > MAX_IMPORT {
        return Err(ImportError::TooLarge);
    }
    let nl = buf.iter().take(MAX_NAME + 2).position(|&b| b == b'\n').ok_or(ImportError::NoName)?;
    let name = core::str::from_utf8(&buf[..nl]).map_err(|_| ImportError::BadName)?;
    let name = name.strip_suffix('\r').unwrap_or(name);
    let data = &buf[nl + 1..];

    let rom = match name {
        "rom:basic" => Some(RomKind::Basic),
        "rom:kernal" => Some(RomKind::Kernal),
        "rom:chargen" => Some(RomKind::Chargen),
        _ => None,
    };
    if let Some(kind) = rom {
        if data.len() != kind.expected_len() {
            return Err(ImportError::BadRomSize { kind, got: data.len() });
        }
        return Ok(Import::Rom { kind, data: data.to_vec() });
    }
    if !valid_name(name) {
        return Err(ImportError::BadName);
    }
    match file_kind(data) {
        FileKind::Prg => {
            Prg::parse(data).map_err(ImportError::BadPrg)?;
        }
        FileKind::Disk => {
            Disk::open(data.to_vec()).map_err(ImportError::BadDisk)?;
        }
    }
    Ok(Import::Game { name: name.to_string(), file: data.to_vec() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn basic_sys(addr: &str) -> Vec<u8> {
        // 10 SYS addr
        let mut v = vec![0x01, 0x08, 0x0B, 0x08, 0x0A, 0x00, 0x9E];
        v.extend_from_slice(addr.as_bytes());
        v.extend_from_slice(&[0, 0, 0]);
        v
    }

    #[test]
    fn small_basic_loaders_are_understood() {
        fn basic(lines: &[&[u8]]) -> Vec<u8> {
            let mut v = vec![1, 8];
            for (i, l) in lines.iter().enumerate() {
                let next = 0x0801 + v.len() - 2 + 4 + l.len() + 1;
                v.extend_from_slice(&(next as u16).to_le_bytes());
                v.extend_from_slice(&[i as u8, 0]);
                v.extend_from_slice(l);
                v.push(0);
            }
            v.extend_from_slice(&[0, 0]);
            v
        }
        let read = |lines: &[&[u8]]| Prg::parse(&basic(lines)).unwrap().loader();
        assert_eq!(read(&[b"\x97 2075,8", b"\x9E 2076"]), Some((vec![(2075, 8)], 2076)));
        assert_eq!(read(&[b"\x8F HI:\x99", b"\x9753280,0: \x97 53281 , 0:\x9E 20 61"]), Some((vec![(53280, 0), (53281, 0)], 2061)));
        for no in [&b"\x99\"HI\""[..], b"\x97 1,300", b"\x97 1", b"\x9E A", b"\x9E", b"\x9E 70000", b"\x9E+5", b""] {
            assert_eq!(read(&[no]), None, "{no:?}");
        }
        // Lines that point at themselves, or cut short.
        let mut b = basic(&[b"\x97 1,1", b"\x9E 2061"]);
        for n in 0..b.len() {
            if let Ok(p) = Prg::parse(&b[..n]) {
                p.loader();
            }
        }
        (b[2], b[3]) = (1, 8);
        assert_eq!(Prg::parse(&b).unwrap().loader(), None);
    }

    #[test]
    fn parses_load_address_and_payload() {
        let p = Prg::parse(&[0x00, 0xC0, 1, 2, 3]).unwrap();
        assert_eq!((p.load, p.data), (0xC000, &[1u8, 2, 3][..]));
        assert_eq!(p.end(), 0xC003);
    }

    #[test]
    fn rejects_bad_prgs() {
        assert_eq!(Prg::parse(&[1, 2]), Err(PrgError::TooShort));
        assert_eq!(Prg::parse(&[0x00, 0x00, 1]), Err(PrgError::BadLoadAddress(0)));
        assert_eq!(Prg::parse(&[0xFF, 0x01, 1]), Err(PrgError::BadLoadAddress(0x01FF)));
        // Regression for C-18: a program reaching past $FFFF is refused, not wrapped.
        assert_eq!(Prg::parse(&[0xFF, 0xFF, 1, 2]), Err(PrgError::TooLarge));
        assert!(Prg::parse(&[0xFF, 0xFF, 1]).is_ok(), "exactly fits");
    }

    #[test]
    fn finds_sys_target() {
        let f = basic_sys("2061");
        assert_eq!(Prg::parse(&f).unwrap().sys_target(), Some(2061));
        let f = basic_sys(" 49152");
        assert_eq!(Prg::parse(&f).unwrap().sys_target(), Some(49152));
        assert_eq!(Prg::parse(&basic_sys("99999")).unwrap().sys_target(), None, "out of range");
        assert_eq!(Prg::parse(&basic_sys("")).unwrap().sys_target(), None);
        // Not at $0801: no stub.
        let mut f = basic_sys("2061");
        f[0] = 0x00;
        f[1] = 0x20;
        assert_eq!(Prg::parse(&f).unwrap().sys_target(), None);
        // A line that isn't SYS (e.g. PRINT = $99).
        let mut f = basic_sys("2061");
        f[6] = 0x99;
        assert_eq!(Prg::parse(&f).unwrap().sys_target(), None);
    }

    #[test]
    fn name_rules() {
        assert!(valid_name("elite.prg"));
        assert!(valid_name("My Game-2"));
        assert!(!valid_name(""));
        assert!(!valid_name("_hidden"));
        assert!(!valid_name(" lead"));
        assert!(!valid_name("trail "));
        assert!(!valid_name("a/b"));
        assert!(!valid_name("naïve"));
        assert!(!valid_name(&"x".repeat(33)));
        assert!(valid_name(&"x".repeat(32)));
    }

    #[test]
    fn import_game_with_crlf_name() {
        let mut buf = b"game.prg\r\n".to_vec();
        buf.extend_from_slice(&[0x00, 0xC0, 0xEA]);
        match parse_import(&buf).unwrap() {
            Import::Game { name, file } => {
                assert_eq!(name, "game.prg");
                assert_eq!(file, vec![0x00, 0xC0, 0xEA]);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn import_rejects_bad_input() {
        assert_eq!(parse_import(b""), Err(ImportError::Empty));
        assert_eq!(parse_import(b"noname"), Err(ImportError::NoName));
        assert_eq!(parse_import(b"\n\x00\xC0\x00"), Err(ImportError::BadName));
        assert_eq!(parse_import(b"_x\n\x00\xC0\x00"), Err(ImportError::BadName));
        assert_eq!(parse_import(b"x\n\x00\x00\x00"), Err(ImportError::BadPrg(PrgError::BadLoadAddress(0))));
        let big = vec![b'a'; MAX_IMPORT + 1];
        assert_eq!(parse_import(&big), Err(ImportError::TooLarge));
        // No newline within the name limit.
        let mut long = vec![b'a'; 100];
        long.push(b'\n');
        assert_eq!(parse_import(&long), Err(ImportError::NoName));
    }

    #[test]
    fn errors_are_sentences() {
        for bad in [&b""[..], b"noname", b"a/b\n\0\xC0\0", b"x\n\0", b"x\n\0\0\0", b"rom:basic\nxx"] {
            let t = parse_import(bad).unwrap_err().text();
            assert!(t.ends_with('.') && !t.contains("Bad") && !t.contains("  "), "{t}");
        }
    }

    #[test]
    fn import_rom_needs_exact_size() {
        let mut buf = b"rom:chargen\n".to_vec();
        buf.extend(vec![0u8; CHARGEN_LEN]);
        assert!(matches!(parse_import(&buf).unwrap(), Import::Rom { kind: RomKind::Chargen, .. }));
        let mut short = b"rom:kernal\n".to_vec();
        short.extend(vec![0u8; 100]);
        assert_eq!(parse_import(&short), Err(ImportError::BadRomSize { kind: RomKind::Kernal, got: 100 }));
    }

    #[test]
    fn disks_and_p00_files_are_told_apart() {
        let d = Disk::blank(b"X");
        assert_eq!(file_kind(d.image()), FileKind::Disk);
        let mut buf = b"a.d64\n".to_vec();
        buf.extend_from_slice(d.image());
        assert!(matches!(parse_import(&buf), Ok(Import::Game { .. })));
        buf.push(0);
        assert_eq!(parse_import(&buf), Err(ImportError::BadDisk(DiskError::Size(174_849))));
        let mut p = b"C64File\0NAME".to_vec();
        p.resize(26, 0);
        p.extend_from_slice(&[0x00, 0xC0, 7]);
        assert_eq!(Prg::parse(&p).unwrap(), Prg { load: 0xC000, data: &[7] });
        assert_eq!(Prg::parse(b"C64File\0"), Err(PrgError::TooShort));
    }

    #[test]
    fn random_imports_never_panic() {
        let mut x = 3u32;
        for _ in 0..3000 {
            let mut b: Vec<u8> = [&b"a\n"[..], b"b\nC64 tape", b"c\nC64File\0", b""][x as usize % 4].to_vec();
            for _ in 0..x >> 8 & 0xFF {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
                b.push((x >> 16) as u8);
            }
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            if let Err(e) = parse_import(&b) {
                assert!(e.text().ends_with('.'));
            }
        }
    }
}
