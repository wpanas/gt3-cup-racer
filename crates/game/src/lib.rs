pub mod audio;
pub mod camera;
pub mod car_mesh;
#[cfg(feature = "dev-tools")]
pub mod dev_presets;
pub mod grandstands;
pub mod hud;
pub mod loading;
pub mod persistence;
pub mod png;
pub mod props;
pub mod skidmarks;
pub mod textures;
pub mod track_mesh;
pub mod wet_asphalt;

use bevy::{
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap},
    prelude::*,
};
use sim::GameSession;

#[derive(Resource)]
pub struct SimSessionResource(pub GameSession);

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
    #[cfg_attr(not(feature = "dev-tools"), allow(unused_mut))] mut session: GameSession,
) {
    #[cfg(feature = "dev-tools")]
    let dev_presets = {
        let presets = dev_presets::DevHandlingPresets::load_default();
        session.params = presets.active().params.clone();
        presets
    };
    let shadow_map_size = if cfg!(target_arch = "wasm32") {
        1024
    } else {
        2048
    };
    // WebGL2 renders to a linear canvas surface without hardware sRGB encoding, which naturally
    // produces the darker "Le Mans at night" look; scale native ambient/sunlight to match it.
    let (clear_color, ambient_brightness) = if cfg!(target_arch = "wasm32") {
        (Color::srgb(0.020, 0.032, 0.075), 340.0)
    } else {
        (Color::srgb(0.018, 0.028, 0.068), 65.0)
    };
    app.insert_resource(ClearColor(clear_color))
        .insert_resource(DirectionalLightShadowMap {
            size: shadow_map_size,
        })
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.55, 0.68, 0.96),
            brightness: ambient_brightness,
            ..default()
        })
        .insert_resource(SimSessionResource(session))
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
    app.add_plugins(wet_asphalt::WetAsphaltPlugin)
        .add_systems(Startup, (setup_world, skidmarks::setup_effects_pool));
    add_sync_systems(app, false);
}

/// Registers staged world loading and gameplay-gated visual/HUD synchronization systems.
pub fn add_staged_world_and_sync_systems(app: &mut App) {
    app.add_plugins(wet_asphalt::WetAsphaltPlugin)
        .init_state::<loading::AppState>()
        .add_plugins(loading::LoadingPlugin);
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
        sync_wet_asphalt_system,
        tick_impact_feedback_system,
        sync_camera_system,
        sync_effects_system,
        sync_hud_system,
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
        sync_wet_asphalt_system,
        tick_impact_feedback_system,
        sync_camera_system,
        sync_effects_system,
        sync_hud_system,
    )
        .chain();
    if gate_on_playing {
        app.add_systems(Update, systems.run_if(in_state(loading::AppState::Playing)));
    } else {
        app.add_systems(Update, systems);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn setup_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut wet_materials: ResMut<Assets<wet_asphalt::WetAsphaltMaterial>>,
    mut images: ResMut<Assets<Image>>,
    session: Res<SimSessionResource>,
    preset: Res<camera::CameraPreset>,
    offscreen: Option<Res<OffscreenRenderTarget>>,
    car_design: Res<car_mesh::CarDesignHotReload>,
    #[cfg(feature = "dev-tools")] dev_presets: Res<dev_presets::DevHandlingPresets>,
) {
    spawn_lighting_and_camera(
        &mut commands,
        &mut images,
        &session.0,
        *preset,
        offscreen.map(|t| t.0.clone()),
    );
    track_mesh::spawn_track_scene(
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut wet_materials,
        &mut images,
        &session.0.track,
    );
    props::spawn_track_props(
        &mut commands,
        &mut meshes,
        &mut materials,
        &session.0.props,
    );
    car_mesh::spawn_player_car_with_design(
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut images,
        &session.0.params,
        &car_design.design,
    );
    car_mesh::spawn_ghost_car_with_design(
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut images,
        &session.0.params,
        &car_design.design,
    );
    hud::spawn_hud(&mut commands, &session.0.track, &mut images);
    #[cfg(feature = "dev-tools")]
    dev_presets::spawn_dev_preset_hud(&mut commands, &dev_presets);
}

