//! The words of the language and the numbers they are stored as. Those numbers
//! are documented, and every BASIC program in a file is made of them.

pub const END: u8 = 0x80;
pub const DATA: u8 = 0x83;
pub const GOTO: u8 = 0x89;
pub const GOSUB: u8 = 0x8D;
pub const REM: u8 = 0x8F;
pub const PRINT_FILE: u8 = 0x98;
pub const PRINT: u8 = 0x99;
pub const TAB: u8 = 0xA3;
pub const TO: u8 = 0xA4;
pub const FN: u8 = 0xA5;
pub const SPC: u8 = 0xA6;
pub const THEN: u8 = 0xA7;
pub const NOT: u8 = 0xA8;
pub const STEP: u8 = 0xA9;
pub const PLUS: u8 = 0xAA;
pub const MINUS: u8 = 0xAB;
pub const TIMES: u8 = 0xAC;
pub const DIVIDE: u8 = 0xAD;
pub const POWER: u8 = 0xAE;
pub const AND: u8 = 0xAF;
pub const OR: u8 = 0xB0;
pub const MORE: u8 = 0xB1;
pub const EQUAL: u8 = 0xB2;
pub const LESS: u8 = 0xB3;
pub const SGN: u8 = 0xB4;
pub const GO: u8 = 0xCB;
pub const PI: u8 = 0xFF;

/// In the order of their numbers, from $80.
pub const WORDS: [&str; 76] = [
    "END", "FOR", "NEXT", "DATA", "INPUT#", "INPUT", "DIM", "READ", "LET", "GOTO", "RUN", "IF", "RESTORE", "GOSUB", "RETURN", "REM",
    "STOP", "ON", "WAIT", "LOAD", "SAVE", "VERIFY", "DEF", "POKE", "PRINT#", "PRINT", "CONT", "LIST", "CLR", "CMD", "SYS", "OPEN",
    "CLOSE", "GET", "NEW", "TAB(", "TO", "FN", "SPC(", "THEN", "NOT", "STEP", "+", "-", "*", "/", "^", "AND", "OR", ">", "=", "<", "SGN",
    "INT", "ABS", "USR", "FRE", "POS", "SQR", "RND", "LOG", "EXP", "COS", "SIN", "TAN", "ATN", "PEEK", "LEN", "STR$", "VAL", "ASC",
    "CHR$", "LEFT$", "RIGHT$", "MID$", "GO",
];

/// The word at the start of `s`, and its length: written out, or cut short by a
/// shifted letter.
fn word(s: &[u8]) -> Option<(u8, usize)> {
    for (i, w) in WORDS.iter().enumerate() {
        let w = w.as_bytes();
        for (n, &c) in w.iter().enumerate() {
            match s.get(n) {
                Some(&t) if t == c => {
                    if n + 1 == w.len() {
                        return Some((0x80 + i as u8, w.len()));
                    }
                }
                Some(&t) if n > 0 && t == c | 0x80 => return Some((0x80 + i as u8, n + 1)),
                _ => break,
            }
        }
    }
    None
}

/// A line as it is typed, turned into what is stored.
pub fn crunch(line: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(line.len());
    let (mut quoted, mut data, mut i) = (false, false, 0);
    while let Some(&c) = line.get(i) {
        if c == b'"' {
            quoted = !quoted;
        }
        if quoted || c == b'"' || c == b' ' || c == PI {
            out.push(c);
            i += 1;
        } else if c == b':' {
            data = false;
            out.push(c);
            i += 1;
        } else if data {
            out.push(c);
            i += 1;
        } else if c == b'?' {
            out.push(PRINT);
            i += 1;
        } else if let Some((t, n)) = word(&line[i..]) {
            out.push(t);
            i += n;
            if t == REM {
                out.extend_from_slice(&line[i..]);
                break;
            }
            data = t == DATA;
        } else {
            if c < 0x80 {
                out.push(c); // a shifted letter that belongs to no word is dropped
            }
            i += 1;
        }
    }
    out
}

/// What is stored, as text again.
pub fn spell(line: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(line.len() * 2);
    let mut quoted = false;
    for &c in line {
        if c == b'"' {
            quoted = !quoted;
        }
        match WORDS.get((c as usize).wrapping_sub(0x80)) {
            Some(w) if !quoted => out.extend_from_slice(w.as_bytes()),
            _ => out.push(c),
        }
    }
    out
}

/// A program from its text, as a file that LOAD reads.
pub fn program(text: &str) -> Vec<u8> {
    let mut out = vec![0x01, 0x08];
    for l in text.lines() {
        let l = l.trim_start();
        let n = l.bytes().take_while(u8::is_ascii_digit).count();
        let Ok(number) = l[..n].parse::<u16>() else { continue };
        let body = crunch(super::petscii(l[n..].trim_start()).as_slice());
        let next = 0x0801 + (out.len() - 2 + 4 + body.len() + 1) as u16;
        out.extend(next.to_le_bytes());
        out.extend(number.to_le_bytes());
        out.extend(body);
        out.push(0);
    }
    out.extend([0, 0]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_stored_as_files_have_them() {
        // From the documented numbers: 99 PRINT, 89 GOTO, 81 FOR, B2 =, A4 TO, 8F REM.
        assert_eq!(crunch(b"PRINT\"PRINT\""), b"\x99\"PRINT\"");
        assert_eq!(crunch(b"FORI=1TO9"), b"\x81I\xB21\xA49");
        assert_eq!(crunch(b"?A:DATA PRINT,TO:PRINT"), b"\x99A:\x83 PRINT,TO:\x99");
        assert_eq!(crunch(b"REM PRINT:TO"), b"\x8F PRINT:TO");
        assert_eq!(crunch(b"PRINT#1,INPUT#2 GET#"), b"\x981,\x842 \xA1#");
        // Words cut short: pO is POKE, gO is GOTO, l+shift I is LIST, and names hide words.
        assert_eq!(crunch(b"P\xCF1,2:G\xCF10:L\xC9:SCORE"), b"\x971,2:\x8910:\x9B:SC\xB0E");
        assert_eq!(crunch(b"GO TO 10"), b"\xCB \xA4 10");
        assert_eq!(crunch(b"A\xFF"), b"A\xFF");
    }

    #[test]
    fn every_word_comes_back_as_it_was() {
        for (i, w) in WORDS.iter().enumerate() {
            let c = crunch(w.as_bytes());
            assert_eq!(c, [0x80 + i as u8], "{w}");
            assert_eq!(spell(&c), w.as_bytes());
        }
        let line = b"10 PRINT\"\x93HELLO\";CHR$(65)+A$:IFA>=3THEN20";
        assert_eq!(spell(&crunch(line)), line);
    }

    #[test]
    fn a_program_has_the_layout_of_a_file() {
        assert_eq!(program("10 PRINT\"A\"\n20 GOTO10\n"), b"\x01\x08\x0A\x08\x0A\x00\x99\"A\"\x00\x12\x08\x14\x00\x8910\x00\x00\x00");
    }
}
