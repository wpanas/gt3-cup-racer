//! Complete circuit scene spawner combining road, barriers, structures, and terrain.

mod arena;
mod asphalt;
mod barriers;
mod catch_fence;
mod coastline;
mod dunes;
mod floodlights;
mod footbridges;
mod forest;
mod pit_complex;
mod ribbon;
mod scenery;
mod structures;
mod terrain;

use bevy::{light::NotShadowCaster, pbr::ExtendedMaterial, prelude::*};
use sim::{Track, TrackSample};

use crate::{
    coastal_sea::CoastalSeaMaterial,
    textures::{self, TrackPbrTextures},
    volumetric_beam::VolumetricBeamMaterial,
    wet_asphalt::{WetAsphaltExtension, WetAsphaltMaterial, WetAsphaltMaterialHandle},
};

pub use floodlights::FloodlightPositions;
pub(crate) use footbridges::compute_footbridge_placements;
pub(crate) use ribbon::merge_transformed_meshes;

/// Spawns the complete circuit scene: terrain, wet asphalt, curbs, gravel, barriers,
/// gantries, pit complex, floodlights, scenic props, and grandstands.
pub fn spawn_track_scene(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    wet_materials: &mut Assets<WetAsphaltMaterial>,
    volumetric_materials: &mut Assets<VolumetricBeamMaterial>,
    sea_materials: &mut Assets<CoastalSeaMaterial>,
    images: &mut Assets<Image>,
    track: &Track,
    profile: &crate::atmosphere::AtmosphereProfile,
) {
    let pbr = textures::create_track_pbr_textures_for_scene(
        images,
        profile.asphalt.texture_kind,
        terrain::terrain_surface_kind_for_track(track),
    );

    terrain::spawn_terrain(commands, meshes, materials, &pbr, track);
    spawn_asphalt_and_edge_lines(
        commands,
        meshes,
        materials,
        wet_materials,
        &pbr,
        track,
        profile,
    );
    spawn_gravel_and_curbs(commands, meshes, materials, &pbr, track);
    structures::spawn_track_markings(commands, meshes, materials, track);
    barriers::spawn_barriers_and_tire_stacks(commands, meshes, materials, track);
    barriers::spawn_barrier_reflectors(commands, meshes, materials, track);
    let floodlight_positions = if track.is_visual_test_track() {
        Vec::new()
    } else {
        structures::spawn_start_gantry(commands, meshes, materials, track);
        structures::spawn_sector_gantries(commands, meshes, materials, track);
        spawn_fia_runoff_aprons(commands, meshes, materials, track);
        let positions = floodlights::spawn_floodlight_towers(
            commands,
            meshes,
            materials,
            volumetric_materials,
            images,
            track,
            profile,
        );
        forest::spawn_pine_groves(commands, meshes, materials, track);
        coastline::spawn_coastline(
            commands,
            meshes,
            materials,
            sea_materials,
            images,
            track,
            profile,
        );
        scenery::spawn_marshals_and_chevrons(commands, meshes, materials, track);
        pit_complex::spawn_pit_complex(commands, meshes, materials, track);
        footbridges::spawn_footbridges(commands, meshes, materials, track);
        catch_fence::spawn_catch_fences(commands, meshes, materials, images, track);
        crate::grandstands::spawn_grandstands(commands, meshes, materials, images, track);
        positions
    };
    commands.insert_resource(FloodlightPositions(floodlight_positions));
}

