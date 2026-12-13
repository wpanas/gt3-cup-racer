pub mod audio;
pub mod camera;
pub mod car_mesh;
pub mod hud;
pub mod persistence;
pub mod png;
pub mod skidmarks;
pub mod track_mesh;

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
pub fn configure_scene_resources(app: &mut App, session: GameSession) {
    let shadow_map_size = if cfg!(target_arch = "wasm32") {
        1024
    } else {
        2048
    };
    // WebGL2 renders to a linear canvas surface without hardware sRGB encoding, which naturally
    // produces the darker "Le Mans at night" look; scale native ambient/sunlight to match it.
    let (clear_color, ambient_brightness) = if cfg!(target_arch = "wasm32") {
        (Color::srgb(0.04, 0.06, 0.11), 620.0)
    } else {
        (Color::srgb(0.03, 0.04, 0.08), 105.0)
    };
    app.insert_resource(ClearColor(clear_color))
        .insert_resource(DirectionalLightShadowMap {
            size: shadow_map_size,
        })
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.92, 0.95, 1.0),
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
}

/// Registers world spawning and visual/HUD synchronization systems.
pub fn add_world_and_sync_systems(app: &mut App) {
    app.add_systems(Startup, (setup_world, skidmarks::setup_effects_pool))
        .add_systems(
            Update,
            (
                prepare_visual_sync_system,
                car_mesh::poll_car_design_hot_reload_system,
                sync_player_car_system,
                sync_ghost_car_system,
                tick_impact_feedback_system,
                sync_camera_system,
                sync_effects_system,
                sync_hud_system,
            )
                .chain(),
        );
}

#[allow(clippy::too_many_arguments)]
pub fn setup_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    session: Res<SimSessionResource>,
    preset: Res<camera::CameraPreset>,
    offscreen: Option<Res<OffscreenRenderTarget>>,
    car_design: Res<car_mesh::CarDesignHotReload>,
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
        (18_000.0, 4_500.0)
    } else {
        (3_000.0, 750.0)
    };

    // Primary directional light with crisp shadows around the circuit.
    commands.spawn((
        DirectionalLight {
            illuminance: primary_illuminance,
            color: Color::srgb(1.0, 0.97, 0.92),
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(120.0, 180.0, 80.0).looking_at(Vec3::ZERO, Vec3::Y),
        cascade_config,
    ));

    // Secondary cool sky fill light so metallic clearcoat paint gleams on shaded sides.
    commands.spawn((
        DirectionalLight {
            illuminance: secondary_illuminance,
            color: Color::srgb(0.75, 0.86, 1.0),
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(-100.0, 90.0, -120.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    track_mesh::spawn_track_scene(&mut commands, &mut meshes, &mut materials, &session.0.track);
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
        &session.0.params,
        &car_design.design,
    );
    camera::spawn_generally_camera(
        &mut commands,
        &session.0.car,
        &session.0.track,
        *preset,
        offscreen.map(|t| t.0.clone()),
    );
    hud::spawn_hud(&mut commands);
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
                    z: prev.z + dz * alpha,
                    heading: sim::car::wrap_angle(prev.heading + dh * alpha),
                    pitch: prev.pitch + (curr.pitch - prev.pitch) * alpha,
                    roll: prev.roll + (curr.roll - prev.roll) * alpha,
                    steer: prev.steer + (curr.steer - prev.steer) * alpha,
                    braking: curr.braking,
                })
            }
        }
        (_, curr) => curr,
    };
    car_mesh::sync_ghost_car(pose, queries);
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
    camera::update_generally_camera(time, car, &session.0.track, *preset, &shake, cam_query);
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

pub fn sync_effects_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    mut pool: ResMut<skidmarks::EffectsPool>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut smoke_query: Query<(
        &mut Transform,
        &mut Visibility,
        &mut skidmarks::SmokePuff,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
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
    );
}

#[allow(clippy::type_complexity)]
pub fn sync_hud_system(
    session: Res<SimSessionResource>,
    preset: Res<camera::CameraPreset>,
    muted: Res<audio::AudioMuted>,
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
    bars: ParamSet<(
        Query<(&mut Node, &mut BackgroundColor), With<hud::RpmBarFill>>,
        Query<(&mut Node, &mut BackgroundColor), With<hud::SlipBarFill>>,
    )>,
    visibilities: ParamSet<(
        Query<&mut Visibility, With<hud::NewBestBanner>>,
        Query<&mut Visibility, With<hud::StartPromptOverlay>>,
        Query<&mut Visibility, With<hud::LapInvalidBanner>>,
    )>,
) {
    hud::update_hud(&session.0, *preset, muted.0, &mut cache, texts, bars, visibilities);
}
