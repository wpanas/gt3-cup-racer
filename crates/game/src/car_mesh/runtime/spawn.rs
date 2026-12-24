//! Player car entity hierarchy, wheel assemblies, and ground-decal spawning.

use bevy::{
    camera::visibility::NoFrustumCulling,
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
};
use sim::CarParams;

use super::super::design::CarDesign;
use super::super::geo::{aero, body as body_geo, cabin, lights, wheels};
use super::components::{
    BrakeGlowDecal, BrakeGlowLight, BrakeLightMaterial, CarBodyTilt, ExhaustFlame, FrontWheelPivot,
    HeadlightBeamDecal, HeadlightSpotLight, PlayerCarRoot, WheelSpin,
};
use super::materials::{CarMaterialPalette, srgb_from_array};

pub fn spawn_player_car(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    params: &CarParams,
) {
    spawn_player_car_with_design(
        commands,
        meshes,
        materials,
        images,
        params,
        &CarDesign::embedded(),
    );
}

struct SharedBrakeMeshes {
    rotor_l: Handle<Mesh>,
    rotor_r: Handle<Mesh>,
    caliper_l: Handle<Mesh>,
    caliper_r: Handle<Mesh>,
}

fn spawn_axle_wheels(
    root: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    palette: &CarMaterialPalette,
    design: &CarDesign,
    brakes: &SharedBrakeMeshes,
    axle: (bool, f32, f32, f32),
) {
    let (is_front, x, width, half_track) = axle;
    let wheel_cfg = &design.wheels;
    let tire = meshes.add(wheels::build_tire_mesh(wheel_cfg.radius, width));
    let rim_l = meshes.add(wheels::build_rim_mesh_from_design(width, false, wheel_cfg));
    let rim_r = meshes.add(wheels::build_rim_mesh_from_design(width, true, wheel_cfg));
    let lock_l = meshes.add(wheels::build_center_lock_mesh_from_design(
        width, false, wheel_cfg,
    ));
    let lock_r = meshes.add(wheels::build_center_lock_mesh_from_design(
        width, true, wheel_cfg,
    ));

    let sides = [
        (
            -half_track,
            &rim_l,
            &lock_l,
            &brakes.rotor_l,
            &brakes.caliper_l,
        ),
        (
            half_track,
            &rim_r,
            &lock_r,
            &brakes.rotor_r,
            &brakes.caliper_r,
        ),
    ];

    for (z, rim_m, lock_m, rotor_m, caliper_m) in sides {
        let mut hub = root.spawn((
            Transform::from_xyz(x, design.body.wheel_center_y, z),
            Visibility::default(),
        ));
        if is_front {
            hub.insert(FrontWheelPivot { base_yaw: 0.0 });
        }
        hub.with_children(|w| {
            w.spawn((
                Mesh3d(rotor_m.clone()),
                MeshMaterial3d(palette.rotor.clone()),
                Transform::default(),
            ));
            if wheel_cfg.calipers_enabled {
                w.spawn((
                    Mesh3d(caliper_m.clone()),
                    MeshMaterial3d(palette.caliper.clone()),
                    Transform::default(),
                ));
            }
            w.spawn((
                WheelSpin::default(),
                Transform::default(),
                Visibility::default(),
            ))
            .with_children(|spin| {
                spin.spawn((
                    Mesh3d(tire.clone()),
                    MeshMaterial3d(palette.tire.clone()),
                    Transform::default(),
                ));
                spin.spawn((
                    Mesh3d(rim_m.clone()),
                    MeshMaterial3d(palette.rim.clone()),
                    Transform::default(),
                ));
                spin.spawn((
                    Mesh3d(lock_m.clone()),
                    MeshMaterial3d(palette.center_lock.clone()),
                    Transform::default(),
                ));
            });
        });
    }
}

