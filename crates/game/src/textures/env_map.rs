//! Procedural HDR night-stadium IBL cubemap generator and binary16 encoding helper.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{
        Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
    },
};

use super::noise::smoothstep;

/// Converts finite `f32` to IEEE-754 binary16 (`f16`) bit pattern.
pub fn f32_to_f16(val: f32) -> u16 {
    let clamped = if val.is_finite() {
        val.clamp(-65504.0, 65504.0)
    } else {
        0.0
    };
    let bits = clamped.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mant = bits & 0x007F_FFFF;

    if exp == 0 {
        return sign;
    }
    let new_exp = exp - 127 + 15;
    if new_exp >= 31 {
        return sign | 0x7BFF; // max finite f16
    }
    if new_exp <= 0 {
        if new_exp < -10 {
            return sign;
        }
        let m = (mant | 0x0080_0000) >> (14 - new_exp);
        return sign | (m as u16);
    }
    sign | ((new_exp as u16) << 10) | ((mant >> 13) as u16)
}

/// Direction vector for cubemap face `face` (`0..6`: `+X, -X, +Y, -Y, +Z, -Z`) at UV `(u, v)` in `[-1, 1]`.
fn cubemap_dir(face: usize, u: f32, v: f32) -> Vec3 {
    match face {
        0 => Vec3::new(1.0, -v, -u),
        1 => Vec3::new(-1.0, -v, u),
        2 => Vec3::new(u, 1.0, v),
        3 => Vec3::new(u, -1.0, -v),
        4 => Vec3::new(u, -v, 1.0),
        _ => Vec3::new(-u, -v, -1.0),
    }
    .normalize()
}

fn build_night_cubemap_image(size: usize, specular: bool) -> Image {
    let mut bytes = Vec::with_capacity(size * size * 6 * 8);
    let lights = [
        (
            Vec3::new(0.62, 0.62, 0.48).normalize(),
            Vec3::new(2.8, 2.5, 2.2),
            0.978,
        ),
        (
            Vec3::new(-0.62, 0.62, 0.48).normalize(),
            Vec3::new(2.4, 2.6, 3.0),
            0.978,
        ),
        (
            Vec3::new(0.54, 0.58, -0.61).normalize(),
            Vec3::new(2.6, 2.2, 2.4),
            0.978,
        ),
        (
            Vec3::new(-0.56, 0.56, -0.61).normalize(),
            Vec3::new(1.8, 2.4, 3.0),
            0.976,
        ),
    ];

    for face in 0..6 {
        for y in 0..size {
            let v = ((y as f32 + 0.5) / size as f32) * 2.0 - 1.0;
            for x in 0..size {
                let u = ((x as f32 + 0.5) / size as f32) * 2.0 - 1.0;
                let dir = cubemap_dir(face, u, v);

                // Twilight sky gradient: deep indigo zenith -> electric cobalt -> warm dusk horizon -> dark ground.
                let horizon = (-dir.y.abs() * 5.2).exp();
                let sky_t = dir.y.clamp(0.0, 1.0);
                let zenith = Vec3::new(0.035, 0.065, 0.19);
                let mid_sky = Vec3::new(0.09, 0.17, 0.42);
                let horizon_glow = Vec3::new(0.42, 0.24, 0.52);
                let ground = Vec3::new(0.025, 0.035, 0.055);

                let mut rad = if dir.y >= 0.0 {
                    mid_sky.lerp(zenith, sky_t.sqrt())
                } else {
                    mid_sky.lerp(ground, (-dir.y * 3.0).clamp(0.0, 1.0))
                };
                rad += horizon_glow * horizon * 0.75;

                // Stadium floodlight softboxes for crisp clearcoat, glass, and wet-puddle reflections.
                for &(ldir, lcol, thresh) in &lights {
                    let d = dir.dot(ldir).max(0.0);
                    if specular {
                        let box_glow = smoothstep(thresh, 0.992, d);
                        let halo = d.powf(24.0) * 0.35;
                        rad += lcol * (box_glow + halo);
                    } else {
                        rad += lcol * d.powf(6.0) * 0.16;
                    }
                }

                for ch in [rad.x, rad.y, rad.z, 1.0] {
                    bytes.extend_from_slice(&f32_to_f16(ch).to_le_bytes());
                }
            }
        }
    }

    Image {
        texture_view_descriptor: Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::Cube),
            ..Default::default()
        }),
        ..Image::new(
            Extent3d {
                width: size as u32,
                height: size as u32,
                depth_or_array_layers: 6,
            },
            TextureDimension::D2,
            bytes,
            TextureFormat::Rgba16Float,
            RenderAssetUsages::RENDER_WORLD,
        )
    }
}

/// Generates a procedural HDR night-stadium IBL cubemap pair `(diffuse_map, specular_map)`.
pub fn create_night_stadium_env_map(images: &mut Assets<Image>) -> (Handle<Image>, Handle<Image>) {
    let diffuse = images.add(build_night_cubemap_image(16, false));
    let specular = images.add(build_night_cubemap_image(32, true));
    (diffuse, specular)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f32_to_f16_handles_special_and_normal_values() {
        assert_eq!(f32_to_f16(0.0), 0);
        assert_eq!(f32_to_f16(1.0), 0x3C00);
        assert_eq!(f32_to_f16(9.5), 0x48C0);
        assert_eq!(f32_to_f16(f32::NAN), 0);
        assert_eq!(f32_to_f16(f32::INFINITY), 0);
    }

    #[test]
    fn night_cubemap_generates_six_hdr_faces() {
        let diff = build_night_cubemap_image(8, false);
        let spec = build_night_cubemap_image(16, true);
        assert_eq!(diff.data.as_ref().unwrap().len(), 8 * 8 * 6 * 8);
        assert_eq!(spec.data.as_ref().unwrap().len(), 16 * 16 * 6 * 8);
    }
}
