//! Run a .prg and save its picture, for looking at a program without a device:
//!
//! `cargo run --example shots -- game.prg out.pgm port keys`
//!
//! `keys` is a list of `frames:what`: run so many frames, then press u, d, l,
//! r (stick), f (fire) or any other character (keyboard); `!` saves the picture
//! as out.pgm.N.

use c64_core::machine::{Machine, HEIGHT, WIDTH};
use c64_core::memory::joy;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [prg, out, port, keys] = args.as_slice() else { panic!("shots game.prg out.pgm port keys") };
    let mut m = Machine::new();
    m.launch_prg(&std::fs::read(prg).unwrap()).unwrap();
    m.port = port.parse().ok();
    let mut n = 0;
    for k in keys.split_whitespace() {
        let (frames, what) = k.split_once(':').unwrap();
        for _ in 0..frames.parse::<u32>().unwrap() {
            m.frame();
        }
        for c in what.chars() {
            match c {
                'u' => m.push_stick(joy::UP),
                'd' => m.push_stick(joy::DOWN),
                'l' => m.push_stick(joy::LEFT),
                'r' => m.push_stick(joy::RIGHT),
                'f' => m.push_stick(joy::FIRE),
                '!' => {
                    let mut pgm = format!("P5 {WIDTH} {HEIGHT} 255\n").into_bytes();
                    let fb = m.framebuffer();
                    pgm.extend((0..WIDTH * HEIGHT).map(|i| if fb[i / 8] >> (7 - i % 8) & 1 != 0 { 255 } else { 0 }));
                    std::fs::write(format!("{out}.{n}"), pgm).unwrap();
                    n += 1;
                }
                c => {
                    m.press_char(c);
                }
            }
        }
    }
    if let Some(why) = m.halt_reason() {
        println!("{why}");
    }
    println!("pc {:04X}", m.cpu.pc);
}
