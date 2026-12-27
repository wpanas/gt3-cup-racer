//! Tall steel catch-fencing along Circuit Zandvoort's banked corners and grandstand frontage.

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sim::{Track, TrackSample};

use super::ribbon::merge_transformed_meshes;
use crate::{grandstands::GrandstandPlacement, textures::generate_catch_fence_mesh_texture};

const MIN_BANK_RAD: f32 = 6.0 * std::f32::consts::PI / 180.0;
const FENCE_BEHIND_BARRIER_M: f32 = 0.35;
const POST_SPACING_M: f32 = 4.5;
const POST_BOTTOM_OFFSET: f32 = -0.20;
const POST_TOP_HEIGHT: f32 = 3.85;
const OVERHANG_INWARD_M: f32 = 0.94;
const OVERHANG_RISE_M: f32 = 0.66;
const PANEL_BOTTOM_HEIGHT: f32 = 0.92;
const PANEL_TOP_HEIGHT: f32 = 3.82;
const OVERHANG_TIP_HEIGHT: f32 = 4.48;
const UV_TILE_METERS: f32 = 1.6;

/// Contiguous sequence of track sample indices on one side of the track carrying catch-fencing.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CatchFenceSpan {
    pub side: f32,
    pub indices: Vec<usize>,
}

/// Returns `true` when catch-fencing should be generated for `track`.
pub(super) fn is_catch_fence_enabled(track: &Track) -> bool {
    track.id == sim::TrackId::Zandvoort.id() && !track.samples.is_empty()
}

/// Collects contiguous catch-fence spans along banked outer corners and grandstand frontage.
pub(super) fn collect_catch_fence_spans(track: &Track) -> Vec<CatchFenceSpan> {
    if !is_catch_fence_enabled(track) {
        return Vec::new();
    }

    let grandstands = crate::grandstands::compute_grandstand_placements(track);
    let mut spans = Vec::new();

    for side in [-1.0f32, 1.0f32] {
        let active: Vec<bool> = track
            .samples
            .iter()
            .map(|s| is_sample_fenced(s, side, &grandstands))
            .collect();
        spans.extend(group_contiguous_spans(side, &active));
    }

    spans
}

fn is_sample_fenced(sample: &TrackSample, side: f32, grandstands: &[GrandstandPlacement]) -> bool {
    let high_banked_outer = sample.bank.abs() >= MIN_BANK_RAD && side * sample.bank < 0.0;
    if high_banked_outer {
        return true;
    }

    let p_bar = sample.pos + sample.normal * (side * sample.barrier_offset_for_side(side));
    let outward = sample.normal * side;

    grandstands.iter().any(|gs| {
        let d = p_bar - gs.pos;
        let (sin_y, cos_y) = gs.yaw.sin_cos();
        let lx = d.x * cos_y - d.y * sin_y;
        let lz = d.x * sin_y + d.y * cos_y;
        lx.abs() <= gs.length * 0.5 + 6.0
            && lz > 0.0
            && lz <= gs.depth * 0.5 + 22.0
            && (gs.pos - p_bar).dot(outward) > 0.0
    })
}

