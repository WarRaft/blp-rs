//! DDS pictures, as Warcraft III Reforged keeps its textures: the header
//! (`DDS `, 124 bytes; a `DX10` one after it when its four-character
//! code says so), its mips one after another, each decoded to RGBA (rows
//! top to bottom).
//!
//! What's read: BC1 (`DXT1`), BC2 (`DXT3`), BC3 (`DXT5`), BC4 (`ATI1`,
//! `BC4U`), BC5 (`ATI2`, `BC5U`: a normal map's x and y, z worked out:
//! `sqrt(1 - x² - y²)`), and through `DX10` the same (DXGI 70 to 84) and
//! 8-bit RGBA, BGRA (28, 29, 87, 91); uncompressed by its masks (32 or
//! 24 bits). Anything else is said, not guessed.

use crate::blp::decode::{alpha_block, color_block};

/// Why a DDS isn't read.
#[derive(Debug, Clone, PartialEq)]
pub struct DdsError(pub String);

impl std::fmt::Display for DdsError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DdsError {}

fn err<T>(m: impl Into<String>) -> Result<T, DdsError> {
    Err(DdsError(m.into()))
}

/// How a DDS keeps its pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DdsFormat {
    Bc1,
    Bc2,
    Bc3,
    Bc4,
    Bc5,
    /// 4 bytes a pixel, each channel's mask (R, G, B, A).
    Masks { bytes: u32, masks: [u32; 4] },
}

impl std::fmt::Display for DdsFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            DdsFormat::Bc1 => f.write_str("BC1 (DXT1)"),
            DdsFormat::Bc2 => f.write_str("BC2 (DXT3)"),
            DdsFormat::Bc3 => f.write_str("BC3 (DXT5)"),
            DdsFormat::Bc4 => f.write_str("BC4"),
            DdsFormat::Bc5 => f.write_str("BC5 (a normal map)"),
            DdsFormat::Masks { bytes, .. } => write!(f, "{} bits uncompressed", bytes * 8),
        }
    }
}

impl DdsFormat {
    /// Bytes a 4×4 block, for the block formats.
    fn block(self) -> Option<usize> {
        match self {
            DdsFormat::Bc1 | DdsFormat::Bc4 => Some(8),
            DdsFormat::Bc2 | DdsFormat::Bc3 | DdsFormat::Bc5 => Some(16),
            DdsFormat::Masks { .. } => None,
        }
    }

    fn size(self, w: u32, h: u32) -> usize {
        match (self.block(), self) {
            (Some(b), _) => (w.div_ceil(4) as usize) * (h.div_ceil(4) as usize) * b,
            (None, DdsFormat::Masks { bytes, .. }) => w as usize * h as usize * bytes as usize,
            _ => 0,
        }
    }
}

/// A mip: its size and where its data is.
#[derive(Debug, Clone, PartialEq)]
pub struct DdsMip {
    pub width: u32,
    pub height: u32,
    pub offset: usize,
    pub len: usize,
}

/// A DDS header read: its size, format, mips (the base first; those the
/// file is too short for left out).
#[derive(Debug, Clone, PartialEq)]
pub struct Dds {
    pub width: u32,
    pub height: u32,
    pub format: DdsFormat,
    pub mips: Vec<DdsMip>,
}

/// Does `bytes` start as a DDS does?
pub fn is_dds(bytes: &[u8]) -> bool {
    bytes.starts_with(b"DDS ")
}

