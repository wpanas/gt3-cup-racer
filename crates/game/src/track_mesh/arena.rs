//! Stuttgart Cup Ring cantilevered glass-and-steel pit pavilion and tall LED timing tower.

use bevy::{light::NotShadowCaster, prelude::*};

use super::ribbon::merge_transformed_meshes;

struct PitArenaMaterials {
    apron: Handle<StandardMaterial>,
    pit_line: Handle<StandardMaterial>,
    concrete: Handle<StandardMaterial>,
    steel: Handle<StandardMaterial>,
    roof: Handle<StandardMaterial>,
    glass: Handle<StandardMaterial>,
    amber_glow: Handle<StandardMaterial>,
    red_led: Handle<StandardMaterial>,
    white_led: Handle<StandardMaterial>,
    cyan_led: Handle<StandardMaterial>,
    truck_white: Handle<StandardMaterial>,
    truck_red: Handle<StandardMaterial>,
}

impl PitArenaMaterials {
    fn create(materials: &mut Assets<StandardMaterial>) -> Self {
        Self {
            apron: materials.add(StandardMaterial {
                base_color: Color::srgb(0.11, 0.12, 0.15),
                perceptual_roughness: 0.32,
                reflectance: 0.58,
                ..default()
            }),
            pit_line: materials.add(StandardMaterial {
                base_color: Color::srgb(0.95, 0.78, 0.18),
                emissive: LinearRgba::rgb(0.8, 0.55, 0.08),
                ..default()
            }),
            concrete: materials.add(StandardMaterial {
                base_color: Color::srgb(0.36, 0.38, 0.43),
                perceptual_roughness: 0.82,
                ..default()
            }),
            steel: materials.add(StandardMaterial {
                base_color: Color::srgb(0.14, 0.16, 0.21),
                metallic: 0.75,
                perceptual_roughness: 0.34,
                ..default()
            }),
            roof: materials.add(StandardMaterial {
                base_color: Color::srgb(0.10, 0.12, 0.17),
                metallic: 0.55,
                perceptual_roughness: 0.35,
                ..default()
            }),
            glass: materials.add(StandardMaterial {
                base_color: Color::srgba(0.28, 0.42, 0.58, 0.44),
                alpha_mode: AlphaMode::Blend,
                metallic: 0.22,
                perceptual_roughness: 0.14,
                reflectance: 0.85,
                ..default()
            }),
            amber_glow: materials.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.84, 0.54),
                emissive: LinearRgba::rgb(6.2, 3.6, 1.3),
                perceptual_roughness: 0.22,
                ..default()
            }),
            red_led: materials.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.18, 0.16),
                emissive: LinearRgba::rgb(6.5, 0.65, 0.50),
                ..default()
            }),
            white_led: materials.add(StandardMaterial {
                base_color: Color::srgb(0.95, 0.98, 1.0),
                emissive: LinearRgba::rgb(6.5, 7.2, 8.6),
                ..default()
            }),
            cyan_led: materials.add(StandardMaterial {
                base_color: Color::srgb(0.22, 0.88, 1.0),
                emissive: LinearRgba::rgb(0.8, 4.8, 7.0),
                ..default()
            }),
            truck_white: materials.add(StandardMaterial {
                base_color: Color::srgb(0.86, 0.88, 0.92),
                metallic: 0.3,
                perceptual_roughness: 0.38,
                ..default()
            }),
            truck_red: materials.add(StandardMaterial {
                base_color: Color::srgb(0.82, 0.14, 0.16),
                metallic: 0.4,
                perceptual_roughness: 0.35,
                ..default()
            }),
        }
    }
}

