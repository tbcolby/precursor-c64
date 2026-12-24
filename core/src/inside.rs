//! What is inside the machine, as text: instructions, and a small JSON with
//! registers, voices and sprites for whoever shows it.

use crate::machine::Machine;
use crate::sid;

/// The 256 instructions by name, four letters each: undocumented ones too.
const NAMES: &str = "\
BRK ORA JAM SLO NOP ORA ASL SLO PHP ORA ASL ANC NOP ORA ASL SLO BPL ORA JAM SLO NOP ORA ASL SLO CLC ORA NOP SLO NOP ORA ASL SLO \
JSR AND JAM RLA BIT AND ROL RLA PLP AND ROL ANC BIT AND ROL RLA BMI AND JAM RLA NOP AND ROL RLA SEC AND NOP RLA NOP AND ROL RLA \
RTI EOR JAM SRE NOP EOR LSR SRE PHA EOR LSR ALR JMP EOR LSR SRE BVC EOR JAM SRE NOP EOR LSR SRE CLI EOR NOP SRE NOP EOR LSR SRE \
RTS ADC JAM RRA NOP ADC ROR RRA PLA ADC ROR ARR JMP ADC ROR RRA BVS ADC JAM RRA NOP ADC ROR RRA SEI ADC NOP RRA NOP ADC ROR RRA \
NOP STA NOP SAX STY STA STX SAX DEY NOP TXA ANE STY STA STX SAX BCC STA JAM SHA STY STA STX SAX TYA STA TXS TAS SHY STA SHX SHA \
LDY LDA LDX LAX LDY LDA LDX LAX TAY LDA TAX LXA LDY LDA LDX LAX BCS LDA JAM LAX LDY LDA LDX LAX CLV LDA TSX LAS LDY LDA LDX LAX \
CPY CMP NOP DCP CPY CMP DEC DCP INY CMP DEX SBX CPY CMP DEC DCP BNE CMP JAM DCP NOP CMP DEC DCP CLD CMP NOP DCP NOP CMP DEC DCP \
CPX SBC NOP ISC CPX SBC INC ISC INX SBC NOP SBC CPX SBC INC ISC BEQ SBC JAM ISC NOP SBC INC ISC SED SBC NOP ISC NOP SBC INC ISC ";

