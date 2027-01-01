//! `Bevy` rendering, audio, HUD, camera, and persistence shell for GT3 Cup Racer.

pub mod atmosphere;
pub mod audio;
pub mod camera;
pub mod car_mesh;
pub mod coastal_sea;
#[cfg(feature = "dev-tools")]
pub mod dev_presets;
pub mod effects;
pub mod grandstands;
#[cfg(not(target_arch = "wasm32"))]
pub mod headless;
pub mod hud;
pub mod loading;
pub mod pause;
pub mod perf;
pub mod persistence;
pub mod png;
pub mod props;
pub mod textures;
pub mod track_mesh;
pub mod volumetric_beam;
pub mod wet_asphalt;

use bevy::{
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap},
    prelude::*,
};
use sim::GameSession;

#[derive(Resource)]
pub struct SimSessionResource(pub GameSession);

/// Marker for every top-level entity belonging to the active track/world scene
/// that should be despawned and rebuilt when switching circuits.
#[derive(Component)]
pub struct TrackSceneEntity;

/// Enables reading/writing track selection and best-ghost persistence files.
/// Enabled only by the interactive `game` binary; headless tools leave it `false`.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct TrackPersistenceEnabled(pub bool);

/// Pending circuit switch requested by the pause menu, consumed by `LoadingPlugin`.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct PendingTrackSwitch(pub Option<sim::TrackId>);

/// Pending car model switch requested by the pause menu, consumed by `LoadingPlugin`.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct PendingCarSwitch(pub Option<car_mesh::CarModelId>);

/// Pending session restart requested by the pause menu, consumed by the game loop.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct PendingRestart(pub bool);

#[derive(Resource, Clone)]
pub struct OffscreenRenderTarget(pub Handle<Image>);

#[derive(Resource)]
pub struct AutoChaseCamera(pub bool);

#[derive(Resource, Default)]
pub struct VisualSyncState {
    pub prev_car: Option<sim::CarState>,
    pub prev_ghost: Option<sim::GhostSample>,
    pub display_car: Option<sim::CarState>,
}

/// Inserts shared lighting, clear color, fixed timestep, and session resources.
pub fn configure_scene_resources(
    app: &mut App,
    #[cfg_attr(
        not(feature = "dev-tools"),
        expect(unused_mut, reason = "mutated only when dev-tools is enabled")
    )]
    mut session: GameSession,
) {
    #[cfg(feature = "dev-tools")]
    let dev_presets = {
        let presets = dev_presets::DevHandlingPresets::load_default();
        session.params = presets.active().params.clone();
        presets
    };
    let active_atmosphere = atmosphere::ActiveAtmosphere(
        sim::TrackId::parse_including_test(&session.track.id)
            .unwrap_or_default()
            .default_atmosphere(),
    );
    let profile = active_atmosphere.profile();
    let shadow_map_size = if cfg!(target_arch = "wasm32") {
        1024
    } else {
        2048
    };
    app.insert_resource(ClearColor(profile.clear_color()))
        .insert_resource(active_atmosphere)
        .insert_resource(DirectionalLightShadowMap {
            size: shadow_map_size,
        })
        .insert_resource(GlobalAmbientLight {
            color: profile.ambient_color,
            brightness: profile.ambient_brightness(),
            ..default()
        })
        .insert_resource(SimSessionResource(session))
        .insert_resource(TrackPersistenceEnabled::default())
        .insert_resource(PendingTrackSwitch::default())
        .insert_resource(PendingCarSwitch::default())
        .insert_resource(PendingRestart::default())
        .insert_resource(camera::CameraPreset::default())
        .insert_resource(AutoChaseCamera(true))
        .insert_resource(camera::ImpactShake::default())
        .insert_resource(audio::AudioMuted::default())
        .insert_resource(VisualSyncState::default())
        .insert_resource(car_mesh::CarDesignHotReload::default_watch())
        .insert_resource(Time::<Fixed>::from_hz(120.0));
    #[cfg(feature = "dev-tools")]
    app.insert_resource(dev_presets);
}

