import bevy_pbr::{
    render::{
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
        forward_io::{VertexOutput, FragmentOutput},
        pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
    },
    decal::clustered::apply_decals,
};

struct WetLightStrip {
    endpoints_xz: vec4<f32>,
    color_and_spread: vec4<f32>,
};

struct WetAsphaltUniform {
    car_pos_heading_brake: vec4<f32>,
    ghost_pos_heading_active: vec4<f32>,
    time_and_params: vec4<f32>,
    sky_refl_zenith: vec4<f32>,
    sky_refl_horizon: vec4<f32>,
    sun_dir_and_pad: vec4<f32>,
    sun_sheen_color: vec4<f32>,
    light_strips: array<WetLightStrip, 12>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> wet_uniform: WetAsphaltUniform;

fn headlight_puddle_streak(local_fwd: f32, local_right: f32, lane_offset: f32) -> f32 {
    let fwd_t = clamp((local_fwd - 2.15) / 28.0, 0.0, 1.0);
    let fwd_mask = smoothstep(2.05, 2.95, local_fwd) * pow(1.0 - fwd_t, 1.35);
    let beam_half = 0.24 + fwd_t * 1.45;
    let lat_d = abs(local_right - lane_offset) / beam_half;
    let lat_mask = exp(-lat_d * lat_d * 2.4);
    return fwd_mask * lat_mask;
}

fn taillight_bar_puddle_streak(local_fwd: f32, local_right: f32, car_braking: f32) -> f32 {
    let back_d = -local_fwd;
    let streak_len = mix(4.2, 13.5, car_braking);
    let back_t = clamp((back_d - 2.05) / streak_len, 0.0, 1.0);
    let falloff_exp = mix(2.2, 1.45, car_braking);
    let back_mask = smoothstep(1.95, 2.75, back_d) * pow(1.0 - back_t, falloff_exp);
    let bar_half = 0.68;
    let edge_d = max(abs(local_right) - bar_half, 0.0);
    let spread = mix(0.18, 0.24, car_braking) + back_t * mix(0.55, 1.10, car_braking);
    let lat_mask = exp(-(edge_d / spread) * (edge_d / spread) * 2.2);
    return back_mask * lat_mask;
}

fn light_strip_reflection(wxz: vec2<f32>, view_xz: vec2<f32>, strip: WetLightStrip) -> vec3<f32> {
    let a = strip.endpoints_xz.xy;
    let b = strip.endpoints_xz.zw;
    let ab = b - a;
    let ab_len2 = max(dot(ab, ab), 0.001);
    let t = clamp(dot(wxz - a, ab) / ab_len2, 0.0, 1.0);
    let closest = a + ab * t;
    let delta = wxz - closest;
    let spread = max(strip.color_and_spread.w, 0.5);
    let side_xz = vec2<f32>(-view_xz.y, view_xz.x);
    let along = dot(delta, view_xz) / (spread * 1.65);
    let perp = dot(delta, side_xz) / (spread * 0.85);
    let falloff = exp(-(along * along + perp * perp) * 1.35);
    return strip.color_and_spread.rgb * falloff;
}

@fragment
fn fragment(
    vertex_output: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var in = vertex_output;
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color,
    );

    apply_decals(&pbr_input);

    // Puddle mask derived from procedural asphalt roughness texture (puddles have low roughness ~0.08-0.115).
    let rough = pbr_input.material.perceptual_roughness;
    let wetness = wet_uniform.time_and_params.z;
    let puddle = clamp((0.42 - rough) * 3.1, 0.0, 1.0) * wetness;
    let damp = clamp((0.72 - rough) * 1.45, 0.0, 1.0) * wetness;

    // Modulate dry tarmac roughness by the rubbered-in racing groove encoded in vertex color.
    let rubber_line_strength = wet_uniform.sun_sheen_color.w;
    let groove_mask = clamp((1.16 - in.color.r) / 0.58, 0.0, 1.0) * rubber_line_strength;
    if rubber_line_strength > 0.001 {
        pbr_input.material.perceptual_roughness = clamp(
            rough - groove_mask * 0.28 + (1.0 - groove_mask) * 0.04 * rubber_line_strength,
            0.34,
            0.92,
        );
    }
    let dry_rough = pbr_input.material.perceptual_roughness;

    // Subtle rain-puddle surface ripple in normal for live specular glint.
    let wxz = in.world_position.xz;
    let t = wet_uniform.time_and_params.x;
    let ripple_a = sin(wxz.x * 2.6 + wxz.y * 2.1 + t * 2.2) * cos(wxz.y * 3.1 - t * 1.7);
    let ripple_b = cos(wxz.x * 5.2 - wxz.y * 4.3 + t * 3.1);
    let ripple = (ripple_a * 0.6 + ripple_b * 0.4) * puddle * 0.025;
    pbr_input.N = normalize(pbr_input.N + vec3<f32>(ripple, 0.0, -ripple * 0.8));

