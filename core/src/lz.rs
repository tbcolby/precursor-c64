//! A small LZ compressor for save states: 64 KB of C64 memory is mostly
//! repeats, and the PDDB is slow to write.
//!
//! Format: a control byte `n`. Below 128, `n + 1` plain bytes follow. From 128,
//! copy `n - 124` bytes (4 to 131) from `distance` back, two bytes, low first.

const MIN: usize = 4;
const MAX: usize = 131;

fn hash(b: &[u8]) -> usize {
    (u32::from_le_bytes([b[0], b[1], b[2], b[3]]).wrapping_mul(2_654_435_761) >> 20) as usize
}

pub fn compress(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 3);
    let mut table = vec![0u32; 4096]; // position + 1
    let (mut i, mut plain) = (0, 0);
    let flush = |out: &mut Vec<u8>, part: &[u8]| {
        for p in part.chunks(128) {
            out.push(p.len() as u8 - 1);
            out.extend_from_slice(p);
        }
    };
    while i + MIN <= data.len() {
        let slot = &mut table[hash(&data[i..])];
        let at = core::mem::replace(slot, i as u32 + 1) as usize;
        if at > 0 && i + 1 - at <= 0xFFFF {
            let len = data[at - 1..].iter().zip(&data[i..]).take(MAX).take_while(|(a, b)| a == b).count();
            if len >= MIN {
                flush(&mut out, &data[plain..i]);
                out.push((len + 124) as u8);
                out.extend_from_slice(&((i + 1 - at) as u16).to_le_bytes());
                i += len;
                plain = i;
                continue;
            }
        }
        i += 1;
    }
    flush(&mut out, &data[plain..]);
    out
}

/// None if the data is damaged or would be longer than `max`.
pub fn expand(mut data: &[u8], max: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    while let Some((&n, rest)) = data.split_first() {
        if n < 128 {
            let (part, rest) = rest.split_at_checked(n as usize + 1)?;
            out.extend_from_slice(part);
            data = rest;
        } else {
            let (d, rest) = rest.split_at_checked(2)?;
            let from = out.len().checked_sub(u16::from_le_bytes([d[0], d[1]]) as usize)?;
            if from == out.len() {
                return None;
            }
            for i in 0..n as usize - 124 {
                out.push(out[from + i]);
            }
            data = rest;
        }
        if out.len() > max {
            return None;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anything_comes_back_and_repeats_get_small() {
        let mut x = 1u32;
        let noise: Vec<u8> = (0..70_000)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 24) as u8
            })
            .collect();
        let mut mixed = vec![0; 40_000];
        mixed.extend_from_slice(&noise[..5000]);
        mixed.extend(b"HELLO THERE. ".iter().cycle().take(20_000));
        for d in [&b""[..], b"a", b"abcd", b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaa", &noise, &mixed] {
            assert!(expand(&compress(d), d.len()).as_deref() == Some(d), "{}", d.len());
        }
        assert!(compress(&mixed).len() < 7000);
        assert!(compress(&noise).len() < 71_000);
    }

    #[test]
    fn damage_is_noticed_or_harmless() {
        assert_eq!(expand(&[5, 1], 100), None);
        assert_eq!(expand(&[200, 1, 0], 100), None, "copies from before the start");
        assert_eq!(expand(&[0, 7, 255, 1, 0], 100), None, "too long");
        assert_eq!(expand(&[0, 7, 128, 0, 0], 100), None);
    }
}