/// Registers world spawning and visual/HUD synchronization systems.
pub fn add_world_and_sync_systems(app: &mut App) {
    app.add_plugins((
        car_mesh::CarAssetPlugin,
        wet_asphalt::WetAsphaltPlugin,
        volumetric_beam::VolumetricBeamPlugin,
        coastal_sea::CoastalSeaPlugin,
        effects::EffectsPlugin,
    ))
    .add_systems(Startup, (setup_world, effects::setup_effects_pool));
    add_sync_systems(app, false);
}

/// Registers staged world loading and gameplay-gated visual/HUD synchronization systems.
pub fn add_staged_world_and_sync_systems(app: &mut App) {
    app.add_plugins((
        car_mesh::CarAssetPlugin,
        wet_asphalt::WetAsphaltPlugin,
        volumetric_beam::VolumetricBeamPlugin,
        coastal_sea::CoastalSeaPlugin,
        effects::EffectsPlugin,
    ))
    .init_state::<loading::AppState>()
    .add_plugins((loading::LoadingPlugin, pause::PausePlugin));
    add_sync_systems(app, true);
}

fn add_sync_systems(app: &mut App, gate_on_playing: bool) {
    #[cfg(feature = "dev-tools")]
    let systems = (
        prepare_visual_sync_system,
        car_mesh::poll_car_design_hot_reload_system,
        dev_presets::poll_dev_presets_hot_reload_system,
        sync_player_car_system,
        sync_ghost_car_system,
        props::sync_track_props_system,
        (sync_wet_asphalt_system, sync_coastal_sea_system),
        tick_impact_feedback_system,
        sync_camera_system,
        atmosphere::sky::sync_sky_dome_system,
        (
            effects::sync_skidmarks_system,
            effects::sync_terrain_tracks_system,
            effects::sync_particles_system,
            effects::sync_sparks_system,
            effects::sync_rain_system,
        ),
        (
            hud::sync_timing_hud_system,
            hud::sync_telemetry_hud_system,
            hud::sync_elevation_hud_system,
            hud::sync_minimap_hud_system,
        )
            .in_set(hud::HudSystems),
        dev_presets::sync_dev_preset_hud_system,
    )
        .chain();
    #[cfg(not(feature = "dev-tools"))]
    let systems = (
        prepare_visual_sync_system,
        grandstands::sync_grandstands_system,
        car_mesh::poll_car_design_hot_reload_system,
        sync_player_car_system,
        sync_ghost_car_system,
        props::sync_track_props_system,
        (sync_wet_asphalt_system, sync_coastal_sea_system),
        tick_impact_feedback_system,
        sync_camera_system,
        atmosphere::sky::sync_sky_dome_system,
        (
            effects::sync_skidmarks_system,
            effects::sync_terrain_tracks_system,
            effects::sync_particles_system,
            effects::sync_sparks_system,
            effects::sync_rain_system,
        ),
        (
            hud::sync_timing_hud_system,
            hud::sync_telemetry_hud_system,
            hud::sync_elevation_hud_system,
            hud::sync_minimap_hud_system,
        )
            .in_set(hud::HudSystems),
    )
        .chain();
    if gate_on_playing {
        app.add_systems(
            Update,
            (
                systems
                    .run_if(in_state(loading::AppState::Playing))
                    .run_if(in_state(pause::PauseState::Running)),
                hud::sync_overlays_hud_system
                    .in_set(hud::HudSystems)
                    .run_if(in_state(loading::AppState::Playing)),
            ),
        )
        .add_systems(
            PostUpdate,
            (
                car_mesh::sync_spawned_player_pose_system,
                car_mesh::sync_spawned_ghost_pose_system,
            )
                .before(TransformSystems::Propagate)
                .run_if(in_state(loading::AppState::Playing)),
        );
    } else {
        app.add_systems(
            Update,
            (
                systems,
                hud::sync_overlays_hud_system.in_set(hud::HudSystems),
            ),
        );
    }
}

