//! Saving without losing what was there: every save goes to a new place first
//! and carries a number and a checksum, so after an interrupted write the
//! older one is still found and still good.

/// Where things are kept; the app's is the PDDB.
pub trait Shelf {
    fn read(&self, key: &str) -> Option<Vec<u8>>;
    /// False if it couldn't be written.
    fn write(&self, key: &str, data: &[u8]) -> bool;
    fn delete(&self, key: &str);
}

const MAGIC: [u8; 3] = *b"V1\n";
const HEAD: usize = 11;

/// The two places a save alternates between.
fn places(key: &str) -> [String; 2] { [format!("{key}~a"), format!("{key}~b")] }

fn checksum(number: u32, data: &[u8]) -> u32 {
    // Fletcher's, on bytes: order matters, and it is quick.
    let (mut a, mut b) = (number | 1, number.rotate_left(16) ^ data.len() as u32);
    for &x in data {
        a = a.wrapping_add(x as u32);
        b = b.wrapping_add(a);
    }
    a ^ b.rotate_left(11)
}

fn open(file: &[u8]) -> Option<(u32, &[u8])> {
    let (head, data) = file.split_at_checked(HEAD)?;
    let word = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
    (head[..3] == MAGIC && word(7) == checksum(word(3), data)).then(|| (word(3), data))
}

/// Save `data`. True if it is safely there; if not, the last save still is.
pub fn save(shelf: &impl Shelf, key: &str, data: &[u8]) -> bool {
    let places = places(key);
    let old = places.each_ref().map(|p| shelf.read(p).and_then(|f| open(&f).map(|(n, _)| n)));
    let newest = match old {
        [Some(a), Some(b)] => (b.wrapping_sub(a) as i32 > 0) as usize,
        [None, Some(_)] => 1,
        _ => 0,
    };
    let into = if old == [None, None] { 0 } else { 1 - newest };
    let number = old[newest].map_or(1, |n| n.wrapping_add(1));
    let mut file = Vec::with_capacity(HEAD + data.len());
    file.extend_from_slice(&MAGIC);
    file.extend_from_slice(&number.to_le_bytes());
    file.extend_from_slice(&checksum(number, data).to_le_bytes());
    file.extend_from_slice(data);
    if !shelf.write(&places[into], &file) {
        return false;
    }
    shelf.delete(&places[1 - into]);
    true
}

/// The last thing saved, if any of it is good.
pub fn load(shelf: &impl Shelf, key: &str) -> Option<Vec<u8>> {
    let files = places(key).map(|p| shelf.read(&p));
    let good = files.iter().flatten().filter_map(|f| open(f));
    good.reduce(|a, b| if b.0.wrapping_sub(a.0) as i32 > 0 { b } else { a }).map(|(_, d)| d.to_vec())
}

pub fn delete(shelf: &impl Shelf, key: &str) {
    for p in places(key) {
        shelf.delete(&p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    /// Storage that loses power after so many bytes.
    #[derive(Default)]
    struct Memory {
        files: RefCell<HashMap<String, Vec<u8>>>,
        left: Cell<Option<usize>>,
    }

    impl Shelf for Memory {
        fn read(&self, key: &str) -> Option<Vec<u8>> { self.files.borrow().get(key).cloned() }

        fn write(&self, key: &str, data: &[u8]) -> bool {
            let n = self.left.get().map_or(data.len(), |l| l.min(data.len()));
            // As the PDDB: the old one goes first.
            self.files.borrow_mut().insert(key.into(), data[..n].to_vec());
            n == data.len()
        }

        fn delete(&self, key: &str) {
            if self.left.get().is_none() {
                self.files.borrow_mut().remove(key);
            }
        }
    }

    #[test]
    fn saves_and_replaces() {
        let m = Memory::default();
        assert_eq!(load(&m, "x"), None);
        for i in 0..5u8 {
            assert!(save(&m, "x", &[i; 100]));
            assert_eq!(load(&m, "x"), Some(vec![i; 100]));
            assert_eq!(m.files.borrow().len(), 1);
        }
        delete(&m, "x");
        assert_eq!(load(&m, "x"), None);
    }

    #[test]
    fn an_interrupted_save_keeps_the_last_one() {
        for already in 1..4u8 {
            for cut in 0..=60 {
                let m = Memory::default();
                for i in 0..already {
                    save(&m, "x", &[i; 50]);
                }
                m.left.set(Some(cut));
                let done = save(&m, "x", &[9; 50]);
                let now = load(&m, "x").unwrap();
                assert_eq!(now, if done { [9; 50] } else { [already - 1; 50] }, "cut after {cut}");
                m.left.set(None);
                assert!(save(&m, "x", &[7; 50]));
                assert_eq!((load(&m, "x"), m.files.borrow().len()), (Some(vec![7; 50]), 1));
            }
        }
    }
}
