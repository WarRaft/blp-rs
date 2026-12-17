//! JPEG as Warcraft III's textures were written: ijl15.dll's `ijlWrite`
//! (Intel's JPEG library 1.5, the one Blizzard's BLPs were made with: its
//! JFIF and comment in every one of them) the way a BLP1 mip is one (four
//! channels as they are, `IJL_OTHER` both sides, no subsampling,
//! `IJL_JBUFF_WRITEWHOLEIMAGE`), reproduced to the byte:
//!
//! - the samples less 128, a block past the right or bottom edge filled
//!   with the last column, then the last row (ijl15.dll+0x1B790);
//! - its integer FDCT (+0x27430): rows to 12 bits, columns to 21;
//! - its quantization (+0x270F0, +0x27370): `32768 / q` truncated, then
//!   `(c * r + 0x4000) >> 15`;
//! - IJG's tables scaled by the quality, the standard Huffman tables,
//!   every component quantized by the first table (the second written
//!   all the same), the first coded by the first Huffman tables, the rest
//!   by the second.
//!
//! Checked against the library itself (wc3-run `examples/ijl_write.rs`:
//! the same bytes, any size, any quality).

/// IJG's luminance and chrominance tables (natural order).
const LUMA: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];
const CHROMA: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

/// Natural order's index of each zigzag place.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

