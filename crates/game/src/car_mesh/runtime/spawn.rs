//! Player car entity hierarchy, wheel assemblies, and ground-decal spawning.

use bevy::{
    camera::visibility::NoFrustumCulling,
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
};
use sim::CarParams;

use super::super::assets::LoadedCarAssets;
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
    loaded: &LoadedCarAssets<'_>,
) {
    spawn_player_car_with_design(
        commands,
        meshes,
        materials,
        images,
        params,
        &CarDesign::embedded(),
        loaded,
    );
}

struct SharedBrakeMeshes {
    rotor_l: Option<Handle<Mesh>>,
    rotor_r: Option<Handle<Mesh>>,
    caliper_l: Option<Handle<Mesh>>,
    caliper_r: Option<Handle<Mesh>>,
}

struct AxleHandles {
    is_front: bool,
    x: f32,
    half_track: f32,
    wheel_l: Option<Handle<Mesh>>,
    wheel_r: Option<Handle<Mesh>>,
    tire: Option<Handle<Mesh>>,
    rim_l: Option<Handle<Mesh>>,
    rim_r: Option<Handle<Mesh>>,
    lock_l: Option<Handle<Mesh>>,
    lock_r: Option<Handle<Mesh>>,
}

fn spawn_opt_handle(
    parent: &mut ChildSpawnerCommands,
    mesh: Option<&Handle<Mesh>>,
    material: &Handle<StandardMaterial>,
) {
    if let Some(m) = mesh {
        parent.spawn((
            Mesh3d(m.clone()),
            MeshMaterial3d(material.clone()),
            Transform::default(),
        ));
    }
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
            axle.wheel_l.as_ref(),
            axle.rim_l.as_ref(),
            axle.lock_l.as_ref(),
            brakes.rotor_l.as_ref(),
            brakes.caliper_l.as_ref(),
        ),
        (
            axle.half_track,
            axle.wheel_r.as_ref(),
            axle.rim_r.as_ref(),
            axle.lock_r.as_ref(),
            brakes.rotor_r.as_ref(),
            brakes.caliper_r.as_ref(),
        ),
    ];

    for (z, wheel_m, rim_m, lock_m, rotor_m, caliper_m) in sides {
        let mut hub = root.spawn((
            Transform::from_xyz(axle.x, wheel_center_y, z),
            Visibility::default(),
        ));
        if axle.is_front {
            hub.insert(FrontWheelPivot { base_yaw: 0.0 });
        }
        hub.with_children(|w| {
            spawn_opt_handle(w, rotor_m, &palette.rotor);
            if calipers_enabled {
                spawn_opt_handle(w, caliper_m, &palette.caliper);
            }
            w.spawn((
                WheelSpin::default(),
                Transform::default(),
                Visibility::default(),
            ))
            .with_children(|spin| {
                spawn_opt_handle(spin, wheel_m, &palette.meshy_pbr);
                spawn_opt_handle(spin, axle.tire.as_ref(), &palette.tire);
                spawn_opt_handle(spin, rim_m, &palette.rim);
                spawn_opt_handle(spin, lock_m, &palette.center_lock);
            });
        });
    }
}

