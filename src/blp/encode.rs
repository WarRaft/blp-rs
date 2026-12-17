use crate::{
    BlpError,
    blp::{Blp, MAX_MIPS, ijl_write},
};
use image::{RgbaImage, imageops::FilterType};

/// Where the first mip starts: the header's length and a 1020-byte slot
/// for the JPEG header the mips share, as every one of the game's BLPs has
/// it (548 of war3.mpq's: 624 bytes of it, the rest zeros).
const FIRST_MIP: usize = 156 + 4 + 1020;

impl Blp {
    /// Encodes RGBA pixels as a BLP1 JPEG texture.
    ///
    /// A side that isn't a power of two is scaled up to the next one. Mip
    /// `i` is produced when `mip_visible[i]` is true or missing, each one
    /// halving the one before, down to 1×1. `quality` is JPEG's, 1–100.
    pub fn encode_from_rgba(rgba: &[u8], width: u32, height: u32, quality: u8, mip_visible: &[bool]) -> Result<Vec<u8>, BlpError> {
        if width == 0 || height == 0 {
            return Err(BlpError::new("encode.image-empty")
                .with_arg("width", width)
                .with_arg("height", height));
        }
        if quality > 100 {
            return Err(BlpError::new("encode.quality").with_arg("quality", quality));
        }
        let base = RgbaImage::from_raw(width, height, rgba.to_vec()).ok_or_else(|| {
            BlpError::new("encode.rgba-size")
                .with_arg("expected", width as usize * height as usize * 4)
                .with_arg("actual", rgba.len())
        })?;

        let (tw, th) = (width.next_power_of_two(), height.next_power_of_two());
        let base = if (tw, th) != (width, height) {
            image::imageops::resize(&base, tw, th, FilterType::Lanczos3)
        } else {
            base
        };

        let levels = ((u32::BITS - tw.max(th).leading_zeros()) as usize).min(MAX_MIPS);
        let visible = |i: usize| {
            mip_visible
                .get(i)
                .copied()
                .unwrap_or(true)
        };
        let last = (0..levels)
            .rev()
            .find(|&i| visible(i))
            .ok_or_else(|| BlpError::new("encode.no-mips"))?;
        let has_alpha = base.pixels().any(|p| p[3] != 255);

        // Every level down to the last wanted one, each from the one above,
        // written as ijl15.dll writes it (`ijl_write`): B, G, R, A (A 255
        // without alpha). The header the mips share: up to the frame's
        // marker (`FF C0`), as the game's BLPs keep it.
        let mut shared: Vec<u8> = Vec::new();
        let mut mips: Vec<(usize, Vec<u8>)> = Vec::new();
        let mut level = base;
        for i in 0..=last {
            if i > 0 {
                level = image::imageops::resize(&level, (tw >> i).max(1), (th >> i).max(1), FilterType::Lanczos3);
            }
            if visible(i) {
                let bgra: Vec<u8> = level.pixels().flat_map(|p| [p[2], p[1], p[0], if has_alpha { p[3] } else { 255 }]).collect();
                let jpeg = ijl_write::write(&bgra, level.width(), level.height(), quality.max(1));
                let at = jpeg.windows(2).position(|w| w == [0xFF, 0xC0]).ok_or_else(|| BlpError::new("encode.shared-header"))? + 2;
                if shared.is_empty() {
                    shared = jpeg[..at].to_vec();
                }
                mips.push((i, jpeg[at..].to_vec()));
            }
        }

        let mut out = Vec::new();
        out.extend_from_slice(b"BLP1");
        // The kind's field (unused by the game for JPEG): the game's own
        // say 4 with alpha, 5 without, the most of them.
        for v in [0, if has_alpha { 8 } else { 0 }, tw, th, if has_alpha { 4 } else { 5 }, (mips.len() > 1) as u32] {
            out.extend_from_slice(&u32::to_le_bytes(v));
        }
        let table = out.len();
        out.resize(table + MAX_MIPS * 8, 0);
        out.extend_from_slice(&(shared.len() as u32).to_le_bytes());
        out.extend_from_slice(&shared);
        out.resize(FIRST_MIP.max(out.len()), 0);

        for (i, payload) in &mips {
            let offset = u32::try_from(out.len()).map_err(|_| BlpError::new("encode.too-large"))?;
            out[table + i * 4..][..4].copy_from_slice(&offset.to_le_bytes());
            out[table + (MAX_MIPS + i) * 4..][..4].copy_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(payload);
        }
        Ok(out)
    }
}

