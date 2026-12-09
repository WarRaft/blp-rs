//! A texture as the asset store knows it (website-rs README "Asset
//! store"): by what its first mip shows, not by its file. `key`: the
//! SHA-256 of `pixels1`, its width, height and RGBA (as the site's
//! `pixels.rs`: the same picture uploaded as an image is the same key);
//! a BLP decoded as the game decodes it (`ijl`), so the key is what
//! 1.26a draws. `perceptual`: textures alike (a DCT's 64 bits of its
//! light, an 8×8 mask of its alpha).

use crate::{AnyImage, BlpError, RgbaImage, dds};
use sha2::{Digest, Sha256};

/// A texture's first mip: a BLP's, a DDS's, a TGA's picture.
pub fn first_mip(bytes: &[u8]) -> Result<RgbaImage, BlpError> {
    if dds::is_dds(bytes) {
        let d = dds::Dds::parse(bytes).map_err(|e| BlpError::new("dds").with_arg("error", format!("{e:?}")))?;
        let mip = &d.mips[0];
        let rgba = d.decode(mip, bytes).map_err(|e| BlpError::new("dds").with_arg("error", format!("{e:?}")))?;
        return RgbaImage::from_raw(mip.width, mip.height, rgba).ok_or_else(|| BlpError::new("dds"));
    }
    if <crate::Blp as crate::FormatDetector>::detect(bytes) {
        return AnyImage::from_buffer(bytes)?.decode_frame(0);
    }
    // A TGA has no magic: the game's other kind.
    image::load_from_memory_with_format(bytes, image::ImageFormat::Tga).map(|i| i.to_rgba8()).map_err(|e| BlpError::new("tga").with_arg("error", e.to_string()))
}

/// What a picture is known by: the SHA-256 of `pixels1`, width, height
/// (little-endian), RGBA; hex.
pub fn key(img: &RgbaImage) -> String {
    let mut h = Sha256::new();
    h.update(b"pixels1");
    h.update(img.width().to_le_bytes());
    h.update(img.height().to_le_bytes());
    h.update(img.as_raw());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// A texture file's key (its first mip's).
pub fn texture_key(bytes: &[u8]) -> Result<String, BlpError> {
    first_mip(bytes).map(|i| key(&i))
}

/// 64 bits of a channel made 32×32 (areas averaged), its DCT's 8×8 lowest
/// but the first, each above their median or not.
fn phash(img: &RgbaImage, of: impl Fn(&image::Rgba<u8>) -> f64) -> u64 {
    const N: usize = 32;
    let (w, h) = (img.width() as usize, img.height() as usize);
    let mut g = [[0f64; N]; N];
    for (y, row) in g.iter_mut().enumerate() {
        for (x, v) in row.iter_mut().enumerate() {
            // The source's pixels this cell covers (at least one).
            let (x0, x1) = (x * w / N, ((x + 1) * w / N).max(x * w / N + 1));
            let (y0, y1) = (y * h / N, ((y + 1) * h / N).max(y * h / N + 1));
            let mut sum = 0.0;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    sum += of(img.get_pixel(sx as u32, sy as u32));
                }
            }
            *v = sum / ((x1 - x0) * (y1 - y0)) as f64;
        }
    }
    let c = |k: usize, n: usize| (std::f64::consts::PI * (2 * n + 1) as f64 * k as f64 / (2 * N) as f64).cos();
    let mut low = Vec::with_capacity(64);
    for u in 0..8 {
        for v in 0..8 {
            let mut s = 0.0;
            for (y, row) in g.iter().enumerate() {
                for (x, p) in row.iter().enumerate() {
                    s += p * c(u, y) * c(v, x);
                }
            }
            low.push(s);
        }
    }
    let mut sorted: Vec<f64> = low[1..].to_vec();
    sorted.sort_by(f64::total_cmp);
    let median = (sorted[31] + sorted[32]) / 2.0;
    low.iter().enumerate().skip(1).fold(0u64, |bits, (i, v)| if *v > median { bits | 1 << i } else { bits })
}

/// The alpha's 64 bits: made 8×8 (areas averaged), each cell more
/// opaque than half or not. Alpha is mostly a mask: a DCT's bits of it
/// flip with any noise (most of its coefficients near zero).
fn mask(img: &RgbaImage) -> u64 {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let mut bits = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            let (x0, x1) = (x * w / 8, ((x + 1) * w / 8).max(x * w / 8 + 1));
            let (y0, y1) = (y * h / 8, ((y + 1) * h / 8).max(y * h / 8 + 1));
            let mut sum = 0u64;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    sum += img.get_pixel(sx as u32, sy as u32)[3] as u64;
                }
            }
            if sum * 2 > 255 * ((x1 - x0) * (y1 - y0)) as u64 {
                bits |= 1 << (y * 8 + x);
            }
        }
    }
    bits
}

/// A picture's perceptual hashes: its light's (a DCT's) and its alpha's
/// (a mask's). Two textures alike differ in few bits
/// (`(a ^ b).count_ones()`).
pub fn perceptual(img: &RgbaImage) -> (u64, u64) {
    (phash(img, |p| 0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64), mask(img))
}

#[cfg(test)]
#[path = "key.test.rs"]
mod tests;