// The standard Huffman tables (ITU T.81 K.3): codes of each length, values.
const DC_LUMA: ([u8; 16], &[u8]) = ([0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0], &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
const DC_CHROMA: ([u8; 16], &[u8]) = ([0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0], &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
const AC_LUMA: ([u8; 16], &[u8]) = (
    [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7D],
    &[
        0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52, 0xD1, 0xF0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA,
    ],
);
const AC_CHROMA: ([u8; 16], &[u8]) = (
    [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77],
    &[
        0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xA1, 0xB1, 0xC1, 0x09, 0x23, 0x33, 0x52, 0xF0, 0x15, 0x62, 0x72, 0xD1, 0x0A, 0x16, 0x24, 0x34, 0xE1, 0x25, 0xF1, 0x17, 0x18, 0x19, 0x1A, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA,
    ],
);

/// The library's comment, in every JPEG it writes.
const COMMENT: &[u8] = b"Intel(R) JPEG Library, version 1,5,4,36\0";

/// The tables at `quality` (1 to 100), IJG's way: under 50 `5000 / q`
/// percent, else `200 - 2q`; each `(t * s + 50) / 100`, 1 to 255.
pub fn tables(quality: u8) -> [[u8; 64]; 2] {
    let q = quality.clamp(1, 100) as u32;
    let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
    [LUMA, CHROMA].map(|t| t.map(|v| ((v as u32 * scale + 50) / 100).clamp(1, 255) as u8))
}

/// Codes of a Huffman table: (code, length) by value.
fn codes((counts, values): ([u8; 16], &[u8])) -> [(u16, u8); 256] {
    let mut out = [(0u16, 0u8); 256];
    let (mut code, mut k) = (0u16, 0usize);
    for (len, &n) in counts.iter().enumerate() {
        for _ in 0..n {
            out[values[k] as usize] = (code, len as u8 + 1);
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    out
}

struct Bits {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl Bits {
    fn put(&mut self, v: u32, len: u32) {
        if len == 0 {
            return;
        }
        self.acc = self.acc << len | (v & ((1u32 << len) - 1));
        self.n += len;
        while self.n >= 8 {
            self.n -= 8;
            let b = (self.acc >> self.n) as u8;
            self.out.push(b);
            if b == 0xFF {
                self.out.push(0);
            }
        }
        self.acc &= (1u32 << self.n).wrapping_sub(1);
    }

    /// The last byte filled with zeros (the library's way; the standard
    /// says ones).
    fn flush(&mut self) {
        if self.n > 0 {
            let n = 8 - self.n;
            self.put(0, n);
        }
    }
}

/// A value's category (its bits) and its bits as JPEG writes them.
fn category(v: i32) -> (u32, u32) {
    let size = 32 - v.unsigned_abs().leading_zeros();
    let bits = if v < 0 { (v - 1) as u32 } else { v as u32 };
    (size, bits & ((1u32 << size).wrapping_sub(1)))
}

/// The library's integer FDCT (+0x27430), in place: rows, then columns,
/// each pass's outputs 16-bit.
fn fdct(b: &mut [i16; 64]) {
    let m = |a: i32, k: i32| a.wrapping_mul(k);
    for pass in 0..2 {
        let (at, shift, round): (fn(usize, usize) -> usize, u32, i32) = if pass == 0 { (|r, i| r * 8 + i, 12, 0x800) } else { (|c, i| i * 8 + c, 21, 0x100000) };
        for line in 0..8 {
            let x = |i: usize| b[at(line, i)] as i32;
            let (s07, s34) = (x(0) + x(7), x(3) + x(4));
            let (s16, s25) = (x(1) + x(6), x(2) + x(5));
            let t07 = (m(x(0) - x(7), 0xB505) + 0x800) >> 12;
            let t34 = (m(x(3) - x(4), 0xB505) + 0x800) >> 12;
            let (d16, d25) = (x(1) - x(6), x(2) - x(5));
            let a = t07 + 8 * (d25 + d16);
            let c = t07 - 8 * (d25 + d16);
            let bb = t34 + 8 * (d16 - d25);
            let d = t34 - 8 * (d16 - d25);
            let e = s07 - s34;
            let f = s16 - s25;
            let out = |v: i32| (v >> shift) as i16;
            let o1 = out(m(a, 0xFB1) + m(bb, 0x31F) + round);
            let o7 = out(m(a, 0x31F) + m(bb, -0xFB1) + round);
            let o5 = out(m(c, 0x8E4) + m(d, 0xD4E) + round);
            let o3 = out(m(c, 0xD4E) + m(d, -0x8E4) + round);
            let o2 = out(m(e, 0xA73D) + m(f, 0x4546) + round);
            let o6 = out(m(e, 0x4546) + m(f, -0xA73D) + round);
            let (sum, dif) = (s07 + s34 + (s16 + s25), s07 + s34 - (s16 + s25));
            let (o0, o4) = if pass == 0 { ((sum << 19 >> 16) as i16, (dif << 19 >> 16) as i16) } else { (((sum + 0x20) >> 6) as i16, ((dif + 0x20) >> 6) as i16) };
            for (i, v) in [o0, o1, o2, o3, o4, o5, o6, o7].into_iter().enumerate() {
                b[at(line, i)] = v;
            }
        }
    }
}

/// A JPEG of four channels as the library writes it: `pixels` rows from
/// the top, four bytes each (stored as they are: a BLP's B, G, R, A).
pub fn write(pixels: &[u8], width: u32, height: u32, quality: u8) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let qt = tables(quality);
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0];
    out.extend([0xFF, 0xFE, 0, COMMENT.len() as u8 + 2]);
    out.extend(COMMENT);
    for (i, t) in qt.iter().enumerate() {
        out.extend([0xFF, 0xDB, 0, 67, i as u8]);
        out.extend(ZIGZAG.map(|n| t[n]));
    }
    out.extend([0xFF, 0xC4, 0x01, 0xA2]);
    for (class, t) in [(0x00, DC_LUMA), (0x10, AC_LUMA), (0x01, DC_CHROMA), (0x11, AC_CHROMA)] {
        out.push(class);
        out.extend(t.0);
        out.extend(t.1);
    }
    out.extend([0xFF, 0xC0, 0, 20, 8, (height >> 8) as u8, height as u8, (width >> 8) as u8, width as u8, 4]);
    for c in 1..=4 {
        out.extend([c, 0x11, 0]);
    }
    out.extend([0xFF, 0xDA, 0, 14, 4, 1, 0x00, 2, 0x11, 3, 0x11, 4, 0x11, 0, 63, 0]);

    // The reciprocals of the first table, by the coefficients' places.
    let recip: [i32; 64] = std::array::from_fn(|n| 32768 / qt[0][n] as i32);
    let (dc, ac) = ([codes(DC_LUMA), codes(DC_CHROMA)], [codes(AC_LUMA), codes(AC_CHROMA)]);
    let mut bits = Bits { out, acc: 0, n: 0 };
    let mut last = [0i32; 4];
    for by in (0..h).step_by(8) {
        for bx in (0..w).step_by(8) {
            for c in 0..4 {
                let mut b = [0i16; 64];
                for y in 0..8 {
                    for x in 0..8 {
                        let (px, py) = ((bx + x).min(w - 1), (by + y).min(h - 1));
                        b[y * 8 + x] = pixels[(py * w + px) * 4 + c] as i16 - 128;
                    }
                }
                fdct(&mut b);
                let q: [i32; 64] = std::array::from_fn(|n| ((b[n] as i32).wrapping_mul(recip[n]) + 0x4000) >> 15 & 0xFFFF).map(|v| v as i16 as i32);
                let t = usize::from(c > 0);
                let (size, v) = category(q[0] - last[c]);
                last[c] = q[0];
                let (code, len) = dc[t][size as usize];
                bits.put(code as u32, len as u32);
                bits.put(v, size);
                let mut run = 0;
                for &n in &ZIGZAG[1..] {
                    let v = q[n];
                    if v == 0 {
                        run += 1;
                        continue;
                    }
                    while run > 15 {
                        let (code, len) = ac[t][0xF0];
                        bits.put(code as u32, len as u32);
                        run -= 16;
                    }
                    let (size, v) = category(v);
                    let (code, len) = ac[t][(run << 4 | size) as usize];
                    bits.put(code as u32, len as u32);
                    bits.put(v, size);
                    run = 0;
                }
                if run > 0 {
                    let (code, len) = ac[t][0];
                    bits.put(code as u32, len as u32);
                }
            }
        }
    }
    bits.flush();
    let mut out = bits.out;
    out.extend([0xFF, 0xD9]);
    out
}
