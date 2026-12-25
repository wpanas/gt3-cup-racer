//! Starting grid markings, checkered line, start gantry, and pit-lane complex.

use bevy::{light::NotShadowCaster, prelude::*};
use sim::Track;

use super::ribbon::merge_transformed_meshes;

/// Spawns painted starting grid boxes behind Start/Finish.
pub(super) fn spawn_track_markings(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let grid_line_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.90, 0.92, 0.95),
        perceptual_roughness: 0.45,
        reflectance: 0.4,
        ..default()
    });
    let side_bar = Mesh::from(Cuboid::new(2.2, 0.012, 0.14));
    let front_bar = Mesh::from(Cuboid::new(0.16, 0.012, 2.0));
    let mut grid_parts = Vec::new();
    for slot in 0..6 {
        let back_dist = 8.0 + slot as f32 * 7.5;
        let s_pos = (track.total_length - back_dist).rem_euclid(track.total_length);
        let sample = track.sample_at_s(s_pos);
        let lat = if slot % 2 == 0 { 2.6 } else { -2.6 };
        let center = sample.pos + sample.normal * lat;
        let y_box = sample.surface_height_at_lateral(lat, track.curb_width) + 0.01;
        let angle = (-sample.tangent.y).atan2(sample.tangent.x);
        let rot = Quat::from_rotation_y(angle)
            * Quat::from_rotation_z(sample.grade.atan())
            * Quat::from_rotation_x(-sample.bank);
        let base_tf = Transform::from_xyz(center.x, y_box, center.y).with_rotation(rot);

        grid_parts.push((&front_bar, base_tf * Transform::from_xyz(1.1, 0.0, 0.0)));
        grid_parts.push((&side_bar, base_tf * Transform::from_xyz(0.0, 0.0, 0.93)));
        grid_parts.push((&side_bar, base_tf * Transform::from_xyz(0.0, 0.0, -0.93)));
    }
    if let Some(grid_mesh) = merge_transformed_meshes(&grid_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            Mesh3d(meshes.add(grid_mesh)),
            MeshMaterial3d(grid_line_mat),
            NotShadowCaster,
        ));
    }
}

pub(super) fn build_checkered_line_meshes(half_width: f32) -> (Option<Mesh>, Option<Mesh>) {
    let square_w = (half_width * 2.0) / 14.0;
    let square_proto = Mesh::from(Cuboid::new(0.85, 0.016, square_w));
    let mut white_squares = Vec::with_capacity(14);
    let mut black_squares = Vec::with_capacity(14);
    for row in 0..2 {
        let x = (row as f32 - 0.5) * 0.85;
        for col in 0..14 {
            let z = -half_width + (col as f32 + 0.5) * square_w;
            let tf = Transform::from_xyz(x, 0.01, z);
            if (row + col) % 2 == 0 {
                white_squares.push((&square_proto, tf));
            } else {
                black_squares.push((&square_proto, tf));
            }
        }
    }
    (
        merge_transformed_meshes(&white_squares),
        merge_transformed_meshes(&black_squares),
    )
}

