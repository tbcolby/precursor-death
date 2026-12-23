//! Small pictures made of rectangles: digits, a star. A counter that changes ten
//! times a second costs a few pixels this way, and a line of text costs 8 ms.

/// Pixels across and down a digit, before scaling.
pub const DIGIT_W: i32 = 5;
pub const DIGIT_H: i32 = 7;

const DIGITS: [[u8; 7]; 10] = [
    [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
    [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
    [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
    [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
    [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
    [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
    [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
    [0b11111, 0b00001, 0b00010, 0b00100, 0b00100, 0b01000, 0b01000],
    [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
    [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
];

const STAR: [u16; 11] = [
    0b00000100000,
    0b00000100000,
    0b00001110000,
    0b00001110000,
    0b11111111111,
    0b01111111110,
    0b00111111100,
    0b00011111000,
    0b00111011100,
    0b00110001100,
    0b01100000110,
];

/// `(x0, y0, x1, y1)`, corners included.
pub type Box4 = (i32, i32, i32, i32);

/// Rectangles for a picture given as rows of bits, the top bit on the left.
fn picture(rows: impl Iterator<Item = u16>, width: i32, (x, y): (i32, i32), scale: i32) -> Vec<Box4> {
    let mut out = Vec::new();
    for (r, bits) in rows.enumerate() {
        let on = |c: i32| c < width && bits >> (width - 1 - c) & 1 == 1;
        let top = y + r as i32 * scale;
        let mut c = 0;
        while c < width {
            let start = c;
            while on(c) {
                c += 1;
            }
            if c > start {
                out.push((x + start * scale, top, x + c * scale - 1, top + scale - 1));
            }
            c += 1;
        }
    }
    out
}

/// The digits of `n` from `at` to the right, `scale` pixels to a dot.
pub fn number(n: u32, at: (i32, i32), scale: i32) -> Vec<Box4> {
    let mut x = at.0;
    let mut out = Vec::new();
    for c in n.to_string().bytes() {
        out.extend(picture(DIGITS[(c - b'0') as usize].iter().map(|&b| b as u16), DIGIT_W, (x, at.1), scale));
        x += (DIGIT_W + 1) * scale;
    }
    out
}

/// A star, 11 dots across and down.
pub fn star(at: (i32, i32), scale: i32) -> Vec<Box4> { picture(STAR.into_iter(), 11, at, scale) }