fn spawn_wheel_assemblies(
    root: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    palette: &CarMaterialPalette,
    design: &CarDesign,
    axles: (f32, f32),
) {
    let (front_x, rear_x) = axles;
    let wheel_cfg = &design.wheels;
    let brakes = SharedBrakeMeshes {
        rotor_l: meshes.add(wheels::build_brake_rotor_mesh_from_design(false, wheel_cfg)),
        rotor_r: meshes.add(wheels::build_brake_rotor_mesh_from_design(true, wheel_cfg)),
        caliper_l: meshes.add(wheels::build_brake_caliper_mesh_from_design(
            false, wheel_cfg,
        )),
        caliper_r: meshes.add(wheels::build_brake_caliper_mesh_from_design(
            true, wheel_cfg,
        )),
    };
    spawn_axle_wheels(
        root,
        meshes,
        palette,
        design,
        &brakes,
        (
            true,
            front_x,
            wheel_cfg.front_width,
            wheel_cfg.front_half_track,
        ),
    );
    spawn_axle_wheels(
        root,
        meshes,
        palette,
        design,
        &brakes,
        (
            false,
            rear_x,
            wheel_cfg.rear_width,
            wheel_cfg.rear_half_track,
        ),
    );
}

fn spawn_ground_decals(
    root: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    palette: &CarMaterialPalette,
    design: &CarDesign,
    headlights_on: bool,
) {
    let light_cfg = &design.lights;
    let brake_glow_quad = meshes.add(Plane3d::default().mesh().size(2.8, 1.4));
    let decal_x = design.body.x_min - 1.02;

    // Ground-hugging tail-light glow cones (parented to root so nose-dive doesn't clip them).
    for z in [-0.66f32, 0.66f32] {
        root.spawn((
            BrakeGlowDecal,
            Mesh3d(brake_glow_quad.clone()),
            MeshMaterial3d(palette.brake_glow_decal.clone()),
            Transform::from_xyz(decal_x, 0.06, z).with_scale(Vec3::ZERO),
            Visibility::Inherited,
            NotShadowCaster,
            NotShadowReceiver,
            NoFrustumCulling,
        ));
    }

    // Ground-hugging forward headlight beam cones (parented to root so pitch doesn't clip them).
    if headlights_on && light_cfg.headlights_enabled && light_cfg.headlight_beam_decal_alpha > 0.0 {
        let headlight_beam_length = 24.0;
        let headlight_beam_quad =
            meshes.add(Plane3d::default().mesh().size(headlight_beam_length, 7.2));
        let beam_center_x = 1.92 + headlight_beam_length * 0.5 - 0.8;
        for side in [-1.0f32, 1.0f32] {
            root.spawn((
                HeadlightBeamDecal,
                Mesh3d(headlight_beam_quad.clone()),
                MeshMaterial3d(palette.headlight_beam_decal.clone()),
                Transform::from_xyz(beam_center_x, 0.055, side * light_cfg.headlight_z)
                    .with_rotation(Quat::from_rotation_y(-side * 0.035)),
                Visibility::Inherited,
                NotShadowCaster,
                NotShadowReceiver,
                NoFrustumCulling,
            ));
        }
    }
}

fn spawn_body_and_cabin(
    body: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    palette: &CarMaterialPalette,
    design: &CarDesign,
    axles: (f32, f32),
) {
    let (front_x, rear_x) = axles;
    body.spawn((
        Mesh3d(meshes.add(body_geo::build_body_shell_with_design(
            front_x, rear_x, design,
        ))),
        MeshMaterial3d(palette.body_livery_paint.clone()),
        Transform::default(),
    ));
    body.spawn((
        Mesh3d(
            meshes.add(body_geo::build_underbody_and_wheel_wells_with_design(
                front_x, rear_x, design,
            )),
        ),
        MeshMaterial3d(palette.carbon.clone()),
        Transform::default(),
    ));
    if design.body.arch_lips_enabled {
        body.spawn((
            Mesh3d(meshes.add(body_geo::build_fender_arch_lips_with_design(
                front_x, rear_x, design,
            ))),
            MeshMaterial3d(palette.carbon.clone()),
            Transform::default(),
        ));
    }
    body.spawn((
        Mesh3d(meshes.add(cabin::build_greenhouse_glass_with_design(design))),
        MeshMaterial3d(palette.glass.clone()),
        Transform::default(),
    ));
    body.spawn((
        Mesh3d(meshes.add(cabin::build_roof_and_pillars_with_design(design))),
        MeshMaterial3d(palette.body_paint.clone()),
        Transform::default(),
    ));
    if design.cabin.roof_stripe_enabled {
        body.spawn((
            Mesh3d(meshes.add(cabin::build_roof_center_stripe_with_design(design))),
            MeshMaterial3d(palette.white_paint.clone()),
            Transform::default(),
        ));
    }
    body.spawn((
        Mesh3d(meshes.add(cabin::build_window_trim_and_louvers_with_design(design))),
        MeshMaterial3d(palette.rear_panel.clone()),
        Transform::default(),
    ));
}

