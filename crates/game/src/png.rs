//! Minimal pure-Rust uncompressed RGBA8 PNG encoder and file writer.

use std::path::Path;

const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65_521;
    let mut a = 1_u32;
    let mut b = 0_u32;
    for &byte in data {
        a = (a + u32::from(byte)) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}

fn write_chunk(out: &mut Vec<u8>, chunk_type: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(&chunk_type);
    out.extend_from_slice(data);
    let crc = crc32_ieee(&out[crc_start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// Encodes an RGBA8 image buffer into a valid PNG byte stream using pure Rust (stored DEFLATE).
pub fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err(format!(
            "PNG dimensions must be non-zero, got {width}x{height}"
        ));
    }
    let expected_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| "PNG dimensions overflow".to_string())?;
    if rgba.len() != expected_len {
        return Err(format!(
            "PNG RGBA buffer length {} does not match {}x{}x4 ({expected_len})",
            rgba.len(),
            width,
            height
        ));
    }

    let row_bytes = (width as usize) * 4;
    let raw_len = (height as usize) * (1 + row_bytes);
    let mut raw_scanlines = Vec::with_capacity(raw_len);
    for y in 0..(height as usize) {
        raw_scanlines.push(0x00); // Filter type 0 (None)
        let start = y * row_bytes;
        raw_scanlines.extend_from_slice(&rgba[start..start + row_bytes]);
    }

    // Wrap raw scanlines in RFC 1950 zlib stream with RFC 1951 uncompressed stored blocks.
    let max_block: usize = 65_535;
    let num_blocks = raw_scanlines.len().div_ceil(max_block).max(1);
    let mut zlib = Vec::with_capacity(2 + raw_scanlines.len() + num_blocks * 5 + 4);
    zlib.push(0x78); // CMF: DEFLATE, 32K window
    zlib.push(0x01); // FLG: FCHECK valid, no dict, fastest

    if raw_scanlines.is_empty() {
        zlib.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
    } else {
        let chunks = raw_scanlines.chunks(max_block);
        let total_chunks = chunks.len();
        for (idx, block) in chunks.enumerate() {
            let bfinal = u8::from(idx + 1 == total_chunks);
            let len = block.len() as u16;
            let nlen = !len;
            zlib.push(bfinal);
            zlib.extend_from_slice(&len.to_le_bytes());
            zlib.extend_from_slice(&nlen.to_le_bytes());
            zlib.extend_from_slice(block);
        }
    }
    zlib.extend_from_slice(&adler32(&raw_scanlines).to_be_bytes());

    let mut out = Vec::with_capacity(8 + 25 + 12 + zlib.len() + 12);
    out.extend_from_slice(&PNG_SIGNATURE);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // Bit depth
    ihdr[9] = 6; // Color type: RGBA
    ihdr[10] = 0; // Compression: deflate
    ihdr[11] = 0; // Filter: adaptive
    ihdr[12] = 0; // Interlace: none
    write_chunk(&mut out, *b"IHDR", &ihdr);
    write_chunk(&mut out, *b"IDAT", &zlib);
    write_chunk(&mut out, *b"IEND", &[]);

    Ok(out)
}

/// Saves an RGBA8 image buffer to a PNG file, creating parent directories if needed.
pub fn save_rgba_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let bytes = encode_rgba_png(width, height, rgba)?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("Failed to write PNG {}: {e}", path.display()))
}

/// Copies `src` RGBA8 pixels into `dst` at `(dst_x, dst_y)`, clipping safely to `dst` bounds.
pub fn blit_rgba(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst_x: u32,
    dst_y: u32,
) {
    if dst_x >= dst_w || dst_y >= dst_h || src_w == 0 || src_h == 0 {
        return;
    }
    let copy_w = src_w.min(dst_w - dst_x) as usize;
    let copy_h = src_h.min(dst_h - dst_y) as usize;
    let src_stride = (src_w as usize) * 4;
    let dst_stride = (dst_w as usize) * 4;
    let row_bytes = copy_w * 4;

    if src.len() < copy_h * src_stride
        || dst.len() < (dst_y as usize + copy_h - 1) * dst_stride + (dst_x as usize) * 4 + row_bytes
    {
        return;
    }

    for row in 0..copy_h {
        let s0 = row * src_stride;
        let d0 = (dst_y as usize + row) * dst_stride + (dst_x as usize) * 4;
        dst[d0..d0 + row_bytes].copy_from_slice(&src[s0..s0 + row_bytes]);
    }
}

