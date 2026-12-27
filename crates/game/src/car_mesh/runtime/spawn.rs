//! Player car entity hierarchy, wheel assemblies, and ground-decal spawning.

use bevy::{
    camera::visibility::NoFrustumCulling,
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
};
use sim::CarParams;

use super::super::design::CarDesign;
use super::super::geo::{
    CarBodyMeshes, CarModelBundle, CarModelLayout, CarWheelMeshes, build_car_model,
};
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

struct AxleHandles {
    is_front: bool,
    x: f32,
    half_track: f32,
    tire: Handle<Mesh>,
    rim_l: Handle<Mesh>,
    rim_r: Handle<Mesh>,
    lock_l: Handle<Mesh>,
    lock_r: Handle<Mesh>,
}

fn spawn_axle_wheels(
    root: &mut ChildSpawnerCommands,
    palette: &CarMaterialPalette,
    wheel_center_y: f32,
    calipers_enabled: bool,
    brakes: &SharedBrakeMeshes,
    axle: &AxleHandles,
) {
    let sides = [
        (
            -axle.half_track,
            &axle.rim_l,
            &axle.lock_l,
            &brakes.rotor_l,
            &brakes.caliper_l,
        ),
        (
            axle.half_track,
            &axle.rim_r,
            &axle.lock_r,
            &brakes.rotor_r,
            &brakes.caliper_r,
        ),
    ];

    for (z, rim_m, lock_m, rotor_m, caliper_m) in sides {
        let mut hub = root.spawn((
            Transform::from_xyz(axle.x, wheel_center_y, z),
            Visibility::default(),
        ));
        if axle.is_front {
            hub.insert(FrontWheelPivot { base_yaw: 0.0 });
        }
        hub.with_children(|w| {
            w.spawn((
                Mesh3d(rotor_m.clone()),
                MeshMaterial3d(palette.rotor.clone()),
                Transform::default(),
            ));
            if calipers_enabled {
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
                    Mesh3d(axle.tire.clone()),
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
    layout: &CarModelLayout,
    wheel_meshes: CarWheelMeshes,
    axles: (f32, f32),
) {
    let (front_x, rear_x) = axles;
    let brakes = SharedBrakeMeshes {
        rotor_l: meshes.add(wheel_meshes.rotor_l),
        rotor_r: meshes.add(wheel_meshes.rotor_r),
        caliper_l: meshes.add(wheel_meshes.caliper_l),
        caliper_r: meshes.add(wheel_meshes.caliper_r),
    };
    let front_handles = AxleHandles {
        is_front: true,
        x: front_x,
        half_track: layout.front_half_track,
        tire: meshes.add(wheel_meshes.front_tire),
        rim_l: meshes.add(wheel_meshes.front_rim_l),
        rim_r: meshes.add(wheel_meshes.front_rim_r),
        lock_l: meshes.add(wheel_meshes.front_lock_l),
        lock_r: meshes.add(wheel_meshes.front_lock_r),
    };
    let rear_handles = AxleHandles {
        is_front: false,
        x: rear_x,
        half_track: layout.rear_half_track,
        tire: meshes.add(wheel_meshes.rear_tire),
        rim_l: meshes.add(wheel_meshes.rear_rim_l),
        rim_r: meshes.add(wheel_meshes.rear_rim_r),
        lock_l: meshes.add(wheel_meshes.rear_lock_l),
        lock_r: meshes.add(wheel_meshes.rear_lock_r),
    };

    spawn_axle_wheels(
        root,
        palette,
        layout.wheel_center_y,
        layout.calipers_enabled,
        &brakes,
        &front_handles,
    );
    spawn_axle_wheels(
        root,
        palette,
        layout.wheel_center_y,
        layout.calipers_enabled,
        &brakes,
        &rear_handles,
    );
}

fn spawn_ground_decals(
    root: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    palette: &CarMaterialPalette,
    design: &CarDesign,
    layout: &CarModelLayout,
    headlights_on: bool,
) {
    let light_cfg = &design.lights;
    let brake_glow_quad = meshes.add(Plane3d::default().mesh().size(2.8, 1.4));

    for z in [-0.66f32, 0.66f32] {
        root.spawn((
            BrakeGlowDecal,
            Mesh3d(brake_glow_quad.clone()),
            MeshMaterial3d(palette.brake_glow_decal.clone()),
            Transform::from_xyz(layout.brake_decal_x, 0.06, z).with_scale(Vec3::ZERO),
            Visibility::Inherited,
            NotShadowCaster,
            NotShadowReceiver,
            NoFrustumCulling,
        ));
    }

    if headlights_on && light_cfg.headlights_enabled && light_cfg.headlight_beam_decal_alpha > 0.0 {
        let headlight_beam_length = 24.0;
        let headlight_beam_quad =
            meshes.add(Plane3d::default().mesh().size(headlight_beam_length, 7.2));
        let beam_center_x = layout.headlight_origin_x + headlight_beam_length * 0.5 - 0.8;
        for side in [-1.0f32, 1.0f32] {
            root.spawn((
                HeadlightBeamDecal,
                Mesh3d(headlight_beam_quad.clone()),
                MeshMaterial3d(palette.headlight_beam_decal.clone()),
                Transform::from_xyz(beam_center_x, 0.055, side * layout.headlight_z)
                    .with_rotation(Quat::from_rotation_y(-side * 0.035)),
                Visibility::Inherited,
                NotShadowCaster,
                NotShadowReceiver,
                NoFrustumCulling,
            ));
        }
    }
}

fn spawn_optional_mesh(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    mesh: Option<Mesh>,
    material: &Handle<StandardMaterial>,
) {
    if let Some(m) = mesh {
        parent.spawn((
            Mesh3d(meshes.add(m)),
            MeshMaterial3d(material.clone()),
            Transform::default(),
        ));
    }
}

fn spawn_body_and_aero(
    body: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    palette: &CarMaterialPalette,
    layout: &CarModelLayout,
    model_meshes: CarBodyMeshes,
) {
    body.spawn((
        Mesh3d(meshes.add(model_meshes.body_shell)),
        MeshMaterial3d(palette.body_livery_paint.clone()),
        Transform::default(),
    ));
    body.spawn((
        Mesh3d(meshes.add(model_meshes.underbody)),
        MeshMaterial3d(palette.carbon.clone()),
        Transform::default(),
    ));
    spawn_optional_mesh(body, meshes, model_meshes.arch_lips, &palette.carbon);
    body.spawn((
        Mesh3d(meshes.add(model_meshes.greenhouse_glass)),
        MeshMaterial3d(palette.glass.clone()),
        Transform::default(),
    ));
    body.spawn((
        Mesh3d(meshes.add(model_meshes.roof_and_pillars)),
        MeshMaterial3d(palette.body_paint.clone()),
        Transform::default(),
    ));
    spawn_optional_mesh(body, meshes, model_meshes.roof_stripe, &palette.white_paint);
    body.spawn((
        Mesh3d(meshes.add(model_meshes.window_trim)),
        MeshMaterial3d(palette.rear_panel.clone()),
        Transform::default(),
    ));

    spawn_optional_mesh(body, meshes, model_meshes.aero_carbon_kit, &palette.carbon);
    spawn_optional_mesh(body, meshes, model_meshes.mirror_caps, &palette.body_paint);
    spawn_optional_mesh(body, meshes, model_meshes.exhaust_tips, &palette.exhaust);

    if !layout.exhaust_flame_z_offsets.is_empty() {
        let flame_mesh = meshes.add(Cone::new(0.082, 0.52).mesh().resolution(8).build());
        let flame_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.88, 1.0),
            emissive: LinearRgba::rgb(12.0, 14.5, 30.0),
            unlit: true,
            ..default()
        });
        for &z_off in &layout.exhaust_flame_z_offsets {
            body.spawn((
                ExhaustFlame,
                Mesh3d(flame_mesh.clone()),
                MeshMaterial3d(flame_mat.clone()),
                Transform::from_xyz(layout.exhaust_flame_x, layout.exhaust_flame_y, z_off)
                    .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))
                    .with_scale(Vec3::ZERO),
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
    }

    spawn_optional_mesh(body, meshes, model_meshes.wing_carbon, &palette.carbon);
    spawn_optional_mesh(
        body,
        meshes,
        model_meshes.wing_endplates,
        &palette.white_paint,
    );

    spawn_optional_mesh(
        body,
        meshes,
        model_meshes.headlight_housings,
        &palette.rear_panel,
    );
    spawn_optional_mesh(
        body,
        meshes,
        model_meshes.headlight_lenses,
        &palette.headlight,
    );
    body.spawn((
        Mesh3d(meshes.add(model_meshes.rear_light_panel)),
        MeshMaterial3d(palette.rear_panel.clone()),
        Transform::default(),
    ));
    body.spawn((
        Mesh3d(meshes.add(model_meshes.brake_lights)),
        MeshMaterial3d(palette.brake_light.clone()),
        Transform::default(),
    ));
}

fn spawn_lights_fx(
    body: &mut ChildSpawnerCommands,
    design: &CarDesign,
    layout: &CarModelLayout,
    headlights_on: bool,
) {
    let light_cfg = &design.lights;
    if headlights_on && light_cfg.headlights_enabled {
        for side in [-1.0f32, 1.0f32] {
            let origin = Vec3::new(
                layout.headlight_origin_x,
                layout.headlight_origin_y,
                side * layout.headlight_z,
            );
            let target = Vec3::new(22.0, 0.0, side * layout.headlight_z * 1.25);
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
    body.spawn((
        BrakeGlowLight,
        PointLight {
            color: srgb_from_array(light_cfg.brake_on_color),
            intensity: 0.0,
            range: 9.0,
            radius: 0.35,
            ..default()
        },
        Transform::from_xyz(layout.brake_light_x, 0.72, 0.0),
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
    let CarModelBundle {
        layout,
        body: body_meshes,
        wheels: wheel_meshes,
    } = build_car_model(front_x, rear_x, design);

    commands
        .spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Car,
            PlayerCarRoot,
            BrakeLightMaterial {
                handle: palette.brake_light.clone(),
                last_braking: false,
                off_base: palette.off_base,
                off_emissive: palette.off_emissive,
                on_base: palette.on_base,
                on_emissive: palette.on_emissive,
                glow_intensity: design.lights.brake_glow_intensity,
                wheel_radius: layout.wheel_radius,
                last_gear: 1,
                last_throttle: 0.0,
                flame_timer: 0.0,
            },
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|root| {
            spawn_wheel_assemblies(root, meshes, &palette, &layout, wheel_meshes, axles);
            spawn_ground_decals(root, meshes, &palette, design, &layout, headlights_on);

            root.spawn((CarBodyTilt, Transform::default(), Visibility::default()))
                .with_children(|body| {
                    spawn_body_and_aero(body, meshes, materials, &palette, &layout, body_meshes);
                    spawn_lights_fx(body, design, &layout, headlights_on);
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
