import bevy_pbr::{
    render::{
        pbr_fragment::pbr_input_from_standard_material,
        forward_io::{VertexOutput, FragmentOutput},
    },
};

struct VolumetricBeamUniform {
    color_and_intensity: vec4<f32>,
    falloff_params: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> beam_uniform: VolumetricBeamUniform;

@fragment
fn fragment(
    vertex_output: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    let pbr_input = pbr_input_from_standard_material(vertex_output, is_front);

    let edge_power = beam_uniform.falloff_params.x;
    let axial_power = beam_uniform.falloff_params.y;
    let top_fade_end = beam_uniform.falloff_params.z;

    let t = clamp(vertex_output.uv.y, 0.0, 1.0);
    let axial_fade = smoothstep(0.0, top_fade_end, t) * pow(1.0 - t, axial_power);

    let n = normalize(pbr_input.N);
    let v = normalize(pbr_input.V);
    let ndotv = clamp(abs(dot(n, v)), 0.0, 1.0);
    let radial_fade = pow(ndotv, edge_power);

    let intensity = beam_uniform.color_and_intensity.w;
    let alpha = clamp(axial_fade * radial_fade * intensity, 0.0, 1.0);
    let beam_rgb = beam_uniform.color_and_intensity.rgb * alpha;

    var out: FragmentOutput;
    out.color = vec4<f32>(beam_rgb, alpha);
    return out;
}
