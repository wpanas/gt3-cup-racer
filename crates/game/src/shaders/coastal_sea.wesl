import bevy_pbr::{
    render::{
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
        forward_io::{VertexOutput, FragmentOutput},
        pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
    },
};

struct CoastalSeaUniform {
    // (elapsed_secs, sun_glint_strength, foam_intensity, wave_scale)
    time_and_params: vec4<f32>,
    // (sun_dir.xyz, 0.0)
    sun_dir_and_pad: vec4<f32>,
    // Deep North Sea slate-teal linear RGB
    deep_color: vec4<f32>,
    // Sunlit shallow turquoise-green linear RGB
    shallow_color: vec4<f32>,
    // Warm sunlit ivory-white surf foam linear RGB
    foam_color: vec4<f32>,
    // (sky_horizon.rgb, glint_power)
    sky_horizon_and_glint: vec4<f32>,
    // (sky_zenith.rgb, 0.0)
    sky_zenith_and_pad: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> sea_uniform: CoastalSeaUniform;

fn shoreline_x(z: f32) -> f32 {
    return -306.0 - 0.045 * z + 11.0 * sin(z * 0.0065 + 0.5) + 6.0 * cos(z * 0.014 - 0.3);
}

fn shoreline_dx_dz(z: f32) -> f32 {
    return -0.045 + 0.0715 * cos(z * 0.0065 + 0.5) - 0.084 * sin(z * 0.014 - 0.3);
}

fn hash21(p: vec2<f32>) -> f32 {
    let p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    let q = p3 + dot(p3, p3.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm2(p: vec2<f32>) -> f32 {
    let n0 = value_noise(p);
    let n1 = value_noise(p * 2.13 + vec2<f32>(17.3, 9.7));
    return n0 * 0.65 + n1 * 0.35;
}

@fragment
fn fragment(
    vertex_output: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var in = vertex_output;
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let wxz = in.world_position.xz;
    let t = sea_uniform.time_and_params.x;
    let sun_glint_strength = sea_uniform.time_and_params.y;
    let foam_intensity = sea_uniform.time_and_params.z;
    let wave_scale = sea_uniform.time_and_params.w;

    // Screen-space anti-aliasing for high-frequency wave chop & micro-ripples.
    let px_size = max(fwidth(wxz.x), fwidth(wxz.y));
    let med_fade = 1.0 - smoothstep(0.35, 1.4, px_size);
    let micro_fade = 1.0 - smoothstep(0.10, 0.42, px_size);

    // Exact signed distance offshore (> 0 offshore, <= 0 on wet beach).
    let along = wxz.y;
    let shore_x = shoreline_x(along);
    let shore_slope = shoreline_dx_dz(along);
    let dist = shore_x - wxz.x;

    // Gentle organic along-coast phase modulation so wave crests curve naturally.
    let along_warp = sin(along * 0.017 + 0.4) * 1.45 + cos(along * 0.039 - 0.8) * 0.65;
    let coast_jitter = sin(along * 0.045 + 0.7) * 1.15
        + cos(along * 0.11 - 0.4) * 0.55
        + sin(along * 0.019 + t * 0.18) * 0.90;

    // 1. Shoreward-rolling wave trains & analytical surface normals.
    // Phase = dist * k + t * omega => constant phase moves toward dist -> 0 (shoreward).
    let p1 = dist * 0.24 + t * 1.25 + along_warp * 0.85;
    let s1 = sin(p1);
    let c1 = cos(p1);
    // Sharpened crests via (sin + 0.28 * sin(2p))
    let ds1 = (c1 + 0.56 * cos(p1 * 2.0)) * 0.085;

    let p2 = dist * 0.39 + along * 0.095 + t * 1.58 - along_warp * 0.45;
    let s2 = sin(p2);
    let c2 = cos(p2);
    let ds2 = c2 * 0.068;

    let shoal_mask = 1.0 - smoothstep(6.0, 64.0, max(dist, 0.0));
    let p3 = dist * 0.57 + t * 1.95 + coast_jitter * 0.75;
    let s3 = sin(p3);
    let c3 = cos(p3);
    let ds3 = (c3 + 0.45 * cos(p3 * 2.0)) * (0.055 + 0.065 * shoal_mask);

    // Medium crossing wind chop (warped to avoid regular grid patterns, attenuated at distance).
    let chop_warp = value_noise(wxz * 0.085) * 2.2;
    let p4 = wxz.x * 0.78 + wxz.y * 0.51 + chop_warp + t * 2.15;
    let p5 = -wxz.x * 1.05 + wxz.y * 0.89 - chop_warp * 0.8 + t * 2.55;
    let c4 = cos(p4) * 0.036 * med_fade;
    let c5 = cos(p5) * 0.028 * med_fade;

    // Fine sun-glint micro-ripples (only visible close to shore/camera).
    let p6 = wxz.x * 2.4 - wxz.y * 1.7 + chop_warp * 1.4 + t * 3.1;
    let p7 = wxz.x * 1.9 + wxz.y * 2.6 - chop_warp * 1.1 - t * 2.7;
    let c6 = cos(p6) * 0.015 * micro_fade;
    let c7 = cos(p7) * 0.012 * micro_fade;

    // Chain rule: d(dist)/dx = -1, d(dist)/dz = shore_slope.
    let d_dist_dx = -1.0;
    let d_dist_dz = shore_slope;
    let dh_dx = (
        ds1 * 0.24 * d_dist_dx
        + ds2 * 0.39 * d_dist_dx
        + ds3 * 0.57 * d_dist_dx
        + c4 * 0.78
        + c5 * -1.05
        + c6 * 2.4
        + c7 * 1.9
    ) * wave_scale;
    let dh_dz = (
        ds1 * (0.24 * d_dist_dz + 0.022 * cos(along * 0.017 + 0.4))
        + ds2 * (0.39 * d_dist_dz + 0.095)
        + ds3 * (0.57 * d_dist_dz + 0.032 * cos(along * 0.045 + 0.7))
        + c4 * 0.51
        + c5 * 0.89
        + c6 * -1.7
        + c7 * 2.6
    ) * wave_scale;

    pbr_input.N = normalize(vec3<f32>(-dh_dx, 1.0, -dh_dz));

    // 2. Depth-based water color & wave-crest translucency.
    let shallow_t = 1.0 - smoothstep(2.0, 52.0, max(dist, 0.0));
    let crest_height = clamp((s1 * 0.45 + s2 * 0.30 + s3 * 0.25) * 0.5 + 0.5, 0.0, 1.0);
    var water_rgb = mix(sea_uniform.deep_color.rgb, sea_uniform.shallow_color.rgb, shallow_t);
    water_rgb = water_rgb * mix(0.86, 1.24, crest_height * (0.45 + 0.55 * shallow_t));

    // 3. Breaking surf rollers & white shoreline foam.
    let lace_uv = vec2<f32>(dist * 0.14 + t * 0.24, along * 0.070);
    let lace_coarse = fbm2(lace_uv);
    let lace_fine = value_noise(lace_uv * 2.9 + vec2<f32>(t * 0.20, -t * 0.14));
    let lacy = smoothstep(0.20, 0.70, lace_coarse * 0.68 + lace_fine * 0.32);

    // Primary breaking surf roller train (active 0..40m offshore).
    let surf_phase = dist * 0.36 + t * 1.55 + coast_jitter;
    let surf_wave = sin(surf_phase);
    let surf_lip = pow(clamp(surf_wave * 0.5 + 0.5, 0.0, 1.0), 5.5) * 1.25;
    let surf_wake = pow(clamp(sin(surf_phase + 0.65) * 0.5 + 0.5, 0.0, 1.0), 2.8) * 0.58;
    let surf_zone = smoothstep(-0.5, 3.0, dist) * (1.0 - smoothstep(16.0, 42.0, dist));
    let primary_breakers = (surf_lip + surf_wake) * surf_zone * (0.30 + 0.70 * lacy);

    // Secondary nearshore chop breaker (active 0..24m offshore).
    let chop_phase = dist * 0.58 + t * 2.15 - coast_jitter * 0.70;
    let chop_lip = pow(clamp(sin(chop_phase) * 0.5 + 0.5, 0.0, 1.0), 6.0) * 1.15;
    let chop_zone = smoothstep(0.0, 2.5, dist) * (1.0 - smoothstep(10.0, 25.0, dist));
    let secondary_breakers = chop_lip * chop_zone * (0.25 + 0.75 * lacy) * 0.85;

    // Pulsing shoreline swash collar crashing onto the wet beach (-2.0m..11.0m).
    let swash_surge = 0.5 + 0.5 * sin(t * 1.55 + coast_jitter);
    let swash_edge = -1.4 * swash_surge - 0.8 * (lace_coarse - 0.5);
    let swash_reach = 4.8 + 6.2 * swash_surge;
    let swash_band = smoothstep(swash_edge - 1.0, swash_edge + 0.8, dist)
        * (1.0 - smoothstep(swash_reach * 0.42, swash_reach, dist));
    let swash_crest = smoothstep(swash_edge - 0.6, swash_edge + 1.2, dist)
        * (1.0 - smoothstep(swash_edge + 1.4, swash_edge + 3.2, dist));
    let swash_foam = (swash_band * (0.45 + 0.55 * lacy) + swash_crest * 0.85)
        * (0.78 + 0.32 * swash_surge);

    // Subtle offshore whitecap flecks on peak swell crests.
    let whitecap_zone = smoothstep(24.0, 48.0, dist);
    let whitecap_crest = smoothstep(0.75, 0.96, crest_height);
    let whitecaps = whitecap_zone * whitecap_crest * smoothstep(0.42, 0.78, lace_coarse) * 0.55;

    let foam_mask = clamp(
        (primary_breakers + secondary_breakers + swash_foam + whitecaps) * foam_intensity,
        0.0,
        1.0,
    );

    // 4. Foam PBR response: frothy matte white foam over glossy deep-to-shallow sea.
    pbr_input.material.base_color = vec4<f32>(
        mix(water_rgb, sea_uniform.foam_color.rgb, foam_mask),
        1.0,
    );
    pbr_input.material.perceptual_roughness = mix(0.11, 0.78, foam_mask);
    pbr_input.material.reflectance = vec3<f32>(mix(0.85, 0.16, foam_mask));

    var out: FragmentOutput;
    if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
    } else {
        out.color = pbr_input.material.base_color;
    }

    // 5. Grazing Fresnel sky reflection & golden-morning sun sparkle on open water.
    let view_dir = normalize(pbr_input.V);
    let n_dot_v = clamp(dot(pbr_input.N, view_dir), 0.04, 1.0);
    let fresnel = mix(0.05, 0.78, pow(1.0 - n_dot_v, 3.4));
    let refl = reflect(-view_dir, pbr_input.N);
    let sky_band = clamp(refl.y * 1.4, 0.0, 1.0);
    let horizon_band = exp(-abs(refl.y) * 4.5);
    let sky_refl = mix(
        sea_uniform.sky_horizon_and_glint.rgb * 0.50,
        sea_uniform.sky_zenith_and_pad.rgb,
        sky_band,
    ) + sea_uniform.sky_horizon_and_glint.rgb * horizon_band * 0.45;

    let water_only = 1.0 - foam_mask * 0.95;
    out.color = vec4<f32>(
        out.color.rgb + sky_refl * fresnel * 0.24 * water_only + sea_uniform.foam_color.rgb * foam_mask * 0.22,
        out.color.a,
    );

    if sun_glint_strength > 0.001 {
        let sun_dir = normalize(sea_uniform.sun_dir_and_pad.xyz);
        let half_vec = normalize(view_dir + sun_dir);
        let n_dot_h = clamp(dot(pbr_input.N, half_vec), 0.0, 1.0);
        let glint_pow = max(sea_uniform.sky_horizon_and_glint.w, 16.0);
        let sharp_glint = pow(n_dot_h, glint_pow) * 0.75;
        let broad_sheen = pow(n_dot_h, 14.0) * 0.20;
        let sun_glint = (sharp_glint + broad_sheen)
            * sun_glint_strength
            * (0.20 + 0.80 * fresnel)
            * water_only;
        out.color = vec4<f32>(
            out.color.rgb + sea_uniform.sky_horizon_and_glint.rgb * sun_glint,
            out.color.a,
        );
    }

    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
