use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{
        Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
    },
};

/// Bundle of procedural PBR surface textures generated once at scene startup.
pub struct TrackPbrTextures {
    pub asphalt_albedo: Handle<Image>,
    pub asphalt_metallic_roughness: Handle<Image>,
    pub asphalt_normal: Handle<Image>,
    pub grass_albedo: Handle<Image>,
    pub grass_normal: Handle<Image>,
    pub gravel_albedo: Handle<Image>,
    pub gravel_normal: Handle<Image>,
    pub curb_albedo: Handle<Image>,
}

/// Generates all procedural tileable track surface textures and adds them to `images`.
pub fn create_track_pbr_textures(images: &mut Assets<Image>) -> TrackPbrTextures {
    let (asphalt_albedo, asphalt_mr, asphalt_norm) = generate_wet_asphalt_maps(256);
    let (grass_albedo, grass_norm) = generate_mowed_grass_maps(256);
    let (gravel_albedo, gravel_norm) = generate_raked_gravel_maps(256);
    let curb_albedo = generate_weathered_curb_map(128);

    TrackPbrTextures {
        asphalt_albedo: images.add(asphalt_albedo),
        asphalt_metallic_roughness: images.add(asphalt_mr),
        asphalt_normal: images.add(asphalt_norm),
        grass_albedo: images.add(grass_albedo),
        grass_normal: images.add(grass_norm),
        gravel_albedo: images.add(gravel_albedo),
        gravel_normal: images.add(gravel_norm),
        curb_albedo: images.add(curb_albedo),
    }
}

