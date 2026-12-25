//! Shared procedural noise functions and Bevy `Image` builders for textures.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

#[inline]
pub(super) fn hash2(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut h = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iy as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[inline]
pub(crate) fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub(crate) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Seamless periodic 2D value noise over an integer period `period` in `[0, 1]`.
pub(crate) fn periodic_noise(u: f32, v: f32, period: i32, seed: u32) -> f32 {
    let x = u * period as f32;
    let y = v * period as f32;
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);

    let x0w = x0.rem_euclid(period);
    let x1w = (x0 + 1).rem_euclid(period);
    let y0w = y0.rem_euclid(period);
    let y1w = (y0 + 1).rem_euclid(period);

    let n00 = hash2(x0w, y0w, seed);
    let n10 = hash2(x1w, y0w, seed);
    let n01 = hash2(x0w, y1w, seed);
    let n11 = hash2(x1w, y1w, seed);

    lerp(lerp(n00, n10, sx), lerp(n01, n11, sx), sy)
}

/// Seamless multi-octave periodic FBM in `[0, 1]`.
pub(crate) fn periodic_fbm(u: f32, v: f32, base_period: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut period = base_period;
    for oct in 0..octaves {
        sum += periodic_noise(u, v, period, seed.wrapping_add(oct * 97)) * amp;
        norm += amp;
        amp *= 0.5;
        period *= 2;
    }
    sum / norm.max(1e-6)
}

pub(crate) fn make_repeating_image(size: usize, format: TextureFormat, data: Vec<u8>) -> Image {
    let mut img = make_image_2d(size, format, data);
    let mut desc = ImageSamplerDescriptor::linear();
    desc.address_mode_u = ImageAddressMode::Repeat;
    desc.address_mode_v = ImageAddressMode::Repeat;
    desc.address_mode_w = ImageAddressMode::Repeat;
    img.sampler = ImageSampler::Descriptor(desc);
    img
}

pub(super) fn make_sprite_image(size: usize, data: Vec<u8>) -> Image {
    make_image_2d(size, TextureFormat::Rgba8UnormSrgb, data)
}

fn make_image_2d(size: usize, format: TextureFormat, data: Vec<u8>) -> Image {
    Image::new(
        Extent3d {
            width: size as u32,
            height: size as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        format,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Converts a tileable scalar heightmap `[size * size]` into a tangent-space RGBA normal map.
pub(crate) fn heightfield_to_normal_map(heights: &[f32], size: usize, strength: f32) -> Image {
    let mut data = vec![0u8; size * size * 4];
    for y in 0..size {
        let ym = (y + size - 1) % size;
        let yp = (y + 1) % size;
        for x in 0..size {
            let xm = (x + size - 1) % size;
            let xp = (x + 1) % size;

            let hl = heights[y * size + xm];
            let hr = heights[y * size + xp];
            let hd = heights[ym * size + x];
            let hu = heights[yp * size + x];

            let dx = (hl - hr) * strength;
            let dy = (hd - hu) * strength;
            let n = Vec3::new(dx, dy, 1.0).normalize();

            let idx = (y * size + x) * 4;
            data[idx] = ((n.x * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 1] = ((n.y * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 2] = ((n.z * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 3] = 255;
        }
    }
    make_repeating_image(size, TextureFormat::Rgba8Unorm, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periodic_noise_wraps_seamlessly() {
        let a = periodic_noise(0.0, 0.35, 8, 42);
        let b = periodic_noise(1.0, 0.35, 8, 42);
        assert!((a - b).abs() < 1e-6);

        let c = periodic_noise(0.2, 0.0, 8, 42);
        let d = periodic_noise(0.2, 1.0, 8, 42);
        assert!((c - d).abs() < 1e-6);
    }

    #[test]
    fn flat_heightfield_produces_neutral_upward_normal() {
        let heights = vec![0.5f32; 4 * 4];
        let img = heightfield_to_normal_map(&heights, 4, 2.0);
        let bytes = img.data.as_ref().unwrap();
        assert_eq!(bytes.len(), 4 * 4 * 4);
        for px in bytes.as_chunks::<4>().0 {
            assert_eq!(*px, [128, 128, 255, 255]);
        }
    }
}