fn spawn_aero_and_trim(
    body: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    palette: &CarMaterialPalette,
    design: &CarDesign,
    axles: (f32, f32),
) {
    let (front_x, rear_x) = axles;
    let a = &design.aero;
    if a.splitter_enabled
        || a.dive_planes_enabled
        || a.side_skirts_enabled
        || a.diffuser_enabled
        || a.quarter_intakes_enabled
        || a.mirrors_enabled
    {
        body.spawn((
            Mesh3d(meshes.add(aero::build_aero_carbon_kit_with_design(
                front_x, rear_x, design,
            ))),
            MeshMaterial3d(palette.carbon.clone()),
            Transform::default(),
        ));
    }
    if a.mirrors_enabled {
        body.spawn((
            Mesh3d(meshes.add(aero::build_side_mirror_caps_with_design(design))),
            MeshMaterial3d(palette.body_paint.clone()),
            Transform::default(),
        ));
    }
    if a.exhaust_tips_enabled {
        body.spawn((
            Mesh3d(meshes.add(aero::build_exhaust_tips_with_design(design))),
            MeshMaterial3d(palette.exhaust.clone()),
            Transform::default(),
        ));
        let flame_mesh = meshes.add(Cone::new(0.082, 0.52).mesh().resolution(8).build());
        let flame_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.88, 1.0),
            emissive: LinearRgba::rgb(12.0, 14.5, 30.0),
            unlit: true,
            ..default()
        });
        for side in [-1.0f32, 1.0f32] {
            body.spawn((
                ExhaustFlame,
                Mesh3d(flame_mesh.clone()),
                MeshMaterial3d(flame_mat.clone()),
                Transform::from_xyz(design.body.x_min - 0.16, 0.22, side * a.exhaust_spacing)
                    .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))
                    .with_scale(Vec3::ZERO),
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
    }
    if a.wing_enabled {
        body.spawn((
            Mesh3d(meshes.add(aero::build_swan_neck_wing_carbon_with_design(design))),
            MeshMaterial3d(palette.carbon.clone()),
            Transform::default(),
        ));
        if a.wing_endplates_enabled {
            body.spawn((
                Mesh3d(meshes.add(aero::build_wing_endplates_with_design(design))),
                MeshMaterial3d(palette.white_paint.clone()),
                Transform::default(),
            ));
        }
    }
}