fn spawn_asphalt_and_edge_lines(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    wet_materials: &mut Assets<WetAsphaltMaterial>,
    pbr: &TrackPbrTextures,
    track: &Track,
    profile: &crate::atmosphere::AtmosphereProfile,
) {
    let asphalt_mat = wet_materials.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: profile.asphalt.base_color,
            base_color_texture: Some(pbr.asphalt_albedo.clone()),
            metallic_roughness_texture: Some(pbr.asphalt_metallic_roughness.clone()),
            normal_map_texture: Some(pbr.asphalt_normal.clone()),
            metallic: 0.0,
            perceptual_roughness: 1.0,
            reflectance: profile.asphalt.reflectance,
            ..default()
        },
        extension: WetAsphaltExtension::for_track_and_profile(track, profile),
    });
    commands.insert_resource(WetAsphaltMaterialHandle(asphalt_mat.clone()));
    let asphalt_mesh = asphalt::build_asphalt_ribbon_mesh(
        &track.samples,
        track.curb_width,
        24.0,
        profile.asphalt.rubber_line_strength,
    );
    commands.spawn((
        crate::TrackSceneEntity,
        crate::perf::PerfCategory::Track,
        Mesh3d(meshes.add(asphalt_mesh)),
        MeshMaterial3d(asphalt_mat),
        NotShadowCaster,
    ));

    let white_line_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.94, 0.97),
        perceptual_roughness: 0.42,
        reflectance: 0.45,
        ..default()
    });
    let left_line =
        ribbon::build_closed_ribbon_mesh(&track.samples, track.curb_width, 0.008, 12.0, |s| {
            (s.half_width - 0.32, s.half_width - 0.06)
        });
    let right_line =
        ribbon::build_closed_ribbon_mesh(&track.samples, track.curb_width, 0.008, 12.0, |s| {
            (-s.half_width + 0.06, -s.half_width + 0.32)
        });
    for line in [left_line, right_line] {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(line)),
            MeshMaterial3d(white_line_mat.clone()),
            NotShadowCaster,
        ));
    }
}

fn spawn_gravel_and_curbs(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    pbr: &TrackPbrTextures,
    track: &Track,
) {
    let gravel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.85, 0.82, 0.78),
        base_color_texture: Some(pbr.gravel_albedo.clone()),
        normal_map_texture: Some(pbr.gravel_normal.clone()),
        perceptual_roughness: 0.94,
        reflectance: 0.08,
        ..default()
    });
    for is_left in [true, false] {
        if let Some(gravel) = ribbon::build_conditional_ribbon_mesh(
            &track.samples,
            track.curb_width,
            -0.015,
            8.0,
            |s| {
                if is_left {
                    s.left_gravel
                } else {
                    s.right_gravel
                }
            },
            |s| {
                let has_curb = if is_left { s.left_curb } else { s.right_curb };
                let outer = s.half_width
                    + if has_curb { track.curb_width } else { 0.0 }
                    + track.gravel_width;
                if is_left {
                    (s.half_width, outer)
                } else {
                    (-outer, -s.half_width)
                }
            },
        ) {
            commands.spawn((
                crate::TrackSceneEntity,
                crate::perf::PerfCategory::Track,
                Mesh3d(meshes.add(gravel)),
                MeshMaterial3d(gravel_mat.clone()),
                NotShadowCaster,
            ));
        }
    }

    let red_curb_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.86, 0.14, 0.15),
        base_color_texture: Some(pbr.curb_albedo.clone()),
        perceptual_roughness: 0.48,
        reflectance: 0.42,
        ..default()
    });
    let white_curb_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.93, 0.94, 0.96),
        base_color_texture: Some(pbr.curb_albedo.clone()),
        perceptual_roughness: 0.48,
        reflectance: 0.42,
        ..default()
    });

    for (want_red, mat) in [(true, red_curb_mat), (false, white_curb_mat)] {
        if let Some(mesh) = ribbon::build_curb_mesh(&track.samples, track.curb_width, want_red) {
            commands.spawn((
                crate::TrackSceneEntity,
                crate::perf::PerfCategory::Track,
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(mat),
                NotShadowCaster,
            ));
        }
    }
}

fn fia_apron_active(s: &TrackSample, want_left: bool) -> bool {
    if want_left {
        s.curvature < -0.011 && !s.left_gravel
    } else {
        s.curvature > 0.011 && !s.right_gravel
    }
}

