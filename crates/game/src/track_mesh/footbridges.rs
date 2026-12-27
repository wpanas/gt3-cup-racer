//! Illuminated glass pedestrian footbridges spanning Stuttgart Cup Ring.

use bevy::{light::NotShadowCaster, prelude::*};
use sim::Track;

use super::ribbon::merge_transformed_meshes;

/// Placement specification for a pedestrian footbridge spanning the circuit.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FootbridgePlacement {
    pub pos: Vec2,
    pub yaw: f32,
    pub left_span: f32,
    pub right_span: f32,
    pub deck_y: f32,
}

/// Computes clearance-checked footbridge placements for Stuttgart Cup Ring.
pub(crate) fn compute_footbridge_placements(track: &Track) -> Vec<FootbridgePlacement> {
    if track.id != sim::TrackId::StuttgartCupRing.id() || track.samples.is_empty() {
        return Vec::new();
    }

    // Both footbridges sit on straight/chute sections clear of corner apexes and curbs:
    // 1. Start/Finish straight (~51 m east of S/F, clear of pit complex, timing tower, and grandstand).
    // 2. Straight chute between T1 exit and T2 braking zone (~300 m).
    let fracs = [0.039f32, 0.228f32];
    fracs
        .into_iter()
        .map(|frac| {
            let s = track.sample_at_s(track.total_length * frac);
            let yaw = (-s.tangent.y).atan2(s.tangent.x);
            let left_span = s.barrier_offset_for_side(1.0) + 3.2;
            let right_span = s.barrier_offset_for_side(-1.0) + 3.2;
            let left_y = s.surface_height_at_lateral(left_span, track.curb_width);
            let right_y = s.surface_height_at_lateral(-right_span, track.curb_width);
            let deck_y = s.elevation.max(left_y).max(right_y) + 6.8;
            FootbridgePlacement {
                pos: s.pos,
                yaw,
                left_span,
                right_span,
                deck_y,
            }
        })
        .collect()
}

/// Returns `true` if `world_xz` falls within any footbridge tower or staircase footprint.
pub(super) fn is_inside_any_footbridge_footprint(
    placements: &[FootbridgePlacement],
    world_xz: Vec2,
) -> bool {
    for p in placements {
        let d = world_xz - p.pos;
        let (sin_y, cos_y) = p.yaw.sin_cos();
        let lx = d.x * cos_y - d.y * sin_y;
        let lz = d.x * sin_y + d.y * cos_y;
        if lx.abs() <= 9.0 && lz >= -(p.left_span + 11.0) && lz <= (p.right_span + 11.0) {
            return true;
        }
    }
    false
}

