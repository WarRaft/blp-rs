//! JPEG as Warcraft III decodes it: ijl15.dll's `ijlRead` (Intel's JPEG
//! library 1.5) the way the game calls it for a BLP1 mip (the shared
//! header and the mip's data, `IJL_JBUFF_READWHOLEIMAGE`, four channels,
//! `IJL_OTHER` both sides: no color conversion), reproduced to the byte:
//! the Huffman codes, its dequantization (16-bit products), its integer
//! IDCT (ijl15.dll+0x27900, the one it picks on every processor), the
//! channels as they are stored, rows from the top.
//!
//! Checked against the library itself by wc3-run (`WC3RUN_SHADOW=1`: the
//! game's every texture decoded by both, compared; `examples/ijl.rs`: JPEGs
//! of every kind). It reads any Huffman JPEG of 8 bits: one to four
//! channels, subsampled (each sample repeated over its pixels), several
//! scans, progressive, with restarts. One that doesn't end (no EOI) or is
//! broken it refuses, and so the game has no such texture: `None` here.

/// A JPEG the game decodes.
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// The channels it has (1..=4): the library leaves the rest of a
    /// pixel's four bytes alone.
    pub channels: usize,
    /// The sides of what's decoded: whole blocks (MCUs), which the library
    /// writes as far as the bitmap it's given goes.
    pub full: (u32, u32),
    /// `full`'s pixels, rows from the top, four bytes each: the channels
    /// as stored, 0 for those there are none of.
    pub pixels: Vec<u8>,
}

/// The pixels (rows from the top, four bytes each: the channels as
/// stored) of a JPEG of four channels the game decodes, its width and
/// height.
pub fn decode(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let i = image(data).filter(|i| i.channels == 4)?;
    let (w, row) = (i.width as usize * 4, i.full.0 as usize * 4);
    let pixels = if w == row {
        let mut p = i.pixels;
        p.truncate(w * i.height as usize);
        p
    } else {
        i.pixels.chunks_exact(row).take(i.height as usize).flat_map(|r| &r[..w]).copied().collect()
    };
    Some((i.width, i.height, pixels))
}

/// A JPEG of any number of channels as the game's call decodes it.
pub fn image(data: &[u8]) -> Option<Image> {
    Jpeg { data, at: 0, quant: [[0; 64]; 4], tables: Default::default(), restart: 0 }.read()
}

struct Jpeg<'a> {
    data: &'a [u8],
    at: usize,
    quant: [[i16; 64]; 4],
    /// Huffman tables: DC 0..4, AC 4..8.
    tables: [Option<Huffman>; 8],
    /// MCUs between restarts (0: none).
    restart: usize,
}

/// A frame's channel: its sampling, its blocks (in whole MCUs).
struct Channel {
    id: u8,
    h: usize,
    v: usize,
    quant: usize,
    /// Its blocks in a row and rows of them: whole MCUs', its own.
    stored: (usize, usize),
    own: (usize, usize),
    /// A progressive one's coefficients, block by block, till the end.
    coefs: Vec<[i16; 64]>,
}

/// A frame (SOF0, SOF1, SOF2) and what's decoded of it.
struct Sof {
    image: Image,
    progressive: bool,
    /// The most samples across and down (an MCU's blocks), MCUs.
    most: (usize, usize),
    mcus: (usize, usize),
    channels: Vec<Channel>,
}

impl Sof {
    /// A channel's block's samples put in the image: each over its pixels.
    fn put(&mut self, c: usize, bx: usize, by: usize, samples: &[u8; 64]) {
        let ch = &self.channels[c];
        let (sx, sy) = (self.most.0 / ch.h, self.most.1 / ch.v);
        let row = self.image.full.0 as usize * 4;
        for (y, line) in samples.chunks_exact(8).enumerate() {
            for py in (by * 8 + y) * sy..(by * 8 + y + 1) * sy {
                let at = py * row + bx * 8 * sx * 4;
                let out = &mut self.image.pixels[at..at + 8 * sx * 4];
                for (p, d) in out.chunks_exact_mut(4).enumerate() {
                    d[c] = line[if sx == 1 { p } else { p / sx }];
                }
            }
        }
    }
}