#[derive(Clone, Copy, PartialEq, Eq)]
enum How {
    Alone,
    Value,
    Low(&'static str),
    Far(&'static str),
    /// In brackets on the zero page, before or after Y.
    PointerX,
    PointerY,
    Pointer,
    Branch,
}

fn how(op: u8) -> How {
    use How::*;
    match op {
        0x00 | 0x40 | 0x60 => Alone,
        0x20 => Far(""),
        0x6C => Pointer,
        0x96 | 0x97 | 0xB6 | 0xB7 => Low(",Y"),
        0x9E | 0x9F | 0xBE | 0xBF => Far(",Y"),
        _ => match op & 0x1F {
            0x00 | 0x02 if op & 0x1F == 2 && op & 0x80 == 0 => Alone,
            0x00 | 0x02 | 0x09 | 0x0B => Value,
            0x01 | 0x03 => PointerX,
            0x04..=0x07 => Low(""),
            0x0C..=0x0F => Far(""),
            0x10 => Branch,
            0x11 | 0x13 => PointerY,
            0x14..=0x17 => Low(",X"),
            0x19 | 0x1B => Far(",Y"), // lint-allow(esc-key): an instruction, not a key
            0x1C..=0x1F => Far(",X"),
            _ => Alone,
        },
    }
}

/// The instruction at an address, and how many bytes it has.
pub fn instruction(at: u16, peek: impl Fn(u16) -> u8) -> (String, u16) {
    let op = peek(at);
    let (lo, hi) = (peek(at.wrapping_add(1)), peek(at.wrapping_add(2)));
    let far = u16::from_le_bytes([lo, hi]);
    let name = &NAMES[op as usize * 4..op as usize * 4 + 3];
    match how(op) {
        How::Alone => (name.into(), 1),
        How::Value => (format!("{name} #${lo:02X}"), 2),
        How::Low(i) => (format!("{name} ${lo:02X}{i}"), 2),
        How::Far(i) => (format!("{name} ${far:04X}{i}"), 3),
        How::PointerX => (format!("{name} (${lo:02X},X)"), 2),
        How::PointerY => (format!("{name} (${lo:02X}),Y"), 2),
        How::Pointer => (format!("{name} (${far:04X})"), 3),
        How::Branch => (format!("{name} ${:04X}", at.wrapping_add(2).wrapping_add(lo as i8 as u16)), 2),
    }
}

/// A string as JSON has it.
fn quoted(s: &str) -> String {
    let mut o = String::from('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => o.extend(['\\', c]),
            c if c < ' ' => o.push(' '),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn list<T>(items: impl IntoIterator<Item = T>, text: impl Fn(T) -> String) -> String {
    let v: Vec<String> = items.into_iter().map(text).collect();
    format!("[{}]", v.join(","))
}

/// What the page beside the picture shows. Reads only: nothing is disturbed.
pub fn report(m: &Machine, program: &str, held: bool) -> String {
    let c = &m.cpu;
    let mut at = c.pc;
    let mut lines = Vec::new();
    for _ in 0..8 {
        let (mut text, len) = instruction(at, |a| m.peek(a));
        let ours = text == "JAM" && m.is_stand_in(at);
        if ours {
            text = m.stand_in(at).into();
        }
        lines.push(format!("{{\"at\":\"{at:04X}\",\"text\":{}}}", quoted(&text)));
        at = at.wrapping_add(len);
        if ours {
            break;
        }
    }
    let flags: String = "NV-BDIZC".chars().enumerate().map(|(i, f)| if c.p & 0x80 >> i != 0 { f } else { f.to_ascii_lowercase() }).collect();
    let voices = list(0..3, |n| {
        let v: sid::Look = m.bus.sid.look(n);
        format!(
            "{{\"hz\":{:.1},\"level\":{},\"shape\":{},\"on\":{},\"width\":{},\"adsr\":\"{:04X}\",\"filtered\":{}}}",
            v.hz, v.level, quoted(v.shape), v.on, v.width, v.adsr, v.filtered
        )
    });
    let vic = &m.bus.vic;
    let r = &vic.registers;
    let sprites = list(0..8usize, |n| {
        let bit = |reg: usize| r[reg] >> n & 1;
        format!(
            "{{\"x\":{},\"y\":{},\"on\":{},\"pointer\":{},\"colour\":{},\"multi\":{},\"wide\":{},\"tall\":{},\"behind\":{}}}",
            r[n * 2] as u16 | (bit(0x10) as u16) << 8,
            r[n * 2 + 1],
            bit(0x15) != 0,
            vic.pointer(&m.bus.ram, n),
            r[0x27 + n] & 15,
            bit(0x1C) != 0,
            bit(0x1D) != 0,
            bit(0x17) != 0,
            bit(0x1B) != 0,
        )
    });
    let shapes = list(0..8usize, |n| {
        let hex: String = vic.shape(&m.bus.ram, n).iter().map(|b| format!("{b:02X}")).collect();
        quoted(&hex)
    });
    format!(
        "{{\"program\":{},\"held\":{held},\"stopped\":{},\"frame\":{},\"line\":{},\"cycle\":{},\"pc\":{},\"a\":{},\"x\":{},\"y\":{},\"sp\":{},\"p\":\"{flags}\",\
         \"next\":[{}],\"voices\":{voices},\"volume\":{},\"filter\":{},\"sprites\":{sprites},\"shapes\":{shapes},\
         \"border\":{},\"paper\":{},\"shared\":[{},{}],\"mode\":{},\"bank\":{},\"screen\":{}}}",
        quoted(program),
        c.halted,
        m.frames,
        c.clock.max(0) / crate::vic::LINE_CYCLES % crate::vic::LINES,
        c.clock.max(0) % crate::vic::LINE_CYCLES,
        c.pc,
        c.a,
        c.x,
        c.y,
        c.sp,
        lines.join(","),
        m.bus.sid.regs[0x18] & 15,
        quoted(sid::filter_name(m.bus.sid.regs[0x18])),
        vic.border_color(),
        vic.bg_color(),
        r[0x25] & 15,
        r[0x26] & 15,
        quoted(vic.mode_name()),
        vic.bank,
        vic.bank | (r[0x18] as usize & 0xF0) << 6,
    )
}

/// The nearest note to a pitch, as musicians call it: 440 is "A4". Empty where
/// there is no note to speak of.
pub fn note(hz: f32) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    if !(16.0..5000.0).contains(&hz) {
        return String::new();
    }
    let n = crate::basic::float::semitones(hz as f64) + 57;
    format!("{}{}", NAMES[n.rem_euclid(12) as usize], n.div_euclid(12))
}

/// What is shown under the picture while a program runs.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Glance {
    /// Of each voice: how loud, 0 to 255, and its note and shape while it can be heard.
    pub voices: [(u8, String); 3],
    /// The sprites that are on, one bit each.
    pub sprites: u8,
}

impl Glance {
    pub fn of(m: &Machine) -> Self {
        let voice = |n| {
            let v = m.bus.sid.look(n);
            let text = match v.shape {
                _ if v.level < 4 => String::new(),
                "noise" => "noise".into(),
                s => format!("{} {s}", note(v.hz)),
            };
            (v.level, text)
        };
        Glance { voices: core::array::from_fn(voice), sprites: m.bus.vic.registers[0x15] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: &[u8]) -> (String, u16) { instruction(0xC000, |a| bytes.get(a as usize - 0xC000).copied().unwrap_or(0)) }

    #[test]
    fn instructions_are_written_as_people_write_them() {
        for (b, text, len) in [
            (&[0xA9, 0x05][..], "LDA #$05", 2), (&[0x8D, 0x20, 0xD0], "STA $D020", 3), (&[0xB1, 0xFB], "LDA ($FB),Y", 2),
            (&[0xA1, 0xFB], "LDA ($FB,X)", 2), (&[0x6C, 0x14, 0x03], "JMP ($0314)", 3), (&[0xD0, 0xFE], "BNE $C000", 2),
            (&[0x60], "RTS", 1), (&[0x0A], "ASL", 1), (&[0xB6, 0x10], "LDX $10,Y", 2), (&[0x9D, 0, 4], "STA $0400,X", 3),
            (&[0xBE, 0, 4], "LDX $0400,Y", 3), (&[0xA2, 1], "LDX #$01", 2), (&[0x20, 0xD2, 0xFF], "JSR $FFD2", 3), (&[0x02], "JAM", 1),
            (&[0xCB, 3], "SBX #$03", 2), (&[0xE8], "INX", 1), (&[0x00], "BRK", 1), (&[0x99, 0, 0xD4], "STA $D400,Y", 3),
        ] {
            assert_eq!(read(b), (text.into(), len));
        }
    }

    #[test]
    fn notes_have_their_names() {
        assert_eq!([440.0, 261.6, 65.4, 466.2, 27.5, 0.0, 9000.0].map(note), ["A4", "C4", "C2", "A#4", "A0", "", ""]);
        let mut m = Machine::new();
        m.bus.sid.watched = true;
        // A pulse of 440 Hz on the second voice.
        for (at, v) in [(7, 0x45), (8, 0x1D), (9, 0), (10, 8), (12, 0), (13, 0xF0), (24, 15), (11, 0x41)] {
            crate::cpu::MemAccess::write(&mut m.bus, 0xD400 + at, v, 0);
        }
        m.run_cycles(100_000);
        let g = Glance::of(&m);
        assert_eq!((g.voices[1].1.as_str(), g.voices[0].1.as_str(), g.voices[0].0), ("A4 pulse", "", 0));
        assert!(g.voices[1].0 > 200);
    }

    /// The lengths agree with what the processor does.
    #[test]
    fn lengths_are_those_of_the_processor() {
        for op in 0..=255u8 {
            let (text, len) = read(&[op, 0x10, 0xC1]);
            if matches!(&text[..3], "JAM" | "JMP" | "JSR" | "RTS" | "RTI" | "BRK") {
                continue;
            }
            let mut m = Machine::new();
            m.bus.ram[0xC000..0xC003].copy_from_slice(&[op, 0x10, 0xC1]);
            for p in [0x20, 0xE3] {
                (m.cpu.pc, m.cpu.p, m.cpu.halted) = (0xC000, p, false);
                m.cpu.step(&mut m.bus);
                let taken = 0xC000 + 2 + 0x10;
                assert!(m.cpu.pc == 0xC000 + len || op & 0x1F == 0x10 && m.cpu.pc == taken, "{op:02X} {text}: {:04X}", m.cpu.pc);
            }
        }
    }

    #[test]
    fn the_report_is_small_and_closed() {
        for b in crate::programs::BUILTINS {
            let mut m = Machine::new();
            m.launch_prg(&b.file()).unwrap();
            for _ in 0..30 {
                m.frame();
                m.step();
            }
            let r = report(&m, "a \"name\"\\", false);
            assert!(r.len() < 8000, "{}", r.len());
            let depth = r.chars().fold(0i32, |d, c| d + match c { '{' | '[' => 1, '}' | ']' => -1, _ => 0 });
            assert_eq!((depth, r.matches("\"hz\"").count()), (0, 3));
            // Fewer where our stand-in for the ROM comes next.
            assert!((1..=8).contains(&r.matches("\"at\"").count()));
        }
    }
}
