//! MOS 6502/6510 CPU: all 151 legal opcodes with NMOS decimal mode, and the
//! undocumented ones programs use. JAM opcodes halt the CPU.
//!
//! [`Cpu::run`] executes until a given time with the registers held in locals,
//! which is what makes it fast: on the device every load and store counts.
//! Time is a cycle count (`clock`) that the caller may rebase between runs.
//!
//! Modelled: page-cross and branch penalties, the double write of
//! read-modify-write instructions on I/O (programs acknowledge interrupts with
//! `ASL $D019`), and the one-instruction delay after `CLI` and `PLP`.
//! Not modelled: the other dummy reads. The unstable opcodes (ANE, LXA, SHA,
//! SHX, SHY, TAS, LAS) use the usual formulas with the constant $EE.

const FLAG_C: u32 = 0x01;
const FLAG_Z: u32 = 0x02;
const FLAG_I: u32 = 0x04;
const FLAG_D: u32 = 0x08;
const FLAG_B: u32 = 0x10;
const FLAG_U: u32 = 0x20;
const FLAG_V: u32 = 0x40;
const FLAG_N: u32 = 0x80;

/// Cycles per opcode, without page crossings or taken branches.
#[rustfmt::skip]
static CYCLES: [u8; 256] = [
    7,6,2,8,3,3,5,5,3,2,2,2,4,4,6,6, 2,5,2,8,4,4,6,6,2,4,2,7,4,4,7,7,
    6,6,2,8,3,3,5,5,4,2,2,2,4,4,6,6, 2,5,2,8,4,4,6,6,2,4,2,7,4,4,7,7,
    6,6,2,8,3,3,5,5,3,2,2,2,3,4,6,6, 2,5,2,8,4,4,6,6,2,4,2,7,4,4,7,7,
    6,6,2,8,3,3,5,5,4,2,2,2,5,4,6,6, 2,5,2,8,4,4,6,6,2,4,2,7,4,4,7,7,
    2,6,2,6,3,3,3,3,2,2,2,2,4,4,4,4, 2,6,2,6,4,4,4,4,2,5,2,5,5,5,5,5,
    2,6,2,6,3,3,3,3,2,2,2,2,4,4,4,4, 2,5,2,5,4,4,4,4,2,4,2,4,4,4,4,4,
    2,6,2,8,3,3,5,5,2,2,2,2,4,4,6,6, 2,5,2,8,4,4,6,6,2,4,2,7,4,4,7,7,
    2,6,2,8,3,3,5,5,2,2,2,2,4,4,6,6, 2,5,2,8,4,4,6,6,2,4,2,7,4,4,7,7,
];

/// Cycles of an instruction, without those for crossing a page or branching.
pub fn cycles(op: u8) -> i32 { CYCLES[op as usize] as i32 }

/// In which of its cycles an instruction writes, a bit for each.
pub fn writes(op: u8) -> u8 {
    let last = 1u8 << (CYCLES[op as usize] - 1);
    match op {
        0x00 => 0b0001_1100,
        0x20 => 0b0001_1000,
        0x08 | 0x48 => last,
        // Stores.
        0x81 | 0x83..=0x87 | 0x8C..=0x8F | 0x91 | 0x93..=0x97 | 0x99 | 0x9B..=0x9F => last,
        // Reads that end in 2 or A and have no address, and all that change memory.
        _ if op & 0x1F == 0x0A || op & 0x1F == 0x1A || op & 0x1F == 0x02 || op & 0x1F == 0x12 || op & 0xE0 == 0x80 || op & 0xE0 == 0xA0 => 0,
        _ if op & 3 == 2 && op & 0xF != 0x2 || op & 3 == 3 && op & 0x1F != 0x0B => last | last >> 1,
        _ => 0,
    }
}