/// A scan's header: its channels (with the tables' numbers), the
/// coefficients it gives and their bits.
struct Scan {
    channels: Vec<(usize, usize, usize)>,
    start: usize,
    end: usize,
    high: u32,
    low: u32,
}

/// The library's dequantization (16-bit products) and IDCT.
fn samples(block: &[i16; 64], quant: &[i16; 64]) -> [u8; 64] {
    let mut b = *block;
    for (b, &q) in b.iter_mut().zip(quant) {
        *b = (*b as i32).wrapping_mul(q as i32) as i16;
    }
    idct(&b)
}

/// A Huffman table as JPEG's F.2.2.3 decodes it.
#[derive(Clone)]
struct Huffman {
    max: [i32; 18],
    offset: [i32; 17],
    values: Vec<u8>,
}

impl Huffman {
    fn new(counts: &[u8], values: &[u8]) -> Huffman {
        let (mut max, mut offset) = ([-1i32; 18], [0i32; 17]);
        let (mut code, mut k) = (0i32, 0i32);
        for l in 1..=16 {
            let n = counts[l - 1] as i32;
            offset[l] = k - code;
            if n > 0 {
                code += n;
                max[l] = code - 1;
            }
            k += n;
            code <<= 1;
        }
        max[17] = i32::MAX;
        Huffman { max, offset, values: values.to_vec() }
    }
}

/// Natural order of the zigzag's places.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43,
    36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// The entropy-coded bits: a marker (or the end) gives zeros.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    acc: u32,
    n: u32,
}

impl Bits<'_> {
    fn bit(&mut self) -> u32 {
        if self.n == 0 {
            let mut b = 0;
            if self.at < self.data.len() {
                b = self.data[self.at];
                if b == 0xFF {
                    match self.data.get(self.at + 1) {
                        Some(0) => self.at += 2,
                        _ => b = 0,
                    }
                } else {
                    self.at += 1;
                }
            }
            self.acc = b as u32;
            self.n = 8;
        }
        self.n -= 1;
        self.acc >> self.n & 1
    }

    fn bits(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |v, _| v << 1 | self.bit())
    }

    fn decode(&mut self, t: &Huffman) -> Option<u8> {
        let mut code = 0i32;
        for l in 1..=16 {
            code = code << 1 | self.bit() as i32;
            if code <= t.max[l] {
                return t.values.get((code + t.offset[l]) as usize).copied();
            }
        }
        None
    }

    /// On to after the next restart marker.
    fn restart(&mut self) -> Option<()> {
        self.n = 0;
        while !matches!(self.data.get(self.at..self.at + 2)?, [0xFF, 0xD0..=0xD7]) {
            self.at += 1;
        }
        self.at += 2;
        Some(())
    }

    /// `s` bits as JPEG's EXTEND makes them a value.
    fn value(&mut self, s: u8) -> i32 {
        if s == 0 {
            return 0;
        }
        let v = self.bits(s as u32) as i32;
        if v < 1 << (s - 1) { v - (1 << s) + 1 } else { v }
    }
}

impl<'a> Jpeg<'a> {
    fn u8(&mut self) -> Option<u8> {
        let b = *self.data.get(self.at)?;
        self.at += 1;
        Some(b)
    }

    fn u16(&mut self) -> Option<usize> {
        Some((self.u8()? as usize) << 8 | self.u8()? as usize)
    }