fn spawn_start_gantry_bridge(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    black_mat: &Handle<StandardMaterial>,
    span_half: f32,
) {
    let steel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.35, 0.40),
        metallic: 0.7,
        perceptual_roughness: 0.35,
        ..default()
    });
    let red_accent_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.14, 0.16),
        perceptual_roughness: 0.25,
        emissive: LinearRgba::rgb(4.5, 0.35, 0.35),
        ..default()
    });
    let start_light_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.18, 0.12),
        perceptual_roughness: 0.2,
        emissive: LinearRgba::rgb(12.0, 1.1, 0.4),
        ..default()
    });
    let gantry_flood_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.97, 1.0),
        emissive: LinearRgba::rgb(8.0, 8.5, 9.5),
        ..default()
    });

    let pillar_mesh = meshes.add(Cuboid::new(0.65, 5.4, 0.65));
    for z_sign in [-1.0f32, 1.0f32] {
        parent.spawn((
            Mesh3d(pillar_mesh.clone()),
            MeshMaterial3d(steel_mat.clone()),
            Transform::from_xyz(0.0, 2.7, z_sign * span_half),
        ));
    }
    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.2, 1.3, span_half * 2.0 + 1.0))),
        MeshMaterial3d(black_mat.clone()),
        Transform::from_xyz(0.0, 5.45, 0.0),
    ));
    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.28, 0.24, span_half * 2.0 + 0.4))),
        MeshMaterial3d(red_accent_mat),
        Transform::from_xyz(0.0, 5.95, 0.0),
    ));
    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.32, 0.08, span_half * 1.75))),
        MeshMaterial3d(gantry_flood_mat),
        Transform::from_xyz(0.0, 4.78, 0.0),
    ));

    let pod_housing = meshes.add(Cuboid::new(0.24, 0.56, 0.42));
    let pod_lens = Sphere::new(0.12).mesh().ico(1).ok().map(|m| meshes.add(m));
    for i in 0..5 {
        let z = (i as f32 - 2.0) * 1.15;
        parent.spawn((
            Mesh3d(pod_housing.clone()),
            MeshMaterial3d(black_mat.clone()),
            Transform::from_xyz(-0.68, 5.38, z),
        ));
        if let Some(lens) = &pod_lens {
            parent.spawn((
                Mesh3d(lens.clone()),
                MeshMaterial3d(start_light_mat.clone()),
                Transform::from_xyz(-0.80, 5.38, z),
            ));
        }
    }
}

/// Spawns Start/Finish checkered strip and illuminated GT Cup gantry.
pub(super) fn spawn_start_gantry(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let s0 = &track.samples[0];
    let rot = Quat::from_rotation_y(track.start_heading());
    let black_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.08, 0.10),
        perceptual_roughness: 0.7,
        ..default()
    });
    let white_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.94, 0.94, 0.94),
        perceptual_roughness: 0.6,
        ..default()
    });
    let (white_squares_mesh, black_squares_mesh) = build_checkered_line_meshes(s0.half_width);
    let span_half = s0.half_width + 1.5;

    commands
        .spawn((
            crate::TrackSceneEntity,
            Transform::from_xyz(s0.pos.x, s0.elevation, s0.pos.y).with_rotation(rot),
            Visibility::default(),
        ))
        .with_children(|parent| {
            if let Some(mesh) = white_squares_mesh {
                parent.spawn((
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(white_mat),
                    NotShadowCaster,
                ));
            }
            if let Some(mesh) = black_squares_mesh {
                parent.spawn((
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(black_mat.clone()),
                    NotShadowCaster,
                ));
            }
            spawn_start_gantry_bridge(parent, meshes, materials, &black_mat, span_half);
        });
}

/// Spawns two illuminated overhead sector sponsor bridges around the circuit.
pub(super) fn spawn_sector_gantries(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let steel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.22, 0.24, 0.29),
        metallic: 0.72,
        perceptual_roughness: 0.36,
        ..default()
    });
    let fascia_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.06, 0.07, 0.10),
        perceptual_roughness: 0.6,
        ..default()
    });
    let flood_strip_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.98, 1.0),
        emissive: LinearRgba::rgb(6.5, 7.2, 8.5),
        ..default()
    });

    let sector_specs = [
        (
            0.44f32,
            Color::srgb(0.18, 0.92, 1.0),
            LinearRgba::rgb(0.6, 4.8, 6.8),
        ),
        (
            0.73f32,
            Color::srgb(1.0, 0.64, 0.12),
            LinearRgba::rgb(6.4, 2.8, 0.3),
        ),
    ];

    for (frac, led_col, led_emissive) in sector_specs {
        let s = track.sample_at_s(track.total_length * frac);
        let angle = (-s.tangent.y).atan2(s.tangent.x);
        let span_half = s.half_width + 1.5;
        let led_mat = materials.add(StandardMaterial {
            base_color: led_col,
            emissive: led_emissive,
            ..default()
        });

        commands
            .spawn((
                crate::TrackSceneEntity,
                Transform::from_xyz(s.pos.x, s.elevation, s.pos.y)
                    .with_rotation(Quat::from_rotation_y(angle)),
                Visibility::default(),
            ))
            .with_children(|parent| {
                let pillar = meshes.add(Cuboid::new(0.55, 6.2, 0.55));
                for z_sign in [-1.0f32, 1.0f32] {
                    parent.spawn((
                        Mesh3d(pillar.clone()),
                        MeshMaterial3d(steel_mat.clone()),
                        Transform::from_xyz(0.0, 2.1, z_sign * span_half),
                    ));
                }
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(1.0, 1.15, span_half * 2.0 + 0.8))),
                    MeshMaterial3d(fascia_mat.clone()),
                    Transform::from_xyz(0.0, 5.3, 0.0),
                ));
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(1.08, 0.24, span_half * 2.0))),
                    MeshMaterial3d(led_mat),
                    Transform::from_xyz(0.0, 5.75, 0.0),
                ));
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.28, 0.08, span_half * 1.7))),
                    MeshMaterial3d(flood_strip_mat.clone()),
                    Transform::from_xyz(0.0, 4.68, 0.0),
                ));
            });
    }
}