/// Spawns Paul Ricard-style dark paved corner shoulders with crimson & cobalt grip stripes.
fn spawn_fia_runoff_aprons(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let apron_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.09, 0.12),
        perceptual_roughness: 0.42,
        reflectance: 0.42,
        ..default()
    });
    let red_stripe_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.82, 0.14, 0.16),
        perceptual_roughness: 0.45,
        reflectance: 0.35,
        ..default()
    });
    let blue_stripe_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.36, 0.82),
        perceptual_roughness: 0.45,
        reflectance: 0.35,
        ..default()
    });

    for (want_left, sign) in [(true, 1.0f32), (false, -1.0f32)] {
        if let Some(apron) = ribbon::build_conditional_ribbon_mesh(
            &track.samples,
            track.curb_width,
            -0.024,
            12.0,
            |s| fia_apron_active(s, want_left),
            |s| {
                let has_curb = if want_left { s.left_curb } else { s.right_curb };
                let outer_base = s.half_width + if has_curb { track.curb_width } else { 0.0 };
                let outer = (outer_base + 3.4).min(s.barrier_offset_for_side(sign) - 0.3);
                if want_left {
                    (s.half_width, outer)
                } else {
                    (-outer, -s.half_width)
                }
            },
        ) {
            commands.spawn((
                crate::TrackSceneEntity,
                crate::perf::PerfCategory::Track,
                Mesh3d(meshes.add(apron)),
                MeshMaterial3d(apron_mat.clone()),
                NotShadowCaster,
            ));
        }
    }

    spawn_fia_traction_stripes(commands, meshes, red_stripe_mat, blue_stripe_mat, track);
}