#[inline]
fn hash2(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut h = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iy as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Seamless periodic 2D value noise over an integer period `period` in `[0, 1]`.
fn periodic_noise(u: f32, v: f32, period: i32, seed: u32) -> f32 {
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
fn periodic_fbm(u: f32, v: f32, base_period: i32, octaves: u32, seed: u32) -> f32 {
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

fn make_repeating_image(size: usize, format: TextureFormat, data: Vec<u8>) -> Image {
    let mut img = Image::new(
        Extent3d {
            width: size as u32,
            height: size as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    let mut desc = ImageSamplerDescriptor::linear();
    desc.address_mode_u = ImageAddressMode::Repeat;
    desc.address_mode_v = ImageAddressMode::Repeat;
    desc.address_mode_w = ImageAddressMode::Repeat;
    img.sampler = bevy::image::ImageSampler::Descriptor(desc);
    img
}

/// Converts a tileable scalar heightmap `[size * size]` into a tangent-space RGBA normal map.
fn heightfield_to_normal_map(heights: &[f32], size: usize, strength: f32) -> Image {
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

/// Generates rain-slicked wet racing asphalt: albedo, glTF metallic-roughness (`G = roughness`),
/// and micro-aggregate normal map (smoothed flat inside puddles).
pub fn generate_wet_asphalt_maps(size: usize) -> (Image, Image, Image) {
    let mut albedo = vec![0u8; size * size * 4];
    let mut mr = vec![0u8; size * size * 4];
    let mut heights = vec![0.0f32; size * size];

    for y in 0..size {
        let v = y as f32 / size as f32;
        for x in 0..size {
            let u = x as f32 / size as f32;

            // Low-frequency organic puddle basins.
            let macro_puddle = periodic_fbm(u, v, 2, 4, 11);
            let puddle_mask = smoothstep(0.47, 0.63, macro_puddle);

            // Medium surface wear & micro-aggregate grain.
            let mid_wear = periodic_fbm(u, v, 8, 3, 29);
            let grit = hash2(x as i32, y as i32, 71);
            let fine_stone = periodic_noise(u, v, 64, 103) * 0.65 + grit * 0.35;

            // Wet puddles look slightly darker & richer; damp asphalt has subtle silver-grey mineral glint.
            let base_luma = lerp(0.115, 0.165, mid_wear) + (fine_stone - 0.5) * 0.045;
            let puddle_darken = lerp(1.0, 0.68, puddle_mask);
            let r = (base_luma * puddle_darken * 0.96).clamp(0.03, 0.35);
            let g = (base_luma * puddle_darken * 0.99).clamp(0.03, 0.36);
            let b = (base_luma * puddle_darken * 1.08).clamp(0.04, 0.40);

            // Roughness: glossy rain puddles (0.14-0.185) vs. damp coarse tarmac (0.44-0.60).
            let damp_rough = lerp(0.42, 0.60, mid_wear) + (fine_stone - 0.5) * 0.08;
            let wet_rough = 0.14 + fine_stone * 0.045;
            let roughness = lerp(damp_rough, wet_rough, puddle_mask).clamp(0.10, 0.85);

            // Flatten aggregate height inside puddles so reflections gleam cleanly.
            heights[y * size + x] =
                (fine_stone * 0.75 + mid_wear * 0.25) * (1.0 - puddle_mask * 0.92);

            let idx = (y * size + x) * 4;
            albedo[idx] = (r * 255.0).round() as u8;
            albedo[idx + 1] = (g * 255.0).round() as u8;
            albedo[idx + 2] = (b * 255.0).round() as u8;
            albedo[idx + 3] = 255;

            // glTF metallic-roughness convention: G = roughness, B = metallic (0 for asphalt).
            let rough_u8 = (roughness * 255.0).round() as u8;
            mr[idx] = 255;
            mr[idx + 1] = rough_u8;
            mr[idx + 2] = 0;
            mr[idx + 3] = 255;
        }
    }

    (
        make_repeating_image(size, TextureFormat::Rgba8UnormSrgb, albedo),
        make_repeating_image(size, TextureFormat::Rgba8Unorm, mr),
        heightfield_to_normal_map(&heights, size, 0.80),
    )
}

/// Generates mowed stadium grass with diagonal mowing stripes and organic turf variation.
pub fn generate_mowed_grass_maps(size: usize) -> (Image, Image) {
    let mut albedo = vec![0u8; size * size * 4];
    let mut heights = vec![0.0f32; size * size];

    for y in 0..size {
        let v = y as f32 / size as f32;
        for x in 0..size {
            let u = x as f32 / size as f32;

            let macro_var = periodic_fbm(u, v, 4, 3, 211);
            let blades = periodic_noise(u, v, 48, 307) * 0.6 + hash2(x as i32, y as i32, 313) * 0.4;

            // Diagonal stadium mower stripes (periodic along u + v).
            let stripe_phase = ((u + v) * std::f32::consts::TAU * 2.0).sin();
            let stripe = smoothstep(-0.35, 0.35, stripe_phase);

            let r =
                lerp(0.075, 0.110, stripe) * lerp(0.82, 1.15, macro_var) + (blades - 0.5) * 0.025;
            let g =
                lerp(0.205, 0.275, stripe) * lerp(0.85, 1.12, macro_var) + (blades - 0.5) * 0.040;
            let b =
                lerp(0.085, 0.115, stripe) * lerp(0.84, 1.12, macro_var) + (blades - 0.5) * 0.020;

            heights[y * size + x] = blades * 0.7 + macro_var * 0.3;

            let idx = (y * size + x) * 4;
            albedo[idx] = (r.clamp(0.02, 0.45) * 255.0).round() as u8;
            albedo[idx + 1] = (g.clamp(0.04, 0.55) * 255.0).round() as u8;
            albedo[idx + 2] = (b.clamp(0.02, 0.45) * 255.0).round() as u8;
            albedo[idx + 3] = 255;
        }
    }

    (
        make_repeating_image(size, TextureFormat::Rgba8UnormSrgb, albedo),
        heightfield_to_normal_map(&heights, size, 1.6),
    )
}

/// Generates raked gravel trap texture with parallel rake lines and stone pebble grain.
pub fn generate_raked_gravel_maps(size: usize) -> (Image, Image) {
    let mut albedo = vec![0u8; size * size * 4];
    let mut heights = vec![0.0f32; size * size];

    for y in 0..size {
        let v = y as f32 / size as f32;
        for x in 0..size {
            let u = x as f32 / size as f32;

            // Parallel raked grooves along v with slight organic waviness.
            let wobble = (periodic_noise(u, v, 4, 401) - 0.5) * 0.04;
            let groove = ((v + wobble) * std::f32::consts::TAU * 10.0).sin() * 0.5 + 0.5;
            let pebble =
                periodic_noise(u, v, 56, 419) * 0.55 + hash2(x as i32, y as i32, 431) * 0.45;
            let patch = periodic_fbm(u, v, 5, 3, 449);

            let tone = lerp(0.86, 1.12, groove) * lerp(0.88, 1.12, patch) + (pebble - 0.5) * 0.14;
            let r = (0.52 * tone).clamp(0.18, 0.85);
            let g = (0.45 * tone).clamp(0.15, 0.78);
            let b = (0.34 * tone).clamp(0.10, 0.65);

            heights[y * size + x] = groove * 0.55 + pebble * 0.45;

            let idx = (y * size + x) * 4;
            albedo[idx] = (r * 255.0).round() as u8;
            albedo[idx + 1] = (g * 255.0).round() as u8;
            albedo[idx + 2] = (b * 255.0).round() as u8;
            albedo[idx + 3] = 255;
        }
    }

    (
        make_repeating_image(size, TextureFormat::Rgba8UnormSrgb, albedo),
        heightfield_to_normal_map(&heights, size, 3.0),
    )
}

/// Generates weathered painted curb surface detail (multiplied against red/white curb base colors).
pub fn generate_weathered_curb_map(size: usize) -> Image {
    let mut albedo = vec![0u8; size * size * 4];
    for y in 0..size {
        let v = y as f32 / size as f32;
        for x in 0..size {
            let u = x as f32 / size as f32;
            let grit = periodic_noise(u, v, 24, 509) * 0.6 + hash2(x as i32, y as i32, 521) * 0.4;
            // Subtle dark rubber scuffing near the inner curb edge.
            let scuff = smoothstep(0.65, 0.98, v) * periodic_fbm(u, v, 6, 3, 541) * 0.35;
            let shade = (0.86 + grit * 0.18 - scuff).clamp(0.45, 1.0);
            let c = (shade * 255.0).round() as u8;
            let idx = (y * size + x) * 4;
            albedo[idx] = c;
            albedo[idx + 1] = c;
            albedo[idx + 2] = c;
            albedo[idx + 3] = 255;
        }
    }
    make_repeating_image(size, TextureFormat::Rgba8UnormSrgb, albedo)
}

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

    Image::new(
        Extent3d {
            width: size as u32,
            height: size as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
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

    Image::new(
        Extent3d {
            width: size as u32,
            height: size as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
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
    Image::new(
        Extent3d {
            width: size as u32,
            height: size as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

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
    fn wet_asphalt_maps_have_puddle_roughness_contrast_and_valid_normals() {
        let (albedo, mr, normal) = generate_wet_asphalt_maps(64);
        assert_eq!(albedo.data.as_ref().map(Vec::len), Some(64 * 64 * 4));
        assert_eq!(mr.data.as_ref().map(Vec::len), Some(64 * 64 * 4));
        assert_eq!(normal.data.as_ref().map(Vec::len), Some(64 * 64 * 4));

        let mr_bytes = mr.data.as_ref().unwrap();
        let mut min_rough = 255u8;
        let mut max_rough = 0u8;
        for px in mr_bytes.as_chunks::<4>().0 {
            min_rough = min_rough.min(px[1]);
            max_rough = max_rough.max(px[1]);
            assert_eq!(px[2], 0, "Asphalt metallic channel should stay 0");
        }
        assert!(
            min_rough < 55 && max_rough > 110,
            "Expected puddle vs damp roughness contrast, got min={min_rough}, max={max_rough}"
        );

        let n_bytes = normal.data.as_ref().unwrap();
        for px in n_bytes.as_chunks::<4>().0 {
            assert!(px[2] >= 128, "Normal Z should face +Z in tangent space");
            assert_eq!(px[3], 255);
        }
    }

    #[test]
    fn grass_gravel_and_curb_maps_generate_expected_sizes() {
        let (grass, grass_n) = generate_mowed_grass_maps(64);
        let (gravel, gravel_n) = generate_raked_gravel_maps(64);
        let curb = generate_weathered_curb_map(32);

        assert_eq!(grass.data.as_ref().unwrap().len(), 64 * 64 * 4);
        assert_eq!(grass_n.data.as_ref().unwrap().len(), 64 * 64 * 4);
        assert_eq!(gravel.data.as_ref().unwrap().len(), 64 * 64 * 4);
        assert_eq!(gravel_n.data.as_ref().unwrap().len(), 64 * 64 * 4);
        assert_eq!(curb.data.as_ref().unwrap().len(), 32 * 32 * 4);
    }

    #[test]
    fn night_cubemap_and_puff_sprite_generate_valid_data() {
        assert_eq!(f32_to_f16(0.0), 0);
        assert_eq!(f32_to_f16(1.0), 0x3C00);
        assert_eq!(f32_to_f16(9.5), 0x48C0);

        let diff = build_night_cubemap_image(8, false);
        let spec = build_night_cubemap_image(16, true);
        assert_eq!(diff.data.as_ref().unwrap().len(), 8 * 8 * 6 * 8);
        assert_eq!(spec.data.as_ref().unwrap().len(), 16 * 16 * 6 * 8);

        let puff = generate_soft_puff_texture(32);
        let bytes = puff.data.as_ref().unwrap();
        assert_eq!(bytes.len(), 32 * 32 * 4);
        assert_eq!(bytes[3], 0, "Corner pixel should have zero alpha");
        let center_idx = ((16 * 32) + 16) * 4;
        assert!(bytes[center_idx + 3] > 200, "Center should be opaque");

        let mist = generate_wet_mist_texture(32);
        let mist_bytes = mist.data.as_ref().unwrap();
        assert_eq!(mist_bytes.len(), 32 * 32 * 4);
        assert_eq!(mist_bytes[3], 0, "Mist corner pixel should have zero alpha");
        assert!(
            mist_bytes[center_idx + 3] > 80,
            "Mist center should have non-zero alpha"
        );
    }
}