/// Spawns the primary and fill directional lights plus the main 3D camera.
pub fn spawn_lighting_and_camera(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    session: &GameSession,
    preset: camera::CameraPreset,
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

    let (primary_illuminance, secondary_illuminance) = if cfg!(target_arch = "wasm32") {
        (9_500.0, 2_800.0)
    } else {
        (1_750.0, 520.0)
    };

    // Cool moonlight key directional light casting crisp long twilight shadows across the circuit.
    commands.spawn((
        DirectionalLight {
            illuminance: primary_illuminance,
            color: Color::srgb(0.76, 0.86, 1.0),
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(110.0, 125.0, 95.0).looking_at(Vec3::ZERO, Vec3::Y),
        cascade_config,
    ));

    // Secondary twilight-horizon warm/violet rim fill so metallic clearcoat paint & wet puddles gleam.
    commands.spawn((
        DirectionalLight {
            illuminance: secondary_illuminance,
            color: Color::srgb(0.96, 0.72, 0.84),
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(-120.0, 65.0, -135.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    let initial_cam_car = camera::framing_car_for_session(session, &session.car);
    camera::spawn_generally_camera(
        commands,
        images,
        &initial_cam_car,
        &session.track,
        preset,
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

#[allow(clippy::type_complexity)]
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
        Query<&mut Transform, With<car_mesh::BrakeGlowDecal>>,
        Query<&mut Transform, With<car_mesh::ExhaustFlame>>,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    car_mesh::sync_player_car(car, time.delta_secs(), queries, &mut materials);
}

#[allow(clippy::type_complexity)]
pub fn sync_ghost_car_system(
    fixed_time: Res<Time<Fixed>>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    mut pool: ResMut<skidmarks::EffectsPool>,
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
    skidmarks::update_ghost_trail(pose, &session.0.track, &mut pool, &mut meshes);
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

pub fn sync_camera_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    preset: Res<camera::CameraPreset>,
    auto_cam: Res<AutoChaseCamera>,
    shake: Res<camera::ImpactShake>,
    cam_query: Query<(&mut Transform, &mut Projection, &Camera, &mut camera::ChaseCamera)>,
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
pub fn register_wall_sparks(pool: &mut skidmarks::EffectsPool, session: &GameSession) {
    let impact = session.car.wall_impact;
    if impact <= camera::MIN_IMPACT_SPEED {
        return;
    }
    let proj = session.track.project_point(session.car.pos);
    let wall_dir = proj.normal * proj.lateral.signum();
    pool.queue_impact_sparks(session.car.pos, session.car.vel, wall_dir, impact);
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

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_effects_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    mut pool: ResMut<skidmarks::EffectsPool>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut smoke_query: Query<
        (
            &mut Transform,
            &mut Visibility,
            &mut skidmarks::SmokePuff,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<skidmarks::ImpactSpark>,
    >,
    mut spark_query: Query<
        (&mut Transform, &mut Visibility, &mut skidmarks::ImpactSpark),
        Without<skidmarks::SmokePuff>,
    >,
) {
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    skidmarks::update_effects(
        time.delta_secs().min(0.05),
        car,
        &session.0.params,
        &session.0.track,
        &mut pool,
        &mut meshes,
        &mut smoke_query,
        &mut spark_query,
    );
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn sync_hud_system(
    session: Res<SimSessionResource>,
    preset: Res<camera::CameraPreset>,
    muted: Res<audio::AudioMuted>,
    minimap_proj: Option<Res<hud::MinimapProjection>>,
    mut cache: Local<hud::HudCache>,
    texts: ParamSet<(
        Query<(&mut Text, &mut TextColor), With<hud::LapTimeText>>,
        Query<&mut Text, With<hud::BestTimeText>>,
        Query<(&mut Text, &mut TextColor), With<hud::LastTimeText>>,
        Query<(&mut Text, &mut TextColor), With<hud::DeltaText>>,
        Query<&mut Text, With<hud::GearText>>,
        Query<&mut Text, With<hud::SpeedText>>,
        Query<&mut Text, With<hud::CameraPresetText>>,
        Query<&mut Text, With<hud::MuteHintText>>,
    )>,
    leds_and_bars: ParamSet<(
        Query<(&hud::RpmLedSegment, &mut BackgroundColor)>,
        Query<(&mut Node, &mut BackgroundColor), With<hud::SlipBarFill>>,
        Query<&mut Node, With<hud::MinimapPlayerDot>>,
        Query<(&mut Node, &mut Visibility), With<hud::MinimapGhostDot>>,
        Query<&mut Node, With<hud::ThrottleBarFill>>,
        Query<&mut Node, With<hud::BrakeBarFill>>,
    )>,
    visibilities: ParamSet<(
        Query<&mut Visibility, (With<hud::NewBestBanner>, Without<hud::MinimapGhostDot>)>,
        Query<&mut Visibility, (With<hud::StartPromptOverlay>, Without<hud::MinimapGhostDot>)>,
        Query<&mut Visibility, (With<hud::LapInvalidBanner>, Without<hud::MinimapGhostDot>)>,
        Query<&mut Visibility, (With<hud::FlyingStartBanner>, Without<hud::MinimapGhostDot>)>,
    )>,
) {
    hud::update_hud(
        &session.0,
        *preset,
        muted.0,
        minimap_proj.as_deref(),
        &mut cache,
        texts,
        leds_and_bars,
        visibilities,
    );
}