fn spawn_fia_traction_stripes(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    red_stripe_mat: Handle<StandardMaterial>,
    blue_stripe_mat: Handle<StandardMaterial>,
    track: &Track,
) {
    let stripe_proto = Mesh::from(Cuboid::new(0.95, 0.012, 2.75));
    let mut red_parts = Vec::new();
    let mut blue_parts = Vec::new();
    for (idx, s) in track.samples.iter().enumerate().step_by(2) {
        for (want_left, sign) in [(true, 1.0f32), (false, -1.0f32)] {
            if !fia_apron_active(s, want_left) {
                continue;
            }
            let has_curb = if want_left { s.left_curb } else { s.right_curb };
            let inner = s.half_width + if has_curb { track.curb_width } else { 0.0 };
            let mid = inner + 1.65;
            if mid + 1.3 > s.barrier_offset_for_side(sign) {
                continue;
            }
            let pos = s.pos + s.normal * (sign * mid);
            let y_stripe = s.surface_height_at_lateral(sign * mid, track.curb_width) - 0.010;
            let track_angle = (-s.tangent.y).atan2(s.tangent.x);
            let rot = Quat::from_rotation_y(track_angle)
                * Quat::from_rotation_z(s.grade.atan())
                * Quat::from_rotation_y(sign * 0.42);
            let tf = Transform::from_xyz(pos.x, y_stripe, pos.y).with_rotation(rot);
            if (idx / 2).is_multiple_of(2) {
                red_parts.push((&stripe_proto, tf));
            } else {
                blue_parts.push((&stripe_proto, tf));
            }
        }
    }
    if let Some(mesh) = merge_transformed_meshes(&red_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(red_stripe_mat),
            NotShadowCaster,
        ));
    }
    if let Some(mesh) = merge_transformed_meshes(&blue_parts) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Track,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(blue_stripe_mat),
            NotShadowCaster,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn spawn_track_scene_populates_world_and_wet_asphalt_resource() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<WetAsphaltMaterial>::default());
        world.insert_resource(Assets::<VolumetricBeamMaterial>::default());
        world.insert_resource(Assets::<CoastalSeaMaterial>::default());
        world.insert_resource(Assets::<Image>::default());

        let track = Track::stuttgart_cup_ring();
        world
            .run_system_once(
                move |mut commands: Commands,
                      mut meshes: ResMut<Assets<Mesh>>,
                      mut materials: ResMut<Assets<StandardMaterial>>,
                      mut wet_materials: ResMut<Assets<WetAsphaltMaterial>>,
                      mut volumetric_materials: ResMut<Assets<VolumetricBeamMaterial>>,
                      mut sea_materials: ResMut<Assets<CoastalSeaMaterial>>,
                      mut images: ResMut<Assets<Image>>| {
                    let profile = crate::atmosphere::AtmosphereProfile::for_preset(
                        sim::AtmospherePreset::NightRain,
                    );
                    spawn_track_scene(
                        &mut commands,
                        &mut meshes,
                        &mut materials,
                        &mut wet_materials,
                        &mut volumetric_materials,
                        &mut sea_materials,
                        &mut images,
                        &track,
                        &profile,
                    );
                },
            )
            .expect("spawn_track_scene should run");

        let wet_handle = world
            .get_resource::<WetAsphaltMaterialHandle>()
            .expect("WetAsphaltMaterialHandle resource should be inserted");
        let wet_assets = world.resource::<Assets<WetAsphaltMaterial>>();
        assert!(wet_assets.get(&wet_handle.0).is_some());

        let mesh_entities = world.query::<&Mesh3d>().iter(&world).count();
        let point_lights = world.query::<&PointLight>().iter(&world).count();
        assert!(
            mesh_entities > 50,
            "expected >50 mesh entities, got {mesh_entities}"
        );
        assert!(
            point_lights >= 5,
            "expected >=5 floodlights, got {point_lights}"
        );

        let mesh_assets = world.resource::<Assets<Mesh>>();
        assert!(mesh_assets.len() > 20);
        for (_, mesh) in mesh_assets.iter() {
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("mesh missing Float32x3 positions");
            };
            assert_ne!(pos.len(), 0);
            for p in pos {
                assert!(p.iter().all(|v| v.is_finite()), "non-finite position {p:?}");
            }
            if let Some(bevy::mesh::Indices::U32(idxs)) = mesh.indices() {
                assert_eq!(idxs.len() % 3, 0);
                let n_verts = pos.len() as u32;
                assert!(idxs.iter().all(|&i| i < n_verts));
            }
        }
    }

    #[test]
    fn spawn_track_scene_on_proving_ground_skips_decorative_scenery() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<WetAsphaltMaterial>::default());
        world.insert_resource(Assets::<VolumetricBeamMaterial>::default());
        world.insert_resource(Assets::<CoastalSeaMaterial>::default());
        world.insert_resource(Assets::<Image>::default());

        let track = Track::proving_ground();
        world
            .run_system_once(
                move |mut commands: Commands,
                      mut meshes: ResMut<Assets<Mesh>>,
                      mut materials: ResMut<Assets<StandardMaterial>>,
                      mut wet_materials: ResMut<Assets<WetAsphaltMaterial>>,
                      mut volumetric_materials: ResMut<Assets<VolumetricBeamMaterial>>,
                      mut sea_materials: ResMut<Assets<CoastalSeaMaterial>>,
                      mut images: ResMut<Assets<Image>>| {
                    let profile = crate::atmosphere::AtmosphereProfile::for_preset(
                        sim::AtmospherePreset::TestNeutral,
                    );
                    spawn_track_scene(
                        &mut commands,
                        &mut meshes,
                        &mut materials,
                        &mut wet_materials,
                        &mut volumetric_materials,
                        &mut sea_materials,
                        &mut images,
                        &track,
                        &profile,
                    );
                },
            )
            .expect("spawn_track_scene should run on proving_ground");

        let mesh_entities = world.query::<&Mesh3d>().iter(&world).count();
        let point_lights = world.query::<&PointLight>().iter(&world).count();
        assert_eq!(point_lights, 0, "proving_ground should have no floodlights");
        assert!(
            mesh_entities > 5 && mesh_entities < 40,
            "expected minimal proving_ground mesh count in (5, 40), got {mesh_entities}"
        );
    }
}