/// 5x7 uppercase bitmap glyph rows (bit 4 = leftmost pixel, bit 0 = rightmost pixel).
const GLYPHS_5X7: &[(char, [u8; 7])] = &[
    (
        'A',
        [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
    ),
    (
        'B',
        [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
    ),
    (
        'C',
        [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
    ),
    (
        'D',
        [
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
        ],
    ),
    (
        'E',
        [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
    ),
    (
        'F',
        [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
    ),
    (
        'G',
        [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
    ),
    (
        'H',
        [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
    ),
    (
        'I',
        [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
    ),
    (
        'J',
        [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
    ),
    (
        'K',
        [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
    ),
    (
        'L',
        [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
    ),
    (
        'M',
        [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
    ),
    (
        'N',
        [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
    ),
    (
        'O',
        [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
    ),
    (
        'P',
        [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
    ),
    (
        'Q',
        [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
    ),
    (
        'R',
        [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
    ),
    (
        'S',
        [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
    ),
    (
        'T',
        [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
    ),
    (
        'U',
        [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
    ),
    (
        'V',
        [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
    ),
    (
        'W',
        [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
    ),
    (
        'X',
        [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
    ),
    (
        'Y',
        [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
    ),
    (
        'Z',
        [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
    ),
    (
        '0',
        [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
    ),
    (
        '1',
        [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
    ),
    (
        '2',
        [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
    ),
    (
        '3',
        [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
    ),
    (
        '4',
        [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
    ),
    (
        '5',
        [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
    ),
    (
        '6',
        [
            0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
    ),
    (
        '7',
        [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
    ),
    (
        '8',
        [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
    ),
    (
        '9',
        [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
    ),
    (
        '/',
        [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
    ),
    (
        '[',
        [
            0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110,
        ],
    ),
    (
        ']',
        [
            0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110,
        ],
    ),
    (
        '-',
        [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
    ),
    (
        ':',
        [
            0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000,
        ],
    ),
    (
        '.',
        [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
        ],
    ),
    (
        '#',
        [
            0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000,
        ],
    ),
];

fn glyph_5x7(ch: char) -> [u8; 7] {
    let upper = ch.to_ascii_uppercase();
    GLYPHS_5X7
        .iter()
        .find_map(|&(glyph_ch, rows)| (glyph_ch == upper).then_some(rows))
        .unwrap_or([0b00000; 7])
}

/// Stamps a dark translucent label pill with crisp uppercase bitmap text onto an RGBA8 buffer.
pub fn draw_label_badge(
    rgba: &mut [u8],
    img_w: u32,
    img_h: u32,
    x: u32,
    y: u32,
    scale: u32,
    text: &str,
) {
    if text.is_empty() || scale == 0 || img_w == 0 || img_h == 0 {
        return;
    }
    let expected = (img_w as usize) * (img_h as usize) * 4;
    if rgba.len() < expected {
        return;
    }

    let char_count = text.chars().count() as u32;
    let pad_x = 4 * scale;
    let pad_y = 3 * scale;
    let char_advance = 6 * scale;
    let text_w = char_count * char_advance - scale;
    let badge_w = text_w + pad_x * 2;
    let badge_h = 7 * scale + pad_y * 2;

    let bx0 = x.min(img_w);
    let by0 = y.min(img_h);
    let bx1 = x.saturating_add(badge_w).min(img_w);
    let by1 = y.saturating_add(badge_h).min(img_h);

    for py in by0..by1 {
        for px in bx0..bx1 {
            let idx = ((py * img_w + px) as usize) * 4;
            // Blend dark charcoal backdrop (alpha ~72%).
            rgba[idx] = ((u16::from(rgba[idx]) * 72 + 12 * 183) / 255) as u8;
            rgba[idx + 1] = ((u16::from(rgba[idx + 1]) * 72 + 15 * 183) / 255) as u8;
            rgba[idx + 2] = ((u16::from(rgba[idx + 2]) * 72 + 20 * 183) / 255) as u8;
            rgba[idx + 3] = 255;
        }
    }

    for (ci, ch) in text.chars().enumerate() {
        let rows = glyph_5x7(ch);
        let gx0 = x + pad_x + (ci as u32) * char_advance;
        let gy0 = y + pad_y;
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5u32 {
                if (bits >> (4 - rx)) & 1 == 0 {
                    continue;
                }
                for sy in 0..scale {
                    for sx in 0..scale {
                        let px = gx0 + rx * scale + sx;
                        let py = gy0 + (ry as u32) * scale + sy;
                        if px < img_w && py < img_h {
                            let idx = ((py * img_w + px) as usize) * 4;
                            rgba[idx] = 245;
                            rgba[idx + 1] = 247;
                            rgba[idx + 2] = 252;
                            rgba[idx + 3] = 255;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_encoder_writes_valid_signature_chunks_and_crc() {
        let w = 4u32;
        let h = 3u32;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for (i, chunk) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            chunk[0] = (i * 20) as u8;
            chunk[1] = 128;
            chunk[2] = 255;
            chunk[3] = 255;
        }

        let png = encode_rgba_png(w, h, &rgba).expect("encode png");
        assert_eq!(&png[0..8], &PNG_SIGNATURE);

        // Parse chunks and verify CRCs + types + IHDR dimensions + IDAT zlib stream.
        let mut pos = 8usize;
        let mut chunk_types = Vec::new();
        let mut idat_payload = Vec::new();
        while pos < png.len() {
            let len = u32::from_be_bytes(png[pos..pos + 4].try_into().unwrap()) as usize;
            let ctype: [u8; 4] = png[pos + 4..pos + 8].try_into().unwrap();
            let payload = &png[pos + 8..pos + 8 + len];
            let crc_read =
                u32::from_be_bytes(png[pos + 8 + len..pos + 12 + len].try_into().unwrap());
            let crc_calc = crc32_ieee(&png[pos + 4..pos + 8 + len]);
            assert_eq!(
                crc_read,
                crc_calc,
                "CRC mismatch on {:?}",
                std::str::from_utf8(&ctype)
            );

            if &ctype == b"IHDR" {
                assert_eq!(len, 13);
                assert_eq!(u32::from_be_bytes(payload[0..4].try_into().unwrap()), w);
                assert_eq!(u32::from_be_bytes(payload[4..8].try_into().unwrap()), h);
                assert_eq!(payload[8], 8);
                assert_eq!(payload[9], 6);
            } else if &ctype == b"IDAT" {
                idat_payload.extend_from_slice(payload);
            }
            chunk_types.push(ctype);
            pos += 12 + len;
        }
        assert_eq!(pos, png.len());
        assert_eq!(chunk_types, vec![*b"IHDR", *b"IDAT", *b"IEND"]);

        // Verify zlib header check: (CMF * 256 + FLG) % 31 == 0
        let cmf_flg = u16::from_be_bytes([idat_payload[0], idat_payload[1]]);
        assert_eq!(cmf_flg % 31, 0);
        // Verify Adler-32 trailer matches uncompressed scanline bytes.
        let mut scanlines = Vec::new();
        for y in 0..(h as usize) {
            scanlines.push(0u8);
            let s = y * (w as usize) * 4;
            scanlines.extend_from_slice(&rgba[s..s + (w as usize) * 4]);
        }
        let expected_adler = adler32(&scanlines).to_be_bytes();
        assert_eq!(&idat_payload[idat_payload.len() - 4..], &expected_adler);
    }

    #[test]
    fn label_badge_and_blit_stay_in_bounds() {
        let mut canvas = vec![40u8; 32 * 24 * 4];
        let tile = vec![200u8; 16 * 12 * 4];
        blit_rgba(&mut canvas, 32, 24, &tile, 16, 12, 24, 18);
        draw_label_badge(&mut canvas, 32, 24, 2, 2, 1, "1 FRONT 3/4");
        draw_label_badge(&mut canvas, 32, 24, 28, 20, 2, "CLIP");

        // Badge pixel at (6, 5) must be opaque and bright (text) or dark pill.
        let idx = (5 * 32 + 6) * 4;
        assert_eq!(canvas[idx + 3], 255);
    }
}
