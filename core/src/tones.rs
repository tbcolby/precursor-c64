//! Sixteen colours into one bit.
//!
//! Every colour gets a tone from 0 (black) to 8 (white) by its brightness, and
//! every tone a pattern. Patterns are fixed to the screen, so nothing shimmers
//! when a picture scrolls. Horizontal lines are the usual pattern because the
//! screen is painted with rectangles: a grey area of lines is a few long
//! rectangles, one of dots is thousands of small ones.
//!
//! Text gets a contrast guard: its paper is black or near white, and the letters
//! are solid.

/// Brightness of the colours, after Pepto's measurements (0 to 32).
pub const LUMA: [u8; 16] = [0, 32, 10, 20, 12, 16, 8, 24, 12, 8, 16, 10, 15, 24, 15, 20];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Greys are horizontal lines.
    Lines,
    /// Only black and white: the quickest to draw and the plainest.
    Solid,
    /// Greys are dots: the finest picture, slow when much of it moves.
    Dots,
}

impl Style {
    pub const ALL: [Style; 3] = [Style::Lines, Style::Solid, Style::Dots];

    pub fn name(self) -> &'static str {
        match self {
            Style::Lines => "Lines",
            Style::Solid => "Black and white",
            Style::Dots => "Dots",
        }
    }

    pub fn next(self) -> Style { Self::ALL[(self as usize + 1) % 3] }

    pub fn from_index(i: u8) -> Style { Self::ALL[i as usize % 3] }
}

/// Tone of each colour, 0 to 8.
const TONE: [u8; 16] = [0, 8, 2, 6, 3, 4, 2, 7, 3, 1, 5, 2, 4, 7, 4, 6];

/// Order in which the eight rows of the lines pattern light up.
const ROW_ORDER: [u8; 8] = [0, 4, 2, 6, 1, 5, 3, 7];
/// The same for dots, a 4x4 ordered dither.
const DOT_ORDER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

#[derive(Clone)]
pub struct Tones {
    pub style: Style,
    /// Sprites are solid on a dark picture, whatever their colour.
    pub crisp: bool,
    /// Sprite colours, a bit each, that keep their tone whatever is behind them.
    pub dark: u16,
    /// Pattern byte of each tone in each of 8 screen rows.
    pat: [[u8; 9]; 8],
}

/// Move `t` away from `other` until they are `gap` apart, up if `up`.
fn apart(t: u8, other: u8, gap: u8, up: bool) -> u8 {
    if up { t.max((other + gap).min(8)) } else { t.min(other.saturating_sub(gap)) }
}

impl Tones {
    pub fn new(style: Style) -> Self {
        let mut pat = [[0u8; 9]; 8];
        for (y, row) in pat.iter_mut().enumerate() {
            for (t, p) in row.iter_mut().enumerate() {
                *p = match style {
                    Style::Solid => if t >= 4 { 0xFF } else { 0 },
                    Style::Lines => if ROW_ORDER[y] < t as u8 { 0xFF } else { 0 },
                    Style::Dots => (0..8).filter(|x| DOT_ORDER[y % 4][x % 4] < 2 * t as u8).map(|x| 0x80u8 >> x).sum(),
                };
            }
        }
        Tones { style, crisp: false, dark: 0, pat }
    }

    /// The patterns of all tones in screen row `y`.
    pub fn row(&self, y: usize) -> &[u8; 9] { &self.pat[y & 7] }

    /// Tone of a colour on its own.
    pub fn tone(&self, c: u8) -> u8 {
        let t = TONE[c as usize & 15];
        if self.style == Style::Solid { if t >= 4 { 8 } else { 0 } } else { t }
    }

    /// The tone behind text: black for the darker half of the colours, near white
    /// for the others.
    pub fn paper(&self, c: u8) -> u8 {
        match self.tone(c) {
            0..=4 => 0,
            t => t.max(7),
        }
    }

    /// The tone of letters in colour `fg` on paper in colour `bg`: solid, and
    /// visible unless the colours are the same.
    pub fn ink(&self, fg: u8, bg: u8) -> u8 {
        let (fg, bg) = (fg & 15, bg & 15);
        let paper = self.paper(bg);
        if fg == bg {
            paper
        } else if paper == 0 || LUMA[fg as usize] > LUMA[bg as usize] && paper < 8 {
            8 // on black also for a darker colour: there is nothing below black
        } else {
            0
        }
    }