    fn read(mut self) -> Option<Image> {
        if self.u16()? != 0xFFD8 {
            return None;
        }
        let mut frame: Option<Sof> = None;
        let mut scanned = false;
        loop {
            if self.u8()? != 0xFF {
                return None;
            }
            let mut marker = self.u8()?;
            while marker == 0xFF {
                marker = self.u8()?;
            }
            // EOI.
            if marker == 0xD9 {
                return frame.filter(|_| scanned).map(|f| self.finish(f));
            }
            let len = self.u16()?.checked_sub(2)?;
            let end = self.at + len;
            if end > self.data.len() {
                return None;
            }
            match marker {
                // DQT
                0xDB => {
                    while self.at < end {
                        let pq = self.u8()?;
                        let (precision, t) = (pq >> 4, (pq & 15) as usize);
                        if t > 3 {
                            return None;
                        }
                        for &k in &ZIGZAG {
                            let q = if precision == 0 { self.u8()? as i16 } else { self.u16()? as i16 };
                            self.quant[t][k] = q;
                        }
                    }
                }
                // DHT
                0xC4 => {
                    while self.at < end {
                        let tc = self.u8()?;
                        let (class, t) = ((tc >> 4) as usize, (tc & 15) as usize);
                        if class > 1 || t > 3 {
                            return None;
                        }
                        let counts = self.data.get(self.at..self.at + 16)?;
                        self.at += 16;
                        let n: usize = counts.iter().map(|&c| c as usize).sum();
                        let values = self.data.get(self.at..self.at + n)?;
                        self.at += n;
                        self.tables[class * 4 + t] = Some(Huffman::new(counts, values));
                    }
                }
                // DRI
                0xDD => self.restart = self.u16()?,
                // SOF0, SOF1 (baseline), SOF2 (progressive).
                0xC0..=0xC2 if frame.is_none() => frame = Some(self.frame(marker == 0xC2)?),
                0xDA => {
                    let f = frame.as_mut()?;
                    let scan = self.scan_header(f)?;
                    self.at = end;
                    self.scan(f, &scan)?;
                    scanned = true;
                    // On to the next marker, whatever is before it.
                    while !matches!(self.data.get(self.at..self.at + 2)?, [0xFF, 1..=0xCF | 0xD8..=0xFE]) {
                        self.at += 1;
                    }
                    continue;
                }
                // APPn, COM.
                0xE0..=0xEF | 0xFE => {}
                _ => return None,
            }
            self.at = end;
        }
    }

    fn frame(&mut self, progressive: bool) -> Option<Sof> {
        if self.u8()? != 8 {
            return None;
        }
        let (h, w) = (self.u16()?, self.u16()?);
        let n = self.u8()? as usize;
        if !(1..=4).contains(&n) || w == 0 || h == 0 {
            return None;
        }
        let mut channels = Vec::new();
        for _ in 0..n {
            let (id, hv, t) = (self.u8()?, self.u8()?, self.u8()?);
            let (h, v) = ((hv >> 4) as usize, (hv & 15) as usize);
            if !(1..=4).contains(&h) || !(1..=4).contains(&v) || t > 3 {
                return None;
            }
            channels.push(Channel { id, h, v, quant: t as usize, stored: (0, 0), own: (0, 0), coefs: Vec::new() });
        }
        let most = (channels.iter().map(|c| c.h).max()?, channels.iter().map(|c| c.v).max()?);
        let mcus = (w.div_ceil(8 * most.0), h.div_ceil(8 * most.1));
        for c in &mut channels {
            if most.0 % c.h != 0 || most.1 % c.v != 0 {
                return None;
            }
            c.stored = (mcus.0 * c.h, mcus.1 * c.v);
            c.own = ((w * c.h).div_ceil(most.0 * 8), (h * c.v).div_ceil(most.1 * 8));
        }
        let full = (mcus.0 * most.0 * 8, mcus.1 * most.1 * 8);
        // Larger than any texture: not held in memory for a broken one.
        if full.0 * full.1 > 1 << 26 {
            return None;
        }
        for c in channels.iter_mut().filter(|_| progressive) {
            c.coefs = vec![[0; 64]; c.stored.0 * c.stored.1];
        }
        let image = Image { width: w as u32, height: h as u32, channels: n, full: (full.0 as u32, full.1 as u32), pixels: vec![0; full.0 * full.1 * 4] };
        Some(Sof { image, progressive, most, mcus, channels })
    }

    fn scan_header(&mut self, f: &Sof) -> Option<Scan> {
        let n = self.u8()? as usize;
        if !(1..=f.channels.len()).contains(&n) {
            return None;
        }
        let mut channels = Vec::new();
        for _ in 0..n {
            let (id, t) = (self.u8()?, self.u8()?);
            let (dc, ac) = ((t >> 4) as usize, (t & 15) as usize);
            if dc > 3 || ac > 3 {
                return None;
            }
            channels.push((f.channels.iter().position(|c| c.id == id)?, dc, 4 + ac));
        }
        let (start, end, bits) = (self.u8()? as usize, self.u8()? as usize, self.u8()? as u32);
        let s = Scan { channels, start, end, high: bits >> 4, low: bits & 15 };
        let right = if f.progressive { s.start <= s.end && s.end < 64 && (s.start > 0 || s.end == 0) && (s.start == 0 || n == 1) && s.low < 14 } else { (start, end, bits) == (0, 63, 0) };
        right.then_some(s)
    }