pub fn setup_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    (mut wet_materials, mut volumetric_materials, mut sea_materials): (
        ResMut<Assets<wet_asphalt::WetAsphaltMaterial>>,
        ResMut<Assets<volumetric_beam::VolumetricBeamMaterial>>,
        ResMut<Assets<coastal_sea::CoastalSeaMaterial>>,
    ),
    mut images: ResMut<Assets<Image>>,
    car_glbs: ResMut<Assets<car_mesh::CarGlbAsset>>,
    car_assets: ResMut<car_mesh::CarModelAssets>,
    session: Res<SimSessionResource>,
    preset: Res<camera::CameraPreset>,
    active_atmosphere: Res<atmosphere::ActiveAtmosphere>,
    offscreen: Option<Res<OffscreenRenderTarget>>,
    car_design: Res<car_mesh::CarDesignHotReload>,
    #[cfg(feature = "dev-tools")] dev_presets: Res<dev_presets::DevHandlingPresets>,
) {
    let profile = active_atmosphere.profile();
    spawn_lighting_and_camera(
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut images,
        &session.0,
        *preset,
        &profile,
        offscreen.map(|t| t.0.clone()),
    );
    track_mesh::spawn_track_scene(
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut wet_materials,
        &mut volumetric_materials,
        &mut sea_materials,
        &mut images,
        &session.0.track,
        &profile,
    );
    props::spawn_track_props(&mut commands, &mut meshes, &mut materials, &session.0.props);
    #[cfg(not(target_arch = "wasm32"))]
    let (mut car_glbs, mut car_assets) = (car_glbs, car_assets);
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(err) = car_assets.ensure_loaded_sync(
        car_design.design.model,
        &mut meshes,
        &mut car_glbs,
        &mut images,
    ) {
        error!("[setup_world] Failed to load car assets: {err}");
    }
    if let Some(loaded) = car_assets.try_get(car_design.design.model, &car_glbs, &images) {
        car_mesh::spawn_player_car_with_atmosphere(
            &mut commands,
            &mut meshes,
            &mut materials,
            &mut images,
            &session.0.params,
            &car_design.design,
            &loaded,
            profile.car_headlights_enabled,
        );
        car_mesh::spawn_ghost_car_with_design(
            &mut commands,
            &mut meshes,
            &mut materials,
            &mut images,
            &session.0.params,
            &car_design.design,
            &loaded,
        );
    } else {
        error!(
            "[setup_world] Car assets not ready for {:?}",
            car_design.design.model
        );
    }
    hud::spawn_hud(&mut commands, &session.0.track, &mut images);
    #[cfg(feature = "dev-tools")]
    dev_presets::spawn_dev_preset_hud(&mut commands, &dev_presets);
}

