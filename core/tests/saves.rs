//! Places saved by every release, from the first on, still open and go on.

use c64_core::machine::Machine;

fn saves() -> Vec<(String, Vec<u8>)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/saves");
    let mut all: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "state"))
        .map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap()))
        .collect();
    all.sort();
    all
}

/// Each was saved in the first night of Rooftops, 200 pictures after the start.
#[test]
fn places_saved_by_every_release_go_on() {
    let all: Vec<_> = saves().into_iter().filter(|(n, _)| !n.contains('-')).collect();
    let version = env!("CARGO_PKG_VERSION");
    assert!(all.iter().any(|(n, _)| n == "0.1.0"), "{version}");
    for (name, state) in all {
        let mut m = Machine::new();
        m.load_state(&state).unwrap_or_else(|e| panic!("{name}: {e}"));
        m.port = Some(1);
        let text = |m: &Machine, y: usize| -> String {
            m.bus.ram[0x400 + y * 40..][..40].iter().map(|&c| if c < 27 { (c + 64) as char } else { c as char }).collect()
        };
        assert!(text(&m, 0).starts_with("SCORE 0000"), "{name}: {}", text(&m, 0));
        let score = |m: &Machine| m.bus.ram[0x2B0..0x2B5].iter().fold(0u32, |v, &d| v * 10 + d as u32);
        let (before, mut best) = (score(&m), 0);
        let mut pictures = std::collections::HashSet::new();
        for i in 0..400 {
            m.frame();
            pictures.insert(m.framebuffer().to_vec());
            if i % 40 == 0 {
                m.push_stick(16);
            }
            best = best.max(score(&m));
        }
        assert!(pictures.len() > 60, "{name} moves: {}", pictures.len());
        assert!(best > before, "{name}: the score goes on from {before}");
        assert_eq!(m.halt_reason(), None, "{name}");
        // Saved again and opened again, it is the same machine.
        let again = m.save_state();
        let mut n = Machine::new();
        n.load_state(&again).unwrap();
        (0..50).for_each(|_| { m.frame(); n.frame() });
        assert!(m.bus.ram == n.bus.ram, "{name}");
    }
}

/// Saved while a BASIC program was in the middle of its loops, 60 pictures after the start.
#[test]
fn a_basic_program_goes_on_in_its_loops() {
    let all: Vec<_> = saves().into_iter().filter(|(n, _)| n.ends_with("-basic")).collect();
    assert!(!all.is_empty());
    for (name, state) in all {
        let mut m = Machine::new();
        m.load_state(&state).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!m.at_editor());
        for _ in 0..3000 {
            m.frame();
            if m.at_editor() {
                break;
            }
        }
        let text: Vec<u8> = m.bus.ram[0x400..0x428].iter().map(|&c| if c < 27 { c + 64 } else { c }).collect();
        assert_eq!(String::from_utf8_lossy(&text).trim_end(), "KEPT 80200", "{name}");
    }
}

/// A program with a sprite, a letter and a screen, while its sprite could be moved.
#[test]
fn drawings_are_in_a_saved_place() {
    let all: Vec<_> = saves().into_iter().filter(|(n, _)| n.ends_with("-drawn")).collect();
    assert!(!all.is_empty());
    for (name, state) in all {
        let mut m = Machine::new();
        m.load_state(&state).unwrap_or_else(|e| panic!("{name}: {e}"));
        m.port = Some(1);
        let mut art = m.drawings();
        assert!(art.sprites[0].bits == [0xA5; 63] && art.letters.len() == 1 && art.screen.signs[500..505] == [4, 18, 1, 23, 14], "{name}");
        let x = m.peek(0xD000);
        m.push_stick(8);
        (0..60).for_each(|_| m.frame());
        assert!(m.peek(0xD000) > x, "{name}");
        // Changed, it starts again with the new one.
        art.sprites[0].bits[0] = 1;
        m.put_drawings(&art).unwrap();
        (0..150).for_each(|_| m.frame());
        assert!(!m.at_editor() && m.bus.ram[14336] == 1, "{name}");
    }
}

/// A tune of one's own that was playing: C, D, E, and a name.
#[test]
fn a_tune_in_a_saved_place_plays_and_can_be_changed() {
    let all: Vec<_> = saves().into_iter().filter(|(n, _)| n.ends_with("-tune")).collect();
    assert!(!all.is_empty());
    for (name, state) in all {
        let mut m = Machine::new();
        m.load_state(&state).unwrap_or_else(|e| panic!("{name}: {e}"));
        let t = c64_core::maker::Tune::of(&m).unwrap();
        assert_eq!(t.name(), "KEPT TUNE", "{name}");
        assert_eq!(m.bus.ram[0x1100..0x1104], [49, 51, 53, 255], "{name}");
        let mut notes = std::collections::HashSet::new();
        for _ in 0..200 {
            m.frame();
            notes.insert(m.bus.ram[0xE4]);
        }
        assert!([48, 50, 52].iter().all(|n| notes.contains(n)), "{name}: {notes:?}");
    }
}
