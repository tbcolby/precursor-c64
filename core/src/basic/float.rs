//! Numbers as BASIC has them: five bytes, 32 bits of them the digits, and its
//! functions, worked out from sums, products and quotients only.

use core::f64::consts::{FRAC_PI_2, LN_2, SQRT_2, TAU};

/// The largest number is just below this, 2 to the 127.
const TOP: f64 = 170_141_183_460_469_231_731_687_303_715_884_105_728.0;

/// Round to the 32 bits that a number keeps. None if it is too large.
pub fn fit(x: f64) -> Option<f64> {
    // 21 of the 52 bits after the point go.
    let r = f64::from_bits((x.to_bits() + (1 << 20)) & !((1 << 21) - 1));
    if !x.is_finite() || r.abs() >= TOP {
        None
    } else if r.abs() < 1.0 / TOP / 2.0 {
        Some(0.0)
    } else {
        Some(r)
    }
}

/// The exponent and what is left, 0.5 to 1.
fn split(x: f64) -> (i32, f64) {
    let e = (x.to_bits() >> 52 & 0x7FF) as i32 - 1022;
    (e, scale(x, -e))
}

/// Times 2 to the n, within what f64 holds.
fn scale(x: f64, n: i32) -> f64 { x * f64::from_bits(((1023 + n.clamp(-1022, 1023)) as u64) << 52) }

/// The five bytes of a number that fits.
pub fn pack(x: f64) -> [u8; 5] {
    if x == 0.0 {
        return [0; 5];
    }
    let (e, m) = split(x.abs());
    let digits = scale(m, 32) as u32;
    let mut b = [(e + 128).clamp(1, 255) as u8, 0, 0, 0, 0];
    b[1..].copy_from_slice(&digits.to_be_bytes());
    b[1] = b[1] & 0x7F | if x < 0.0 { 0x80 } else { 0 };
    b
}

pub fn unpack(b: [u8; 5]) -> f64 {
    if b[0] == 0 {
        return 0.0;
    }
    let m = u32::from_be_bytes([b[1] | 0x80, b[2], b[3], b[4]]);
    let x = scale(m as f64, b[0] as i32 - 128 - 32);
    if b[1] & 0x80 != 0 { -x } else { x }
}

/// The whole number below.
pub fn int(x: f64) -> f64 {
    if x.abs() >= 4_503_599_627_370_496.0 {
        return x; // no room for a fraction
    }
    let t = x as i64 as f64;
    if t > x { t - 1.0 } else { t }
}

pub fn sqrt(x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut r = scale(1.0, split(x).0 / 2);
    for _ in 0..7 {
        r = (r + x / r) / 2.0;
    }
    r
}

/// The natural logarithm of a number above 0.
pub fn ln(x: f64) -> f64 {
    let (mut e, mut m) = split(x);
    if m < SQRT_2 / 2.0 {
        (e, m) = (e - 1, m * 2.0);
    }
    // ln m = 2 (t + t^3/3 + t^5/5 ...) with t = (m - 1) / (m + 1), at most 0.172.
    let t = (m - 1.0) / (m + 1.0);
    let sum = (0..12).rev().fold(0.0, |s, k| s * t * t + 1.0 / (2 * k + 1) as f64);
    e as f64 * LN_2 + 2.0 * t * sum
}

/// None if it is too large.
pub fn exp(x: f64) -> Option<f64> {
    if x > 89.0 {
        return None;
    }
    if x < -90.0 {
        return Some(0.0);
    }
    let n = int(x / LN_2 + 0.5);
    let r = x - n * LN_2;
    let sum = (1..16).rev().fold(1.0, |s, k| 1.0 + s * r / k as f64);
    Some(scale(sum, n as i32))
}

/// x to the power y. None if it is too large, or not a number at all.
pub fn power(x: f64, y: f64) -> Option<f64> {
    if y == 0.0 {
        return Some(1.0);
    }
    if x == 0.0 {
        return (y > 0.0).then_some(0.0);
    }
    let whole = int(y) == y;
    if whole && y.abs() <= 64.0 {
        // Exact where that can be: 3^3 is 27.
        let p = (0..y.abs() as u32).fold(1.0, |p, _| p * x);
        return if y > 0.0 { Some(p) } else { (p != 0.0).then(|| 1.0 / p) };
    }
    if x < 0.0 && !whole {
        return None;
    }
    let p = exp(y * ln(x.abs()))?;
    Some(if x < 0.0 && int(y / 2.0) * 2.0 != y { -p } else { p })
}

