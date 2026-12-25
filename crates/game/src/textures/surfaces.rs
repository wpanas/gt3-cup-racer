//! Tileable procedural PBR track surface textures (asphalt, grass, gravel, curb).

use bevy::{prelude::*, render::render_resource::TextureFormat};

use super::noise::{
    hash2, heightfield_to_normal_map, lerp, make_repeating_image, periodic_fbm, periodic_noise,
    smoothstep,
};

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
            let puddle_mask = smoothstep(0.46, 0.59, macro_puddle);

            // Medium surface wear & micro-aggregate grain.
            let mid_wear = periodic_fbm(u, v, 8, 3, 29);
            let grit = hash2(x as i32, y as i32, 71);
            let fine_stone = periodic_noise(u, v, 64, 103) * 0.65 + grit * 0.35;

            // Wet puddles look slightly darker & richer; damp asphalt has subtle silver-grey mineral glint.
            let base_luma = lerp(0.115, 0.165, mid_wear) + (fine_stone - 0.5) * 0.045;
            let puddle_darken = lerp(1.0, 0.56, puddle_mask);
            let r = (base_luma * puddle_darken * 0.96).clamp(0.03, 0.35);
            let g = (base_luma * puddle_darken * 0.99).clamp(0.03, 0.36);
            let b = (base_luma * puddle_darken * 1.08).clamp(0.04, 0.40);

            // Roughness: glossy rain puddles (0.08-0.115) vs. damp coarse tarmac (0.48-0.66).
            let damp_rough = lerp(0.48, 0.66, mid_wear) + (fine_stone - 0.5) * 0.08;
            let wet_rough = 0.08 + fine_stone * 0.035;
            let roughness = lerp(damp_rough, wet_rough, puddle_mask).clamp(0.06, 0.85);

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

