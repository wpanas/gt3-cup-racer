//! Procedural stadium fascia banner texture generator with checkered trim and text.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

/// Generates a crisp 512x64 motorsport fascia banner texture reading "STUTTGART CUP // GT3".
pub(super) fn generate_fascia_banner_texture() -> Image {
    let w = 512usize;
    let h = 64usize;
    let mut data = vec![0u8; w * h * 4];

    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            let (r, g, b) = fascia_base_pixel(x, y, w, h);
            data[idx] = r;
            data[idx + 1] = g;
            data[idx + 2] = b;
            data[idx + 3] = 255;
        }
    }

    // Stamp "STUTTGART CUP  GT3" in crisp 5x7 pixel blocks across the center.
    stamp_banner_text(&mut data, w, h, b"STUTTGART CUP  GT3");

    let mut img = Image::new(
        Extent3d {
            width: w as u32,
            height: h as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    let mut desc = ImageSamplerDescriptor::linear();
    desc.address_mode_u = ImageAddressMode::ClampToEdge;
    desc.address_mode_v = ImageAddressMode::ClampToEdge;
    img.sampler = bevy::image::ImageSampler::Descriptor(desc);
    img
}

fn fascia_base_pixel(x: usize, y: usize, w: usize, h: usize) -> (u8, u8, u8) {
    // Deep carbon-navy base.
    let mut rgb = (18u8, 22u8, 32u8);

    // Top and bottom crimson racing stripes.
    if y < 6 || y >= h - 6 {
        rgb = (220, 28, 32);
    } else if y == 7 || y == h - 8 {
        rgb = (235, 240, 248);
    }

    // Diagonal checkered accent blocks on left and right ends.
    if (x < 44 || x >= w - 44) && y >= 10 && y < h - 10 {
        let cx = x / 8;
        let cy = y / 8;
        rgb = if (cx + cy).is_multiple_of(2) {
            (232, 236, 242)
        } else {
            (24, 28, 38)
        };
    }

    rgb
}

fn stamp_banner_text(data: &mut [u8], w: usize, h: usize, text: &[u8]) {
    let scale = 4usize;
    let char_adv = 6 * scale;
    let total_w = text.len() * char_adv;
    let start_x = (w.saturating_sub(total_w)) / 2;
    let start_y = (h.saturating_sub(7 * scale)) / 2;

    for (ci, &ch) in text.iter().enumerate() {
        let glyph = glyph_5x7(ch);
        let gx0 = start_x + ci * char_adv;
        for (row, &bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 == 1 {
                    stamp_scaled_block(data, w, h, gx0 + col * scale, start_y + row * scale, scale);
                }
            }
        }
    }
}

fn stamp_scaled_block(data: &mut [u8], w: usize, h: usize, x0: usize, y0: usize, scale: usize) {
    for sy in 0..scale {
        for sx in 0..scale {
            let px = x0 + sx;
            let py = y0 + sy;
            if px < w && py < h {
                let idx = (py * w + px) * 4;
                data[idx] = 246;
                data[idx + 1] = 248;
                data[idx + 2] = 252;
                data[idx + 3] = 255;
            }
        }
    }
}

pub(super) fn glyph_5x7(ch: u8) -> [u8; 7] {
    match ch {
        b'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        b'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        b'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        b'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        b'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        b'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        b'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        b'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        b'3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        _ => [0; 7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fascia_banner_texture_has_expected_dimensions_stripes_checks_and_text() {
        let img = generate_fascia_banner_texture();
        assert_eq!(img.width(), 512);
        assert_eq!(img.height(), 64);
        let data = img.data.as_ref().expect("image data present");
        let px = |x: usize, y: usize| -> [u8; 4] {
            let idx = (y * 512 + x) * 4;
            [data[idx], data[idx + 1], data[idx + 2], data[idx + 3]]
        };

        // Top and bottom crimson stripes.
        assert_eq!(px(256, 2), [220, 28, 32, 255]);
        assert_eq!(px(256, 61), [220, 28, 32, 255]);

        // Checkered corner alternation at (4, 12) vs (12, 12).
        assert_ne!(px(4, 12), px(12, 12));

        // Center text band contains crisp white glyph pixels.
        let has_text_white = (18..46).any(|y| (44..468).any(|x| px(x, y) == [246, 248, 252, 255]));
        assert!(has_text_white, "expected stamped text pixels in banner");
    }

    #[test]
    fn glyph_5x7_returns_empty_for_unknown_characters() {
        assert_eq!(glyph_5x7(b' '), [0; 7]);
        assert_eq!(glyph_5x7(b'?'), [0; 7]);
        assert_ne!(glyph_5x7(b'S'), [0; 7]);
    }
}
