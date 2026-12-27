//! GT3 pit garages, pit-lane apron, team haulers, and timing tower spawner.

use bevy::{light::NotShadowCaster, prelude::*};
use sim::Track;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PitComplexPalette {
    Standard,
    Coastal,
}

impl PitComplexPalette {
    fn for_track_id(track_id: &str) -> Self {
        if track_id == sim::TrackId::Zandvoort.id() {
            Self::Coastal
        } else {
            Self::Standard
        }
    }

    fn spec(self) -> &'static PitComplexPaletteSpec {
        match self {
            Self::Standard => &STANDARD_PIT_PALETTE,
            Self::Coastal => &COASTAL_PIT_PALETTE,
        }
    }
}

struct PitComplexPaletteSpec {
    apron: (Color, f32, f32),
    pit_line: (Color, LinearRgba),
    concrete: (Color, f32),
    bay_glow: (Color, LinearRgba),
    roof: (Color, f32, f32, f32),
    tower_band: (Color, LinearRgba, f32, f32, f32),
    trim_accent: (Color, LinearRgba, f32, f32),
    truck_primary: (Color, f32, f32),
    truck_accent: (Color, f32, f32),
}

const STANDARD_PIT_PALETTE: PitComplexPaletteSpec = PitComplexPaletteSpec {
    apron: (Color::srgb(0.11, 0.12, 0.15), 0.34, 0.55),
    pit_line: (
        Color::srgb(0.95, 0.78, 0.18),
        LinearRgba::rgb(0.8, 0.55, 0.08),
    ),
    concrete: (Color::srgb(0.45, 0.47, 0.52), 0.82),
    bay_glow: (Color::srgb(1.0, 0.86, 0.62), LinearRgba::rgb(5.5, 3.6, 1.8)),
    roof: (Color::srgb(0.11, 0.13, 0.18), 0.48, 0.38, 0.5),
    tower_band: (
        Color::srgb(0.25, 0.90, 1.0),
        LinearRgba::rgb(0.8, 4.8, 6.8),
        0.0,
        0.5,
        0.5,
    ),
    trim_accent: (
        Color::srgb(1.0, 0.22, 0.18),
        LinearRgba::rgb(6.5, 0.8, 0.6),
        0.0,
        0.5,
    ),
    truck_primary: (Color::srgb(0.86, 0.88, 0.92), 0.3, 0.38),
    truck_accent: (Color::srgb(0.82, 0.14, 0.16), 0.4, 0.35),
};

const COASTAL_PIT_PALETTE: PitComplexPaletteSpec = PitComplexPaletteSpec {
    apron: (Color::srgb(0.24, 0.25, 0.27), 0.78, 0.25),
    pit_line: (Color::srgb(0.94, 0.78, 0.20), LinearRgba::BLACK),
    concrete: (Color::srgb(0.76, 0.75, 0.72), 0.84),
    bay_glow: (
        Color::srgb(0.92, 0.86, 0.76),
        LinearRgba::rgb(0.35, 0.28, 0.18),
    ),
    roof: (Color::srgb(0.84, 0.86, 0.89), 0.32, 0.34, 0.55),
    tower_band: (
        Color::srgb(0.20, 0.34, 0.48),
        LinearRgba::BLACK,
        0.25,
        0.18,
        0.85,
    ),
    trim_accent: (Color::srgb(0.91, 0.42, 0.10), LinearRgba::BLACK, 0.18, 0.42),
    truck_primary: (Color::srgb(0.90, 0.91, 0.93), 0.25, 0.38),
    truck_accent: (Color::srgb(0.91, 0.42, 0.10), 0.25, 0.38),
};