    /// Two colours sharing the cells of a picture: their own tones, pushed
    /// apart by brightness. The answer doesn't depend on which is which.
    pub fn pair(&self, a: u8, b: u8) -> (u8, u8) {
        let (a, b) = (a & 15, b & 15);
        let (ta, tb) = (self.tone(a), self.tone(b));
        if a == b {
            return (ta, tb);
        }
        let a_up = (LUMA[a as usize], a) > (LUMA[b as usize], b);
        let (mut lo, mut hi) = if a_up { (tb, ta) } else { (ta, tb) };
        const GAP: u8 = 4;
        while hi < lo + GAP {
            if hi < 8 { hi += 1 }
            if hi < lo + GAP && lo > 0 { lo -= 1 }
        }
        if self.style == Style::Solid {
            (lo, hi) = (0, 8);
        }
        if a_up { (hi, lo) } else { (lo, hi) }
    }

    /// Tones for the four colours of multicolour text (paper, two shared
    /// colours, and the cell's own): different ones where that can be done.
    pub fn four(&self, c: [u8; 4]) -> [u8; 4] {
        let mut t = c.map(|c| self.tone(c));
        t[0] = self.paper(c[0]);
        let gap = if self.style == Style::Solid { 8 } else { 2 };
        for i in 1..4 {
            for j in 0..i {
                if c[i] & 15 != c[j] & 15 && t[i].abs_diff(t[j]) < 2 && !(i == 3 && j > 0 && self.style == Style::Solid) {
                    let up = LUMA[c[i] as usize & 15] >= LUMA[c[j] as usize & 15];
                    let moved = apart(t[i], t[j], gap, up);
                    t[i] = if moved.abs_diff(t[j]) >= 2 { moved } else { apart(t[i], t[j], gap, !up) };
                }
            }
        }
        t
    }

    /// The tone of a sprite's colour against the background.
    pub fn sprite(&self, c: u8, bg: u8) -> u8 {
        let (t, b) = (self.tone(c), self.paper(bg));
        if self.dark >> (c & 15) & 1 != 0 {
            t
        } else if c & 15 == bg & 15 {
            b
        } else if self.crisp && b == 0 && c & 15 != 0 {
            8
        } else if t.abs_diff(b) >= 3 {
            t
        } else {
            let up = b <= 4;
            apart(t, b, if self.style == Style::Solid { 8 } else { 4 }, up)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tones_light_the_right_share_of_pixels_in_order() {
        for style in Style::ALL {
            let t = Tones::new(style);
            let lit = |n: usize| (0..8).map(|y| t.row(y)[n].count_ones()).sum::<u32>();
            assert_eq!((lit(0), lit(8)), (0, 64));
            for n in 0..8 {
                assert!(lit(n) <= lit(n + 1));
                if style != Style::Solid {
                    assert_eq!(lit(n), n as u32 * 8, "{style:?} {n}");
                }
            }
        }
    }

    #[test]
    fn brighter_colours_never_get_a_darker_tone() {
        for a in 0..16 {
            for b in 0..16 {
                if LUMA[a] > LUMA[b] {
                    assert!(TONE[a] >= TONE[b], "{a} {b}");
                }
            }
        }
    }

    // Regression for C-11: foreground and background never collapse to one value.
    #[test]
    fn different_colours_stay_apart() {
        for style in Style::ALL {
            let t = Tones::new(style);
            for fg in 0..16 {
                for bg in 0..16 {
                    if fg == bg {
                        assert_eq!(t.ink(fg, bg), t.paper(bg));
                        assert_eq!(t.pair(fg, bg).0, t.pair(fg, bg).1);
                        continue;
                    }
                    let gap = t.ink(fg, bg).abs_diff(t.paper(bg));
                    // Black on dark blue is lines that stop, the rest is strong.
                    assert!(gap >= 7 || gap >= 1 && LUMA[fg as usize].abs_diff(LUMA[bg as usize]) <= 24, "{style:?} {fg} {bg}: {gap}");
                    let (a, b) = t.pair(fg, bg);
                    assert!(a.abs_diff(b) >= 4 && t.pair(bg, fg) == (b, a), "{style:?} {fg} {bg}");
                    assert!(t.sprite(fg, bg).abs_diff(t.paper(bg)) >= 3, "{style:?} sprite {fg} on {bg}");
                    let f = t.four([bg, fg, bg, bg]);
                    assert!(f[0].abs_diff(f[1]) >= 2, "{style:?} {fg} {bg} {f:?}");
                }
            }
        }
    }
}
