# blp-rs

Blizzard's BLP textures (crate `blp`, on crates.io): reads every kind,
writes BLP1 JPEG, converts between BLP and any image format. Used by
wc3-run (the game's textures), wc3-mcp (`blp_image`, `blp_write`) and
JASS-Tree-sitter-Rust.

## At a glance

- **Code:** `src/blp/` — `parse.rs` (header, where each mip lives),
  `decode.rs` (a mip to RGBA), `ijl.rs` (JPEG as the game decodes it: every kind ijl15.dll reads; its tests' JPEGs in `ijl-tests/`),
  `encode.rs` (BLP1 JPEG); `src/key.rs` (the asset store's: `texture_key`,
  `perceptual`); `src/any_image.rs` (`AnyImage`: any input,
  one API); `dds.rs`, `gif.rs`, `psd.rs`, `jpg.rs` (formats); `src/error/`.
- **Build / test:** `cargo test`; `cargo test --no-default-features` (the
  pure-Rust build). Publish: `cargo-publish.sh`.
- **Try:** `cargo run --example inspect_blp <file or folder>` (checks
  every .blp), `convert_to_blp`, `convert_from_blp`, `extract_mipmaps`
  (`examples/README.md`).
- **Format:** [WarRaft/BLP](https://github.com/WarRaft/BLP).

## Rules

- **Decode as the game does, to the byte.** JPEG mips go through
  `blp::ijl`: Warcraft III's ijl15.dll (Intel's JPEG library) reproduced
  as the game calls it — its Huffman codes, 16-bit dequantization,
  integer IDCT, channels as stored. Checked against the library on every
  texture the game loads (wc3-run, `WC3RUN_SHADOW=1`). Every kind it
  reads is read so (subsampled, progressive, restarts, several scans;
  `ijl::image`: one to four channels), one with no end refused. BLPs with
  other than four channels, and those refused, are still read by
  jpeg-decoder (its colors converted: not what the game shows).
- **Alpha as the game reads it:** a JPEG mip's alpha is its fourth
  channel even with no alpha bits (the game copies all four; some of its
  own textures hold 0 there); a palette mip's alpha bits other than 1, 4,
  8 read as opaque; the palette's own alpha is unused.
- **A bad file is an error, never a panic** (truncated, corrupt).
- **A texture is known by its first mip's pixels** (`key`: the SHA-256 of
  `pixels1`, width, height, RGBA, the site's `pixels.rs` too; website-rs
  README "Asset store"): decoded as the game does, so the key is what
  1.26a draws. Textures alike by `perceptual`: a DCT's 64 bits of the
  light (made 32×32), an 8×8 mask of the alpha (a DCT of a mask flips
  with noise).

## Reference

**Kinds read:** BLP1 (Warcraft III) and BLP2 (World of Warcraft) as JPEG,
palette (alpha 1, 4 or 8 bits), DXT1, DXT3, DXT5, raw BGRA. BLP0 (the
beta) keeps its mips in separate files: `Blp::decode_data`.

**Features** (all default):

| feature   | adds                                                                 |
|-----------|----------------------------------------------------------------------|
| `encode`  | writing BLP; builds libjpeg-turbo from source (cmake, a C compiler) |
| `psd`     | Photoshop input                                                      |
| `formats` | every format `image` reads (AVIF, BMP, DDS, EXR, TGA, TIFF, WebP …) |

None of them: pure Rust; reads BLP, PNG, JPEG, GIF; writes PNG, JPEG.

**API:**

- `Blp::parse(&buf) -> (Blp, mips)`: the header only (version, encoding,
  alpha depth, size, where each mip and the shared data are). Mip `i` is
  `width >> i` by `height >> i`, at least 1; a mip the file lacks has
  length 0. `blp.decode(&mip, &buf)` → `RgbaImage`.
- `AnyImage::from_buffer(&bytes)`: any input. `dimensions()`,
  `decode_frame(i)` / `decode_frames()` (a BLP's mips, a GIF's frames),
  `to_dynamic()`, `encode(&EncodeOptions)`: PNG (`compression` 0–9),
  JPEG (`quality` 0–100) or BLP (sides scaled up to powers of two;
  `raw: Some(i)` gives a JPEG BLP's mip `i` as stored).
- `EncodeMipOptions` picks the mips, the first set wins:
  `specific_mips` (mip `i` when `vec[i]` is true or missing), `min_size`
  (while the smaller side ≥ n), `mip_count` (the first n), none (all,
  down to 1×1).