fn spawn_pit_apron_and_bays(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    spec: &PitComplexPaletteSpec,
) {
    let pit_apron_mat = materials.add(StandardMaterial {
        base_color: spec.apron.0,
        perceptual_roughness: spec.apron.1,
        reflectance: spec.apron.2,
        ..default()
    });
    let pit_line_mat = materials.add(StandardMaterial {
        base_color: spec.pit_line.0,
        emissive: spec.pit_line.1,
        ..default()
    });
    let concrete_mat = materials.add(StandardMaterial {
        base_color: spec.concrete.0,
        perceptual_roughness: spec.concrete.1,
        ..default()
    });
    let warm_pit_glow = materials.add(StandardMaterial {
        base_color: spec.bay_glow.0,
        emissive: spec.bay_glow.1,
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
    spec: &PitComplexPaletteSpec,
) {
    let roof_mat = materials.add(StandardMaterial {
        base_color: spec.roof.0,
        metallic: spec.roof.1,
        perceptual_roughness: spec.roof.2,
        reflectance: spec.roof.3,
        ..default()
    });
    let tower_band_mat = materials.add(StandardMaterial {
        base_color: spec.tower_band.0,
        emissive: spec.tower_band.1,
        metallic: spec.tower_band.2,
        perceptual_roughness: spec.tower_band.3,
        reflectance: spec.tower_band.4,
        ..default()
    });
    let trim_accent_mat = materials.add(StandardMaterial {
        base_color: spec.trim_accent.0,
        emissive: spec.trim_accent.1,
        metallic: spec.trim_accent.2,
        perceptual_roughness: spec.trim_accent.3,
        ..default()
    });
    let truck_primary_mat = materials.add(StandardMaterial {
        base_color: spec.truck_primary.0,
        metallic: spec.truck_primary.1,
        perceptual_roughness: spec.truck_primary.2,
        ..default()
    });
    let truck_accent_mat = materials.add(StandardMaterial {
        base_color: spec.truck_accent.0,
        metallic: spec.truck_accent.1,
        perceptual_roughness: spec.truck_accent.2,
        ..default()
    });

    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(58.0, 0.4, 11.2))),
        MeshMaterial3d(roof_mat.clone()),
        Transform::from_xyz(0.0, 4.6, -1.0),
    ));
    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(57.8, 0.22, 0.24))),
        MeshMaterial3d(trim_accent_mat.clone()),
        Transform::from_xyz(0.0, 4.7, -6.55),
    ));

    let truck_mesh = meshes.add(Cuboid::new(11.5, 3.2, 2.6));
    for (ti, tx) in [-18.0f32, -2.0, 14.0].iter().enumerate() {
        let mat = if ti == 1 {
            truck_accent_mat.clone()
        } else {
            truck_primary_mat.clone()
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
            MeshMaterial3d(tower_band_mat.clone()),
            Transform::from_xyz(33.5, 6.4 + band as f32 * 1.9, 0.2),
        ));
    }
    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(5.9, 0.45, 5.9))),
        MeshMaterial3d(trim_accent_mat),
        Transform::from_xyz(33.5, 13.7, 0.2),
    ));
}

/// Spawns the GT3 pit garages, pit-lane apron, team haulers, and timing tower.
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
    let spec = PitComplexPalette::for_track_id(&track.id).spec();
    commands
        .spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Transform::from_xyz(pit_pos.x, pit_y, pit_pos.y).with_rotation(pit_rot),
            Visibility::default(),
        ))
        .with_children(|parent| {
            spawn_pit_apron_and_bays(parent, meshes, materials, spec);
            spawn_pit_roof_haulers_and_tower(parent, meshes, materials, spec);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn pit_complex_palette_selects_coastal_for_zandvoort_and_spawns_cleanly() {
        assert_eq!(
            PitComplexPalette::for_track_id(sim::TrackId::Zandvoort.id()),
            PitComplexPalette::Coastal
        );
        assert_eq!(
            PitComplexPalette::for_track_id(sim::TrackId::StuttgartCupRing.id()),
            PitComplexPalette::Standard
        );
        assert_eq!(COASTAL_PIT_PALETTE.trim_accent.1, LinearRgba::BLACK);
        assert!(COASTAL_PIT_PALETTE.roof.0.to_srgba().red > 0.8);

        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        let track = Track::zandvoort();
        world
            .run_system_once(
                move |mut commands: Commands,
                      mut meshes: ResMut<Assets<Mesh>>,
                      mut materials: ResMut<Assets<StandardMaterial>>| {
                    spawn_pit_complex(&mut commands, &mut meshes, &mut materials, &track);
                },
            )
            .expect("system should run");
        assert!(world.query::<&Mesh3d>().iter(&world).count() > 20);
    }
}
