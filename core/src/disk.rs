//! Disk images (.d64) and tape archives (.t64): directory, reading files by
//! name as a 1541 would (`*` and `?` work), and writing files to a .d64.
//!
//! Everything read from an image is checked: a broken or hostile file gives an
//! error or a short directory, never a panic or an endless loop.

use std::borrow::Cow;

pub const SECTOR: usize = 256;
/// A 35-track image has 683 sectors; the longest accepted has 40 tracks and error bytes.
pub const D64_LEN: usize = 683 * SECTOR;
const D64_40: usize = 768 * SECTOR;
pub const MAX_IMAGE: usize = D64_40 + 768;
/// A disk's directory track holds at most 144 files.
const MAX_FILES: usize = 144;
const DIR_TRACK: u8 = 18;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum DiskError {
    /// Not the size of any .d64.
    Size(usize),
    /// A T64 whose header or entries make no sense.
    Tape,
    /// No program in it.
    Empty,
    NotFound,
    /// The chain of sectors leaves the disk or goes round in circles.
    Damaged,
    Full,
    Exists,
    /// Tapes can't be written to.
    ReadOnly,
    NoName,
}

impl DiskError {
    pub fn text(&self) -> String {
        match self {
            DiskError::Size(n) => format!("A .d64 disk image has 174848 bytes, or 196608 with 40 tracks. This file has {n}."),
            DiskError::Tape => "This .t64 file is damaged: its table of contents makes no sense.".into(),
            DiskError::Empty => "There are no programs in this file.".into(),
            DiskError::NotFound => "That file isn't on the disk.".into(),
            DiskError::Damaged => "The disk image is damaged there: the file can't be read to its end.".into(),
            DiskError::Full => "The disk is full.".into(),
            DiskError::Exists => "There is already a file with that name on the disk.".into(),
            DiskError::ReadOnly => "Programs can only be saved to a disk image, not to a tape archive.".into(),
            DiskError::NoName => "The file needs a name.".into(),
        }
    }