/// What the CPU is wired to.
pub trait MemAccess {
    /// `now` is the time of the access, for chips whose registers depend on it.
    fn read(&mut self, addr: u16, now: i32) -> u8;
    /// Returns true if the write reached a chip, so [`MemAccess::limit`] may have changed.
    fn write(&mut self, addr: u16, val: u8, now: i32) -> bool;
    /// The first of a read-modify-write instruction's two writes; matters for chips only.
    fn write_back(&mut self, _addr: u16, _old: u8, _now: i32) {}
    /// Where the instruction at `pc` is: pass this, +1 and +2 to [`MemAccess::byte`].
    fn code(&mut self, pc: u16) -> usize;
    fn byte(&self, at: usize) -> u8;
    /// Zero page and stack ($0000-$01FF).
    fn low(&mut self, addr: u16) -> u8 { self.read(addr, 0) }
    fn set_low(&mut self, addr: u16, val: u8) { self.write(addr, val, 0); }
    /// The latest time `run` may go on to, after a chip was written to.
    fn limit(&self) -> i32 { i32::MAX }
    /// Is the interrupt line pulled?
    fn irq_line(&self) -> bool { false }
    /// Until when a loop from `from` to the end of the branch before `to` does the
    /// same each time round, given that nothing changed between `since` and
    /// `now`. `now` if that isn't certain.
    fn still_until(&mut self, _from: u16, _to: u16, _since: i32, now: i32) -> i32 { now }
}

pub struct Cpu {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub sp: u8,
    pub pc: u16,
    pub p: u8,
    /// Time in cycles. The machine takes a frame's worth off once per frame.
    pub clock: i32,
    /// Set by a JAM opcode (or by the shell); `run` then does nothing.
    pub halted: bool,
    /// Last executed opcode (shown when halted).
    pub last_opcode: u8,
    /// Address of the instruction that halted the CPU.
    pub halt_pc: u16,
    /// `CLI` or `PLP` let a waiting interrupt in after one more instruction,
    /// even if that one is `SEI`.
    pub irq_due: bool,
}

impl Default for Cpu {
    fn default() -> Self { Self::new() }
}

/// ADC: (result, carry, overflow, nz).
#[inline(never)]
fn adc_decimal(a: u32, v: u32, c: u32) -> (u32, u32, u32, u32) {
    // NMOS decimal mode (6502.org "Decimal Mode" appendix A): Z comes from the
    // binary sum, N and V from the intermediate result.
    let mut lo = (a & 0x0F) + (v & 0x0F) + c;
    if lo >= 0x0A {
        lo = ((lo + 0x06) & 0x0F) + 0x10;
    }
    let mut t = (a & 0xF0) + (v & 0xF0) + lo;
    let nz = ((a + v + c) & 0xFF != 0) as u32 | (t & 0x80) << 1;
    let ov = !(a ^ v) & (a ^ t) & 0x80;
    if t >= 0xA0 {
        t += 0x60;
    }
    (t & 0xFF, (t > 0xFF) as u32, ov, nz)
}

#[inline(never)]
fn sbc_decimal(a: u32, v: u32, c: u32) -> u32 {
    let (a, v, borrow) = (a as i32, v as i32, 1 - c as i32);
    let mut lo = (a & 0x0F) - (v & 0x0F) - borrow;
    if lo < 0 {
        lo = ((lo - 0x06) & 0x0F) - 0x10;
    }
    let mut t = (a & 0xF0) - (v & 0xF0) + lo;
    if t < 0 {
        t -= 0x60;
    }
    t as u32 & 0xFF
}

impl Cpu {
    pub fn new() -> Self {
        Cpu {
            a: 0,
            x: 0,
            y: 0,
            sp: 0xFD,
            pc: 0,
            p: (FLAG_U | FLAG_I) as u8,
            clock: 0,
            halted: false,
            last_opcode: 0,
            halt_pc: 0,
            irq_due: false,
        }
    }

    pub fn reset<M: MemAccess>(&mut self, mem: &mut M) {
        *self = Cpu { clock: self.clock, ..Cpu::new() };
        self.pc = self.vector(mem, 0xFFFC);
    }