fn group_contiguous_spans(side: f32, active: &[bool]) -> Vec<CatchFenceSpan> {
    let n = active.len();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut current = Vec::new();

    for (i, &is_on) in active.iter().enumerate() {
        if is_on {
            current.push(i);
        } else if !current.is_empty() {
            groups.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        groups.push(current);
    }

    if groups.len() > 1 && active[0] && active[n - 1] {
        let mut tail = groups.pop().unwrap_or_default();
        let head = groups.remove(0);
        tail.extend(head);
        groups.insert(0, tail);
    }

    groups
        .into_iter()
        .filter(|indices| indices.len() >= 2)
        .map(|indices| CatchFenceSpan { side, indices })
        .collect()
}

/// Computes `(world_xz, base_y, inward_xz)` along the catch-fence line behind the guardrail.
fn fence_point(track: &Track, sample: &TrackSample, side: f32) -> (Vec2, f32, Vec2) {
    let lat = side * (sample.barrier_offset_for_side(side) + FENCE_BEHIND_BARRIER_M);
    let p2 = sample.pos + sample.normal * lat;
    let y_base = sample.surface_height_at_lateral(lat, track.curb_width);
    let inward = -sample.normal * side;
    (p2, y_base, inward)
}

struct PostAnchor {
    p: Vec2,
    y_base: f32,
    inward: Vec2,
    yaw: f32,
}

struct CableSegment {
    p0: Vec2,
    y0: f32,
    in0: Vec2,
    p1: Vec2,
    y1: f32,
    in1: Vec2,
}

/// Builds batched steel `(posts_and_arms_mesh, tension_cables_mesh)` for all catch-fence spans.
pub(super) fn build_catch_fence_structure_meshes(
    track: &Track,
    spans: &[CatchFenceSpan],
) -> (Option<Mesh>, Option<Mesh>) {
    if spans.is_empty() {
        return (None, None);
    }

    let post_height = POST_TOP_HEIGHT - POST_BOTTOM_OFFSET;
    let post_center_offset = f32::midpoint(POST_TOP_HEIGHT, POST_BOTTOM_OFFSET);
    let post_proto = Mesh::from(Cuboid::new(0.11, post_height, 0.13));
    let arm_len =
        (OVERHANG_INWARD_M * OVERHANG_INWARD_M + OVERHANG_RISE_M * OVERHANG_RISE_M).sqrt();
    let arm_proto = Mesh::from(Cuboid::new(arm_len, 0.08, 0.08));
    let cable_proto = Mesh::from(Cuboid::new(1.0, 0.045, 0.045));

    let mut post_parts: Vec<(&Mesh, Transform)> = Vec::new();
    let mut cable_parts: Vec<(&Mesh, Transform)> = Vec::new();

    for span in spans {
        let pts: Vec<(Vec2, f32, Vec2)> = span
            .indices
            .iter()
            .map(|&idx| fence_point(track, &track.samples[idx], span.side))
            .collect();
        if pts.len() < 2 {
            continue;
        }

        let mut accum_since_post = POST_SPACING_M;
        for seg_i in 0..pts.len() - 1 {
            let (p0, y0, in0) = pts[seg_i];
            let (p1, y1, in1) = pts[seg_i + 1];
            let seg2 = p1 - p0;
            let len2 = seg2.length();
            if len2 < 1e-3 {
                continue;
            }
            let yaw = (-seg2.y).atan2(seg2.x);

            if seg_i == 0 || accum_since_post >= POST_SPACING_M {
                accum_since_post = 0.0;
                add_post_and_arm(
                    &post_proto,
                    &arm_proto,
                    &mut post_parts,
                    PostAnchor {
                        p: p0,
                        y_base: y0,
                        inward: in0,
                        yaw,
                    },
                    post_center_offset,
                );
            }
            accum_since_post += len2;

            add_segment_cables(
                &cable_proto,
                &mut cable_parts,
                CableSegment {
                    p0,
                    y0,
                    in0,
                    p1,
                    y1,
                    in1,
                },
            );
        }

        let (p_last, y_last, in_last) = pts[pts.len() - 1];
        let (p_prev, _, _) = pts[pts.len() - 2];
        let last_seg = p_last - p_prev;
        let last_yaw = (-last_seg.y).atan2(last_seg.x);
        add_post_and_arm(
            &post_proto,
            &arm_proto,
            &mut post_parts,
            PostAnchor {
                p: p_last,
                y_base: y_last,
                inward: in_last,
                yaw: last_yaw,
            },
            post_center_offset,
        );
    }

    (
        merge_transformed_meshes(&post_parts),
        merge_transformed_meshes(&cable_parts),
    )
}

fn add_post_and_arm<'a>(
    post_proto: &'a Mesh,
    arm_proto: &'a Mesh,
    parts: &mut Vec<(&'a Mesh, Transform)>,
    anchor: PostAnchor,
    post_center_offset: f32,
) {
    let post_tf = Transform::from_xyz(anchor.p.x, anchor.y_base + post_center_offset, anchor.p.y)
        .with_rotation(Quat::from_rotation_y(anchor.yaw));
    parts.push((post_proto, post_tf));

    let arm_vec = Vec3::new(
        anchor.inward.x * OVERHANG_INWARD_M,
        OVERHANG_RISE_M,
        anchor.inward.y * OVERHANG_INWARD_M,
    );
    let arm_dir = arm_vec.normalize_or_zero();
    let arm_center =
        Vec3::new(anchor.p.x, anchor.y_base + POST_TOP_HEIGHT, anchor.p.y) + arm_vec * 0.5;
    let arm_tf = Transform::from_translation(arm_center)
        .with_rotation(Quat::from_rotation_arc(Vec3::X, arm_dir));
    parts.push((arm_proto, arm_tf));
}

fn add_segment_cables<'a>(
    cable_proto: &'a Mesh,
    parts: &mut Vec<(&'a Mesh, Transform)>,
    seg: CableSegment,
) {
    for h in [1.65f32, 2.65, 3.65] {
        push_cable_span(
            cable_proto,
            parts,
            Vec3::new(seg.p0.x, seg.y0 + h, seg.p0.y),
            Vec3::new(seg.p1.x, seg.y1 + h, seg.p1.y),
        );
    }

    let tip0 = Vec3::new(
        seg.p0.x + seg.in0.x * OVERHANG_INWARD_M,
        seg.y0 + OVERHANG_TIP_HEIGHT,
        seg.p0.y + seg.in0.y * OVERHANG_INWARD_M,
    );
    let tip1 = Vec3::new(
        seg.p1.x + seg.in1.x * OVERHANG_INWARD_M,
        seg.y1 + OVERHANG_TIP_HEIGHT,
        seg.p1.y + seg.in1.y * OVERHANG_INWARD_M,
    );
    push_cable_span(cable_proto, parts, tip0, tip1);
}

fn push_cable_span<'a>(
    cable_proto: &'a Mesh,
    parts: &mut Vec<(&'a Mesh, Transform)>,
    a: Vec3,
    b: Vec3,
) {
    let delta = b - a;
    let len = delta.length();
    if len < 1e-3 {
        return;
    }
    let dir = delta / len;
    let tf = Transform::from_translation((a + b) * 0.5)
        .with_rotation(Quat::from_rotation_arc(Vec3::X, dir))
        .with_scale(Vec3::new(len, 1.0, 1.0));
    parts.push((cable_proto, tf));
}

#[derive(Default)]
struct PanelBuffers {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl PanelBuffers {
    fn push_double_sided_quad(
        &mut self,
        p0_bot: Vec3,
        p0_top: Vec3,
        p1_bot: Vec3,
        p1_top: Vec3,
        u0: f32,
        u1: f32,
        v_height: f32,
    ) {
        let edge_u = p1_bot - p0_bot;
        let edge_v = p0_top - p0_bot;
        let n_front = edge_v.cross(edge_u).normalize_or_zero();
        if n_front.length_squared() < 1e-6 {
            return;
        }
        let n_back = -n_front;
        let v1 = v_height / UV_TILE_METERS;
        let quad_pos = [
            p0_top.to_array(),
            p0_bot.to_array(),
            p1_top.to_array(),
            p1_bot.to_array(),
        ];
        let quad_uv = [[u0, 0.0], [u0, v1], [u1, 0.0], [u1, v1]];

        let f = self.positions.len() as u32;
        self.positions.extend(quad_pos);
        self.normals.extend([n_front.to_array(); 4]);
        self.uvs.extend(quad_uv);
        self.indices.extend([f, f + 1, f + 2, f + 2, f + 1, f + 3]);

        let b = self.positions.len() as u32;
        self.positions.extend(quad_pos);
        self.normals.extend([n_back.to_array(); 4]);
        self.uvs.extend(quad_uv);
        self.indices.extend([b, b + 2, b + 1, b + 2, b + 3, b + 1]);
    }

    fn into_mesh(self) -> Option<Mesh> {
        (!self.positions.is_empty()).then(|| {
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_indices(Indices::U32(self.indices))
        })
    }
}

/// Builds the double-sided wire-mesh panel geometry (vertical face + inward overhang) for all spans.
pub(super) fn build_catch_fence_panel_mesh(
    track: &Track,
    spans: &[CatchFenceSpan],
) -> Option<Mesh> {
    let mut buf = PanelBuffers::default();
    let main_height = PANEL_TOP_HEIGHT - PANEL_BOTTOM_HEIGHT;
    let overhang_height =
        (OVERHANG_INWARD_M * OVERHANG_INWARD_M + OVERHANG_RISE_M * OVERHANG_RISE_M).sqrt();

    for span in spans {
        let mut accum_dist = 0.0f32;
        for seg_i in 0..span.indices.len().saturating_sub(1) {
            let s0 = &track.samples[span.indices[seg_i]];
            let s1 = &track.samples[span.indices[seg_i + 1]];
            let (p0, y0, in0) = fence_point(track, s0, span.side);
            let (p1, y1, in1) = fence_point(track, s1, span.side);
            let seg_len = p1.distance(p0);
            if seg_len < 1e-3 {
                continue;
            }
            let u0 = accum_dist / UV_TILE_METERS;
            accum_dist += seg_len;
            let u1 = accum_dist / UV_TILE_METERS;

            let p0_bot = Vec3::new(p0.x, y0 + PANEL_BOTTOM_HEIGHT, p0.y);
            let p0_top = Vec3::new(p0.x, y0 + PANEL_TOP_HEIGHT, p0.y);
            let p1_bot = Vec3::new(p1.x, y1 + PANEL_BOTTOM_HEIGHT, p1.y);
            let p1_top = Vec3::new(p1.x, y1 + PANEL_TOP_HEIGHT, p1.y);
            buf.push_double_sided_quad(p0_bot, p0_top, p1_bot, p1_top, u0, u1, main_height);

            let p0_tip = Vec3::new(
                p0.x + in0.x * OVERHANG_INWARD_M,
                y0 + OVERHANG_TIP_HEIGHT,
                p0.y + in0.y * OVERHANG_INWARD_M,
            );
            let p1_tip = Vec3::new(
                p1.x + in1.x * OVERHANG_INWARD_M,
                y1 + OVERHANG_TIP_HEIGHT,
                p1.y + in1.y * OVERHANG_INWARD_M,
            );
            buf.push_double_sided_quad(p0_top, p0_tip, p1_top, p1_tip, u0, u1, overhang_height);
        }
    }

    buf.into_mesh()
}

/// Spawns Circuit Zandvoort's tall steel catch-fencing along banked corners and grandstands.
pub(super) fn spawn_catch_fences(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    track: &Track,
) {
    let spans = collect_catch_fence_spans(track);
    if spans.is_empty() {
        return;
    }

    let (posts_mesh, cables_mesh) = build_catch_fence_structure_meshes(track, &spans);
    let panel_mesh = build_catch_fence_panel_mesh(track, &spans);

    if let Some(mesh) = posts_mesh {
        let post_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.68, 0.71, 0.75),
            metallic: 0.72,
            perceptual_roughness: 0.36,
            ..default()
        });
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(post_mat),
        ));
    }

    if let Some(mesh) = cables_mesh {
        let cable_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.48, 0.51, 0.56),
            metallic: 0.78,
            perceptual_roughness: 0.34,
            ..default()
        });
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(cable_mat),
        ));
    }

    if let Some(mesh) = panel_mesh {
        let wire_tex = images.add(generate_catch_fence_mesh_texture(128));
        let panel_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.76, 0.79, 0.84),
            base_color_texture: Some(wire_tex),
            metallic: 0.65,
            perceptual_roughness: 0.42,
            alpha_mode: AlphaMode::Blend,
            ..default()
        });
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(panel_mat),
            NotShadowCaster,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_mesh::ribbon::tests::assert_valid_triangle_mesh;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn catch_fence_spans_only_enable_for_zandvoort() {
        assert_eq!(
            collect_catch_fence_spans(&Track::stuttgart_cup_ring()),
            Vec::new()
        );
        assert_eq!(
            collect_catch_fence_spans(&Track::proving_ground()),
            Vec::new()
        );
        assert_ne!(collect_catch_fence_spans(&Track::zandvoort()), Vec::new());
    }

    #[test]
    fn zandvoort_spans_cover_banked_outer_corners_and_main_grandstand_only() {
        let track = Track::zandvoort();
        let spans = collect_catch_fence_spans(&track);

        let sample_covered = |sample_idx: usize, side: f32| -> bool {
            spans
                .iter()
                .any(|sp| (sp.side - side).abs() < 1e-4 && sp.indices.contains(&sample_idx))
        };

        // Sample 0 on main straight: left (+1.0) has main grandstand, right (-1.0) has pit/no stand.
        assert!(
            sample_covered(0, 1.0),
            "expected main grandstand frontage at sample 0 left side"
        );
        assert!(
            !sample_covered(0, -1.0),
            "did not expect catch fence on bare pit-side straight at sample 0"
        );

        // High-banked samples (bank.abs() >= 6 deg) must be fenced on the outer/high side.
        let banked_samples: Vec<(usize, f32)> = track
            .samples
            .iter()
            .enumerate()
            .filter(|(_, s)| s.bank.abs() >= MIN_BANK_RAD)
            .map(|(i, s)| (i, -s.bank.signum()))
            .collect();
        assert_ne!(banked_samples, Vec::new());
        for (idx, outer_side) in banked_samples {
            assert!(
                sample_covered(idx, outer_side),
                "banked sample {idx} outer side {outer_side} should be covered"
            );
        }
    }

    #[test]
    fn catch_fence_meshes_are_valid_triangles() {
        let track = Track::zandvoort();
        let spans = collect_catch_fence_spans(&track);
        let (posts, cables) = build_catch_fence_structure_meshes(&track, &spans);
        let panel = build_catch_fence_panel_mesh(&track, &spans);

        let posts = posts.expect("posts mesh");
        let cables = cables.expect("cables mesh");
        let panel = panel.expect("panel mesh");

        assert_valid_triangle_mesh(&posts);
        assert_valid_triangle_mesh(&cables);
        assert_valid_triangle_mesh(&panel);
    }

    #[test]
    fn spawn_catch_fences_spawns_three_entities_on_zandvoort_and_zero_on_stuttgart() {
        let run_for_track = |track: Track| -> usize {
            let mut world = World::new();
            world.insert_resource(Assets::<Mesh>::default());
            world.insert_resource(Assets::<StandardMaterial>::default());
            world.insert_resource(Assets::<Image>::default());
            world
                .run_system_once(
                    move |mut commands: Commands,
                          mut meshes: ResMut<Assets<Mesh>>,
                          mut materials: ResMut<Assets<StandardMaterial>>,
                          mut images: ResMut<Assets<Image>>| {
                        spawn_catch_fences(
                            &mut commands,
                            &mut meshes,
                            &mut materials,
                            &mut images,
                            &track,
                        );
                    },
                )
                .expect("spawn_catch_fences system should run");
            world.query::<&Mesh3d>().iter(&world).count()
        };

        assert_eq!(run_for_track(Track::zandvoort()), 3);
        assert_eq!(run_for_track(Track::stuttgart_cup_ring()), 0);
    }
}
