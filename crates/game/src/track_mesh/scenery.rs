//! Marshal LED panels and corner braking-zone chevron signs.

use bevy::{light::NotShadowCaster, prelude::*};
use sim::Track;

use super::ribbon::merge_transformed_meshes;

/// Spawns glowing marshal LED panels and corner braking-zone chevron signs.
pub(super) fn spawn_marshals_and_chevrons(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    if track.samples.len() < 20 {
        return;
    }
    spawn_marshal_panels(commands, meshes, materials, track);
    spawn_corner_chevrons(commands, meshes, materials, track);
}

fn spawn_marshal_panels(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let n = track.samples.len();
    let post_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.18, 0.22),
        metallic: 0.6,
        perceptual_roughness: 0.45,
        ..default()
    });
    let marshal_led_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 0.98, 0.62),
        emissive: LinearRgba::rgb(0.5, 5.2, 2.6),
        ..default()
    });
    let post_proto = Mesh::from(Cuboid::new(0.18, 2.2, 0.18));
    let led_panel_proto = Mesh::from(Cuboid::new(0.28, 0.85, 1.35));
    let mut post_parts = Vec::new();
    let mut marshal_parts = Vec::new();

    for m_idx in 0..8 {
        let sample = &track.samples[((m_idx * n) / 8 + 14) % n];
        let side = if m_idx % 2 == 0 { 1.0 } else { -1.0 };
        let pos =
            sample.pos + sample.normal * (side * (sample.barrier_offset_for_side(side) + 1.1));
        let proj = track.project_point(pos);
        if proj.lateral.abs() < proj.barrier_offset + 0.6 {
            continue;
        }
        let angle = (-sample.tangent.y).atan2(sample.tangent.x);
        let y_pos = track.terrain_height_at(pos) - 0.20;
        let tf =
            Transform::from_xyz(pos.x, y_pos, pos.y).with_rotation(Quat::from_rotation_y(angle));
        post_parts.push((&post_proto, tf * Transform::from_xyz(0.0, 1.1, 0.0)));
        marshal_parts.push((&led_panel_proto, tf * Transform::from_xyz(0.0, 2.05, 0.0)));
    }

    if let Some(mesh) = merge_transformed_meshes(&post_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(post_mat),
        ));
    }
    if let Some(mesh) = merge_transformed_meshes(&marshal_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(marshal_led_mat),
            NotShadowCaster,
        ));
    }
}

fn spawn_corner_chevrons(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let chevron_panel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.09, 0.12),
        perceptual_roughness: 0.5,
        ..default()
    });
    let chevron_led_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.62, 0.10),
        emissive: LinearRgba::rgb(9.5, 3.4, 0.35),
        ..default()
    });
    let chev_board_proto = Mesh::from(Cuboid::new(1.8, 0.95, 0.22));
    let chev_led_proto = Mesh::from(Cuboid::new(0.42, 0.72, 0.26));
    let mut chev_board_parts = Vec::new();
    let mut chev_led_parts = Vec::new();

    for s in track.samples.iter().step_by(6) {
        if !(s.left_gravel || s.right_gravel) {
            continue;
        }
        let side = if s.left_gravel { 1.0 } else { -1.0 };
        let lat = side * (s.barrier_offset_for_side(side) + 0.45);
        let pos = s.pos + s.normal * lat;
        let proj = track.project_point(pos);
        if proj.lateral.abs() < proj.barrier_offset + 0.1 {
            continue;
        }
        let angle = (-s.tangent.y).atan2(s.tangent.x);
        let y_chev = s.surface_height_at_lateral(lat, track.curb_width) + 1.25;
        let tf =
            Transform::from_xyz(pos.x, y_chev, pos.y).with_rotation(Quat::from_rotation_y(angle));
        chev_board_parts.push((&chev_board_proto, tf));
        for dx in [-0.35f32, 0.35] {
            chev_led_parts.push((
                &chev_led_proto,
                tf * Transform::from_xyz(dx, 0.0, 0.0).with_rotation(Quat::from_rotation_z(0.32)),
            ));
        }
    }

    if let Some(mesh) = merge_transformed_meshes(&chev_board_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(chevron_panel_mat),
        ));
    }
    if let Some(mesh) = merge_transformed_meshes(&chev_led_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(chevron_led_mat),
            NotShadowCaster,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn marshals_and_chevrons_handle_empty_and_populated_tracks() {
        let mut empty_world = World::new();
        empty_world.insert_resource(Assets::<Mesh>::default());
        empty_world.insert_resource(Assets::<StandardMaterial>::default());
        let mut empty_track = Track::test_pad();
        empty_track.samples.clear();

        empty_world
            .run_system_once(
                move |mut c: Commands,
                      mut m: ResMut<Assets<Mesh>>,
                      mut mat: ResMut<Assets<StandardMaterial>>| {
                    spawn_marshals_and_chevrons(&mut c, &mut m, &mut mat, &empty_track);
                },
            )
            .expect("empty track system should run");
        assert_eq!(empty_world.query::<&Mesh3d>().iter(&empty_world).count(), 0);

        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        let ring = Track::stuttgart_cup_ring();
        world
            .run_system_once(
                move |mut c: Commands,
                      mut m: ResMut<Assets<Mesh>>,
                      mut mat: ResMut<Assets<StandardMaterial>>| {
                    spawn_marshals_and_chevrons(&mut c, &mut m, &mut mat, &ring);
                },
            )
            .expect("ring scenery system should run");
        assert!(world.query::<&Mesh3d>().iter(&world).count() >= 4);
    }
}