/// Spawns the primary and fill directional lights, sky dome, and main 3D camera.
pub fn spawn_lighting_and_camera(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    session: &GameSession,
    preset: camera::CameraPreset,
    profile: &atmosphere::AtmosphereProfile,
    offscreen: Option<Handle<Image>>,
) {
    #[cfg(target_arch = "wasm32")]
    let cascade_config = CascadeShadowConfigBuilder {
        num_cascades: 1,
        minimum_distance: 20.0,
        first_cascade_far_bound: 260.0,
        maximum_distance: 260.0,
        ..default()
    }
    .build();

    #[cfg(not(target_arch = "wasm32"))]
    let cascade_config = CascadeShadowConfigBuilder {
        num_cascades: 4,
        first_cascade_far_bound: 150.0,
        maximum_distance: 650.0,
        ..default()
    }
    .build();

    commands.spawn((
        TrackSceneEntity,
        DirectionalLight {
            illuminance: profile.key_illuminance(),
            color: profile.key_light_color,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_translation(profile.key_light_dir * 160.0).looking_at(Vec3::ZERO, Vec3::Y),
        cascade_config,
    ));

    commands.spawn((
        TrackSceneEntity,
        DirectionalLight {
            illuminance: profile.fill_illuminance(),
            color: profile.fill_light_color,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_translation(profile.fill_light_dir * 160.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    atmosphere::sky::spawn_sky_dome(commands, meshes, materials, images, profile);

    let initial_cam_car = camera::framing_car_for_session(session, &session.car);
    camera::spawn_generally_camera(
        commands,
        images,
        &initial_cam_car,
        &session.track,
        preset,
        profile,
        offscreen,
    );
}

pub fn prepare_visual_sync_system(
    fixed_time: Res<Time<Fixed>>,
    session: Res<SimSessionResource>,
    mut visual: ResMut<VisualSyncState>,
) {
    let curr = &session.0.car;
    let alpha = fixed_time.overstep_fraction().clamp(0.0, 1.0);
    let interpolated = if let Some(ref prev) = visual.prev_car {
        let mut car = curr.clone();
        car.pos = prev.pos.lerp(curr.pos, alpha);
        let dh = sim::car::wrap_angle(curr.heading - prev.heading);
        car.heading = sim::car::wrap_angle(prev.heading + dh * alpha);
        car.vel = prev.vel.lerp(curr.vel, alpha);
        car.pitch = prev.pitch + (curr.pitch - prev.pitch) * alpha;
        car.roll = prev.roll + (curr.roll - prev.roll) * alpha;
        car.steer_angle = prev.steer_angle + (curr.steer_angle - prev.steer_angle) * alpha;
        car.speed_kmh = prev.speed_kmh + (curr.speed_kmh - prev.speed_kmh) * alpha;
        car.elevation = prev.elevation + (curr.elevation - prev.elevation) * alpha;
        car.road_pitch = prev.road_pitch + (curr.road_pitch - prev.road_pitch) * alpha;
        car.road_roll = prev.road_roll + (curr.road_roll - prev.road_roll) * alpha;
        car
    } else {
        curr.clone()
    };
    visual.display_car = Some(interpolated);
}

pub fn sync_player_car_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    queries: ParamSet<(
        Query<(&mut Transform, &mut car_mesh::BrakeLightMaterial), With<car_mesh::PlayerCarRoot>>,
        Query<&mut Transform, With<car_mesh::CarBodyTilt>>,
        Query<(&mut Transform, &car_mesh::FrontWheelPivot)>,
        Query<(&mut Transform, &mut car_mesh::WheelSpin)>,
        Query<&mut PointLight, With<car_mesh::BrakeGlowLight>>,
        Query<(&mut Transform, &mut Visibility), With<car_mesh::BrakeGlowDecal>>,
        Query<&mut Transform, With<car_mesh::ExhaustFlame>>,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    car_mesh::sync_player_car(car, time.delta_secs(), queries, &mut materials);
}

pub fn sync_ghost_car_system(
    fixed_time: Res<Time<Fixed>>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    mut ghost_trail: ResMut<effects::GhostTrailPool>,
    mut meshes: ResMut<Assets<Mesh>>,
    queries: ParamSet<(
        Query<(&mut Transform, &mut Visibility), With<car_mesh::GhostCarRoot>>,
        Query<&mut Transform, With<car_mesh::GhostCarTilt>>,
    )>,
) {
    let curr_ghost = session.0.ghost_pose();
    let pose = match (visual.prev_ghost, curr_ghost) {
        (Some(prev), Some(curr)) => {
            let dx = curr.x - prev.x;
            let dz = curr.z - prev.z;
            if dx * dx + dz * dz > 400.0 {
                Some(curr)
            } else {
                let alpha = fixed_time.overstep_fraction().clamp(0.0, 1.0);
                let dh = sim::car::wrap_angle(curr.heading - prev.heading);
                Some(sim::GhostSample {
                    t: prev.t + (curr.t - prev.t) * alpha,
                    s: prev.s + (curr.s - prev.s) * alpha,
                    x: prev.x + dx * alpha,
                    y: prev.y + (curr.y - prev.y) * alpha,
                    z: prev.z + dz * alpha,
                    heading: sim::car::wrap_angle(prev.heading + dh * alpha),
                    pitch: prev.pitch + (curr.pitch - prev.pitch) * alpha,
                    roll: prev.roll + (curr.roll - prev.roll) * alpha,
                    road_pitch: prev.road_pitch + (curr.road_pitch - prev.road_pitch) * alpha,
                    road_roll: prev.road_roll + (curr.road_roll - prev.road_roll) * alpha,
                    steer: prev.steer + (curr.steer - prev.steer) * alpha,
                    braking: curr.braking,
                })
            }
        }
        (_, curr) => curr,
    };
    car_mesh::sync_ghost_car(pose, queries);
    effects::update_ghost_trail(pose, &session.0.track, &mut ghost_trail, &mut meshes);
}

pub fn sync_wet_asphalt_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    handle: Option<Res<wet_asphalt::WetAsphaltMaterialHandle>>,
    mut wet_materials: ResMut<Assets<wet_asphalt::WetAsphaltMaterial>>,
) {
    let Some(handle) = handle else {
        return;
    };
    let Some(mut mat) = wet_materials.get_mut(&handle.0) else {
        return;
    };
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    mat.extension
        .update(car, session.0.ghost_pose(), time.elapsed_secs());
}

/// Updates Zandvoort's animated coastal sea shader time uniform each frame.
pub fn sync_coastal_sea_system(
    time: Res<Time>,
    handle: Option<Res<coastal_sea::CoastalSeaMaterialHandle>>,
    mut sea_materials: ResMut<Assets<coastal_sea::CoastalSeaMaterial>>,
) {
    let Some(handle) = handle else {
        return;
    };
    let Some(mut mat) = sea_materials.get_mut(&handle.0) else {
        return;
    };
    mat.extension.update(time.elapsed_secs());
}

pub fn sync_camera_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    preset: Res<camera::CameraPreset>,
    auto_cam: Res<AutoChaseCamera>,
    shake: Res<camera::ImpactShake>,
    cam_query: Query<(
        &mut Transform,
        &mut Projection,
        &Camera,
        &mut camera::ChaseCamera,
        Option<&mut DistanceFog>,
    )>,
) {
    if !auto_cam.0 {
        return;
    }
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    let cam_car = camera::framing_car_for_session(&session.0, car);
    camera::update_generally_camera(time, &cam_car, &session.0.track, *preset, &shake, cam_query);
}

/// Feeds the latest simulation step's barrier impact (if any) into the impact shake.
/// Call from the fixed-step simulation system right after `GameSession::step`.
pub fn register_wall_impact(shake: &mut camera::ImpactShake, session: &GameSession) {
    let impact = session.car.wall_impact;
    if impact <= camera::MIN_IMPACT_SPEED {
        return;
    }
    let proj = session.track.project_point(session.car.pos);
    let wall_dir = proj.normal * proj.lateral.signum();
    shake.register_impact(impact, wall_dir);
}

/// Feeds the latest simulation step's trackside prop impacts into the subtle camera jolt.
pub fn register_prop_impacts(shake: &mut camera::ImpactShake, session: &GameSession) {
    for ev in &session.props.last_impacts {
        shake.register_prop_impact(ev.speed, ev.dir, ev.broke);
    }
}

/// Queues barrier impact sparks for the latest simulation step when a collision occurs.
pub fn register_wall_sparks(sparks: &mut effects::SparkPool, session: &GameSession) {
    let impact = session.car.wall_impact;
    if impact <= camera::MIN_IMPACT_SPEED {
        return;
    }
    let proj = session.track.project_point(session.car.pos);
    let wall_dir = proj.normal * proj.lateral.signum();
    sparks.queue_impact_sparks(session.car.pos, session.car.vel, wall_dir, impact);
}

/// Advances camera shake / kick / flash and updates the red impact vignette.
pub fn tick_impact_feedback_system(
    time: Res<Time>,
    mut shake: ResMut<camera::ImpactShake>,
    mut vignette: Query<(&mut BackgroundGradient, &mut Visibility), With<hud::ImpactVignette>>,
) {
    if shake.is_active() || shake.flash > 0.0 {
        shake.tick(time.delta_secs());
    }
    hud::update_impact_vignette(shake.flash, &mut vignette);
}