fn spawn_pit_apron_and_bays(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let pit_apron_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.11, 0.12, 0.15),
        perceptual_roughness: 0.34,
        reflectance: 0.55,
        ..default()
    });
    let pit_line_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.78, 0.18),
        emissive: LinearRgba::rgb(0.8, 0.55, 0.08),
        ..default()
    });
    let concrete_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.45, 0.47, 0.52),
        perceptual_roughness: 0.82,
        ..default()
    });
    let warm_pit_glow = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.86, 0.62),
        emissive: LinearRgba::rgb(5.5, 3.6, 1.8),
        ..default()
    });

    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(66.0, 0.04, 10.0))),
        MeshMaterial3d(pit_apron_mat),
        Transform::from_xyz(0.0, -0.02, -8.5),
        NotShadowCaster,
    ));
    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(64.0, 0.02, 0.18))),
        MeshMaterial3d(pit_line_mat.clone()),
        Transform::from_xyz(0.0, 0.01, -12.6),
        NotShadowCaster,
    ));
    let divider_mesh = meshes.add(Cuboid::new(6.8, 0.02, 0.14));
    let bay_glow = meshes.add(Cuboid::new(6.4, 2.7, 0.25));
    for bay in 0..6 {
        let x = -22.5 + bay as f32 * 9.0;
        parent.spawn((
            Mesh3d(divider_mesh.clone()),
            MeshMaterial3d(pit_line_mat.clone()),
            Transform::from_xyz(x, 0.01, -6.2),
            NotShadowCaster,
        ));
        parent.spawn((
            Mesh3d(bay_glow.clone()),
            MeshMaterial3d(warm_pit_glow.clone()),
            Transform::from_xyz(x, 1.5, -4.08),
        ));
    }
    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(56.0, 4.4, 8.2))),
        MeshMaterial3d(concrete_mat),
        Transform::from_xyz(0.0, 2.2, 0.0),
    ));
}