fn spawn_lights_and_fx(
    body: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    palette: &CarMaterialPalette,
    design: &CarDesign,
    headlights_on: bool,
) {
    let light_cfg = &design.lights;
    if light_cfg.headlights_enabled {
        body.spawn((
            Mesh3d(meshes.add(lights::build_headlight_housings_with_design(design))),
            MeshMaterial3d(palette.rear_panel.clone()),
            Transform::default(),
        ));
        body.spawn((
            Mesh3d(meshes.add(lights::build_headlight_lenses_with_design(design))),
            MeshMaterial3d(palette.headlight.clone()),
            Transform::default(),
        ));
        if headlights_on {
            for side in [-1.0f32, 1.0f32] {
                let origin = Vec3::new(1.92, 0.56, side * light_cfg.headlight_z);
                let target = Vec3::new(22.0, 0.0, side * light_cfg.headlight_z * 1.25);
                body.spawn((
                    HeadlightSpotLight,
                    SpotLight {
                        color: srgb_from_array(light_cfg.headlight_color),
                        intensity: light_cfg.headlight_beam_intensity,
                        range: light_cfg.headlight_beam_range,
                        radius: 0.14,
                        inner_angle: 0.20,
                        outer_angle: 0.54,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_translation(origin).looking_at(target, Vec3::Y),
                ));
            }
        }
    }
    body.spawn((
        Mesh3d(meshes.add(lights::build_rear_light_panel_with_design(design))),
        MeshMaterial3d(palette.rear_panel.clone()),
        Transform::default(),
    ));
    body.spawn((
        Mesh3d(meshes.add(lights::build_brake_lights_mesh_with_design(design))),
        MeshMaterial3d(palette.brake_light.clone()),
        Transform::default(),
    ));
    body.spawn((
        BrakeGlowLight,
        PointLight {
            color: srgb_from_array(light_cfg.brake_on_color),
            intensity: 0.0,
            range: 9.0,
            radius: 0.35,
            ..default()
        },
        Transform::from_xyz(design.body.x_min - 0.42, 0.72, 0.0),
    ));
}

pub fn spawn_player_car_with_design(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    params: &CarParams,
    design: &CarDesign,
) {
    spawn_player_car_with_atmosphere(commands, meshes, materials, images, params, design, true);
}

pub fn spawn_player_car_with_atmosphere(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    params: &CarParams,
    design: &CarDesign,
    headlights_on: bool,
) {
    let palette = CarMaterialPalette::build(materials, images, design, headlights_on);
    let front_x = params.wheelbase * params.rear_weight_bias;
    let rear_x = -params.wheelbase * (1.0 - params.rear_weight_bias);
    let axles = (front_x, rear_x);

    commands
        .spawn((
            crate::TrackSceneEntity,
            PlayerCarRoot,
            BrakeLightMaterial {
                handle: palette.brake_light.clone(),
                last_braking: false,
                off_base: palette.off_base,
                off_emissive: palette.off_emissive,
                on_base: palette.on_base,
                on_emissive: palette.on_emissive,
                glow_intensity: design.lights.brake_glow_intensity,
                wheel_radius: design.wheels.radius,
                last_gear: 1,
                last_throttle: 0.0,
                flame_timer: 0.0,
            },
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|root| {
            spawn_wheel_assemblies(root, meshes, &palette, design, axles);
            spawn_ground_decals(root, meshes, &palette, design, headlights_on);

            root.spawn((CarBodyTilt, Transform::default(), Visibility::default()))
                .with_children(|body| {
                    spawn_body_and_cabin(body, meshes, &palette, design, axles);
                    spawn_aero_and_trim(body, meshes, materials, &palette, design, axles);
                    spawn_lights_and_fx(body, meshes, &palette, design, headlights_on);
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headlight_spotlights_and_beam_decals_spawn_when_enabled() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<Image>::default());

        let mut spawn_schedule = Schedule::default();
        spawn_schedule.add_systems(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut materials: ResMut<Assets<StandardMaterial>>,
             mut images: ResMut<Assets<Image>>| {
                spawn_player_car(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &CarParams::default(),
                );
            },
        );
        spawn_schedule.run(&mut world);

        let mut spots = world.query_filtered::<&SpotLight, With<HeadlightSpotLight>>();
        let spot_list: Vec<_> = spots.iter(&world).collect();
        assert_eq!(spot_list.len(), 2, "expected 2 HeadlightSpotLight entities");
        for spot in spot_list {
            assert!(spot.intensity > 0.0);
            assert!(spot.range >= 30.0);
        }

        let mut beams = world
            .query_filtered::<(&Transform, Option<&NoFrustumCulling>), With<HeadlightBeamDecal>>();
        let beam_list: Vec<_> = beams.iter(&world).collect();
        assert_eq!(beam_list.len(), 2, "expected 2 HeadlightBeamDecal entities");
        for (tf, no_cull) in beam_list {
            assert!(
                tf.translation.x > 2.0,
                "beam decal should project ahead of car"
            );
            assert!(no_cull.is_some(), "expected NoFrustumCulling on beam decal");
        }
    }

    #[test]
    fn headlight_spotlights_and_beam_decals_skipped_when_headlights_off() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<Image>::default());

        let mut spawn_schedule = Schedule::default();
        spawn_schedule.add_systems(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut materials: ResMut<Assets<StandardMaterial>>,
             mut images: ResMut<Assets<Image>>| {
                spawn_player_car_with_atmosphere(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &CarParams::default(),
                    &CarDesign::embedded(),
                    false,
                );
            },
        );
        spawn_schedule.run(&mut world);

        assert_eq!(
            world
                .query_filtered::<&SpotLight, With<HeadlightSpotLight>>()
                .iter(&world)
                .count(),
            0
        );
        assert_eq!(
            world
                .query_filtered::<&Transform, With<HeadlightBeamDecal>>()
                .iter(&world)
                .count(),
            0
        );
        assert_eq!(
            world
                .query_filtered::<&PointLight, With<BrakeGlowLight>>()
                .iter(&world)
                .count(),
            1
        );
        assert_eq!(
            world
                .query_filtered::<&Transform, With<BrakeGlowDecal>>()
                .iter(&world)
                .count(),
            2
        );
    }
}
