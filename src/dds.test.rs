use super::*;

/// A DDS header: `four` (or masks when empty), `w` by `h`, `mips`.
fn header(four: &[u8; 4], w: u32, h: u32, mips: u32) -> Vec<u8> {
    let mut b = vec![0u8; 128];
    b[..4].copy_from_slice(b"DDS ");
    b[4..8].copy_from_slice(&124u32.to_le_bytes());
    b[12..16].copy_from_slice(&h.to_le_bytes());
    b[16..20].copy_from_slice(&w.to_le_bytes());
    b[28..32].copy_from_slice(&mips.to_le_bytes());
    b[80..84].copy_from_slice(&4u32.to_le_bytes());
    b[84..88].copy_from_slice(four);
    b
}

#[test]
fn bc1_its_mips_and_its_colours() {
    // 8 by 4: two blocks; then 4 by 2, 2 by 1: a block each.
    let mut b = header(b"DXT1", 8, 4, 3);
    // Red (0xF800) and blue (0x001F), every texel index 0, then 1.
    let red = [0x00, 0xF8, 0x1F, 0x00, 0, 0, 0, 0];
    let blue = [0x00, 0xF8, 0x1F, 0x00, 0x55, 0x55, 0x55, 0x55];
    for blk in [red, blue, red, red] {
        b.extend_from_slice(&blk);
    }
    let d = Dds::parse(&b).unwrap();
    assert_eq!((d.width, d.height, d.format, d.mips.len()), (8, 4, DdsFormat::Bc1, 3));
    assert_eq!((d.mips[1].width, d.mips[1].height, d.mips[2].width, d.mips[2].height), (4, 2, 2, 1));
    let px = d.decode(&d.mips[0], &b).unwrap();
    assert_eq!(&px[..4], &[255, 0, 0, 255]);
    assert_eq!(&px[4 * 4..4 * 4 + 4], &[0, 0, 255, 255]);
}

#[test]
fn bc5_a_normal_maps_z_worked_out() {
    let mut b = header(b"ATI2", 4, 4, 1);
    // x and y both at their middle (128): flat, z up.
    for _ in 0..2 {
        b.extend_from_slice(&[128, 128, 0, 0, 0, 0, 0, 0]);
    }
    let d = Dds::parse(&b).unwrap();
    let px = d.decode(&d.mips[0], &b).unwrap();
    assert_eq!(&px[..4], &[128, 128, 255, 255]);
}

#[test]
fn uncompressed_and_what_isnt_read() {
    let mut b = header(b"\0\0\0\0", 1, 1, 1);
    // RGB, alpha: 32 bits, BGRA masks.
    b[80..84].copy_from_slice(&0x41u32.to_le_bytes());
    b[88..92].copy_from_slice(&32u32.to_le_bytes());
    for (at, m) in [(92, 0xFF_0000u32), (96, 0xFF00), (100, 0xFF), (104, 0xFF00_0000)] {
        b[at..at + 4].copy_from_slice(&m.to_le_bytes());
    }
    b.extend_from_slice(&[10, 20, 30, 40]);
    let d = Dds::parse(&b).unwrap();
    assert_eq!(d.decode(&d.mips[0], &b).unwrap(), [30, 20, 10, 40]);
    assert!(Dds::parse(&header(b"WHAT", 4, 4, 1)).unwrap_err().0.contains("WHAT"));
    assert!(Dds::parse(b"BLP2").is_err());
    // Too short for its picture.
    assert!(Dds::parse(&header(b"DXT5", 4, 4, 1)).unwrap_err().0.contains("short"));
}