    /// A scan's blocks: a baseline one's to the image at once, a
    /// progressive one's bits added to their coefficients.
    fn scan(&mut self, f: &mut Sof, s: &Scan) -> Option<()> {
        let tables: Vec<(Option<Huffman>, Option<Huffman>)> = s.channels.iter().map(|&(_, dc, ac)| (self.tables[dc].clone(), self.tables[ac].clone())).collect();
        let mut bits = Bits { data: self.data, at: self.at, acc: 0, n: 0 };
        let mut pred = [0i32; 4];
        let mut run = 0;
        // One channel alone: its own blocks, one by one; more: by MCUs.
        let alone = s.channels.len() == 1;
        let (across, down) = if alone { f.channels[s.channels[0].0].own } else { f.mcus };
        for m in 0..across * down {
            if self.restart > 0 && m > 0 && m % self.restart == 0 {
                bits.restart()?;
                (pred, run) = ([0; 4], 0);
            }
            let (mx, my) = (m % across, m / across);
            for (&(c, ..), (dc, ac)) in s.channels.iter().zip(&tables) {
                let (h, v) = if alone { (1, 1) } else { (f.channels[c].h, f.channels[c].v) };
                for b in 0..h * v {
                    let (bx, by) = (mx * h + b % h, my * v + b / h);
                    if f.progressive {
                        let at = by * f.channels[c].stored.0 + bx;
                        let block = &mut f.channels[c].coefs[at];
                        match (s.start, s.high) {
                            (0, 0) => {
                                pred[c] += bits.dc(dc.as_ref()?)?;
                                block[0] = (pred[c] << s.low) as i16;
                            }
                            (0, _) => block[0] |= (bits.bit() as i16) << s.low,
                            (_, 0) => bits.ac_first(ac.as_ref()?, block, s, &mut run)?,
                            _ => bits.ac_refined(ac.as_ref()?, block, s, &mut run)?,
                        }
                    } else {
                        let mut block = [0i16; 64];
                        pred[c] += bits.dc(dc.as_ref()?)?;
                        block[0] = pred[c] as i16;
                        bits.ac(ac.as_ref()?, &mut block)?;
                        let samples = samples(&block, &self.quant[f.channels[c].quant]);
                        f.put(c, bx, by, &samples);
                    }
                }
            }
        }
        self.at = bits.at;
        Some(())
    }

    fn finish(&self, mut f: Sof) -> Image {
        for c in 0..f.channels.len() {
            let (across, quant) = (f.channels[c].stored.0, self.quant[f.channels[c].quant]);
            for (i, block) in std::mem::take(&mut f.channels[c].coefs).iter().enumerate() {
                f.put(c, i % across, i / across, &samples(block, &quant));
            }
        }
        f.image
    }
}