#[derive(Default)]
struct FootbridgeBatches<'a> {
    steel: Vec<(&'a Mesh, Transform)>,
    deck: Vec<(&'a Mesh, Transform)>,
    glass: Vec<(&'a Mesh, Transform)>,
    red_led: Vec<(&'a Mesh, Transform)>,
    white_led: Vec<(&'a Mesh, Transform)>,
}

fn push_tf<'a>(list: &mut Vec<(&'a Mesh, Transform)>, unit: &'a Mesh, tf: Transform) {
    list.push((unit, tf));
}

fn append_bridge_span<'a>(
    b: &mut FootbridgeBatches<'a>,
    unit: &'a Mesh,
    base_tf: Transform,
    p: &FootbridgePlacement,
) {
    let total_span = p.left_span + p.right_span;
    let mid_z = 0.5 * (p.right_span - p.left_span);
    let corridor_w = 3.8f32;
    let corridor_h = 3.1f32;
    let y0 = p.deck_y;

    // Structural deck slab + interior walkway surface.
    push_tf(
        &mut b.deck,
        unit,
        base_tf
            * Transform::from_xyz(0.0, y0, mid_z)
                .with_scale(Vec3::new(corridor_w, 0.34, total_span)),
    );
    push_tf(
        &mut b.steel,
        unit,
        base_tf
            * Transform::from_xyz(0.0, y0 - 0.20, mid_z).with_scale(Vec3::new(
                corridor_w + 0.36,
                0.24,
                total_span + 0.6,
            )),
    );

    // Longitudinal upper & lower steel truss chords + glass walls + roof skylight.
    for x_sign in [-1.0f32, 1.0] {
        let wall_x = x_sign * (corridor_w * 0.5);
        push_tf(
            &mut b.steel,
            unit,
            base_tf
                * Transform::from_xyz(wall_x, y0 + corridor_h, mid_z).with_scale(Vec3::new(
                    0.22,
                    0.24,
                    total_span + 0.6,
                )),
        );
        push_tf(
            &mut b.glass,
            unit,
            base_tf
                * Transform::from_xyz(wall_x, y0 + corridor_h * 0.5, mid_z).with_scale(Vec3::new(
                    0.08,
                    corridor_h - 0.25,
                    total_span - 0.4,
                )),
        );
        // Continuous glowing crimson LED lower fascia + cool-white LED upper edge strips.
        push_tf(
            &mut b.red_led,
            unit,
            base_tf
                * Transform::from_xyz(x_sign * (corridor_w * 0.5 + 0.18), y0 - 0.14, mid_z)
                    .with_scale(Vec3::new(0.10, 0.16, total_span + 0.6)),
        );
        push_tf(
            &mut b.white_led,
            unit,
            base_tf
                * Transform::from_xyz(
                    x_sign * (corridor_w * 0.5 + 0.16),
                    y0 + corridor_h + 0.04,
                    mid_z,
                )
                .with_scale(Vec3::new(0.10, 0.10, total_span + 0.6)),
        );
    }

    // Translucent glass roof + interior cool-white ceiling light spine.
    push_tf(
        &mut b.glass,
        unit,
        base_tf
            * Transform::from_xyz(0.0, y0 + corridor_h + 0.08, mid_z).with_scale(Vec3::new(
                corridor_w + 0.2,
                0.10,
                total_span + 0.4,
            )),
    );
    push_tf(
        &mut b.white_led,
        unit,
        base_tf
            * Transform::from_xyz(0.0, y0 + corridor_h - 0.14, mid_z).with_scale(Vec3::new(
                0.28,
                0.08,
                total_span - 0.4,
            )),
    );

    append_bridge_truss_ribs(b, unit, base_tf, p, corridor_w, corridor_h, total_span);
}

fn append_bridge_truss_ribs<'a>(
    b: &mut FootbridgeBatches<'a>,
    unit: &'a Mesh,
    base_tf: Transform,
    p: &FootbridgePlacement,
    corridor_w: f32,
    corridor_h: f32,
    total_span: f32,
) {
    let y0 = p.deck_y;
    // Transverse steel portal ribs and diagonal truss braces every ~3.8 m.
    let bay_count = ((total_span / 3.8).round() as usize).max(4);
    let bay_len = total_span / bay_count as f32;
    for i in 0..=bay_count {
        let z = -p.left_span + i as f32 * bay_len;
        for x_sign in [-1.0f32, 1.0] {
            push_tf(
                &mut b.steel,
                unit,
                base_tf
                    * Transform::from_xyz(x_sign * (corridor_w * 0.5), y0 + corridor_h * 0.5, z)
                        .with_scale(Vec3::new(0.20, corridor_h, 0.20)),
            );
        }
        push_tf(
            &mut b.steel,
            unit,
            base_tf
                * Transform::from_xyz(0.0, y0 + corridor_h + 0.04, z).with_scale(Vec3::new(
                    corridor_w + 0.24,
                    0.20,
                    0.20,
                )),
        );
        if i < bay_count {
            let diag_z = z + bay_len * 0.5;
            let diag_len = bay_len.hypot(corridor_h);
            let diag_ang = corridor_h.atan2(bay_len);
            let sign = if i % 2 == 0 { 1.0f32 } else { -1.0f32 };
            for x_sign in [-1.0f32, 1.0] {
                push_tf(
                    &mut b.steel,
                    unit,
                    base_tf
                        * Transform::from_xyz(
                            x_sign * (corridor_w * 0.5),
                            y0 + corridor_h * 0.5,
                            diag_z,
                        )
                        .with_rotation(Quat::from_rotation_x(sign * diag_ang))
                        .with_scale(Vec3::new(0.14, 0.14, diag_len)),
                );
            }
        }
    }
}