#[derive(Default)]
struct PitArenaBatches<'a> {
    apron: Vec<(&'a Mesh, Transform)>,
    pit_line: Vec<(&'a Mesh, Transform)>,
    concrete: Vec<(&'a Mesh, Transform)>,
    steel: Vec<(&'a Mesh, Transform)>,
    roof: Vec<(&'a Mesh, Transform)>,
    glass: Vec<(&'a Mesh, Transform)>,
    amber_glow: Vec<(&'a Mesh, Transform)>,
    red_led: Vec<(&'a Mesh, Transform)>,
    white_led: Vec<(&'a Mesh, Transform)>,
    cyan_led: Vec<(&'a Mesh, Transform)>,
    truck_white: Vec<(&'a Mesh, Transform)>,
    truck_red: Vec<(&'a Mesh, Transform)>,
}

fn push_box<'a>(list: &mut Vec<(&'a Mesh, Transform)>, unit: &'a Mesh, pos: Vec3, size: Vec3) {
    list.push((unit, Transform::from_translation(pos).with_scale(size)));
}

fn append_pit_apron_and_bays<'a>(b: &mut PitArenaBatches<'a>, unit: &'a Mesh) {
    push_box(
        &mut b.apron,
        unit,
        Vec3::new(0.0, -0.02, -8.5),
        Vec3::new(68.0, 0.04, 11.0),
    );
    push_box(
        &mut b.pit_line,
        unit,
        Vec3::new(0.0, 0.01, -12.9),
        Vec3::new(64.0, 0.02, 0.18),
    );

    // Core rear garage structure & foundation skirt.
    push_box(
        &mut b.concrete,
        unit,
        Vec3::new(0.0, 2.2, 1.4),
        Vec3::new(56.4, 4.4, 5.4),
    );
    push_box(
        &mut b.concrete,
        unit,
        Vec3::new(0.0, -1.0, 0.0),
        Vec3::new(56.4, 2.0, 8.4),
    );

    // Six open warm-amber-lit pit garages framed by dark-steel portal piers.
    for bay in 0..=6 {
        let px = -27.0 + bay as f32 * 9.0;
        push_box(
            &mut b.steel,
            unit,
            Vec3::new(px, 2.2, -3.5),
            Vec3::new(0.45, 4.4, 1.4),
        );
    }
    for bay in 0..6 {
        let x = -22.5 + bay as f32 * 9.0;
        push_box(
            &mut b.pit_line,
            unit,
            Vec3::new(x, 0.01, -6.2),
            Vec3::new(6.8, 0.02, 0.14),
        );
        push_box(
            &mut b.amber_glow,
            unit,
            Vec3::new(x, 1.85, -1.45),
            Vec3::new(7.4, 3.3, 0.22),
        );
        push_box(
            &mut b.amber_glow,
            unit,
            Vec3::new(x, 4.12, -2.6),
            Vec3::new(7.6, 0.14, 2.4),
        );
    }
}

fn append_pit_mezzanine_and_canopy<'a>(b: &mut PitArenaBatches<'a>, unit: &'a Mesh) {
    // Upper hospitality mezzanine with warm amber interior & glazed trackside facade.
    push_box(
        &mut b.concrete,
        unit,
        Vec3::new(0.0, 5.45, 1.0),
        Vec3::new(56.0, 2.2, 4.6),
    );
    push_box(
        &mut b.amber_glow,
        unit,
        Vec3::new(0.0, 5.45, -1.4),
        Vec3::new(53.4, 1.85, 0.25),
    );
    push_box(
        &mut b.glass,
        unit,
        Vec3::new(0.0, 5.45, -3.55),
        Vec3::new(55.4, 2.0, 0.10),
    );
    for m in 0..=10 {
        let mx = -27.5 + m as f32 * 5.5;
        push_box(
            &mut b.steel,
            unit,
            Vec3::new(mx, 5.45, -3.55),
            Vec3::new(0.24, 2.25, 0.22),
        );
    }

    // Cantilevered steel-ribbed roof with smoked-glass skylight bays and red/white LED fascia.
    let roof_y = 6.75;
    let roof_z = -2.2;
    let rib_count = 9usize;
    let rib_span = 56.0f32;
    for r in 0..rib_count {
        let rx = -rib_span * 0.5 + (r as f32 / (rib_count - 1) as f32) * rib_span;
        push_box(
            &mut b.steel,
            unit,
            Vec3::new(rx, roof_y, roof_z),
            Vec3::new(0.38, 0.36, 12.2),
        );
    }
    let bay_w = rib_span / (rib_count - 1) as f32;
    for i in 0..(rib_count - 1) {
        let bx = -rib_span * 0.5 + (i as f32 + 0.5) * bay_w;
        push_box(
            &mut b.glass,
            unit,
            Vec3::new(bx, roof_y + 0.12, roof_z - 1.2),
            Vec3::new(bay_w - 0.42, 0.12, 8.6),
        );
    }
    push_box(
        &mut b.roof,
        unit,
        Vec3::new(0.0, roof_y + 0.10, 2.6),
        Vec3::new(59.0, 0.26, 2.8),
    );
    push_box(
        &mut b.steel,
        unit,
        Vec3::new(0.0, roof_y, -8.15),
        Vec3::new(59.2, 0.38, 0.42),
    );

    // Continuous red & cool-white LED fascia strips on roof and mezzanine edge.
    push_box(
        &mut b.red_led,
        unit,
        Vec3::new(0.0, roof_y + 0.10, -8.38),
        Vec3::new(59.0, 0.18, 0.12),
    );
    push_box(
        &mut b.white_led,
        unit,
        Vec3::new(0.0, roof_y + 0.24, -8.38),
        Vec3::new(59.0, 0.09, 0.12),
    );
    push_box(
        &mut b.red_led,
        unit,
        Vec3::new(0.0, 4.35, -3.72),
        Vec3::new(56.4, 0.15, 0.10),
    );
    push_box(
        &mut b.white_led,
        unit,
        Vec3::new(0.0, 4.48, -3.72),
        Vec3::new(56.4, 0.08, 0.10),
    );

    // Team haulers behind the pit pavilion.
    for (ti, tx) in [-18.0f32, -2.0, 14.0].iter().enumerate() {
        let target = if ti == 1 {
            &mut b.truck_red
        } else {
            &mut b.truck_white
        };
        push_box(
            target,
            unit,
            Vec3::new(*tx, 1.6, 8.5),
            Vec3::new(11.5, 3.2, 2.6),
        );
    }
}

fn append_led_timing_tower<'a>(b: &mut PitArenaBatches<'a>, unit: &'a Mesh) {
    let tx = 33.5f32;
    let tz = 0.2f32;

    // Slender dark-steel core + 4 proud vertical corner columns (~20.8 m tall).
    push_box(
        &mut b.steel,
        unit,
        Vec3::new(tx, 10.2, tz),
        Vec3::new(5.0, 20.4, 5.0),
    );
    for sx in [-2.45f32, 2.45] {
        for sz in [-2.45f32, 2.45] {
            push_box(
                &mut b.steel,
                unit,
                Vec3::new(tx + sx, 10.4, tz + sz),
                Vec3::new(0.42, 20.8, 0.42),
            );
        }
    }
    push_box(
        &mut b.white_led,
        unit,
        Vec3::new(tx, 0.9, tz),
        Vec3::new(5.2, 0.22, 5.2),
    );

    // 6 stacked 4-sided glowing cyan LED leaderboard display panels + white data rows.
    for panel in 0..6 {
        let py = 4.0 + panel as f32 * 2.2;
        push_box(
            &mut b.cyan_led,
            unit,
            Vec3::new(tx, py, tz),
            Vec3::new(5.16, 1.62, 5.16),
        );
        push_box(
            &mut b.white_led,
            unit,
            Vec3::new(tx, py + 0.36, tz),
            Vec3::new(5.22, 0.12, 5.22),
        );
        push_box(
            &mut b.white_led,
            unit,
            Vec3::new(tx, py - 0.28, tz),
            Vec3::new(5.22, 0.10, 5.22),
        );
    }

    // Glowing crimson/red crown header band + recessed dark-steel roof cap + perimeter bezel.
    push_box(
        &mut b.red_led,
        unit,
        Vec3::new(tx, 18.6, tz),
        Vec3::new(5.22, 2.0, 5.22),
    );
    push_box(
        &mut b.roof,
        unit,
        Vec3::new(tx, 20.1, tz),
        Vec3::new(5.35, 0.65, 5.35),
    );
    push_box(
        &mut b.red_led,
        unit,
        Vec3::new(tx, 20.46, tz),
        Vec3::new(5.42, 0.14, 5.42),
    );
    push_box(
        &mut b.white_led,
        unit,
        Vec3::new(tx, 20.58, tz),
        Vec3::new(5.10, 0.08, 5.10),
    );
}

fn spawn_pit_batches(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    b: PitArenaBatches<'_>,
    m: &PitArenaMaterials,
) {
    let entries = [
        (b.apron, m.apron.clone(), false),
        (b.pit_line, m.pit_line.clone(), false),
        (b.concrete, m.concrete.clone(), true),
        (b.steel, m.steel.clone(), true),
        (b.roof, m.roof.clone(), true),
        (b.glass, m.glass.clone(), false),
        (b.amber_glow, m.amber_glow.clone(), false),
        (b.red_led, m.red_led.clone(), false),
        (b.white_led, m.white_led.clone(), false),
        (b.cyan_led, m.cyan_led.clone(), false),
        (b.truck_white, m.truck_white.clone(), true),
        (b.truck_red, m.truck_red.clone(), true),
    ];

    for (parts, mat, casts_shadow) in entries {
        if let Some(mesh) = merge_transformed_meshes(&parts) {
            let mut entity = parent.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat)));
            if !casts_shadow {
                entity.insert(NotShadowCaster);
            }
        }
    }
}

/// Spawns the Stuttgart Cup Ring cantilevered pit pavilion, warm amber pit bays,
/// team haulers, and tall multi-panel LED timing tower.
pub(super) fn spawn_stuttgart_pit_complex(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    pit_pos: Vec2,
    pit_y: f32,
    pit_rot: Quat,
) {
    let mats = PitArenaMaterials::create(materials);
    let unit_box = Mesh::from(Cuboid::new(1.0, 1.0, 1.0));
    let mut batches = PitArenaBatches::default();
    append_pit_apron_and_bays(&mut batches, &unit_box);
    append_pit_mezzanine_and_canopy(&mut batches, &unit_box);
    append_led_timing_tower(&mut batches, &unit_box);

    let light_intensity = if cfg!(target_arch = "wasm32") {
        1_100_000.0
    } else {
        420_000.0
    };

    commands
        .spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Transform::from_xyz(pit_pos.x, pit_y, pit_pos.y).with_rotation(pit_rot),
            Visibility::default(),
        ))
        .with_children(|parent| {
            spawn_pit_batches(parent, meshes, batches, &mats);
            for lx in [-13.5f32, 13.5] {
                parent.spawn((
                    PointLight {
                        color: Color::srgb(1.0, 0.78, 0.44),
                        intensity: light_intensity,
                        range: 34.0,
                        radius: 1.4,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_xyz(lx, 4.2, -7.2),
                ));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_mesh::ribbon::tests::assert_valid_triangle_mesh;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn stuttgart_pit_complex_spawns_batched_meshes_and_amber_lights() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());

        world
            .run_system_once(
                |mut commands: Commands,
                 mut meshes: ResMut<Assets<Mesh>>,
                 mut materials: ResMut<Assets<StandardMaterial>>| {
                    spawn_stuttgart_pit_complex(
                        &mut commands,
                        &mut meshes,
                        &mut materials,
                        Vec2::new(8.0, -96.5),
                        0.0,
                        Quat::IDENTITY,
                    );
                },
            )
            .expect("system should run");

        let mesh_count = world.query::<&Mesh3d>().iter(&world).count();
        let light_count = world.query::<&PointLight>().iter(&world).count();
        assert_eq!(mesh_count, 12, "expected 12 batched material meshes");
        assert_eq!(light_count, 2, "expected 2 warm amber pit apron lights");

        let mesh_assets = world.resource::<Assets<Mesh>>();
        for (_, mesh) in mesh_assets.iter() {
            assert_valid_triangle_mesh(mesh);
        }
    }
}