    var out: FragmentOutput;
    if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
    } else {
        out.color = pbr_input.material.base_color;
    }

    // Grazing Fresnel reflection of sky & horizon across rain puddles (zero when dry).
    let view_dir = normalize(pbr_input.V);
    let n_dot_v = clamp(dot(pbr_input.N, view_dir), 0.04, 1.0);
    if wetness > 0.001 {
        let fresnel = mix(0.08, 0.90, pow(1.0 - n_dot_v, 2.8));
        let refl = reflect(-view_dir, pbr_input.N);
        let sky_band = clamp(refl.y * 1.5, 0.0, 1.0);
        let horizon_band = exp(-abs(refl.y) * 5.0);
        let sky_refl_color = mix(
            wet_uniform.sky_refl_zenith.rgb * 2.0,
            wet_uniform.sky_refl_zenith.rgb,
            sky_band,
        ) + wet_uniform.sky_refl_horizon.rgb * horizon_band;
        let sky_refl_amount = (puddle * 0.88 + damp * 0.14) * fresnel;
        out.color = vec4<f32>(out.color.rgb + sky_refl_color * sky_refl_amount, out.color.a);

        // World-space trackside architectural & gantry LED reflections across wet puddles.
        let v_xz_len = length(pbr_input.V.xz);
        let view_xz = select(
            vec2<f32>(0.0, 1.0),
            pbr_input.V.xz / max(v_xz_len, 0.0001),
            v_xz_len > 0.05,
        );
        let strip_count = min(u32(round(max(wet_uniform.sun_dir_and_pad.w, 0.0))), 12u);
        var strip_accum = vec3<f32>(0.0, 0.0, 0.0);
        for (var i: u32 = 0u; i < strip_count; i = i + 1u) {
            strip_accum = strip_accum + light_strip_reflection(wxz, view_xz, wet_uniform.light_strips[i]);
        }
        let strip_mask = (puddle * 0.92 + damp * 0.24) * mix(0.45, 1.0, fresnel) * (1.0 + ripple * 4.5);
        out.color = vec4<f32>(out.color.rgb + strip_accum * strip_mask, out.color.a);
    }

    // Grazing-angle golden-hour specular sheen on dry asphalt.
    let sun_sheen_strength = wet_uniform.sky_refl_horizon.w;
    if sun_sheen_strength > 0.001 {
        let sun_dir = normalize(wet_uniform.sun_dir_and_pad.xyz);
        let half_vec = normalize(view_dir + sun_dir);
        let n_dot_h = clamp(dot(pbr_input.N, half_vec), 0.0, 1.0);
        let n_dot_l = clamp(dot(pbr_input.N, sun_dir), 0.0, 1.0);
        let micro_smooth = clamp(1.15 - dry_rough, 0.25, 1.0);
        let spec_power = mix(18.0, 72.0, micro_smooth);
        let spec = pow(n_dot_h, spec_power) * micro_smooth;
        let grazing_fresnel = mix(0.18, 1.0, pow(1.0 - n_dot_v, 3.0));
        let groove_sheen_boost = mix(1.0, 0.55 + 0.85 * groove_mask, rubber_line_strength);
        let sheen =
            spec * grazing_fresnel * (0.35 + 0.65 * n_dot_l) * sun_sheen_strength * groove_sheen_boost;
        out.color = vec4<f32>(
            out.color.rgb + wet_uniform.sun_sheen_color.rgb * sheen,
            out.color.a,
        );
    }

    let refl_surface = mix(0.22, 1.0, puddle);
    let headlight_refl_strength = wet_uniform.time_and_params.w;
    if headlight_refl_strength > 0.001 {
        // Live player car wet-asphalt headlight & crimson brake-light puddle reflections.
        let car_rel = wxz - wet_uniform.car_pos_heading_brake.xy;
        let car_h = wet_uniform.car_pos_heading_brake.z;
        let car_braking = wet_uniform.car_pos_heading_brake.w;
        let car_fwd = vec2<f32>(cos(car_h), -sin(car_h));
        let car_right = vec2<f32>(sin(car_h), cos(car_h));
        let c_fwd = dot(car_rel, car_fwd);
        let c_right = dot(car_rel, car_right);

        let head_refl = headlight_puddle_streak(c_fwd, c_right, -0.64)
            + headlight_puddle_streak(c_fwd, c_right, 0.64);
        let tail_refl = taillight_bar_puddle_streak(c_fwd, c_right, car_braking);

        let head_color = vec3<f32>(1.20, 1.38, 1.75)
            * head_refl
            * refl_surface
            * 1.15
            * headlight_refl_strength;
        let brake_boost = mix(0.14, 1.85, car_braking);
        let tail_color = vec3<f32>(1.75, 0.14, 0.10)
            * tail_refl
            * refl_surface
            * brake_boost
            * headlight_refl_strength;
        out.color = vec4<f32>(out.color.rgb + head_color + tail_color, out.color.a);
    }

    // Live electric-cyan holographic ghost puddle reflection when ghost is active.
    let ghost_active = wet_uniform.ghost_pos_heading_active.w;
    let ghost_refl_strength = wet_uniform.sky_refl_zenith.w;
    if ghost_active > 0.5 && ghost_refl_strength > 0.001 {
        let g_rel = wxz - wet_uniform.ghost_pos_heading_active.xy;
        let g_h = wet_uniform.ghost_pos_heading_active.z;
        let g_fwd_dir = vec2<f32>(cos(g_h), -sin(g_h));
        let g_right_dir = vec2<f32>(sin(g_h), cos(g_h));
        let g_f = dot(g_rel, g_fwd_dir);
        let g_r = dot(g_rel, g_right_dir);
        let g_dist = length(vec2<f32>(g_f / 4.2, g_r / 1.55));
        let g_glow = exp(-g_dist * g_dist * 1.45) * refl_surface * ghost_refl_strength;
        out.color = vec4<f32>(
            out.color.rgb + vec3<f32>(0.12, 0.92, 1.35) * g_glow * 0.85,
            out.color.a,
        );
    }

    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