    /// The KERNAL's error number, and the drive's.
    pub fn kernal(&self) -> u8 {
        match self {
            DiskError::NoName => 8,
            DiskError::NotFound | DiskError::Empty => 4,
            _ => 5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// PETSCII, without the padding.
    pub name: Vec<u8>,
    /// 0 DEL, 1 SEQ, 2 PRG, 3 USR, 4 REL.
    pub kind: u8,
    /// Length in blocks of 254 bytes.
    pub blocks: u16,
    /// D64: first track and sector. T64: where in the file, and load address.
    at: (u32, u16),
    len: u32,
}

impl Entry {
    pub fn is_program(&self) -> bool { self.kind == 2 }

    pub fn label(&self) -> String { ascii(&self.name) }
}

/// PETSCII as something to show in a list.
pub fn ascii(name: &[u8]) -> String {
    name.iter()
        .map(|&c| match c {
            0x20..=0x5A | 0x5B | 0x5D => c as char,
            0xC1..=0xDA => (c - 0x80) as char,
            0x61..=0x7A => (c - 0x20) as char,
            0xA0 => ' ',
            _ => '?',
        })
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// Does a name match a pattern the way the drive does it?
pub fn matches(pattern: &[u8], name: &[u8]) -> bool {
    for (i, &p) in pattern.iter().enumerate() {
        match (p, name.get(i)) {
            (b'*', _) => return true,
            (b'?', Some(_)) => {}
            (p, Some(&n)) if p == n => {}
            _ => return false,
        }
    }
    pattern.len() == name.len()
}

#[derive(Clone)]
pub struct Disk {
    image: Vec<u8>,
    tape: bool,
    /// Sectors changed since the image was opened, by number.
    changed: Vec<u16>,
    /// Written to since [`Disk::take_dirty`] was last asked.
    dirty: bool,
    /// Name of the last file loaded, for `*`.
    last: Option<Vec<u8>>,
}

fn sectors(track: u8) -> u8 {
    match track {
        1..=17 => 21,
        18..=24 => 19,
        25..=30 => 18,
        _ => 17,
    }
}

/// Number of a sector from the start of the image.
fn number(track: u8, sector: u8) -> Option<usize> {
    if !(1..=40).contains(&track) || sector >= sectors(track) {
        return None;
    }
    Some((1..track).map(|t| sectors(t) as usize).sum::<usize>() + sector as usize)
}

impl Disk {
    /// Open an image, telling the two kinds apart by what's in them.
    pub fn open(image: Vec<u8>) -> Result<Disk, DiskError> {
        let tape = image.starts_with(b"C64");
        if tape {
            if image.len() < 64 + 32 {
                return Err(DiskError::Tape);
            }
        } else if !matches!(image.len(), D64_LEN | 175_531 | D64_40 | 197_376) {
            return Err(DiskError::Size(image.len()));
        }
        let disk = Disk { image, tape, changed: Vec::new(), dirty: false, last: None };
        if disk.entries().iter().any(|e| e.is_program()) || !tape { Ok(disk) } else { Err(DiskError::Empty) }
    }

    pub fn is_tape(&self) -> bool { self.tape }

    fn sector(&self, track: u8, sector: u8) -> Option<&[u8]> {
        let o = number(track, sector)? * SECTOR;
        self.image.get(o..o + SECTOR)
    }

    fn sector_mut(&mut self, track: u8, sector: u8) -> Option<&mut [u8]> {
        let n = number(track, sector)?;
        if !self.changed.contains(&(n as u16)) {
            self.changed.push(n as u16);
        }
        self.image.get_mut(n * SECTOR..(n + 1) * SECTOR)
    }

    /// The disk's name and ID.
    pub fn title(&self) -> (Vec<u8>, Vec<u8>) {
        if self.tape {
            let name = self.image[40..64].iter().map(|&c| if c == 0 { b' ' } else { c }).collect::<Vec<u8>>();
            return (name[..16].to_vec(), b"TAPE ".to_vec());
        }
        let s = self.sector(DIR_TRACK, 0).unwrap_or(&[0xA0; SECTOR]);
        (s[0x90..0xA0].to_vec(), s[0xA2..0xA7].to_vec())
    }

    /// Everything in the directory, deleted files left out.
    pub fn entries(&self) -> Vec<Entry> {
        if self.tape { self.tape_entries() } else { self.disk_entries() }
    }

    fn disk_entries(&self) -> Vec<Entry> {
        let mut out = Vec::new();
        self.each_slot(|_, _, e| {
            if e[2] & 0x0F != 0 || e[2] & 0x80 != 0 {
                let end = e[5..21].iter().position(|&c| c == 0xA0).unwrap_or(16);
                out.push(Entry {
                    name: e[5..5 + end].to_vec(),
                    kind: e[2] & 7,
                    blocks: u16::from_le_bytes([e[30], e[31]]),
                    at: (e[3] as u32, e[4] as u16),
                    len: 0,
                });
            }
            out.len() < MAX_FILES
        });
        out
    }

    /// Go through the directory's 32-byte slots (first byte included) while `f` says so.
    fn each_slot(&self, mut f: impl FnMut((u8, u8), usize, &[u8]) -> bool) {
        // The directory starts at 18/1 whatever the header says.
        let (mut t, mut s) = (DIR_TRACK, 1);
        for _ in 0..MAX_FILES / 8 + 1 {
            let Some(d) = self.sector(t, s) else { return };
            for i in 0..8 {
                if !f((t, s), i, &d[i * 32..i * 32 + 32]) {
                    return;
                }
            }
            (t, s) = (d[0], d[1]);
            if t == 0 {
                return;
            }
        }
    }

    fn tape_entries(&self) -> Vec<Entry> {
        let i = &self.image;
        let slots = u16::from_le_bytes([i[34], i[35]]).max(1) as usize;
        let mut out: Vec<Entry> = Vec::new();
        for e in i[64..].chunks_exact(32).take(slots.min(MAX_FILES)) {
            let (start, end) = (u16::from_le_bytes([e[2], e[3]]), u16::from_le_bytes([e[4], e[5]]));
            let at = u32::from_le_bytes([e[8], e[9], e[10], e[11]]);
            if e[0] == 0 || at < 64 || at as usize >= i.len() {
                continue;
            }
            let mut name = e[16..32].to_vec();
            while name.last().is_some_and(|c| matches!(c, b' ' | 0 | 0xA0)) {
                name.pop();
            }
            out.push(Entry { name, kind: 2, blocks: 0, at: (at, start), len: end.wrapping_sub(start) as u32 });
        }
        // Many archives give a wrong end address: a file can't run into the next.
        let starts: Vec<u32> = out.iter().map(|e| e.at.0).collect();
        for e in &mut out {
            let room = starts.iter().copied().filter(|&s| s > e.at.0).min().unwrap_or(i.len() as u32) - e.at.0;
            let room = room.min(0x1_0000 - e.at.1 as u32);
            if e.len == 0 || e.len > room {
                e.len = room;
            }
            e.blocks = e.len.div_ceil(254) as u16;
        }
        out
    }

    /// The whole file, load address first for a program.
    pub fn read(&self, e: &Entry) -> Result<Vec<u8>, DiskError> {
        if self.tape {
            let at = e.at.0 as usize;
            let body = self.image.get(at..at + e.len as usize).ok_or(DiskError::Damaged)?;
            let mut v = e.at.1.to_le_bytes().to_vec();
            v.extend_from_slice(body);
            return Ok(v);
        }
        let mut out = Vec::new();
        let (mut t, mut s) = (e.at.0 as u8, e.at.1 as u8);
        for _ in 0..768 {
            let d = self.sector(t, s).ok_or(DiskError::Damaged)?;
            if d[0] == 0 {
                out.extend_from_slice(&d[2..=(d[1] as usize).max(1)]);
                return Ok(out);
            }
            out.extend_from_slice(&d[2..]);
            (t, s) = (d[0], d[1]);
        }
        Err(DiskError::Damaged)
    }

    /// Find a file as `LOAD "name",8` would. `*` alone is the last file
    /// loaded, or the first on the disk.
    pub fn find(&mut self, name: &[u8]) -> Result<Vec<u8>, DiskError> { self.look(name, true) }

    /// The same for a file of any kind.
    pub fn find_any(&mut self, name: &[u8]) -> Result<Vec<u8>, DiskError> { self.look(name, false) }

    fn look(&mut self, name: &[u8], program: bool) -> Result<Vec<u8>, DiskError> {
        // "0:NAME" and "NAME,P,R" are the drive's longer forms.
        let name = match name.iter().position(|&c| c == b':') {
            Some(i) => &name[i + 1..],
            None => name,
        };
        let mut parts = name.split(|&c| c == b',');
        let name = parts.next().unwrap_or(name);
        let program = program && !parts.next().is_some_and(|p| matches!(p.first(), Some(b'S' | b'U')));
        if name.is_empty() {
            return Err(DiskError::NoName);
        }
        let name: Cow<[u8]> = match (&self.last, name) {
            (Some(l), b"*") => l.clone().into(),
            _ => name.into(),
        };
        let e = self.entries().into_iter().find(|e| (e.is_program() || !program) && matches(&name, &e.name)).ok_or(DiskError::NotFound)?;
        let file = self.read(&e)?;
        self.last = Some(e.name);
        Ok(file)
    }

    fn free_blocks(&self) -> u16 {
        let Some(bam) = self.sector(DIR_TRACK, 0) else { return 0 };
        (1..=35).filter(|&t| t != DIR_TRACK as usize).map(|t| bam[t * 4] as u16).sum()
    }

    /// The directory as the BASIC program that `LOAD "$",8` gives.
    pub fn listing(&self) -> Vec<u8> {
        let mut out = vec![0x01, 0x04];
        let mut line = |n: u16, text: &[u8]| {
            out.extend_from_slice(&[1, 1]); // any link: BASIC works them out again
            out.extend_from_slice(&n.to_le_bytes());
            out.extend_from_slice(text);
            out.push(0);
        };
        let (title, id) = self.title();
        let mut head = b"\x12\"".to_vec();
        head.extend(title.iter().map(|&c| if c == 0xA0 { b' ' } else { c }));
        head.extend_from_slice(b"\" ");
        head.extend(id.iter().map(|&c| if c == 0xA0 || c == 0 { b' ' } else { c }));
        line(0, &head);
        for e in self.entries() {
            let digits = e.blocks.to_string().len();
            let mut t = vec![b' '; 4usize.saturating_sub(digits)];
            t.push(b'"');
            t.extend_from_slice(&e.name);
            t.push(b'"');
            t.resize(t.len() + 17 - e.name.len().min(16), b' ');
            t.extend_from_slice([b"DEL", b"SEQ", b"PRG", b"USR", b"REL"].get(e.kind as usize).unwrap_or(&b"???").as_slice());
            line(e.blocks, &t);
        }
        line(if self.tape { 0 } else { self.free_blocks() }, b"BLOCKS FREE.");
        out.extend_from_slice(&[0, 0]);
        out
    }

    /// Take a free sector, near the last one as the drive does (10 further on).
    fn allocate(&mut self, near: Option<(u8, u8)>) -> Result<(u8, u8), DiskError> {
        let order: Vec<u8> = match near {
            Some((t, _)) if t < DIR_TRACK => (1..=t).rev().chain(19..=35).chain(t + 1..18).collect(),
            Some((t, _)) => (t..=35).chain((1..18).rev()).chain(19..t).collect(),
            None => (1..18).rev().zip(19..=35).flat_map(|(a, b)| [a, b]).collect(),
        };
        for t in order {
            let n = sectors(t);
            let start = near.filter(|&(nt, _)| nt == t).map_or(0, |(_, s)| (s + 10) % n);
            for i in 0..n {
                let s = (start + i) % n;
                let bam = self.sector(DIR_TRACK, 0).ok_or(DiskError::Damaged)?;
                let b = t as usize * 4;
                if bam[b] > 0 && bam[b + 1 + s as usize / 8] >> (s % 8) & 1 != 0 {
                    let bam = self.sector_mut(DIR_TRACK, 0).ok_or(DiskError::Damaged)?;
                    bam[b] -= 1;
                    bam[b + 1 + s as usize / 8] &= !(1 << (s % 8));
                    return Ok((t, s));
                }
            }
        }
        Err(DiskError::Full)
    }

    fn release(&mut self, e: &Entry) {
        let (mut t, mut s) = (e.at.0 as u8, e.at.1 as u8);
        for _ in 0..768 {
            let Some(d) = self.sector(t, s) else { return };
            let next = (d[0], d[1]);
            if t <= 35 {
                let Some(bam) = self.sector_mut(DIR_TRACK, 0) else { return };
                let (b, bit) = (t as usize * 4, 1 << (s % 8));
                let map = &mut bam[b + 1 + s as usize / 8];
                if *map & bit == 0 {
                    *map |= bit;
                    bam[b] = bam[b].saturating_add(1);
                }
            }
            (t, s) = next;
            if t == 0 {
                return;
            }
        }
    }

    /// Save a program. `@:NAME` replaces an older one. The image is left as it
    /// was if anything goes wrong.
    pub fn write(&mut self, name: &[u8], file: &[u8]) -> Result<(), DiskError> { self.write_as(name, 2, file) }

    /// Save a file of this kind, see [`Entry::kind`].
    pub fn write_as(&mut self, name: &[u8], kind: u8, file: &[u8]) -> Result<(), DiskError> {
        if self.tape {
            return Err(DiskError::ReadOnly);
        }
        let mut new = self.clone();
        new.write_file(name, kind, file)?;
        *self = new;
        self.dirty = true;
        Ok(())
    }

    fn write_file(&mut self, name: &[u8], kind: u8, file: &[u8]) -> Result<(), DiskError> {
        let replace = name.first() == Some(&b'@');
        let name = name.iter().position(|&c| c == b':').map_or(name, |i| &name[i + 1..]);
        // "NAME,S,W" says what kind of file.
        let mut parts = name.split(|&c| c == b',');
        let name = parts.next().unwrap_or(name);
        let kind = match parts.next().and_then(|p| p.first()) {
            Some(b'S') => 1,
            Some(b'P') => 2,
            Some(b'U') => 3,
            _ => kind,
        };
        let name = &name[..name.len().min(16)];
        if name.is_empty() || name.iter().any(|c| matches!(c, b'*' | b'?' | b',' | 0xA0)) || file.is_empty() {
            return Err(DiskError::NoName);
        }
        let old = self.entries().into_iter().find(|e| e.name == name);
        if let Some(old) = &old {
            if !replace {
                return Err(DiskError::Exists);
            }
            self.release(old);
        }
        // The data first, then the directory entry that points to it.
        let first = self.allocate(None)?;
        let (mut at, mut blocks) = (first, 0u16);
        let mut parts = file.chunks(254).peekable();
        while let Some(part) = parts.next() {
            let next = if parts.peek().is_some() { self.allocate(Some(at))? } else { (0, part.len() as u8 + 1) };
            let d = self.sector_mut(at.0, at.1).ok_or(DiskError::Damaged)?;
            d.fill(0);
            (d[0], d[1]) = next;
            d[2..2 + part.len()].copy_from_slice(part);
            at = next;
            blocks += 1;
        }
        let mut slot = None;
        let mut end = (DIR_TRACK, 1);
        self.each_slot(|at, i, e| {
            end = at;
            let used = e[2] != 0;
            let mine = used && old.is_some() && e[5..21].iter().take_while(|&&c| c != 0xA0).eq(name.iter());
            if mine || !used && slot.is_none() && old.is_none() {
                slot = Some((at, i));
            }
            slot.is_none()
        });
        let ((t, s), i) = match slot {
            Some(x) => x,
            None => {
                // One more directory sector.
                let bam = self.sector(DIR_TRACK, 0).ok_or(DiskError::Damaged)?;
                let b = DIR_TRACK as usize * 4;
                let s = (1..19u8).find(|&s| bam[b + 1 + s as usize / 8] >> (s % 8) & 1 != 0).ok_or(DiskError::Full)?;
                let bam = self.sector_mut(DIR_TRACK, 0).ok_or(DiskError::Damaged)?;
                bam[b] = bam[b].saturating_sub(1);
                bam[b + 1 + s as usize / 8] &= !(1 << (s % 8));
                let last = self.sector_mut(end.0, end.1).ok_or(DiskError::Damaged)?;
                (last[0], last[1]) = (DIR_TRACK, s);
                let d = self.sector_mut(DIR_TRACK, s).ok_or(DiskError::Damaged)?;
                d.fill(0);
                d[1] = 0xFF;
                ((DIR_TRACK, s), 0)
            }
        };
        let d = self.sector_mut(t, s).ok_or(DiskError::Damaged)?;
        let e = &mut d[i * 32 + 2..i * 32 + 32];
        e.fill(0);
        e[0] = 0x80 | kind & 7;
        (e[1], e[2]) = first;
        e[3..19].fill(0xA0);
        e[3..3 + name.len()].copy_from_slice(name);
        e[28..30].copy_from_slice(&blocks.to_le_bytes());
        Ok(())
    }

    /// Delete the files that match.
    pub fn scratch(&mut self, pattern: &[u8]) -> Result<(), DiskError> {
        if self.tape {
            return Err(DiskError::ReadOnly);
        }
        for e in self.entries().iter().filter(|e| matches(pattern, &e.name)) {
            let mut slot = None;
            self.each_slot(|at, i, s| {
                if s[2] != 0 && (s[3] as u32, s[4] as u16) == e.at {
                    slot = Some((at, i));
                }
                slot.is_none()
            });
            let Some(((t, s), i)) = slot else { continue };
            self.release(e);
            if let Some(d) = self.sector_mut(t, s) {
                d[i * 32 + 2] = 0;
            }
            self.dirty = true;
        }
        Ok(())
    }

    /// Has it been written to since this was last asked?
    pub fn take_dirty(&mut self) -> bool { core::mem::take(&mut self.dirty) }

    pub fn is_changed(&self) -> bool { !self.changed.is_empty() }

    /// The changed sectors: two bytes of number and 256 of data for each.
    pub fn changes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.changed.len() * (SECTOR + 2));
        for &n in &self.changed {
            let o = n as usize * SECTOR;
            if let Some(d) = self.image.get(o..o + SECTOR) {
                out.extend_from_slice(&n.to_le_bytes());
                out.extend_from_slice(d);
            }
        }
        out
    }

    /// Put changes from [`Disk::changes`] back. False if they aren't for this disk.
    pub fn apply(&mut self, changes: &[u8]) -> bool {
        let sectors = self.image.len() / SECTOR;
        let ok = |c: &[u8]| (u16::from_le_bytes([c[0], c[1]]) as usize) < sectors;
        if self.tape || changes.len() % (SECTOR + 2) != 0 || !changes.chunks(SECTOR + 2).all(ok) {
            return false;
        }
        for c in changes.chunks(SECTOR + 2) {
            let n = u16::from_le_bytes([c[0], c[1]]);
            self.image[n as usize * SECTOR..(n as usize + 1) * SECTOR].copy_from_slice(&c[2..]);
            if !self.changed.contains(&n) {
                self.changed.push(n);
            }
        }
        true
    }

    /// An empty formatted disk.
    pub fn blank(name: &[u8]) -> Disk {
        let mut image = vec![0u8; D64_LEN];
        let o = number(DIR_TRACK, 0).unwrap() * SECTOR;
        let b = &mut image[o..o + 2 * SECTOR];
        (b[0], b[1], b[2]) = (DIR_TRACK, 1, 0x41);
        for t in 1..=35u8 {
            let n = sectors(t);
            let free: u32 = ((1u32 << n) - 1) & if t == DIR_TRACK { !3 } else { !0 };
            let i = t as usize * 4;
            b[i] = free.count_ones() as u8;
            b[i + 1..i + 4].copy_from_slice(&free.to_le_bytes()[..3]);
        }
        b[0x90..0xAB].fill(0xA0);
        let n = name.len().min(16);
        b[0x90..0x90 + n].copy_from_slice(&name[..n]);
        b[0xA2..0xA7].copy_from_slice(b"XO\xA02A");
        b[SECTOR + 1] = 0xFF;
        Disk { image, tape: false, changed: Vec::new(), dirty: false, last: None }
    }

    /// A disk with one program on it. Only what is saved after this counts as
    /// a change.
    pub fn with(title: &[u8], name: &[u8], file: &[u8]) -> Option<Disk> {
        let mut d = Disk::blank(title);
        d.write(name, file).ok()?;
        d.changed.clear();
        d.dirty = false;
        Some(d)
    }

    pub fn image(&self) -> &[u8] { &self.image }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(n: usize) -> Vec<u8> { [0x01, 0x08].into_iter().chain((0..n).map(|i| (i * 7) as u8)).collect() }

    fn disk() -> Disk {
        let mut d = Disk::blank(b"TEST DISK");
        d.write(b"FIRST", &file(10)).unwrap();
        d.write(b"SECOND PART", &file(5000)).unwrap();
        d.write(b"THIRD", &file(252)).unwrap(); // exactly one block
        Disk::open(d.image().to_vec()).unwrap()
    }

    #[test]
    fn files_come_back_as_they_were_saved() {
        let mut d = disk();
        let names: Vec<String> = d.entries().iter().map(|e| e.label()).collect();
        assert_eq!(names, ["FIRST", "SECOND PART", "THIRD"]);
        assert_eq!(d.entries()[1].blocks, 20);
        assert_eq!(d.find(b"FIRST"), Ok(file(10)));
        assert_eq!(d.find(b"SECOND PART"), Ok(file(5000)));
        assert_eq!(d.find(b"0:THIRD,P,R"), Ok(file(252)));
        assert_eq!(d.find(b"NOPE"), Err(DiskError::NotFound));
        assert_eq!(d.find(b""), Err(DiskError::NoName));
    }

    #[test]
    fn wildcards_work_like_the_drives() {
        let mut d = disk();
        assert_eq!(d.find(b"*"), Ok(file(10)), "the first");
        assert_eq!(d.find(b"S*"), Ok(file(5000)));
        assert_eq!(d.find(b"*"), Ok(file(5000)), "then the last one loaded");
        assert_eq!(d.find(b"T?IRD"), Ok(file(252)));
        assert!(matches(b"AB*", b"ABC") && !matches(b"AB", b"ABC") && !matches(b"ABCD", b"ABC") && !matches(b"A?", b"A"));
    }

    #[test]
    fn the_listing_is_a_basic_program() {
        let l = disk().listing();
        let text: String = l.iter().map(|&c| if (32..96).contains(&c) { c as char } else { '.' }).collect();
        assert_eq!(&l[..2], [1, 4]);
        assert!(text.contains("\"TEST DISK       \" XO 2A"), "{text}");
        assert!(text.contains("\"SECOND PART\"      PRG"), "{text}");
        assert_eq!(&l[l.len() - 2..], [0, 0]);
        let free = l.windows(6).position(|w| w == b"BLOCKS").unwrap();
        assert_eq!(u16::from_le_bytes([l[free - 2], l[free - 1]]), 664 - 1 - 20 - 1);
    }

    #[test]
    fn saving_again_needs_the_at_sign_and_frees_the_old_blocks() {
        let mut d = disk();
        let free = d.free_blocks();
        assert_eq!(d.write(b"FIRST", &file(1)), Err(DiskError::Exists));
        d.write(b"@0:FIRST", &file(600)).unwrap();
        assert_eq!((d.find(b"FIRST"), d.entries().len(), d.free_blocks()), (Ok(file(600)), 3, free - 2));
        assert_eq!(d.write(b"A*", &file(1)), Err(DiskError::NoName));
    }

    #[test]
    fn a_full_disk_stays_as_it_was() {
        let mut d = disk();
        for i in 0..60 {
            if d.write(format!("BIG {i}").as_bytes(), &file(20_000)).is_err() {
                assert!(i > 5);
                break;
            }
        }
        let before = d.image().to_vec();
        assert_eq!(d.write(b"TOO MUCH", &file(60_000)), Err(DiskError::Full));
        assert!(before == d.image());
        assert_eq!(d.find(b"SECOND PART"), Ok(file(5000)));
    }

    #[test]
    fn the_directory_grows_by_sectors_and_ends() {
        let mut d = Disk::blank(b"MANY");
        let n = (0..200).take_while(|i| d.write(format!("F{i}").as_bytes(), &file(3)).is_ok()).count();
        assert_eq!((n, d.entries().len()), (144, 144));
        assert_eq!(d.find(b"F143"), Ok(file(3)));
    }

    #[test]
    fn changes_can_be_kept_apart_from_the_image() {
        let original = disk();
        let mut d = original.clone();
        assert!(!d.is_changed());
        d.write(b"MINE", &file(300)).unwrap();
        let c = d.changes();
        assert!(c.len() < 6 * 258);
        let mut again = original.clone();
        assert!(again.apply(&c));
        assert!(again.image() == d.image() && again.changes() == c);
        assert!(!again.apply(&c[1..]) && !again.apply(&[0xFF; 258]));
    }

    fn tape(files: &[(&[u8], u16, u16, usize)]) -> Vec<u8> {
        let mut t = b"C64 tape image file".to_vec();
        t.resize(64, 0);
        t[34] = files.len() as u8;
        t[36] = files.len() as u8;
        let mut at = 64 + 32 * files.len();
        for (name, start, end, len) in files {
            let mut e = [0u8; 32];
            (e[0], e[1]) = (1, 0x82);
            e[2..4].copy_from_slice(&start.to_le_bytes());
            e[4..6].copy_from_slice(&end.to_le_bytes());
            e[8..12].copy_from_slice(&(at as u32).to_le_bytes());
            e[16..32].fill(b' ');
            e[16..16 + name.len()].copy_from_slice(name);
            t.extend_from_slice(&e);
            at += len;
        }
        for (i, f) in files.iter().enumerate() {
            t.resize(t.len() + f.3, i as u8 + 1);
        }
        t
    }

    #[test]
    fn tapes_open_and_wrong_end_addresses_are_put_right() {
        let mut d = Disk::open(tape(&[(b"GOOD", 0x0801, 0x0805, 4), (b"BAD END", 0xC000, 0xFFC6, 10)])).unwrap();
        assert!(d.is_tape());
        assert_eq!(d.find(b"GOOD"), Ok(vec![1, 8, 1, 1, 1, 1]));
        assert_eq!(d.find(b"BAD*").unwrap().len(), 12);
        assert_eq!(d.write(b"X", &[1, 2, 3]), Err(DiskError::ReadOnly));
        assert_eq!(Disk::open(b"C64".to_vec()).err(), Some(DiskError::Tape));
        assert_eq!(Disk::open(tape(&[])).err(), Some(DiskError::Tape));
        assert_eq!(Disk::open(vec![0; 1000]).err(), Some(DiskError::Size(1000)));
    }

    #[test]
    fn broken_images_never_panic_or_hang() {
        let mut seed = 1u32;
        let mut rnd = move || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            seed >> 16
        };
        let good = disk().image().to_vec();
        let dir = number(18, 0).unwrap() * SECTOR;
        for round in 0..300 {
            let mut i = if round % 2 == 0 { good.clone() } else { tape(&[(b"A", 0x0801, 0x0900, 200), (b"B", 0x2000, 0x2100, 256)]) };
            for _ in 0..1 + rnd() % 60 {
                let len = i.len() as u32;
                let at = if round % 2 == 0 && rnd() % 3 > 0 { dir as u32 + rnd() % 768 } else { rnd() % len.min(4000) } as usize;
                i[at] = rnd() as u8;
            }
            let Ok(mut d) = Disk::open(i) else { continue };
            d.listing();
            for e in d.entries() {
                let _ = d.read(&e);
            }
            let _ = d.find(b"*");
            let _ = d.write(b"NEW", &file(700));
            let _ = d.write(b"@:NEW", &file(3000));
        }
    }
}