fn spawn_wheel_assemblies(
    root: &mut ChildSpawnerCommands,
    palette: &CarMaterialPalette,
    layout: &CarModelLayout,
    wheel_meshes: CarWheelMeshes,
    axles: (f32, f32),
) {
    let (front_x, rear_x) = axles;
    let brakes = SharedBrakeMeshes {
        rotor_l: wheel_meshes.rotor_l,
        rotor_r: wheel_meshes.rotor_r,
        caliper_l: wheel_meshes.caliper_l,
        caliper_r: wheel_meshes.caliper_r,
    };
    let front_handles = AxleHandles {
        is_front: true,
        x: front_x,
        half_track: layout.front_half_track,
        wheel_l: wheel_meshes.front_wheel_l,
        wheel_r: wheel_meshes.front_wheel_r,
        tire: wheel_meshes.front_tire,
        rim_l: wheel_meshes.front_rim_l,
        rim_r: wheel_meshes.front_rim_r,
        lock_l: wheel_meshes.front_lock_l,
        lock_r: wheel_meshes.front_lock_r,
    };
    let rear_handles = AxleHandles {
        is_front: false,
        x: rear_x,
        half_track: layout.rear_half_track,
        wheel_l: wheel_meshes.rear_wheel_l,
        wheel_r: wheel_meshes.rear_wheel_r,
        tire: wheel_meshes.rear_tire,
        rim_l: wheel_meshes.rear_rim_l,
        rim_r: wheel_meshes.rear_rim_r,
        lock_l: wheel_meshes.rear_lock_l,
        lock_r: wheel_meshes.rear_lock_r,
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
    let brake_glow_quad = meshes.add(Plane3d::default().mesh().size(2.8, 2.3));

    root.spawn((
        BrakeGlowDecal,
        Mesh3d(brake_glow_quad),
        MeshMaterial3d(palette.brake_glow_decal.clone()),
        Transform::from_xyz(layout.brake_decal_x, 0.025, 0.0).with_scale(Vec3::ZERO),
        Visibility::Hidden,
        NotShadowCaster,
        NotShadowReceiver,
        NoFrustumCulling,
    ));

    if headlights_on && light_cfg.headlights_enabled && light_cfg.headlight_beam_decal_alpha > 0.0 {
        let headlight_beam_length = 24.0;
        let headlight_beam_quad =
            meshes.add(Plane3d::default().mesh().size(headlight_beam_length, 7.2));
        let beam_center_x = layout.headlight_origin_x + headlight_beam_length * 0.5 + 0.06;
        for side in [-1.0f32, 1.0f32] {
            root.spawn((
                HeadlightBeamDecal,
                Mesh3d(headlight_beam_quad.clone()),
                MeshMaterial3d(palette.headlight_beam_decal.clone()),
                Transform::from_xyz(beam_center_x, 0.025, side * layout.headlight_z)
                    .with_rotation(Quat::from_rotation_y(-side * 0.035)),
                Visibility::Inherited,
                NotShadowCaster,
                NotShadowReceiver,
                NoFrustumCulling,
            ));
        }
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
        Mesh3d(model_meshes.body_shell),
        MeshMaterial3d(palette.meshy_pbr.clone()),
        Transform::default(),
    ));
    spawn_opt_handle(body, model_meshes.underbody.as_ref(), &palette.carbon);
    spawn_opt_handle(body, model_meshes.arch_lips.as_ref(), &palette.carbon);
    spawn_opt_handle(body, model_meshes.greenhouse_glass.as_ref(), &palette.glass);
    spawn_opt_handle(
        body,
        model_meshes.roof_and_pillars.as_ref(),
        &palette.body_paint,
    );
    spawn_opt_handle(
        body,
        model_meshes.roof_stripe.as_ref(),
        &palette.white_paint,
    );
    spawn_opt_handle(body, model_meshes.window_trim.as_ref(), &palette.rear_panel);

    spawn_opt_handle(body, model_meshes.aero_carbon_kit.as_ref(), &palette.carbon);
    spawn_opt_handle(body, model_meshes.mirror_caps.as_ref(), &palette.carbon);
    spawn_opt_handle(body, model_meshes.exhaust_tips.as_ref(), &palette.exhaust);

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

    spawn_opt_handle(body, model_meshes.wing_carbon.as_ref(), &palette.meshy_pbr);
    spawn_opt_handle(
        body,
        model_meshes.wing_endplates.as_ref(),
        &palette.white_paint,
    );

    spawn_opt_handle(
        body,
        model_meshes.headlight_housings.as_ref(),
        &palette.rear_panel,
    );
    spawn_opt_handle(
        body,
        model_meshes.headlight_lenses.as_ref(),
        &palette.headlight,
    );
    spawn_opt_handle(
        body,
        model_meshes.rear_light_panel.as_ref(),
        &palette.rear_panel,
    );
    body.spawn((
        Mesh3d(model_meshes.brake_lights),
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
            range: 4.5,
            radius: 0.04,
            ..default()
        },
        Transform::from_xyz(layout.brake_light_x, 0.42, 0.0),
    ));
}

pub fn spawn_player_car_with_design(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    params: &CarParams,
    design: &CarDesign,
    loaded: &LoadedCarAssets<'_>,
) {
    spawn_player_car_with_atmosphere(
        commands, meshes, materials, images, params, design, loaded, true,
    );
}

pub fn spawn_player_car_with_atmosphere(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    params: &CarParams,
    design: &CarDesign,
    loaded: &LoadedCarAssets<'_>,
    headlights_on: bool,
) {
    let Ok(CarModelBundle {
        layout,
        body: body_meshes,
        wheels: wheel_meshes,
    }) = build_car_model(loaded.glb, design)
    else {
        error!("Failed to build car model for {:?}", design.model);
        return;
    };
    let palette = CarMaterialPalette::build(
        materials,
        images,
        design,
        headlights_on,
        loaded.albedo.clone(),
        loaded.mr.clone(),
    );
    let front_x = params.wheelbase * params.rear_weight_bias;
    let rear_x = -params.wheelbase * (1.0 - params.rear_weight_bias);
    let axles = (front_x, rear_x);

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
            spawn_wheel_assemblies(root, &palette, &layout, wheel_meshes, axles);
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
    use super::super::super::assets::{CarGlbAsset, CarModelAssets};
    use super::super::super::design::CarModelId;
    use super::*;

    fn setup_car_world() -> World {
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mut glbs = Assets::<CarGlbAsset>::default();
        let mut images = Assets::<Image>::default();
        let mut car_assets = CarModelAssets::default();
        car_assets
            .ensure_loaded_sync(CarModelId::ElenaGt3Cup, &mut meshes, &mut glbs, &mut images)
            .expect("sync car assets");
        world.insert_resource(meshes);
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(images);
        world.insert_resource(glbs);
        world.insert_resource(car_assets);
        world
    }

    #[test]
    fn headlight_spotlights_and_beam_decals_spawn_when_enabled() {
        let mut world = setup_car_world();

        let mut spawn_schedule = Schedule::default();
        spawn_schedule.add_systems(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut materials: ResMut<Assets<StandardMaterial>>,
             mut images: ResMut<Assets<Image>>,
             glbs: Res<Assets<CarGlbAsset>>,
             car_assets: Res<CarModelAssets>| {
                let loaded = car_assets
                    .try_get(CarModelId::ElenaGt3Cup, &glbs, &images)
                    .expect("loaded car assets");
                spawn_player_car(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &CarParams::default(),
                    &loaded,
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
        let mut world = setup_car_world();

        let mut spawn_schedule = Schedule::default();
        spawn_schedule.add_systems(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut materials: ResMut<Assets<StandardMaterial>>,
             mut images: ResMut<Assets<Image>>,
             glbs: Res<Assets<CarGlbAsset>>,
             car_assets: Res<CarModelAssets>| {
                let loaded = car_assets
                    .try_get(CarModelId::ElenaGt3Cup, &glbs, &images)
                    .expect("loaded car assets");
                spawn_player_car_with_atmosphere(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &CarParams::default(),
                    &CarDesign::embedded(),
                    &loaded,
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
            1
        );
    }
}
