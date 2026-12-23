//! Pack the games in core/games (`cargo run --release --example pack`):
//! every NAME.prg becomes NAME.lz, which is what goes into the app.
use std::path::Path;

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("games");
    for e in std::fs::read_dir(&dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "prg") {
            let (plain, to) = (std::fs::read(&p).unwrap(), p.with_extension("lz"));
            let packed = c64_core::lz::compress(&plain);
            println!("{}: {} bytes, packed {}", p.file_stem().unwrap().to_string_lossy(), plain.len(), packed.len());
            std::fs::write(to, packed).unwrap();
        }
    }
}
