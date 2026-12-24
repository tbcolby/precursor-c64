//! What the program was a moment ago, and before that: every few pictures the whole
//! machine is kept as what is different from the time before. The differences are
//! an exclusive or, so the same one leads back and forth again. When the room is used
//! up, the oldest goes.

use std::collections::VecDeque;

/// Bytes that are the same, inside a stretch of different ones, that aren't worth a new stretch.
const GAP: usize = 4;

pub struct Tape {
    /// The machine at `at`, and room for the next.
    now: Vec<u8>,
    /// Differences one after the other, oldest first, with their length and when they end.
    old: VecDeque<u8>,
    steps: VecDeque<Step>,
    /// Bytes `old` may have.
    room: usize,
    /// How many steps back from the newest we are.
    back: usize,
    /// Where in `old` the difference that led here ends.
    end: usize,
    /// When the oldest was.
    first: u64,
    work: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Step {
    len: u32,
    when: u64,
}

impl Tape {
    /// `room`: bytes for the past, besides two copies of the machine. None if
    /// there isn't that much memory.
    pub fn new(room: usize) -> Option<Self> {
        let mut old = VecDeque::new();
        // In one piece: growing would need it twice for a moment.
        old.try_reserve_exact(room).ok()?;
        Some(Self {
            now: Vec::new(),
            old,
            steps: VecDeque::new(),
            room,
            back: 0,
            end: 0,
            first: 0,
            work: Vec::new(),
        })
    }

    pub fn clear(&mut self) {
        self.now.clear();
        self.old.clear();
        self.steps.clear();
        (self.back, self.end) = (0, 0);
    }

    pub fn is_empty(&self) -> bool { self.now.is_empty() }

    /// The machine as it is now, at the time `when`. Whatever came after the place we went
    /// back to is forgotten. `state` is swapped for a buffer to use again.
    pub fn push(&mut self, state: &mut Vec<u8>, when: u64) {
        self.cut();
        if self.now.len() != state.len() {
            // The first, or another machine.
            self.old.clear();
            self.steps.clear();
            self.end = 0;
            self.first = when;
            std::mem::swap(&mut self.now, state);
            return;
        }
        self.work.clear();
        difference(&self.now, state, &mut self.work);
        std::mem::swap(&mut self.now, state);
        if self.work.len() > self.room {
            self.old.clear();
            self.steps.clear();
            self.end = 0;
            self.first = when;
            return;
        }
        while self.old.len() + self.work.len() > self.room {
            let Some(s) = self.steps.pop_front() else { break };
            self.old.drain(..s.len as usize);
            self.first = s.when;
        }
        self.old.extend(&self.work);
        self.steps.push_back(Step { len: self.work.len() as u32, when });
        self.end = self.old.len();
    }

    /// Here is now: forget what came later.
    pub fn cut(&mut self) {
        self.steps.truncate(self.steps.len() - self.back);
        self.old.truncate(self.end);
        self.back = 0;
    }

    /// The newest was a mistake.
    pub fn take_back(&mut self) {
        self.cut();
        if self.back().is_some() {
            self.cut();
        } else {
            self.now.clear();
        }
    }

    /// One step back. None at the beginning.
    pub fn back(&mut self) -> Option<&[u8]> {
        let i = self.steps.len().checked_sub(self.back + 1)?;
        let from = self.end - self.steps[i].len as usize;
        apply(&mut self.now, self.old.range(from..self.end));
        self.end = from;
        self.back += 1;
        Some(&self.now)
    }

    /// And one forth.
    pub fn forth(&mut self) -> Option<&[u8]> {
        let i = self.steps.len() - self.back;
        let to = self.end + self.steps.get(i)?.len as usize;
        apply(&mut self.now, self.old.range(self.end..to));
        self.end = to;
        self.back -= 1;
        Some(&self.now)
    }

    /// The newest was at this time, now that it is known.
    pub fn set_time(&mut self, when: u64) {
        match self.steps.back_mut() {
            Some(s) => s.when = when,
            None => self.first = when,
        }
    }

    /// The machine where we are.
    pub fn here(&self) -> &[u8] { &self.now }

    /// Times of the oldest, of where we are, and of the newest.
    pub fn times(&self) -> (u64, u64, u64) {
        let when = |n: usize| if n == 0 { self.first } else { self.steps[n - 1].when };
        (self.first, when(self.steps.len() - self.back), when(self.steps.len()))
    }

    /// Steps before and after this place.
    pub fn steps(&self) -> (usize, usize) { (self.steps.len() - self.back, self.back) }

