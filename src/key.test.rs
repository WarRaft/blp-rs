use super::*;

/// A picture as a texture might be: smooth light, some shapes.
fn picture() -> RgbaImage {
    let mut img = RgbaImage::new(128, 128);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let (fx, fy) = (x as f64 / 128.0, y as f64 / 128.0);
        let r = (fx * 200.0 + 30.0 * (fy * 9.0).sin()) as u8;
        let g = (fy * 180.0 + 40.0 * (fx * 7.0).cos().abs()) as u8;
        let b = if (fx - 0.3).hypot(fy - 0.6) < 0.2 { 220 } else { 40 };
        *p = image::Rgba([r, g, b, if fx < 0.8 { 255 } else { 0 }]);
    }
    img
}

/// The key is the site's `pixels1`.
#[test]
fn key_is_pixels1() {
    let img = picture();
    let mut h = sha2::Sha256::new();
    h.update(b"pixels1");
    h.update(128u32.to_le_bytes());
    h.update(128u32.to_le_bytes());
    h.update(img.as_raw());
    assert_eq!(key(&img), h.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>());
}

/// The same picture as two JPEG BLPs (other qualities): each known by its
/// first mip's pixels, two keys; perceptually near; the picture turned
/// round, far.
#[cfg(feature = "encode")]
#[test]
fn blp_keys_and_likeness() {
    let img = picture();
    let blp = |quality| AnyImage::from_rgba(img.clone().into_raw(), 128, 128).unwrap().encode(&crate::EncodeOptions::Blp { quality, mip_options: None, raw: None }).unwrap();
    let (a, b) = (blp(95), blp(60));
    let (ma, mb) = (first_mip(&a).unwrap(), first_mip(&b).unwrap());
    assert_eq!(texture_key(&a).unwrap(), key(&ma));
    assert_ne!(texture_key(&a).unwrap(), texture_key(&b).unwrap());
    let (pa, pb) = (perceptual(&ma), perceptual(&mb));
    assert!((pa.0 ^ pb.0).count_ones() <= 6, "light {}", (pa.0 ^ pb.0).count_ones());
    assert!((pa.1 ^ pb.1).count_ones() <= 6, "alpha {}", (pa.1 ^ pb.1).count_ones());
    let turned = perceptual(&image::imageops::rotate180(&ma));
    assert!((pa.0 ^ turned.0).count_ones() > 16, "turned {}", (pa.0 ^ turned.0).count_ones());
}
