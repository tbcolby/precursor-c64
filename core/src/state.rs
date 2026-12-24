//! Reading and writing machine state with one list of fields for both, so the
//! two can't disagree.

pub struct State<'a> {
    /// Writing: what has been written. Reading: unused.
    out: Vec<u8>,
    /// Reading: what is left.
    input: Option<&'a [u8]>,
    /// The input ended too early.
    pub short: bool,
}

impl<'a> State<'a> {
    pub fn writer() -> Self { State { out: Vec::new(), input: None, short: false } }

    /// Write into a buffer that was used before.
    pub fn over(mut buffer: Vec<u8>) -> Self {
        buffer.clear();
        State { out: buffer, input: None, short: false }
    }

    pub fn reader(input: &'a [u8]) -> Self { State { out: Vec::new(), input: Some(input), short: false } }

    pub fn finish(self) -> Vec<u8> { self.out }

    /// Was everything there, and nothing more?
    pub fn complete(&self) -> bool { !self.short && self.input.is_none_or(|i| i.is_empty()) }

    pub fn bytes(&mut self, v: &mut [u8]) {
        match &mut self.input {
            None => self.out.extend_from_slice(v),
            Some(i) => match i.split_at_checked(v.len()) {
                Some((a, b)) => {
                    v.copy_from_slice(a);
                    *i = b;
                }
                None => {
                    self.short = true;
                    *i = &[];
                }
            },
        }
    }

    pub fn u8(&mut self, v: &mut u8) { self.bytes(core::slice::from_mut(v)); }

    pub fn u16(&mut self, v: &mut u16) {
        let mut b = v.to_le_bytes();
        self.bytes(&mut b);
        *v = u16::from_le_bytes(b);
    }

    pub fn u32(&mut self, v: &mut u32) {
        let mut b = v.to_le_bytes();
        self.bytes(&mut b);
        *v = u32::from_le_bytes(b);
    }

    pub fn i32(&mut self, v: &mut i32) {
        let mut u = *v as u32;
        self.u32(&mut u);
        *v = u as i32;
    }

    pub fn bool(&mut self, v: &mut bool) {
        let mut b = *v as u8;
        self.u8(&mut b);
        *v = b != 0;
    }
}