    /// Bytes in use for the past.
    pub fn size(&self) -> usize { self.old.len() + self.steps.len() * std::mem::size_of::<Step>() }
}

/// Stretches: how many bytes to leave alone, how many follow, and those. Numbers have seven bits
/// to a byte, the lowest first.
fn difference(a: &[u8], b: &[u8], out: &mut Vec<u8>) {
    let n = a.len();
    // Word by word over what is the same: most of it is.
    let (a4, b4) = (words(a), words(b));
    let same = |mut i: usize| {
        while i % 4 != 0 && i < n && a[i] == b[i] {
            i += 1;
        }
        if i % 4 == 0 {
            let from = (i / 4).min(a4.len().min(b4.len()));
            i += 4 * a4[from..].iter().zip(&b4[from..]).take_while(|(x, y)| x == y).count();
        }
        while i < n && a[i] == b[i] {
            i += 1;
        }
        i
    };
    let mut last = 0;
    let mut i = same(0);
    while i < n {
        let mut end = i + 1;
        let next = loop {
            while end < n && a[end] != b[end] {
                end += 1;
            }
            let next = same(end);
            if next >= n || next - end > GAP {
                break next;
            }
            end = next + 1;
        };
        number(out, i - last);
        number(out, end - i);
        out.extend(a[i..end].iter().zip(&b[i..end]).map(|(x, y)| x ^ y));
        last = end;
        i = next;
    }
}

/// The same bytes as words, or nothing if they don't lie right for that.
fn words(b: &[u8]) -> &[u32] {
    // SAFETY: any four bytes are a u32, and `align_to` sees to where they lie.
    let (before, words, _) = unsafe { b.align_to::<u32>() };
    if before.is_empty() { words } else { &[] }
}

fn number(out: &mut Vec<u8>, mut v: usize) {
    while v > 127 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}

fn apply<'a>(now: &mut [u8], mut d: impl Iterator<Item = &'a u8>) {
    let mut at = 0;
    let read = |d: &mut dyn Iterator<Item = &'a u8>| {
        let (mut v, mut shift) = (0usize, 0);
        loop {
            let b = *d.next()? as usize;
            v |= (b & 127) << shift;
            shift += 7;
            if b < 128 {
                return Some(v);
            }
        }
    };
    while let Some(skip) = read(&mut d) {
        let Some(len) = read(&mut d) else { return };
        at += skip;
        for _ in 0..len {
            if let (Some(b), Some(x)) = (now.get_mut(at), d.next()) {
                *b ^= x;
            }
            at += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_and_forth_and_another_way() {
        let mut x = 5u32;
        let mut rnd = |n: usize| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 8) as usize % n
        };
        let mut t = Tape::new(4000).unwrap();
        let mut kept: Vec<(u64, Vec<u8>)> = vec![];
        let mut s = vec![0u8; 3001];
        for when in 0..3000u64 {
            for _ in 0..rnd(6) {
                let (at, n) = (rnd(3001), rnd(20));
                s[at..(at + n).min(3001)].iter_mut().for_each(|b| *b = b.wrapping_add((when as u8) | 1));
            }
            t.push(&mut s.clone(), when);
            kept.push((when, s.clone()));
            if rnd(50) == 0 {
                // Go somewhere, compare everything on the way, and go on from there.
                let to = rnd(t.steps().0 + 1);
                let mut at = kept.len() - 1;
                for _ in 0..to {
                    at -= 1;
                    assert!(t.back().unwrap() == kept[at].1);
                    assert_eq!(t.times().1, kept[at].0);
                }
                for _ in 0..rnd(to + 1) {
                    at += 1;
                    assert!(t.forth().unwrap() == kept[at].1);
                }
                assert_eq!(t.steps().1, kept.len() - 1 - at);
                assert_eq!(t.times().2, kept.last().unwrap().0);
                kept.truncate(at + 1);
                s = kept[at].1.clone();
            }
            assert!(t.old.len() <= 4000 && t.old.capacity() < 4100);
        }
        // To the very beginning, and no further.
        let n = t.steps().0;
        assert!(n > 20);
        for k in 0..n {
            assert!(t.back().unwrap() == kept[kept.len() - 2 - k].1);
        }
        assert!(t.back().is_none());
        assert_eq!(t.times().0, t.times().1);
    }

    #[test]
    fn changes_larger_than_the_room_start_again() {
        let mut t = Tape::new(10).unwrap();
        t.push(&mut vec![0; 50], 1);
        t.push(&mut vec![1; 50], 2);
        assert_eq!((t.steps(), t.times()), ((0, 0), (2, 2, 2)));
        assert!(t.back().is_none() && t.forth().is_none() && t.here() == [1; 50]);
    }
}