fn append_towers_and_stairs<'a>(
    b: &mut FootbridgeBatches<'a>,
    unit: &'a Mesh,
    track: &Track,
    base_tf: Transform,
    p: &FootbridgePlacement,
) {
    let corridor_h = 3.1f32;
    let y0 = p.deck_y;
    let stair_run = 8.4f32;

    for (side_sign, span) in [(-1.0f32, p.left_span), (1.0f32, p.right_span)] {
        let tower_z = side_sign * span;
        let tower_world = base_tf.transform_point(Vec3::new(0.0, 0.0, tower_z));
        let ground_y = track.terrain_height_at(Vec2::new(tower_world.x, tower_world.z)) - 1.5;
        let tower_top = y0 + corridor_h + 0.15;
        let tower_h = (tower_top - ground_y).max(4.0);
        let tower_cy = ground_y + tower_h * 0.5;

        // Grounded steel support tower + glazed landing enclosure.
        push_tf(
            &mut b.steel,
            unit,
            base_tf
                * Transform::from_xyz(0.0, tower_cy, tower_z)
                    .with_scale(Vec3::new(4.2, tower_h, 3.8)),
        );
        push_tf(
            &mut b.glass,
            unit,
            base_tf
                * Transform::from_xyz(0.0, y0 + corridor_h * 0.5, tower_z).with_scale(Vec3::new(
                    4.3,
                    corridor_h - 0.3,
                    3.9,
                )),
        );
        push_tf(
            &mut b.red_led,
            unit,
            base_tf
                * Transform::from_xyz(0.0, y0 - 0.14, tower_z)
                    .with_scale(Vec3::new(4.45, 0.16, 4.05)),
        );

        // Outward enclosed staircase descending away from the track to a grounded pad.
        let end_z = tower_z + side_sign * stair_run;
        let end_world = base_tf.transform_point(Vec3::new(0.0, 0.0, end_z));
        let end_ground = track.terrain_height_at(Vec2::new(end_world.x, end_world.z)) - 0.2;
        let rise = (y0 - end_ground).max(1.5);
        let stair_len = stair_run.hypot(rise);
        let pitch = side_sign * rise.atan2(stair_run);
        let stair_cz = f32::midpoint(tower_z + side_sign * 1.4, end_z);
        let stair_cy = f32::midpoint(y0, end_ground);

        push_tf(
            &mut b.steel,
            unit,
            base_tf
                * Transform::from_xyz(0.0, stair_cy, stair_cz)
                    .with_rotation(Quat::from_rotation_x(pitch))
                    .with_scale(Vec3::new(2.8, 0.34, stair_len)),
        );
        push_tf(
            &mut b.glass,
            unit,
            base_tf
                * Transform::from_xyz(0.0, stair_cy + 1.35, stair_cz)
                    .with_rotation(Quat::from_rotation_x(pitch))
                    .with_scale(Vec3::new(2.7, 2.3, stair_len)),
        );
        push_tf(
            &mut b.red_led,
            unit,
            base_tf
                * Transform::from_xyz(0.0, stair_cy - 0.04, stair_cz)
                    .with_rotation(Quat::from_rotation_x(pitch))
                    .with_scale(Vec3::new(2.94, 0.14, stair_len)),
        );
        push_tf(
            &mut b.steel,
            unit,
            base_tf
                * Transform::from_xyz(0.0, end_ground - 0.6, end_z)
                    .with_scale(Vec3::new(3.2, 1.6, 2.2)),
        );
    }
}