impl Bits<'_> {
    /// A DC coefficient's difference.
    fn dc(&mut self, t: &Huffman) -> Option<i32> {
        let s = self.decode(t)?;
        (s <= 11).then(|| self.value(s))
    }

    /// A baseline block's other coefficients.
    fn ac(&mut self, t: &Huffman, block: &mut [i16; 64]) -> Option<()> {
        let mut k = 1;
        while k < 64 {
            let rs = self.decode(t)?;
            let (r, s) = (rs >> 4, rs & 15);
            if s == 0 {
                if r != 15 {
                    break;
                }
                k += 16;
                continue;
            }
            k += r as usize;
            if k > 63 {
                return None;
            }
            block[ZIGZAG[k]] = self.value(s) as i16;
            k += 1;
        }
        Some(())
    }

    /// A progressive scan's coefficients, their first bits (G.1.2.2).
    fn ac_first(&mut self, t: &Huffman, block: &mut [i16; 64], scan: &Scan, run: &mut u32) -> Option<()> {
        if *run > 0 {
            *run -= 1;
            return Some(());
        }
        let mut k = scan.start;
        while k <= scan.end {
            let rs = self.decode(t)?;
            let (r, s) = (rs >> 4, rs & 15);
            if s == 0 {
                if r < 15 {
                    *run = (1 << r) - 1 + self.bits(r as u32);
                    break;
                }
                k += 16;
                continue;
            }
            k += r as usize;
            if k > 63 {
                return None;
            }
            block[ZIGZAG[k]] = (self.value(s) << scan.low) as i16;
            k += 1;
        }
        Some(())
    }

    /// And a further bit of them (G.1.2.3).
    fn ac_refined(&mut self, t: &Huffman, block: &mut [i16; 64], scan: &Scan, run: &mut u32) -> Option<()> {
        let one = 1i16 << scan.low;
        let mut k = scan.start;
        if *run == 0 {
            while k <= scan.end {
                let rs = self.decode(t)?;
                let (mut r, s) = (rs >> 4, rs & 15);
                let mut new = 0;
                if s == 0 {
                    if r < 15 {
                        *run = (1 << r) + self.bits(r as u32);
                        break;
                    }
                } else {
                    new = if self.bit() == 1 { one } else { -one };
                }
                // Past `r` zeros, those not 0 on the way refined.
                while k <= scan.end {
                    let c = &mut block[ZIGZAG[k]];
                    k += 1;
                    if *c != 0 {
                        self.refine(c, one);
                    } else if r == 0 {
                        *c = new;
                        break;
                    } else {
                        r -= 1;
                    }
                }
            }
        }
        if *run > 0 {
            for &z in &ZIGZAG[k..=scan.end] {
                if block[z] != 0 {
                    self.refine(&mut block[z], one);
                }
            }
            *run -= 1;
        }
        Some(())
    }

    fn refine(&mut self, c: &mut i16, one: i16) {
        if self.bit() == 1 && *c & one == 0 {
            *c = c.wrapping_add(if *c > 0 { one } else { -one });
        }
    }
}