fn spawn_pit_roof_haulers_and_tower(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let roof_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.11, 0.13, 0.18),
        metallic: 0.48,
        perceptual_roughness: 0.38,
        ..default()
    });
    let tower_cyan_led = materials.add(StandardMaterial {
        base_color: Color::srgb(0.25, 0.90, 1.0),
        emissive: LinearRgba::rgb(0.8, 4.8, 6.8),
        ..default()
    });
    let tower_red_led = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.22, 0.18),
        emissive: LinearRgba::rgb(6.5, 0.8, 0.6),
        ..default()
    });
    let truck_white_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.86, 0.88, 0.92),
        metallic: 0.3,
        perceptual_roughness: 0.38,
        ..default()
    });
    let truck_red_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.82, 0.14, 0.16),
        metallic: 0.4,
        perceptual_roughness: 0.35,
        ..default()
    });

    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(58.0, 0.4, 11.2))),
        MeshMaterial3d(roof_mat.clone()),
        Transform::from_xyz(0.0, 4.6, -1.0),
    ));
    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(57.8, 0.22, 0.24))),
        MeshMaterial3d(tower_red_led.clone()),
        Transform::from_xyz(0.0, 4.7, -6.55),
    ));

    let truck_mesh = meshes.add(Cuboid::new(11.5, 3.2, 2.6));
    for (ti, tx) in [-18.0f32, -2.0, 14.0].iter().enumerate() {
        let mat = if ti == 1 {
            truck_red_mat.clone()
        } else {
            truck_white_mat.clone()
        };
        parent.spawn((
            Mesh3d(truck_mesh.clone()),
            MeshMaterial3d(mat),
            Transform::from_xyz(*tx, 1.6, 8.5),
        ));
    }

    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(5.6, 13.8, 5.6))),
        MeshMaterial3d(roof_mat),
        Transform::from_xyz(33.5, 6.9, 0.2),
    ));
    let band_mesh = meshes.add(Cuboid::new(5.85, 0.36, 5.85));
    for band in 0..4 {
        parent.spawn((
            Mesh3d(band_mesh.clone()),
            MeshMaterial3d(tower_cyan_led.clone()),
            Transform::from_xyz(33.5, 6.4 + band as f32 * 1.9, 0.2),
        ));
    }
    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(5.9, 0.45, 5.9))),
        MeshMaterial3d(tower_red_led),
        Transform::from_xyz(33.5, 13.7, 0.2),
    ));
}

/// Spawns the illuminated GT3 pit garages, pit-lane apron, team haulers, and timing tower.
pub(super) fn spawn_pit_complex(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    if track.samples.is_empty() {
        return;
    }
    let s0 = &track.samples[0];
    let pit_check_pos = s0.pos + s0.tangent * 10.0 - s0.normal * 23.0;
    let pit_check = track.project_point(pit_check_pos);
    if pit_check.lateral.abs() < pit_check.barrier_offset + 3.0 {
        return;
    }

    let pit_pos = s0.pos + s0.tangent * 8.0 - s0.normal * 23.5;
    let pit_y = track.terrain_height_at(pit_pos);
    let pit_rot = Quat::from_rotation_y(track.start_heading());
    if track.id == sim::TrackId::StuttgartCupRing.id() {
        super::arena::spawn_stuttgart_pit_complex(
            commands, meshes, materials, pit_pos, pit_y, pit_rot,
        );
        return;
    }
    commands
        .spawn((
            crate::TrackSceneEntity,
            Transform::from_xyz(pit_pos.x, pit_y, pit_pos.y).with_rotation(pit_rot),
            Visibility::default(),
        ))
        .with_children(|parent| {
            spawn_pit_apron_and_bays(parent, meshes, materials);
            spawn_pit_roof_haulers_and_tower(parent, meshes, materials);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_mesh::ribbon::tests::assert_valid_triangle_mesh;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn checkered_line_builds_two_alternating_14_square_meshes() {
        let (white, black) = build_checkered_line_meshes(6.0);
        let white = white.expect("white checkered squares");
        let black = black.expect("black checkered squares");
        assert_valid_triangle_mesh(&white);
        assert_valid_triangle_mesh(&black);
        let cuboid_verts = Mesh::from(Cuboid::default()).count_vertices();
        assert_eq!(white.count_vertices(), 14 * cuboid_verts);
        assert_eq!(black.count_vertices(), 14 * cuboid_verts);
    }

    #[test]
    fn structure_spawners_populate_expected_entities_in_world() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());

        let track = Track::stuttgart_cup_ring();
        world
            .run_system_once(
                move |mut commands: Commands,
                      mut meshes: ResMut<Assets<Mesh>>,
                      mut materials: ResMut<Assets<StandardMaterial>>| {
                    spawn_track_markings(&mut commands, &mut meshes, &mut materials, &track);
                    spawn_start_gantry(&mut commands, &mut meshes, &mut materials, &track);
                    spawn_sector_gantries(&mut commands, &mut meshes, &mut materials, &track);
                    spawn_pit_complex(&mut commands, &mut meshes, &mut materials, &track);
                },
            )
            .expect("system should run");

        let mesh_entities = world.query::<&Mesh3d>().iter(&world).count();
        assert!(
            mesh_entities > 30,
            "expected >30 structure mesh entities, got {mesh_entities}"
        );
    }
}