/// Spawns illuminated glass pedestrian footbridges spanning Stuttgart Cup Ring.
pub(super) fn spawn_footbridges(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let placements = compute_footbridge_placements(track);
    if placements.is_empty() {
        return;
    }

    let steel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.15, 0.17, 0.22),
        metallic: 0.76,
        perceptual_roughness: 0.34,
        ..default()
    });
    let deck_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.28, 0.30, 0.35),
        perceptual_roughness: 0.75,
        ..default()
    });
    let glass_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.36, 0.56, 0.74, 0.38),
        alpha_mode: AlphaMode::Blend,
        metallic: 0.20,
        perceptual_roughness: 0.12,
        reflectance: 0.85,
        ..default()
    });
    let red_led_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.18, 0.16),
        emissive: LinearRgba::rgb(6.8, 0.65, 0.50),
        ..default()
    });
    let white_led_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.98, 1.0),
        emissive: LinearRgba::rgb(6.4, 7.0, 8.4),
        ..default()
    });

    let unit_box = Mesh::from(Cuboid::new(1.0, 1.0, 1.0));
    let mut batches = FootbridgeBatches::default();

    for p in &placements {
        let base_tf =
            Transform::from_xyz(p.pos.x, 0.0, p.pos.y).with_rotation(Quat::from_rotation_y(p.yaw));
        append_bridge_span(&mut batches, &unit_box, base_tf, p);
        append_towers_and_stairs(&mut batches, &unit_box, track, base_tf, p);
    }

    let entries = [
        (batches.steel, steel_mat, true),
        (batches.deck, deck_mat, true),
        (batches.glass, glass_mat, false),
        (batches.red_led, red_led_mat, false),
        (batches.white_led, white_led_mat, false),
    ];

    for (parts, mat, casts_shadow) in entries {
        if let Some(mesh) = merge_transformed_meshes(&parts) {
            let mut entity = commands.spawn((
                crate::TrackSceneEntity,
                crate::perf::PerfCategory::Track,
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(mat),
            ));
            if !casts_shadow {
                entity.insert(NotShadowCaster);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_mesh::ribbon::tests::assert_valid_triangle_mesh;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn footbridges_spawn_only_on_stuttgart_with_safe_clearances() {
        let stuttgart = Track::stuttgart_cup_ring();
        let placements = compute_footbridge_placements(&stuttgart);
        assert_eq!(placements.len(), 2);

        for (i, p) in placements.iter().enumerate() {
            let proj = stuttgart.project_point(p.pos);
            let sample = stuttgart.sample_at_s(proj.s);
            assert!(
                sample.curvature.abs() < 0.008 && !sample.left_curb && !sample.right_curb,
                "bridge {i} should sit on a straight/chute free of curbs (curvature={}, left_curb={}, right_curb={})",
                sample.curvature,
                sample.left_curb,
                sample.right_curb
            );
            assert!(
                p.deck_y - proj.elevation >= 6.5,
                "bridge {i} vertical clearance too low: {}",
                p.deck_y - proj.elevation
            );
            assert!(
                p.left_span > proj.barrier_offset + 1.0 && p.right_span > proj.barrier_offset + 1.0,
                "bridge {i} towers must sit outside barriers"
            );
            assert!(is_inside_any_footbridge_footprint(&placements, p.pos));
        }

        assert!(!is_inside_any_footbridge_footprint(&placements, Vec2::ZERO));
        assert!(compute_footbridge_placements(&Track::zandvoort()).is_empty());
        assert!(compute_footbridge_placements(&Track::proving_ground()).is_empty());
    }

    #[test]
    fn spawn_footbridges_creates_five_batched_meshes_on_stuttgart() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        let track = Track::stuttgart_cup_ring();

        world
            .run_system_once(
                move |mut commands: Commands,
                      mut meshes: ResMut<Assets<Mesh>>,
                      mut materials: ResMut<Assets<StandardMaterial>>| {
                    spawn_footbridges(&mut commands, &mut meshes, &mut materials, &track);
                },
            )
            .expect("system should run");

        let count = world.query::<&Mesh3d>().iter(&world).count();
        assert_eq!(count, 5, "expected 5 batched material meshes");
        for (_, mesh) in world.resource::<Assets<Mesh>>().iter() {
            assert_valid_triangle_mesh(mesh);
        }
    }
}