/// ijl15.dll's integer IDCT (+0x27900, the one it uses on every processor:
/// rows to 32-bit sums at 12 bits, columns to samples at 21, plus 128,
/// held to 0..255), as its code does it.
fn idct(c: &[i16; 64]) -> [u8; 64] {
    let m = |a: i32, k: i32| a.wrapping_mul(k);
    let mut t = [0i32; 64];
    for r in 0..8 {
        let x = |i: usize| c[r * 8 + i] as i32;
        let a = m(x(1), 0x7D8A).wrapping_add(m(x(7), 0x18F9));
        let b = m(x(1), 0x18F9).wrapping_add(m(x(7), -0x7D8A));
        let cc = m(x(5), 0x471D).wrapping_add(m(x(3), 0x6A6E));
        let d = m(x(5), 0x6A6E).wrapping_add(m(x(3), -0x471D));
        let e = m(a.wrapping_add(cc).wrapping_add(0x800) >> 12, 0x16A1);
        let a_c = a.wrapping_sub(cc);
        let even1 = m(x(2), 0xA73D).wrapping_add(m(x(6), 0x4546));
        let even2 = m(x(2), 0x4546).wrapping_add(m(x(6), -0xA73D));
        let s0 = x(0).wrapping_add(x(4)) << 15;
        let d0 = x(0).wrapping_sub(x(4)) << 15;
        let p = s0.wrapping_add(even1);
        let n = s0.wrapping_sub(even1);
        let o = &mut t[r * 8..r * 8 + 8];
        o[7] = p.wrapping_sub(e).wrapping_add(0x800) >> 12;
        o[0] = e.wrapping_add(p).wrapping_add(0x800) >> 12;
        let f = m(b.wrapping_add(d).wrapping_add(0x800) >> 12, 0x16A1);
        let b_d = b.wrapping_sub(d);
        o[3] = f.wrapping_add(n).wrapping_add(0x800) >> 12;
        o[4] = n.wrapping_sub(f).wrapping_add(0x800) >> 12;
        let (u, v) = (a_c.wrapping_add(b_d), a_c.wrapping_sub(b_d));
        let q = d0.wrapping_add(even2);
        let z = d0.wrapping_sub(even2);
        o[1] = u.wrapping_add(q).wrapping_add(0x800) >> 12;
        o[6] = q.wrapping_sub(u).wrapping_add(0x800) >> 12;
        o[2] = v.wrapping_add(z).wrapping_add(0x800) >> 12;
        o[5] = z.wrapping_sub(v).wrapping_add(0x800) >> 12;
    }
    let mut out = [0u8; 64];
    for col in 0..8 {
        let x = |i: usize| t[i * 8 + col];
        let a = m(x(1), 0x7D8A).wrapping_add(m(x(7), 0x18F9));
        let b = m(x(1), 0x18F9).wrapping_add(m(x(7), -0x7D8A));
        let cc = m(x(5), 0x471D).wrapping_add(m(x(3), 0x6A6E));
        let d = m(x(5), 0x6A6E).wrapping_add(m(x(3), -0x471D));
        let e = m(a.wrapping_add(cc).wrapping_add(0x800) >> 12, 0x16A1);
        let a_c = a.wrapping_sub(cc);
        let even1 = m(x(2), 0xA73D).wrapping_add(m(x(6), 0x4546));
        let even2 = m(x(2), 0x4546).wrapping_add(m(x(6), -0xA73D));
        let s0 = x(0).wrapping_add(x(4)) << 15;
        let d0 = x(0).wrapping_sub(x(4)) << 15;
        let p = s0.wrapping_add(even1);
        let n = s0.wrapping_sub(even1);
        let f = m(b.wrapping_add(d).wrapping_add(0x800) >> 12, 0x16A1);
        let b_d = b.wrapping_sub(d);
        let (u, v) = (a_c.wrapping_add(b_d), a_c.wrapping_sub(b_d));
        let q = d0.wrapping_add(even2);
        let z = d0.wrapping_sub(even2);
        let s = |v: i32| ((v.wrapping_add(0x10_0000) >> 21) + 0x80).clamp(0, 255) as u8;
        let rows = [
            s(e.wrapping_add(p)),
            s(u.wrapping_add(q)),
            s(v.wrapping_add(z)),
            s(f.wrapping_add(n)),
            s(n.wrapping_sub(f)),
            s(z.wrapping_sub(v)),
            s(q.wrapping_sub(u)),
            s(p.wrapping_sub(e)),
        ];
        for (y, v) in rows.into_iter().enumerate() {
            out[y * 8 + col] = v;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::idct;

    #[test]
    fn zero_block_is_mid_gray() {
        assert_eq!(idct(&[0; 64]), [128; 64]);
    }

    #[test]
    fn dc_only_block_is_flat_and_held_to_a_byte() {
        // DC 8·v adds v to every sample (the transform's 1/8 at DC).
        let mut c = [0i16; 64];
        c[0] = 8 * 40;
        assert_eq!(idct(&c), [168; 64]);
        c[0] = 8 * 200;
        assert_eq!(idct(&c), [255; 64]);
        c[0] = -8 * 200;
        assert_eq!(idct(&c), [0; 64]);
    }

    /// A sum of the bytes as they go (FNV-1a).
    fn sum(b: &[u8]) -> u32 {
        b.iter().fold(0x811C_9DC5, |h, &x| (h ^ x as u32).wrapping_mul(0x0100_0193))
    }

    /// JPEGs of every kind, each the library's own pixels (the sums taken
    /// when wc3-run's `examples/ijl.rs` found ours the same).
    #[test]
    fn every_kind_is_the_librarys() {
        macro_rules! kinds {
            ($($name:literal $channels:literal $sum:literal)*) => {$(
                let i = super::image(include_bytes!(concat!("ijl-tests/", $name, ".jpg"))).expect($name);
                assert_eq!((i.width, i.height, i.channels, sum(&i.pixels)), (19, 13, $channels, $sum), $name);
            )*};
        }
        kinds! {
            "cmyk-2x2" 4 3631838624
            "cmyk-progressive-2x1" 4 620652136
            "cmyk" 4 1411050301
            "one" 1 144443383
            "three-progressive-restarts" 3 3967341970
            "three-restarts" 3 185449733
            "three-scans" 3 185449733
            "three-second-2x2" 3 1588482489
        }
    }

    /// One with no end the library refuses, though its pixels are there.
    #[test]
    fn no_end_is_none() {
        let b = include_bytes!("ijl-tests/cmyk.jpg");
        assert!(super::decode(b).is_some());
        assert!(super::decode(&b[..b.len() - 2]).is_none());
        assert!(super::decode(&b[..b.len() / 2]).is_none());
    }

    #[test]
    fn not_a_jpeg_is_none() {
        assert!(super::decode(b"not a jpeg").is_none());
        assert!(super::decode(&[0xFF, 0xD8, 0xFF, 0xD9]).is_none());
    }
}