/// Generates dry sunlit racing asphalt: even tarmac albedo, natural high roughness (`0.68..0.84`),
/// and crisp micro-aggregate normal map without wet puddles or low-frequency blotches.
pub fn generate_dry_asphalt_maps(size: usize) -> (Image, Image, Image) {
    let mut albedo = vec![0u8; size * size * 4];
    let mut mr = vec![0u8; size * size * 4];
    let mut heights = vec![0.0f32; size * size];

    for y in 0..size {
        let v = y as f32 / size as f32;
        for x in 0..size {
            let u = x as f32 / size as f32;

            // Subtle high-to-mid aggregate variation (avoiding low-freq blotches that tile visibly).
            let mid_wear = periodic_fbm(u, v, 10, 3, 37);
            let grit = hash2(x as i32, y as i32, 79);
            let fine_stone = periodic_noise(u, v, 64, 107) * 0.55
                + periodic_noise(u, v, 32, 131) * 0.25
                + grit * 0.20;

            let base_luma = lerp(0.145, 0.168, mid_wear) + (fine_stone - 0.5) * 0.042;
            let r = (base_luma * 1.02).clamp(0.06, 0.34);
            let g = (base_luma * 1.00).clamp(0.06, 0.34);
            let b = (base_luma * 0.96).clamp(0.06, 0.34);

            // Natural dry tarmac roughness (0.68..0.84) with zero mirror-smooth puddles.
            let roughness =
                (lerp(0.70, 0.82, mid_wear) + (fine_stone - 0.5) * 0.08).clamp(0.64, 0.88);
            heights[y * size + x] = fine_stone * 0.82 + mid_wear * 0.18;

            let idx = (y * size + x) * 4;
            albedo[idx] = (r * 255.0).round() as u8;
            albedo[idx + 1] = (g * 255.0).round() as u8;
            albedo[idx + 2] = (b * 255.0).round() as u8;
            albedo[idx + 3] = 255;

            mr[idx] = 255;
            mr[idx + 1] = (roughness * 255.0).round() as u8;
            mr[idx + 2] = 0;
            mr[idx + 3] = 255;
        }
    }

    (
        make_repeating_image(size, TextureFormat::Rgba8UnormSrgb, albedo),
        make_repeating_image(size, TextureFormat::Rgba8Unorm, mr),
        heightfield_to_normal_map(&heights, size, 0.55),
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

/// Generates dark mossy Black Forest floor turf without stadium mowing stripes.
pub fn generate_forest_floor_grass_maps(size: usize) -> (Image, Image) {
    let mut albedo = vec![0u8; size * size * 4];
    let mut heights = vec![0.0f32; size * size];

    for y in 0..size {
        let v = y as f32 / size as f32;
        for x in 0..size {
            let u = x as f32 / size as f32;

            let macro_moss = periodic_fbm(u, v, 3, 4, 601);
            let mid_clump = periodic_fbm(u, v, 9, 3, 617);
            let fine_detail =
                periodic_noise(u, v, 52, 641) * 0.60 + hash2(x as i32, y as i32, 653) * 0.40;

            let r = lerp(0.032, 0.068, macro_moss) * lerp(0.82, 1.15, mid_clump)
                + (fine_detail - 0.5) * 0.016;
            let g = lerp(0.088, 0.148, macro_moss) * lerp(0.84, 1.14, mid_clump)
                + (fine_detail - 0.5) * 0.026;
            let b = lerp(0.044, 0.078, macro_moss) * lerp(0.85, 1.15, mid_clump)
                + (fine_detail - 0.5) * 0.016;

            heights[y * size + x] = fine_detail * 0.55 + mid_clump * 0.30 + macro_moss * 0.15;

            let idx = (y * size + x) * 4;
            albedo[idx] = (r.clamp(0.01, 0.35) * 255.0).round() as u8;
            albedo[idx + 1] = (g.clamp(0.02, 0.42) * 255.0).round() as u8;
            albedo[idx + 2] = (b.clamp(0.01, 0.35) * 255.0).round() as u8;
            albedo[idx + 3] = 255;
        }
    }

    (
        make_repeating_image(size, TextureFormat::Rgba8UnormSrgb, albedo),
        heightfield_to_normal_map(&heights, size, 1.9),
    )
}

/// Generates wind-rippled golden-tan North Sea coastal dune sand albedo and normal maps.
pub fn generate_coastal_dune_sand_maps(size: usize) -> (Image, Image) {
    let mut albedo = vec![0u8; size * size * 4];
    let mut heights = vec![0.0f32; size * size];

    for y in 0..size {
        let v = y as f32 / size as f32;
        for x in 0..size {
            let u = x as f32 / size as f32;

            let macro_drift = periodic_fbm(u, v, 2, 4, 719);
            let mid_patch = periodic_fbm(u, v, 6, 3, 733);
            let ripple_mask = smoothstep(0.30, 0.72, periodic_fbm(u, v, 2, 3, 709));
            let warp_a = (periodic_fbm(u, v, 2, 3, 701) - 0.5) * 0.55;
            let warp_b = (periodic_noise(u, v, 4, 743) - 0.5) * 0.20;

            // Subtle, organically curved wind-blown sand ripples in wind-exposed patches.
            let phase = ((u + v * 2.0) * 5.0 + (warp_a + warp_b) * 5.0) * std::f32::consts::TAU;
            let ripple_raw = ((phase.sin() + 0.25 * (2.0 * phase - 0.35).sin()) / 1.25) * 0.5 + 0.5;
            let ripple = lerp(0.5, ripple_raw, ripple_mask);

            let grain =
                periodic_noise(u, v, 64, 751) * 0.55 + hash2(x as i32, y as i32, 769) * 0.45;

            let tone = lerp(0.965, 1.035, ripple)
                * lerp(0.91, 1.09, macro_drift)
                * lerp(0.95, 1.05, mid_patch)
                + (grain - 0.5) * 0.07;
            let r = (0.81 * tone).clamp(0.45, 0.96);
            let g = (0.71 * tone).clamp(0.38, 0.90);
            let b = (0.52 * tone).clamp(0.25, 0.74);

            heights[y * size + x] =
                ripple * 0.42 + mid_patch * 0.28 + macro_drift * 0.16 + grain * 0.14;

            let idx = (y * size + x) * 4;
            albedo[idx] = (r * 255.0).round() as u8;
            albedo[idx + 1] = (g * 255.0).round() as u8;
            albedo[idx + 2] = (b * 255.0).round() as u8;
            albedo[idx + 3] = 255;
        }
    }

    (
        make_repeating_image(size, TextureFormat::Rgba8UnormSrgb, albedo),
        heightfield_to_normal_map(&heights, size, 1.25),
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

/// Generates a tileable galvanized-steel wire-mesh texture for trackside catch-fencing.
pub fn generate_catch_fence_mesh_texture(size: usize) -> Image {
    let mut data = vec![0u8; size * size * 4];
    let primary_step = (size / 8).max(4);
    let secondary_step = (primary_step / 2).max(2);

    for y in 0..size {
        let ym = y % primary_step;
        let ys = y % secondary_step;
        let primary_y = ym < 2;
        let secondary_y = ys == 0;
        for x in 0..size {
            let xm = x % primary_step;
            let xs = x % secondary_step;
            let primary_x = xm < 2;
            let secondary_x = xs == 0;

            let (r, g, b, a) = if primary_x || primary_y {
                (196u8, 203u8, 212u8, 215u8)
            } else if secondary_x || secondary_y {
                (178u8, 185u8, 194u8, 115u8)
            } else {
                (142u8, 150u8, 160u8, 16u8)
            };

            let idx = (y * size + x) * 4;
            data[idx] = r;
            data[idx + 1] = g;
            data[idx + 2] = b;
            data[idx + 3] = a;
        }
    }

    make_repeating_image(size, TextureFormat::Rgba8UnormSrgb, data)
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
    fn dry_asphalt_maps_have_even_high_roughness_without_puddles() {
        let (albedo, mr, normal) = generate_dry_asphalt_maps(64);
        assert_eq!(albedo.data.as_ref().map(Vec::len), Some(64 * 64 * 4));
        assert_eq!(mr.data.as_ref().map(Vec::len), Some(64 * 64 * 4));
        assert_eq!(normal.data.as_ref().map(Vec::len), Some(64 * 64 * 4));

        let mr_bytes = mr.data.as_ref().unwrap();
        let mut min_rough = 255u8;
        for px in mr_bytes.as_chunks::<4>().0 {
            min_rough = min_rough.min(px[1]);
            assert_eq!(px[2], 0, "Asphalt metallic channel should stay 0");
        }
        assert!(
            min_rough >= 153,
            "Dry asphalt should have no mirror puddles (min_rough={min_rough})"
        );
    }

    #[test]
    fn grass_gravel_and_curb_maps_generate_expected_sizes() {
        let (grass, grass_n) = generate_mowed_grass_maps(64);
        let (forest, forest_n) = generate_forest_floor_grass_maps(64);
        let (gravel, gravel_n) = generate_raked_gravel_maps(64);
        let curb = generate_weathered_curb_map(32);

        assert_eq!(grass.data.as_ref().unwrap().len(), 64 * 64 * 4);
        assert_eq!(grass_n.data.as_ref().unwrap().len(), 64 * 64 * 4);
        assert_eq!(forest.data.as_ref().unwrap().len(), 64 * 64 * 4);
        assert_eq!(forest_n.data.as_ref().unwrap().len(), 64 * 64 * 4);
        assert_eq!(gravel.data.as_ref().unwrap().len(), 64 * 64 * 4);
        assert_eq!(gravel_n.data.as_ref().unwrap().len(), 64 * 64 * 4);
        assert_eq!(curb.data.as_ref().unwrap().len(), 32 * 32 * 4);

        for px in forest_n.data.as_ref().unwrap().as_chunks::<4>().0 {
            assert!(px[2] >= 128, "Normal Z should face +Z in tangent space");
            assert_eq!(px[3], 255);
        }

        let avg_luma = |img: &Image| -> f32 {
            let bytes = img.data.as_ref().unwrap();
            let sum: u32 = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|px| u32::from(px[0]) + u32::from(px[1]) + u32::from(px[2]))
                .sum();
            sum as f32 / (bytes.len() / 4) as f32
        };
        assert!(
            avg_luma(&forest) < avg_luma(&grass),
            "Forest floor grass should be darker than mowed stadium grass"
        );
    }

    #[test]
    fn coastal_dune_sand_maps_have_warm_palette_and_valid_normals() {
        let (sand, sand_n) = generate_coastal_dune_sand_maps(64);
        let (gravel, _) = generate_raked_gravel_maps(64);

        assert_eq!(sand.data.as_ref().unwrap().len(), 64 * 64 * 4);
        assert_eq!(sand_n.data.as_ref().unwrap().len(), 64 * 64 * 4);

        let sand_bytes = sand.data.as_ref().unwrap();
        let mut r_sum = 0u64;
        let mut g_sum = 0u64;
        let mut b_sum = 0u64;
        for px in sand_bytes.as_chunks::<4>().0 {
            assert!(
                px[0] > px[1] && px[1] > px[2],
                "Expected warm golden-tan RGB ordering (r > g > b), got {px:?}"
            );
            assert_eq!(px[3], 255);
            r_sum += u64::from(px[0]);
            g_sum += u64::from(px[1]);
            b_sum += u64::from(px[2]);
        }
        assert!(r_sum > g_sum && g_sum > b_sum);

        let avg_luma = |img: &Image| -> f32 {
            let bytes = img.data.as_ref().unwrap();
            let sum: u32 = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|px| u32::from(px[0]) + u32::from(px[1]) + u32::from(px[2]))
                .sum();
            sum as f32 / (bytes.len() / 4) as f32
        };
        assert!(
            avg_luma(&sand) > avg_luma(&gravel),
            "Coastal dune sand should be brighter/creamier than raked gravel"
        );

        let n_bytes = sand_n.data.as_ref().unwrap();
        let mut min_nx = 255u8;
        let mut max_nx = 0u8;
        for px in n_bytes.as_chunks::<4>().0 {
            assert!(px[2] >= 128, "Normal Z should face +Z in tangent space");
            assert_eq!(px[3], 255);
            min_nx = min_nx.min(px[0]);
            max_nx = max_nx.max(px[0]);
        }
        assert!(
            max_nx - min_nx > 12,
            "Wind-rippled sand normal map should have noticeable X slope variation (min={min_nx}, max={max_nx})"
        );
    }

    #[test]
    fn catch_fence_mesh_texture_has_repeating_wire_grid_and_translucent_cells() {
        let img = generate_catch_fence_mesh_texture(128);
        assert_eq!(img.texture_descriptor.size.width, 128);
        assert_eq!(img.texture_descriptor.size.height, 128);
        let bytes = img.data.as_ref().unwrap();
        assert_eq!(bytes.len(), 128 * 128 * 4);
        assert!(matches!(
            img.sampler,
            bevy::image::ImageSampler::Descriptor(ref desc)
                if desc.address_mode_u == bevy::image::ImageAddressMode::Repeat
                    && desc.address_mode_v == bevy::image::ImageAddressMode::Repeat
        ));

        let mut wire_pixels = 0usize;
        let mut open_pixels = 0usize;
        for px in bytes.as_chunks::<4>().0 {
            if px[3] >= 200 {
                wire_pixels += 1;
            } else if px[3] <= 24 {
                open_pixels += 1;
            }
        }
        assert!(wire_pixels > 0, "expected primary wire pixels");
        assert!(open_pixels > wire_pixels, "expected mostly open cells");
    }
}