impl Dds {
    pub fn parse(b: &[u8]) -> Result<Dds, DdsError> {
        if !is_dds(b) || b.len() < 128 {
            return err("not a DDS: no `DDS ` and its header");
        }
        let u = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        let (height, width, mip_count) = (u(12), u(16), u(28).max(1));
        let (pf_flags, four, bits) = (u(80), &b[84..88], u(88));
        let mut data = 128;
        let format = if pf_flags & 4 != 0 {
            match four {
                b"DXT1" => DdsFormat::Bc1,
                b"DXT2" | b"DXT3" => DdsFormat::Bc2,
                b"DXT4" | b"DXT5" => DdsFormat::Bc3,
                b"ATI1" | b"BC4U" => DdsFormat::Bc4,
                b"ATI2" | b"BC5U" => DdsFormat::Bc5,
                b"DX10" => {
                    if b.len() < 148 {
                        return err("a DX10 header cut short");
                    }
                    data = 148;
                    match u(128) {
                        70..=72 => DdsFormat::Bc1,
                        73..=75 => DdsFormat::Bc2,
                        76..=78 => DdsFormat::Bc3,
                        79..=81 => DdsFormat::Bc4,
                        82..=84 => DdsFormat::Bc5,
                        27..=29 => DdsFormat::Masks { bytes: 4, masks: [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000] },
                        87 | 90 | 91 => DdsFormat::Masks { bytes: 4, masks: [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000] },
                        n => return err(format!("DXGI format {n} isn't read")),
                    }
                }
                other => return err(format!("four-character code {:?} isn't read", String::from_utf8_lossy(other))),
            }
        } else if pf_flags & 0x40 != 0 && (bits == 32 || bits == 24) {
            let alpha = if pf_flags & 1 != 0 { u(104) } else { 0 };
            DdsFormat::Masks { bytes: bits / 8, masks: [u(92), u(96), u(100), alpha] }
        } else {
            return err(format!("a pixel format of flags {pf_flags:#x}, {bits} bits, isn't read"));
        };
        let mut mips = Vec::new();
        let (mut w, mut h, mut at) = (width.max(1), height.max(1), data);
        for _ in 0..mip_count {
            let len = format.size(w, h);
            if at + len > b.len() {
                break;
            }
            mips.push(DdsMip { width: w, height: h, offset: at, len });
            at += len;
            (w, h) = ((w / 2).max(1), (h / 2).max(1));
        }
        if mips.is_empty() {
            return err("the file is too short for its first picture");
        }
        Ok(Dds { width, height, format, mips })
    }

    /// Mip `mip`'s pixels, RGBA, rows top to bottom.
    pub fn decode(&self, mip: &DdsMip, b: &[u8]) -> Result<Vec<u8>, DdsError> {
        let data = b.get(mip.offset..mip.offset + mip.len).ok_or_else(|| DdsError("the mip is cut short".into()))?;
        let (w, h) = (mip.width as usize, mip.height as usize);
        let mut out = vec![0u8; w * h * 4];
        if let DdsFormat::Masks { bytes, masks } = self.format {
            let channel = |px: u32, m: u32| -> u8 {
                if m == 0 {
                    return 255;
                }
                let v = (px & m) >> m.trailing_zeros();
                let top = m >> m.trailing_zeros();
                (v * 255 / top) as u8
            };
            for (i, p) in data.chunks_exact(bytes as usize).enumerate().take(w * h) {
                let px = p.iter().rev().fold(0u32, |v, b| v << 8 | *b as u32);
                out[i * 4..i * 4 + 4].copy_from_slice(&[channel(px, masks[0]), channel(px, masks[1]), channel(px, masks[2]), if masks[3] == 0 { 255 } else { channel(px, masks[3]) }]);
            }
            return Ok(out);
        }
        let block = self.format.block().unwrap();
        let bw = w.div_ceil(4);
        for (n, blk) in data.chunks_exact(block).enumerate() {
            let texels: [[u8; 4]; 16] = match self.format {
                DdsFormat::Bc1 => color_block(blk, true),
                DdsFormat::Bc2 => {
                    let mut t = color_block(&blk[8..], false);
                    for (i, texel) in t.iter_mut().enumerate() {
                        texel[3] = ((blk[i / 2] >> ((i % 2) * 4)) & 0x0F) * 17;
                    }
                    t
                }
                DdsFormat::Bc3 => {
                    let mut t = color_block(&blk[8..], false);
                    for (texel, a) in t.iter_mut().zip(alpha_block(&blk[..8])) {
                        texel[3] = a;
                    }
                    t
                }
                DdsFormat::Bc4 => alpha_block(blk).map(|r| [r, r, r, 255]),
                DdsFormat::Bc5 => {
                    let (x, y) = (alpha_block(&blk[..8]), alpha_block(&blk[8..]));
                    std::array::from_fn(|i| {
                        let (fx, fy) = (x[i] as f32 / 127.5 - 1.0, y[i] as f32 / 127.5 - 1.0);
                        let z = (1.0 - fx * fx - fy * fy).max(0.0).sqrt();
                        [x[i], y[i], ((z * 0.5 + 0.5) * 255.0).round() as u8, 255]
                    })
                }
                DdsFormat::Masks { .. } => unreachable!(),
            };
            let (x0, y0) = ((n % bw) * 4, (n / bw) * 4);
            for (t, texel) in texels.iter().enumerate() {
                let (x, y) = (x0 + t % 4, y0 + t / 4);
                if x < w && y < h {
                    out[(y * w + x) * 4..][..4].copy_from_slice(texel);
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
#[path = "dds.test.rs"]
mod tests;