    /// Execute one instruction, return the cycles it took.
    pub fn step<M: MemAccess>(&mut self, mem: &mut M) -> u32 {
        if self.halted {
            return 1;
        }
        let start = self.clock;
        self.run(mem, start + 1);
        (self.clock - start) as u32
    }

    fn vector<M: MemAccess>(&mut self, mem: &mut M, at: u16) -> u16 {
        let lo = mem.read(at, self.clock) as u16;
        lo | (mem.read(at + 1, self.clock) as u16) << 8
    }

    fn interrupt<M: MemAccess>(&mut self, mem: &mut M, vector: u16) {
        let p = (self.p | FLAG_U as u8) & !(FLAG_B as u8);
        for b in [(self.pc >> 8) as u8, self.pc as u8, p] {
            mem.set_low(0x0100 | self.sp as u16, b);
            self.sp = self.sp.wrapping_sub(1);
        }
        self.p |= FLAG_I as u8;
        self.irq_due = false;
        self.pc = self.vector(mem, vector);
        self.clock += 7;
    }

    pub fn nmi<M: MemAccess>(&mut self, mem: &mut M) { self.interrupt(mem, 0xFFFA); }

    /// Take a maskable interrupt, unless they are masked.
    pub fn irq<M: MemAccess>(&mut self, mem: &mut M) {
        if self.p & FLAG_I as u8 == 0 || self.irq_due {
            self.interrupt(mem, 0xFFFE);
        }
    }

