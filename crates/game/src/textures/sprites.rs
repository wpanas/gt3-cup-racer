//! Procedural sprite textures for particle effects and additive stadium light pools.

use bevy::prelude::*;

use super::noise::{make_sprite_image, periodic_fbm};

/// Generates a soft multi-lobe organic cloud/mist puff sprite texture with clean zero-alpha edges.
pub fn generate_soft_puff_texture(size: usize) -> Image {
    let mut data = vec![0u8; size * size * 4];
    let lobes = [
        (Vec2::new(0.0, 0.0), 0.72, 1.0),
        (Vec2::new(-0.24, 0.14), 0.48, 0.72),
        (Vec2::new(0.26, -0.10), 0.50, 0.72),
        (Vec2::new(-0.12, -0.24), 0.45, 0.66),
        (Vec2::new(0.16, 0.22), 0.44, 0.66),
    ];

    for y in 0..size {
        let ny = y as f32 / (size - 1) as f32 * 2.0 - 1.0;
        for x in 0..size {
            let nx = x as f32 / (size - 1) as f32 * 2.0 - 1.0;
            let p = Vec2::new(nx, ny);
            let mut density = 0.0f32;
            for &(center, radius, weight) in &lobes {
                let d = (p.distance(center) / radius).clamp(0.0, 1.0);
                let falloff = (1.0 - d * d).powi(2);
                density = density.max(falloff * weight);
            }
            let edge = (1.0 - nx.abs()).min(1.0 - ny.abs()).clamp(0.0, 0.14) / 0.14;
            let alpha = (density * edge).clamp(0.0, 1.0);
            let idx = (y * size + x) * 4;
            data[idx] = 255;
            data[idx + 1] = 255;
            data[idx + 2] = 255;
            data[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }

    make_sprite_image(size, data)
}

/// Generates a silky, Gaussian-falloff water-vapor mist sprite texture with subtle FBM wisps.
pub fn generate_wet_mist_texture(size: usize) -> Image {
    let mut data = vec![0u8; size * size * 4];
    for y in 0..size {
        let v = y as f32 / (size - 1) as f32;
        let ny = v * 2.0 - 1.0;
        for x in 0..size {
            let u = x as f32 / (size - 1) as f32;
            let nx = u * 2.0 - 1.0;
            let r2 = nx * nx + ny * ny;

            let fbm = periodic_fbm(u, v, 3, 3, 701);
            let gauss = (-r2 * 3.4).exp();
            let wisps = (0.78 + 0.28 * fbm).clamp(0.0, 1.0);
            let edge = ((1.0 - nx.abs()).min(1.0 - ny.abs()) / 0.14).clamp(0.0, 1.0);
            let alpha = (gauss * wisps * edge).clamp(0.0, 1.0);

            let idx = (y * size + x) * 4;
            data[idx] = 255;
            data[idx + 1] = 255;
            data[idx + 2] = 255;
            data[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }

    make_sprite_image(size, data)
}

/// Generates a soft radial light-pool texture for additive stadium floodlight ground pools.
pub fn generate_light_pool_texture(size: usize) -> Image {
    let mut data = vec![0u8; size * size * 4];
    for y in 0..size {
        let ny = y as f32 / (size - 1) as f32 * 2.0 - 1.0;
        for x in 0..size {
            let nx = x as f32 / (size - 1) as f32 * 2.0 - 1.0;
            let r = (nx * nx + ny * ny).sqrt().clamp(0.0, 1.0);
            let falloff = (1.0 - r * r).powi(2) * (-r * 1.4).exp();
            let edge = (1.0 - nx.abs()).min(1.0 - ny.abs()).clamp(0.0, 0.12) / 0.12;
            let alpha = (falloff * edge).clamp(0.0, 1.0);
            let idx = (y * size + x) * 4;
            data[idx] = 255;
            data[idx + 1] = 255;
            data[idx + 2] = 255;
            data[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }

    make_sprite_image(size, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puff_mist_and_light_pool_sprites_fade_to_zero_at_corners() {
        let center_idx = ((16 * 32) + 16) * 4;

        let puff = generate_soft_puff_texture(32);
        let bytes = puff.data.as_ref().unwrap();
        assert_eq!(bytes.len(), 32 * 32 * 4);
        assert_eq!(bytes[3], 0, "Corner pixel should have zero alpha");
        assert!(bytes[center_idx + 3] > 200, "Center should be opaque");

        let mist = generate_wet_mist_texture(32);
        let mist_bytes = mist.data.as_ref().unwrap();
        assert_eq!(mist_bytes.len(), 32 * 32 * 4);
        assert_eq!(mist_bytes[3], 0, "Mist corner pixel should have zero alpha");
        assert!(
            mist_bytes[center_idx + 3] > 80,
            "Mist center should have non-zero alpha"
        );

        let pool = generate_light_pool_texture(32);
        let pool_bytes = pool.data.as_ref().unwrap();
        assert_eq!(pool_bytes.len(), 32 * 32 * 4);
        assert_eq!(pool_bytes[3], 0, "Pool corner pixel should have zero alpha");
        assert!(
            pool_bytes[center_idx + 3] > 200,
            "Pool center should be bright"
        );
    }
}