/// Sine and cosine.
fn circle(x: f64) -> (f64, f64) {
    let q = int(x / FRAC_PI_2 + 0.5);
    // Half pi in two parts, so that a little less is lost.
    let r = x - q * 1.570_796_251_296_997 - q * 7.549_789_948_768_648e-8;
    let s = (0..9).rev().fold(1.0, |s, k| 1.0 - s * r * r / ((2 * k + 2) * (2 * k + 3)) as f64) * r;
    let c = (0..9).rev().fold(1.0, |s, k| 1.0 - s * r * r / ((2 * k + 1) * (2 * k + 2)) as f64);
    match (q - int(q / 4.0) * 4.0) as u8 {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

pub fn sin(x: f64) -> f64 { circle(x).0 }
pub fn cos(x: f64) -> f64 { circle(x).1 }

pub fn atan(x: f64) -> f64 {
    if x.abs() > 1.0 {
        let half = if x > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 };
        return half - atan(1.0 / x);
    }
    // Twice half the angle, twice over: then the row is short.
    let half = |x: f64| x / (1.0 + sqrt(1.0 + x * x));
    let t = half(half(x));
    4.0 * t * (0..14).rev().fold(0.0, |s, k| 1.0 / (2 * k + 1) as f64 - s * t * t)
}

/// How a number is printed, without the space or sign for "not negative".
pub fn text(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    let sign = if x < 0.0 { "-" } else { "" };
    // Nine digits, one before the point.
    let s = format!("{:.8e}", x.abs());
    let (digits, e) = s.split_once('e').unwrap_or((&s, "0"));
    let e: i32 = e.parse().unwrap_or(0);
    let digits: String = digits.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_end_matches('0');
    let n = digits.len() as i32;
    let point = |whole: i32| {
        if whole >= n {
            format!("{digits}{}", "0".repeat((whole - n) as usize))
        } else if whole <= 0 {
            format!(".{}{digits}", "0".repeat(-whole as usize))
        } else {
            format!("{}.{}", &digits[..whole as usize], &digits[whole as usize..])
        }
    };
    if (-2..=8).contains(&e) {
        format!("{sign}{}", point(e + 1))
    } else {
        format!("{sign}{}E{}{:02}", point(1), if e < 0 { '-' } else { '+' }, e.abs())
    }
}

/// Read a number from the start of a text: its value, and how many bytes it
/// has, spaces among them. None if it is too large.
pub fn read(b: impl Fn(usize) -> u8) -> Option<(f64, usize)> {
    let (mut s, mut i, mut end) = (String::new(), 0, 0);
    let (mut point, mut e) = (false, false);
    // Zeros before the first digit don't count, and no number needs more than this.
    while s.len() < 60 && i < 255 {
        match b(i) {
            b' ' => {
                i += 1;
                continue;
            }
            c if c.is_ascii_digit() => s.push(c as char),
            b'.' if !point && !e => {
                point = true;
                s.push('.');
            }
            b'E' if !e && end > 0 => {
                // Only if digits or a sign come after it.
                let mut j = i + 1;
                while b(j) == b' ' {
                    j += 1;
                }
                let sign = match b(j) {
                    b'-' | 0xAB => "-",
                    b'+' | 0xAA => "+",
                    c if c.is_ascii_digit() => {
                        j -= 1;
                        ""
                    }
                    _ => break,
                };
                e = true;
                s.push('E');
                s.push_str(sign);
                i = j;
            }
            _ => break,
        }
        i += 1;
        end = i;
    }
    if s.ends_with(['E', '+', '-']) {
        s.push('0');
    }
    if s.starts_with('.') {
        s.insert(0, '0');
    }
    let x = if end == 0 { 0.0 } else { s.parse::<f64>().unwrap_or(0.0) };
    Some((fit(x)?, end))
}

/// The nearest note to a pitch, in semitones from A4 (440 Hz).
pub fn semitones(hz: f64) -> i32 { int(12.0 * ln(hz / 440.0) / LN_2 + 0.5) as i32 }

#[allow(dead_code)]
pub const PI: f64 = TAU / 2.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn functions_agree_with_the_computers_own() {
        for i in -400..400 {
            let x = i as f64 * 0.137;
            for (name, a, b) in [
                ("sin", sin(x), x.sin()), ("cos", cos(x), x.cos()), ("atan", atan(x), x.atan()),
                ("exp", exp(x).unwrap(), x.exp()), ("int", int(x), x.floor()),
                ("sqrt", sqrt(x), x.max(0.0).sqrt()),
                ("ln", ln(x.abs() + 1e-9), (x.abs() + 1e-9).ln()),
                ("power", power(x.abs() + 0.01, 2.7).unwrap(), (x.abs() + 0.01).powf(2.7)),
            ] {
                assert!((a - b).abs() <= 1e-12 * b.abs().max(1.0), "{name} {x}: {a} {b}");
            }
        }
        assert_eq!(power(3.0, 3.0), Some(27.0));
        assert_eq!((power(-2.0, 3.0), power(-2.0, 0.5), power(0.0, -1.0), power(10.0, 99.0)), (Some(-8.0), None, None, power(10.0, 99.0)));
        assert_eq!((exp(90.0), power(-1.0, 101.0)), (None, Some(-1.0)));
        assert_eq!([440.0, 880.0, 261.63, 27.5].map(semitones), [0, 12, -9, -48]);
    }

    #[test]
    fn five_bytes_are_those_of_the_books() {
        for (x, b) in [
            (0.0, [0, 0, 0, 0, 0]), (1.0, [0x81, 0, 0, 0, 0]), (-1.0, [0x81, 0x80, 0, 0, 0]), (0.5, [0x80, 0, 0, 0, 0]),
            (10.0, [0x84, 0x20, 0, 0, 0]), (PI, [0x82, 0x49, 0x0F, 0xDA, 0xA2]), (-32768.0, [0x90, 0x80, 0, 0, 0]),
        ] {
            assert_eq!(pack(fit(x).unwrap()), b, "{x}");
            assert_eq!(unpack(b), fit(x).unwrap());
        }
        let mut x = 0.123;
        for i in 0..1000 {
            x = (x * 1.37 + i as f64) % 1e30 * if i % 2 == 0 { 1e-3 } else { 1e3 };
            let f = fit(x).unwrap();
            assert_eq!(unpack(pack(f)), f);
            assert_eq!(unpack(pack(-f)), -f);
        }
        assert_eq!((fit(1.8e38), fit(1e-39), fit(1.7e38).is_some()), (None, Some(0.0), true));
    }

    #[test]
    fn numbers_are_printed_as_a_c64_does() {
        for (x, t) in [
            (0.0, "0"), (1.0, "1"), (-5.0, "-5"), (0.5, ".5"), (-0.25, "-.25"), (0.1, ".1"), (0.01, ".01"), (0.001, "1E-03"),
            (100_000.0, "100000"), (999_999_999.0, "999999999"), (1e9, "1E+09"), (1.5e10, "1.5E+10"), (PI, "3.14159265"),
            (1.0 / 3.0, ".333333333"), (2.0 / 3.0, ".666666667"), (1e38, "1E+38"), (-1.25e-7, "-1.25E-07"), (12345.678, "12345.678"),
        ] {
            assert_eq!(text(fit(x).unwrap()), t);
        }
    }

    #[test]
    fn numbers_are_read_up_to_where_they_end() {
        let r = |s: &str| read(|i| s.as_bytes().get(i).copied().unwrap_or(0));
        assert_eq!(r("12"), Some((12.0, 2)));
        assert_eq!(r("1 0 .5X"), Some((10.5, 6)));
        assert_eq!((r("."), r(""), r("X"), r(" 7 ")), (Some((0.0, 1)), Some((0.0, 0)), Some((0.0, 0)), Some((7.0, 2))));
        assert_eq!((r("1E3"), r("1E-2,"), r("2E"), r("3EX")), (Some((1000.0, 3)), Some((fit(0.01).unwrap(), 4)), Some((2.0, 1)), Some((3.0, 1))));
        assert_eq!((r("1E99"), r("1.2.3")), (None, Some((fit(1.2).unwrap(), 3))));
        assert_eq!(read(|i| [b'1', b'E', 0xAB, b'2', 0][i.min(4)]), Some((fit(0.01).unwrap(), 4)));
    }
}