    /// Execute instructions until `limit` (or the bus's own limit after a chip
    /// was written to). Always at least one, unless the time has already come.
    pub fn run<M: MemAccess>(&mut self, mem: &mut M, mut limit: i32) {
        if self.halted {
            return;
        }
        let (mut a, mut x, mut y, mut sp) = (self.a as u32, self.x as u32, self.y as u32, self.sp as u32);
        let mut pc = self.pc as u32;
        let mut clk = self.clock;
        // Flags: carry 0 or 1; overflow zero or not; `nz` is zero in its low
        // byte for Z and has bit 7 or 8 set for N; `rest` holds I and D.
        let p = self.p as u32;
        let mut c = p & FLAG_C;
        let mut v = p & FLAG_V;
        let mut nz = (p & FLAG_Z ^ FLAG_Z) | (p & FLAG_N) << 1;
        let mut rest = p & (FLAG_I | FLAG_D);
        let mut at: usize;
        let mut op: u32 = self.last_opcode as u32;
        // The last loop: where its branch ends, the registers there, and when.
        let mut idle = (u32::MAX, (0, 0), 0);

        macro_rules! op8 { () => {{ pc += 2; mem.byte(at + 1) as u32 }}; }
        macro_rules! op16 { () => {{ pc += 3; mem.byte(at + 1) as u32 | (mem.byte(at + 2) as u32) << 8 }}; }
        macro_rules! arg16 { () => { mem.byte(at + 1) as u32 | (mem.byte(at + 2) as u32) << 8 }; }
        macro_rules! low16 { ($z:expr) => {{ let z = $z; mem.low(z as u16) as u32 | (mem.low((z + 1 & 0xFF) as u16) as u32) << 8 }}; }
        // Effective addresses. The `r` forms add the cycle for crossing a page.
        macro_rules! cross { ($base:expr, $i:expr) => {{ let b = $base; let e = b + $i; clk += ((b ^ e) >> 8 & 1) as i32; e & 0xFFFF }}; }
        macro_rules! zpx { () => { op8!() + x & 0xFF }; }
        macro_rules! zpy { () => { op8!() + y & 0xFF }; }
        macro_rules! abx { () => { op16!() + x & 0xFFFF }; }
        macro_rules! aby { () => { op16!() + y & 0xFFFF }; }
        macro_rules! abxr { () => { cross!(op16!(), x) }; }
        macro_rules! abyr { () => { cross!(op16!(), y) }; }
        macro_rules! izx { () => {{ let z = op8!() + x & 0xFF; low16!(z) }}; }
        macro_rules! izy { () => {{ let z = op8!(); low16!(z) + y & 0xFFFF }}; }
        macro_rules! izyr { () => {{ let z = op8!(); cross!(low16!(z), y) }}; }
        macro_rules! zp { ($e:expr) => {{ let e = $e; mem.low(e as u16) as u32 }}; }
        macro_rules! rd { ($e:expr) => {{ let e = $e; mem.read(e as u16, clk - 1) as u32 }}; }
        macro_rules! szp { ($e:expr, $v:expr) => {{ let e = $e; mem.set_low(e as u16, $v as u8) }}; }
        macro_rules! wr { ($e:expr, $v:expr) => {{ let e = $e; if mem.write(e as u16, $v as u8, clk - 1) { limit = mem.limit(); } }}; }
        macro_rules! push { ($v:expr) => {{ mem.set_low((0x100 | sp) as u16, $v as u8); sp = sp.wrapping_sub(1) & 0xFF; }}; }
        macro_rules! pull { () => {{ sp = sp + 1 & 0xFF; mem.low((0x100 | sp) as u16) as u32 }}; }
        macro_rules! flags { () => { c | v & FLAG_V | rest | FLAG_U | ((nz & 0xFF == 0) as u32) << 1 | if nz & 0x180 != 0 { FLAG_N } else { 0 } }; }
        macro_rules! set_flags { ($p:expr) => {{ let p = $p; c = p & FLAG_C; v = p & FLAG_V; nz = (p & FLAG_Z ^ FLAG_Z) | (p & FLAG_N) << 1; rest = p & (FLAG_I | FLAG_D); }}; }

        macro_rules! lda { ($v:expr) => {{ a = $v; nz = a; }}; }
        macro_rules! ldx { ($v:expr) => {{ x = $v; nz = x; }}; }
        macro_rules! ldy { ($v:expr) => {{ y = $v; nz = y; }}; }
        macro_rules! ora { ($v:expr) => {{ a |= $v; nz = a; }}; }
        macro_rules! and { ($v:expr) => {{ a &= $v; nz = a; }}; }
        macro_rules! eor { ($v:expr) => {{ a ^= $v; nz = a; }}; }
        macro_rules! cmp { ($r:expr, $v:expr) => {{ let t = $r + 0x100 - $v; c = t >> 8; nz = t & 0xFF; }}; }
        macro_rules! adc { ($v:expr) => {{
            let m = $v;
            if rest & FLAG_D == 0 {
                let t = a + m + c;
                v = (a ^ t) & (m ^ t) & 0x80;
                c = t >> 8;
                a = t & 0xFF;
                nz = a;
            } else {
                (a, c, v, nz) = adc_decimal(a, m, c);
            }
            v >>= 1;
        }}; }
        macro_rules! sbc { ($v:expr) => {{
            let m = $v;
            let t = a + 0xFF - m + c;
            let r = if rest & FLAG_D == 0 { t & 0xFF } else { sbc_decimal(a, m, c) };
            // All flags come from the binary result, also in decimal mode (NMOS).
            v = ((a ^ t) & (a ^ m) & 0x80) >> 1;
            c = t >> 8;
            nz = t & 0xFF;
            a = r;
        }}; }
        macro_rules! bit { ($v:expr) => {{ let m = $v; nz = a & m | (m & 0x80) << 1; v = m & FLAG_V; }}; }
        macro_rules! asl { ($v:expr) => {{ let t = $v << 1; c = t >> 8; nz = t & 0xFF; nz }}; }
        macro_rules! lsr { ($v:expr) => {{ let t = $v; c = t & 1; nz = t >> 1; nz }}; }
        macro_rules! rol { ($v:expr) => {{ let t = $v << 1 | c; c = t >> 8; nz = t & 0xFF; nz }}; }
        macro_rules! ror { ($v:expr) => {{ let t = $v | c << 8; c = t & 1; nz = t >> 1; nz }}; }
        macro_rules! inc { ($v:expr) => {{ nz = $v + 1 & 0xFF; nz }}; }
        macro_rules! dec { ($v:expr) => {{ nz = $v.wrapping_sub(1) & 0xFF; nz }}; }
        // Read, change, write: on the zero page and stack, and anywhere.
        macro_rules! mzp { ($f:ident, $e:expr) => {{ let e = $e; let t = zp!(e); let r = $f!(t); szp!(e, r); r }}; }
        macro_rules! mem { ($f:ident, $e:expr) => {{
            let e = $e;
            let t = mem.read(e as u16, clk - 3) as u32;
            let r = $f!(t);
            mem.write_back(e as u16, t as u8, clk - 2);
            wr!(e, r);
            r
        }}; }
        macro_rules! branch { ($cond:expr) => {{
            pc += 2;
            if $cond {
                let t = pc.wrapping_add(mem.byte(at + 1) as i8 as u32) & 0xFFFF;
                clk += 1 + ((t ^ pc) >> 8 & 1) as i32;
                if t < pc {
                    // Round a loop: if nothing at all has changed since the
                    // last time, and nothing it reads can, skip ahead.
                    let regs = (a | x << 8 | y << 16 | c << 24, nz | v << 16);
                    if idle.0 == pc && idle.1 == regs && clk < limit {
                        let period = clk - idle.2;
                        let still = mem.still_until(t as u16, pc as u16, idle.2, clk).min(limit);
                        clk += (still - clk) / period * period;
                    }
                    idle = (pc, regs, clk);
                }
                pc = t;
            }
        }}; }
        // SHA, SHX, SHY, TAS: the value is ANDed with the base's high byte plus one.
        macro_rules! sh { ($base:expr, $i:expr, $v:expr) => {{ let b = $base; wr!(b + $i & 0xFFFF, $v & (b >> 8) + 1); }}; }

        while clk < limit {
            pc &= 0xFFFF;
            at = mem.code(pc as u16);
            op = mem.byte(at) as u32;
            clk += CYCLES[op as usize] as i32;
            match op as u8 {
                0xA9 => lda!(op8!()), 0xA5 => lda!(zp!(op8!())), 0xB5 => lda!(zp!(zpx!())), 0xAD => lda!(rd!(op16!())),
                0xBD => lda!(rd!(abxr!())), 0xB9 => lda!(rd!(abyr!())), 0xA1 => lda!(rd!(izx!())), 0xB1 => lda!(rd!(izyr!())),
                0xA2 => ldx!(op8!()), 0xA6 => ldx!(zp!(op8!())), 0xB6 => ldx!(zp!(zpy!())), 0xAE => ldx!(rd!(op16!())), 0xBE => ldx!(rd!(abyr!())),
                0xA0 => ldy!(op8!()), 0xA4 => ldy!(zp!(op8!())), 0xB4 => ldy!(zp!(zpx!())), 0xAC => ldy!(rd!(op16!())), 0xBC => ldy!(rd!(abxr!())),

                0x85 => szp!(op8!(), a), 0x95 => szp!(zpx!(), a), 0x8D => wr!(op16!(), a), 0x9D => wr!(abx!(), a),
                0x99 => wr!(aby!(), a), 0x81 => wr!(izx!(), a), 0x91 => wr!(izy!(), a),
                0x86 => szp!(op8!(), x), 0x96 => szp!(zpy!(), x), 0x8E => wr!(op16!(), x),
                0x84 => szp!(op8!(), y), 0x94 => szp!(zpx!(), y), 0x8C => wr!(op16!(), y),

                0x09 => ora!(op8!()), 0x05 => ora!(zp!(op8!())), 0x15 => ora!(zp!(zpx!())), 0x0D => ora!(rd!(op16!())),
                0x1D => ora!(rd!(abxr!())), 0x19 => ora!(rd!(abyr!())), 0x01 => ora!(rd!(izx!())), 0x11 => ora!(rd!(izyr!())),
                0x29 => and!(op8!()), 0x25 => and!(zp!(op8!())), 0x35 => and!(zp!(zpx!())), 0x2D => and!(rd!(op16!())),
                0x3D => and!(rd!(abxr!())), 0x39 => and!(rd!(abyr!())), 0x21 => and!(rd!(izx!())), 0x31 => and!(rd!(izyr!())),
                0x49 => eor!(op8!()), 0x45 => eor!(zp!(op8!())), 0x55 => eor!(zp!(zpx!())), 0x4D => eor!(rd!(op16!())),
                0x5D => eor!(rd!(abxr!())), 0x59 => eor!(rd!(abyr!())), 0x41 => eor!(rd!(izx!())), 0x51 => eor!(rd!(izyr!())),
                0x69 => adc!(op8!()), 0x65 => adc!(zp!(op8!())), 0x75 => adc!(zp!(zpx!())), 0x6D => adc!(rd!(op16!())),
                0x7D => adc!(rd!(abxr!())), 0x79 => adc!(rd!(abyr!())), 0x61 => adc!(rd!(izx!())), 0x71 => adc!(rd!(izyr!())),
                0xE9 | 0xEB => sbc!(op8!()), 0xE5 => sbc!(zp!(op8!())), 0xF5 => sbc!(zp!(zpx!())), 0xED => sbc!(rd!(op16!())),
                0xFD => sbc!(rd!(abxr!())), 0xF9 => sbc!(rd!(abyr!())), 0xE1 => sbc!(rd!(izx!())), 0xF1 => sbc!(rd!(izyr!())),
                0xC9 => cmp!(a, op8!()), 0xC5 => cmp!(a, zp!(op8!())), 0xD5 => cmp!(a, zp!(zpx!())), 0xCD => cmp!(a, rd!(op16!())),
                0xDD => cmp!(a, rd!(abxr!())), 0xD9 => cmp!(a, rd!(abyr!())), 0xC1 => cmp!(a, rd!(izx!())), 0xD1 => cmp!(a, rd!(izyr!())),
                0xE0 => cmp!(x, op8!()), 0xE4 => cmp!(x, zp!(op8!())), 0xEC => cmp!(x, rd!(op16!())),
                0xC0 => cmp!(y, op8!()), 0xC4 => cmp!(y, zp!(op8!())), 0xCC => cmp!(y, rd!(op16!())),
                0x24 => bit!(zp!(op8!())), 0x2C => bit!(rd!(op16!())),

                0xAA => { pc += 1; ldx!(a) } 0xA8 => { pc += 1; ldy!(a) } 0x8A => { pc += 1; lda!(x) } 0x98 => { pc += 1; lda!(y) }
                0xBA => { pc += 1; ldx!(sp) } 0x9A => { pc += 1; sp = x }
                0xE8 => { pc += 1; x = inc!(x) } 0xC8 => { pc += 1; y = inc!(y) }
                0xCA => { pc += 1; x = dec!(x) } 0x88 => { pc += 1; y = dec!(y) }
                0x0A => { pc += 1; a = asl!(a) } 0x4A => { pc += 1; a = lsr!(a) } 0x2A => { pc += 1; a = rol!(a) } 0x6A => { pc += 1; a = ror!(a) }

                0x06 => { mzp!(asl, op8!()); } 0x16 => { mzp!(asl, zpx!()); } 0x0E => { mem!(asl, op16!()); } 0x1E => { mem!(asl, abx!()); }
                0x46 => { mzp!(lsr, op8!()); } 0x56 => { mzp!(lsr, zpx!()); } 0x4E => { mem!(lsr, op16!()); } 0x5E => { mem!(lsr, abx!()); }
                0x26 => { mzp!(rol, op8!()); } 0x36 => { mzp!(rol, zpx!()); } 0x2E => { mem!(rol, op16!()); } 0x3E => { mem!(rol, abx!()); }
                0x66 => { mzp!(ror, op8!()); } 0x76 => { mzp!(ror, zpx!()); } 0x6E => { mem!(ror, op16!()); } 0x7E => { mem!(ror, abx!()); }
                0xE6 => { mzp!(inc, op8!()); } 0xF6 => { mzp!(inc, zpx!()); } 0xEE => { mem!(inc, op16!()); } 0xFE => { mem!(inc, abx!()); }
                0xC6 => { mzp!(dec, op8!()); } 0xD6 => { mzp!(dec, zpx!()); } 0xCE => { mem!(dec, op16!()); } 0xDE => { mem!(dec, abx!()); }

                0xD0 => branch!(nz & 0xFF != 0), 0xF0 => branch!(nz & 0xFF == 0), 0x90 => branch!(c == 0), 0xB0 => branch!(c != 0),
                0x10 => branch!(nz & 0x180 == 0), 0x30 => branch!(nz & 0x180 != 0), 0x50 => branch!(v == 0), 0x70 => branch!(v != 0),
                0x4C => {
                    let t = op16!();
                    if t + 3 == pc && clk < limit {
                        // JMP to itself: nothing can change before the next event.
                        clk += (limit - clk + 2) / 3 * 3;
                    }
                    pc = t;
                }
                0x6C => {
                    let t = arg16!(); // the high byte comes from the same page
                    pc = rd!(t) | rd!(t & 0xFF00 | (t + 1) & 0xFF) << 8;
                }
                0x20 => {
                    let t = op16!();
                    let r = pc - 1;
                    push!(r >> 8);
                    push!(r);
                    pc = t;
                }
                0x60 => { pc = pull!(); pc = (pc | pull!() << 8) + 1; }
                0x40 => {
                    let f = pull!();
                    set_flags!(f);
                    pc = pull!();
                    pc |= pull!() << 8;
                    if rest & FLAG_I == 0 && mem.irq_line() {
                        limit = clk;
                    }
                }
                0x00 => {
                    pc += 2; // skips a padding byte
                    push!(pc >> 8);
                    push!(pc);
                    push!(flags!() | FLAG_B);
                    rest |= FLAG_I;
                    pc = rd!(0xFFFE) | rd!(0xFFFF) << 8;
                }
                0x48 => { pc += 1; push!(a) }
                0x08 => { pc += 1; push!(flags!() | FLAG_B) }
                0x68 => { pc += 1; lda!(pull!()) }
                0x28 | 0x58 => {
                    pc += 1;
                    let was = rest & FLAG_I;
                    if op == 0x28 {
                        let f = pull!();
                        set_flags!(f);
                    } else {
                        rest &= !FLAG_I;
                    }
                    if was != 0 && rest & FLAG_I == 0 && mem.irq_line() {
                        self.irq_due = true; // after the next instruction
                        limit = clk + 1;
                    }
                }
                0x18 => { pc += 1; c = 0 } 0x38 => { pc += 1; c = 1 } 0x78 => { pc += 1; rest |= FLAG_I }
                0xB8 => { pc += 1; v = 0 } 0xD8 => { pc += 1; rest &= !FLAG_D } 0xF8 => { pc += 1; rest |= FLAG_D }
                0xEA => {
                    pc += 1;
                    // They often come in rows, to fill time.
                    while mem.byte(at + 1) == 0xEA && clk < limit && pc & 0xFFF != 0 {
                        (at, pc, clk) = (at + 1, pc + 1, clk + 2);
                    }
                }
                0x1A | 0x3A | 0x5A | 0x7A | 0xDA | 0xFA => pc += 1,

                // Undocumented: NOPs that fetch operands.
                0x80 | 0x82 | 0x89 | 0xC2 | 0xE2 | 0x04 | 0x44 | 0x64 | 0x14 | 0x34 | 0x54 | 0x74 | 0xD4 | 0xF4 => pc += 2,
                0x0C => pc += 3,
                0x1C | 0x3C | 0x5C | 0x7C | 0xDC | 0xFC => { rd!(abxr!()); }
                // LAX, SAX
                0xA7 => { lda!(zp!(op8!())); x = a } 0xB7 => { lda!(zp!(zpy!())); x = a } 0xAF => { lda!(rd!(op16!())); x = a }
                0xBF => { lda!(rd!(abyr!())); x = a } 0xA3 => { lda!(rd!(izx!())); x = a } 0xB3 => { lda!(rd!(izyr!())); x = a }
                0x87 => szp!(op8!(), a & x), 0x97 => szp!(zpy!(), a & x), 0x8F => wr!(op16!(), a & x), 0x83 => wr!(izx!(), a & x),
                // A shift or count on memory combined with an operation on A.
                0x07 | 0x17 | 0x0F | 0x1F | 0x1B | 0x03 | 0x13 | 0x27 | 0x37 | 0x2F | 0x3F | 0x3B | 0x23 | 0x33 | 0x47 | 0x57 | 0x4F
                | 0x5F | 0x5B | 0x43 | 0x53 | 0x67 | 0x77 | 0x6F | 0x7F | 0x7B | 0x63 | 0x73 | 0xC7 | 0xD7 | 0xCF | 0xDF | 0xDB | 0xC3
                | 0xD3 | 0xE7 | 0xF7 | 0xEF | 0xFF | 0xFB | 0xE3 | 0xF3 => {
                    let e = match op >> 2 & 7 {
                        0 => izx!(),
                        1 => op8!(),
                        3 => op16!(),
                        4 => izy!(),
                        5 => zpx!(),
                        6 => aby!(),
                        _ => abx!(),
                    };
                    match op >> 5 {
                        0 => { let r = mem!(asl, e); ora!(r) }
                        1 => { let r = mem!(rol, e); and!(r) }
                        2 => { let r = mem!(lsr, e); eor!(r) }
                        3 => { let r = mem!(ror, e); adc!(r) }
                        6 => { let r = mem!(dec, e); cmp!(a, r) }
                        _ => { let r = mem!(inc, e); sbc!(r) }
                    }
                }
                0x0B | 0x2B => { and!(op8!()); c = a >> 7 }
                0x4B => { a &= op8!(); a = lsr!(a) }
                0x6B => {
                    let t = a & op8!();
                    a = t >> 1 | c << 7;
                    nz = a;
                    v = (a << 1 ^ a) << 1 & 0x80;
                    v >>= 1;
                    if rest & FLAG_D == 0 {
                        c = a >> 6 & 1;
                    } else {
                        if (t & 0x0F) + (t & 1) > 5 {
                            a = a & 0xF0 | (a + 6) & 0x0F;
                        }
                        c = ((t & 0xF0) + (t & 0x10) > 0x50) as u32;
                        if c != 0 {
                            a = (a + 0x60) & 0xFF;
                        }
                    }
                }
                0xCB => { let r = a & x; cmp!(r, op8!()); x = nz }
                0x8B => lda!((a | 0xEE) & x & op8!()),
                0xAB => { lda!((a | 0xEE) & op8!()); x = a }
                0x93 => { let z = op8!(); sh!(low16!(z), y, a & x) }
                0x9F => sh!(op16!(), y, a & x),
                0x9C => sh!(op16!(), x, y),
                0x9E => sh!(op16!(), y, x),
                0x9B => { sp = a & x; sh!(op16!(), y, sp) }
                0xBB => { sp &= rd!(abyr!()); lda!(sp); x = sp }

                0x02 | 0x12 | 0x22 | 0x32 | 0x42 | 0x52 | 0x62 | 0x72 | 0x92 | 0xB2 | 0xD2 | 0xF2 => {
                    self.halted = true; // and stays on the JAM
                    self.halt_pc = pc as u16;
                    break;
                }
            }
        }
        self.a = a as u8;
        self.x = x as u8;
        self.y = y as u8;
        self.sp = sp as u8;
        self.pc = pc as u16;
        self.p = flags!() as u8;
        self.clock = clk;
        self.last_opcode = op as u8;
    }
}
