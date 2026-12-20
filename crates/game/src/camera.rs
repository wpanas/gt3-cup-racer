use bevy::{
    core_pipeline::tonemapping::Tonemapping,
    light::EnvironmentMapLight,
    pbr::{DistanceFog, FogFalloff},
    post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter},
    prelude::*,
};
use sim::{CarState, Track};

use crate::textures;

#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraPreset {
    Wide,
    #[default]
    Overview,
    Close,
}

impl CameraPreset {
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Wide => Self::Overview,
            Self::Overview => Self::Close,
            Self::Close => Self::Wide,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Wide => "Wide",
            Self::Overview => "Overview",
            Self::Close => "Close",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "wide" => Ok(Self::Wide),
            "overview" => Ok(Self::Overview),
            "close" => Ok(Self::Close),
            other => Err(format!(
                "Unknown camera preset '{other}'. Expected one of: wide, overview, close"
            )),
        }
    }

    pub fn base_offset(self) -> Vec3 {
        match self {
            Self::Wide => Vec3::new(0.0, 82.0, 46.0),
            Self::Overview => Vec3::new(0.0, 134.0, 62.0),
            Self::Close => Vec3::new(0.0, 48.0, 34.0),
        }
    }

    pub fn fov_radians(self) -> f32 {
        match self {
            Self::Wide => 36.0_f32.to_radians(),
            Self::Overview => 38.0_f32.to_radians(),
            Self::Close => 34.0_f32.to_radians(),
        }
    }

    pub fn speed_zoom_boost(self) -> f32 {
        match self {
            Self::Wide => 0.36,
            Self::Overview => 0.24,
            Self::Close => 0.28,
        }
    }

    pub fn lookahead_seconds(self) -> f32 {
        match self {
            Self::Wide => 0.58,
            Self::Overview => 0.65,
            Self::Close => 0.36,
        }
    }

    pub fn max_lookahead(self) -> f32 {
        match self {
            Self::Wide => 28.0,
            Self::Overview => 36.0,
            Self::Close => 16.0,
        }
    }
}

#[derive(Component)]
pub struct ChaseCamera {
    pub look_target: Vec3,
    pub current_offset: Vec3,
    /// World-space impact shake translation applied on the previous frame. It is removed
    /// before smoothing so shake never feeds back into the chase-camera lerp.
    pub applied_shake: Vec3,
}

/// Impacts below this barrier normal speed (m/s) are ignored (matches the audio thud).
pub const MIN_IMPACT_SPEED: f32 = 1.0;

/// Trauma-based camera shake + directional kick + screen flash for barrier hits.
///
/// `trauma` decays linearly; visible shake scales with `trauma²` so small scrapes give a
/// subtle rumble while hard hits feel violent. A damped spring adds a one-off jolt of the
/// camera toward the wall, as if the camera overshoots when the car stops dead.
#[derive(Resource, Debug, Clone, Default)]
pub struct ImpactShake {
    pub trauma: f32,
    pub flash: f32,
    kick_pos: Vec2,
    kick_vel: Vec2,
    time: f32,
}

impl ImpactShake {
    const TRAUMA_DECAY_PER_SEC: f32 = 1.45;
    const FLASH_DECAY_SECS: f32 = 0.16;
    const KICK_STIFFNESS: f32 = 355.0; // ~3 Hz spring
    const KICK_DAMPING: f32 = 12.0;

    /// Normalized hit strength `0..=1` for a barrier normal impact speed.
    pub fn strength_for_speed(speed_mps: f32) -> f32 {
        ((speed_mps - MIN_IMPACT_SPEED) / 14.0).clamp(0.0, 1.0)
    }

    /// Registers a barrier impact. `wall_dir` points from the car toward the wall (XZ plane
    /// as sim `Vec2`).
    pub fn register_impact(&mut self, speed_mps: f32, wall_dir: Vec2) {
        if speed_mps <= MIN_IMPACT_SPEED {
            return;
        }
        let s = Self::strength_for_speed(speed_mps);
        self.trauma = self.trauma.max(0.22 + 0.78 * s.powf(0.6));
        self.flash = self.flash.max(s.powf(0.7));

        let dir = wall_dir.normalize_or_zero();
        let impulse = 8.0 + 48.0 * s;
        // Don't keep pumping the spring while scraping along the barrier.
        if self.kick_vel.dot(dir) < impulse * 0.5 {
            self.kick_vel += dir * impulse;
        }
    }

    /// Registers a subtle tactile jolt when knocking or shattering a trackside prop.
    pub fn register_prop_impact(&mut self, speed_mps: f32, dir: Vec2, broke: bool) {
        if speed_mps <= 1.0 {
            return;
        }
        let s = ((speed_mps - 1.0) / 30.0).clamp(0.15, 1.0);
        let boost = if broke { 1.35 } else { 0.85 };
        let target_trauma = (0.08 + 0.12 * s * boost).clamp(0.08, 0.22);
        self.trauma = self.trauma.max(target_trauma);

        let n_dir = dir.normalize_or_zero();
        let impulse = (2.0 + 4.5 * s) * boost;
        if self.kick_vel.dot(n_dir) < impulse * 0.6 {
            self.kick_vel += n_dir * impulse;
        }
    }

    pub fn tick(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        self.time += dt;
        self.trauma = (self.trauma - Self::TRAUMA_DECAY_PER_SEC * dt).max(0.0);
        self.flash *= (-dt / Self::FLASH_DECAY_SECS).exp();
        if self.flash < 0.002 {
            self.flash = 0.0;
        }
        let accel = -self.kick_pos * Self::KICK_STIFFNESS - self.kick_vel * Self::KICK_DAMPING;
        self.kick_vel += accel * dt;
        self.kick_pos += self.kick_vel * dt;
        if self.kick_pos.length_squared() < 1e-6 && self.kick_vel.length_squared() < 1e-4 {
            self.kick_pos = Vec2::ZERO;
            self.kick_vel = Vec2::ZERO;
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Current shake intensity `0..=1` (`trauma²`).
    pub fn intensity(&self) -> f32 {
        self.trauma * self.trauma
    }

    pub fn is_active(&self) -> bool {
        self.trauma > 0.0 || self.kick_pos != Vec2::ZERO || self.kick_vel != Vec2::ZERO
    }

    /// Deterministic smooth pseudo-noise in `[-1, 1]` for a given channel.
    fn noise(&self, channel: f32) -> f32 {
        let t = self.time;
        0.6 * (t * 87.0 + channel * 12.9898).sin() + 0.4 * (t * 143.0 + channel * 78.233).sin()
    }

    /// Returns `(world translation offset, local rotation)` to layer on top of the camera
    /// pose. `distance_scale` scales translation to the camera's distance from its target.
    pub fn offsets(&self, distance_scale: f32) -> (Vec3, Quat) {
        let shake = self.intensity();
        let kick = Vec3::new(self.kick_pos.x, 0.0, self.kick_pos.y);
        let jitter = Vec3::new(self.noise(1.0), self.noise(2.0) * 0.5, self.noise(3.0)) * 1.6;
        let translation = (kick + jitter * shake) * distance_scale;

        let yaw = self.noise(4.0) * 1.2_f32.to_radians() * shake;
        let pitch = self.noise(5.0) * 1.2_f32.to_radians() * shake;
        let roll = self.noise(6.0) * 2.6_f32.to_radians() * shake;
        (
            translation,
            Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll),
        )
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CameraFraming {
    pub look_target: Vec3,
    pub offset: Vec3,
    pub fov: f32,
}

/// Computes `(x_half_span, z_near_span, z_far_span)` visible on the `y = 0` ground plane
/// around the camera's look target.
pub fn ground_view_spans(offset: Vec3, fov: f32, aspect: f32) -> (f32, f32, f32) {
    let half_fov = fov * 0.5;
    let pitch = offset.y.atan2(offset.z);
    let z_near = (offset.z - offset.y / (pitch + half_fov).tan()).max(5.0);
    let z_far = (offset.y / (pitch - half_fov).tan() - offset.z).max(5.0);
    let x_half = offset.length() * half_fov.tan() * aspect.max(1.0);
    (x_half, z_near, z_far)
}

/// Returns a `CarState` suitable for camera framing: while `RunState::Ready`, previews
/// the rolling flying-start velocity so the camera spawns in the exact launch position
/// instead of panning out when the player presses throttle.
pub fn framing_car_for_session<'a>(
    session: &sim::GameSession,
    car: &'a CarState,
) -> std::borrow::Cow<'a, CarState> {
    if session.run_state == sim::RunState::Ready {
        let mut rolling = car.clone();
        rolling.vel = car.forward() * sim::session::FLYING_START_SPEED_MPS;
        rolling.speed_kmh = sim::session::FLYING_START_SPEED_MPS * 3.6;
        std::borrow::Cow::Owned(rolling)
    } else {
        std::borrow::Cow::Borrowed(car)
    }
}

pub fn compute_desired_framing(
    car: &CarState,
    track: &Track,
    preset: CameraPreset,
    aspect: f32,
) -> CameraFraming {
    let speed_norm = (car.speed_kmh / 190.0).clamp(0.0, 1.0);
    let zoom_factor = 1.0 + speed_norm * preset.speed_zoom_boost();
    let offset = preset.base_offset() * zoom_factor;
    let fov = preset.fov_radians();

    let speed = car.vel.length();
    let (raw_look, look_y) = if speed > 1.0 {
        let look_dist = (speed * preset.lookahead_seconds()).min(preset.max_lookahead());
        let vel_dir = car.vel / speed;
        let vel_look = vel_dir * look_dist;

        let proj = track.project_point(car.pos);
        let forward_alignment = vel_dir.dot(proj.tangent).clamp(0.0, 1.0);
        let ahead_sample = track.sample_at_s(proj.s + look_dist * 1.45);
        let track_look = (ahead_sample.pos - car.pos).normalize_or_zero() * look_dist;

        let track_weight = 0.50 * forward_alignment * ((speed - 2.0) / 8.0).clamp(0.0, 1.0);
        let y_target = car.elevation * 0.72 + ahead_sample.elevation * 0.28;
        (vel_look.lerp(track_look, track_weight), y_target)
    } else {
        (Vec2::ZERO, car.elevation)
    };

    let (x_half, z_near, z_far) = ground_view_spans(offset, fov, aspect);
    let look_x = raw_look.x.clamp(-x_half * 0.36, x_half * 0.36);
    let look_z = raw_look.y.clamp(-z_near * 0.32, z_far * 0.36);

    CameraFraming {
        look_target: Vec3::new(car.pos.x + look_x, look_y, car.pos.y + look_z),
        offset,
        fov,
    }
}

pub fn spawn_generally_camera(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    car: &CarState,
    track: &Track,
    preset: CameraPreset,
    offscreen_target: Option<Handle<Image>>,
) -> Entity {
    let framing = compute_desired_framing(car, track, preset, 16.0 / 9.0);
    let (diffuse_map, specular_map) = textures::create_night_stadium_env_map(images);
    let env_intensity = if cfg!(target_arch = "wasm32") {
        900.0
    } else {
        340.0
    };
    let mut entity = commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: framing.fov,
            near: 1.0,
            far: 900.0,
            ..default()
        }),
        Transform::from_translation(framing.look_target + framing.offset)
            .looking_at(framing.look_target, Vec3::Y),
        Tonemapping::TonyMcMapface,
        Bloom {
            intensity: 0.24,
            low_frequency_boost: 0.65,
            low_frequency_boost_curvature: 0.90,
            high_pass_frequency: 1.0,
            prefilter: BloomPrefilter {
                threshold: 1.0,
                threshold_softness: 0.35,
            },
            composite_mode: BloomCompositeMode::EnergyConserving,
            ..default()
        },
        EnvironmentMapLight {
            diffuse_map,
            specular_map,
            intensity: env_intensity,
            ..default()
        },
        DistanceFog {
            color: Color::srgba(0.022, 0.036, 0.088, 1.0),
            directional_light_color: Color::srgba(0.18, 0.24, 0.42, 0.35),
            directional_light_exponent: 8.0,
            falloff: FogFalloff::Linear {
                start: 185.0,
                end: 500.0,
            },
        },
        ChaseCamera {
            look_target: framing.look_target,
            current_offset: framing.offset,
            applied_shake: Vec3::ZERO,
        },
    ));
    if let Some(image_handle) = offscreen_target {
        entity.insert((
            bevy::camera::RenderTarget::Image(image_handle.into()),
            IsDefaultUiCamera,
        ));
    }
    #[cfg(target_arch = "wasm32")]
    entity.insert((Msaa::Off, bevy::light::ShadowFilteringMethod::Hardware2x2));
    entity.id()
}

pub fn snap_generally_camera(
    car: &CarState,
    track: &Track,
    preset: CameraPreset,
    mut query: Query<(&mut Transform, &mut Projection, &Camera, &mut ChaseCamera)>,
) {
    for (mut transform, mut projection, camera, mut cam) in query.iter_mut() {
        let aspect = camera
            .logical_viewport_size()
            .filter(|s| s.y > 0.0)
            .map_or(16.0 / 9.0, |s| s.x / s.y);
        let desired = compute_desired_framing(car, track, preset, aspect);

        cam.look_target = desired.look_target;
        cam.current_offset = desired.offset;
        cam.applied_shake = Vec3::ZERO;

        if let Projection::Perspective(ref mut persp) = *projection {
            persp.fov = desired.fov;
        }

        transform.translation = desired.look_target + desired.offset;
        transform.look_at(desired.look_target, Vec3::Y);
    }
}

pub fn update_generally_camera(
    time: Res<Time>,
    car: &CarState,
    track: &Track,
    preset: CameraPreset,
    shake: &ImpactShake,
    mut query: Query<(&mut Transform, &mut Projection, &Camera, &mut ChaseCamera)>,
) {
    let dt = time.delta_secs().min(0.05);
    let target_blend = 1.0 - (-5.5 * dt).exp();
    let offset_blend = 1.0 - (-3.2 * dt).exp();

    for (mut transform, mut projection, camera, mut cam) in query.iter_mut() {
        let aspect = camera
            .logical_viewport_size()
            .filter(|s| s.y > 0.0)
            .map_or(16.0 / 9.0, |s| s.x / s.y);
        let desired = compute_desired_framing(car, track, preset, aspect);

        cam.look_target = cam.look_target.lerp(desired.look_target, target_blend);
        cam.current_offset = cam.current_offset.lerp(desired.offset, offset_blend);

        if let Projection::Perspective(ref mut persp) = *projection {
            persp.fov = persp.fov + (desired.fov - persp.fov) * offset_blend;
        }

        let clean_pos = cam.look_target + cam.current_offset;
        transform.translation = clean_pos;
        transform.look_at(cam.look_target, Vec3::Y);

        let distance_scale = (cam.current_offset.length() / 94.0).clamp(0.4, 2.0);
        let (shake_offset, shake_rot) = shake.offsets(distance_scale);
        transform.translation = clean_pos + shake_offset;
        transform.rotation *= shake_rot;
        cam.applied_shake = shake_offset;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_cycles_in_order() {
        let p = CameraPreset::Wide;
        assert_eq!(p.next(), CameraPreset::Overview);
        assert_eq!(p.next().next(), CameraPreset::Close);
        assert_eq!(p.next().next().next(), CameraPreset::Wide);
    }

    #[test]
    fn impact_shake_scales_with_speed_and_settles() {
        let mut soft = ImpactShake::default();
        soft.register_impact(0.8, Vec2::X);
        assert!(!soft.is_active(), "Sub-threshold touches should not shake");

        soft.register_impact(2.5, Vec2::X);
        let mut hard = ImpactShake::default();
        hard.register_impact(16.0, Vec2::X);
        assert!(hard.trauma > soft.trauma && hard.flash > soft.flash);
        assert!((hard.trauma - 1.0).abs() < 1e-5);

        // Kick jolts the camera toward the wall (+X) shortly after the hit.
        hard.tick(1.0 / 60.0);
        hard.tick(1.0 / 60.0);
        let (offset, _) = hard.offsets(1.0);
        assert!(
            offset.x > 0.5,
            "Expected camera jolt toward wall, got {offset:?}"
        );

        for _ in 0..120 {
            hard.tick(1.0 / 60.0);
        }
        assert_eq!(hard.trauma, 0.0);
        assert_eq!(hard.flash, 0.0);
        let (offset, rot) = hard.offsets(1.0);
        assert!(
            offset.length() < 0.05,
            "Shake should settle, got {offset:?}"
        );
        assert!(rot.angle_between(Quat::IDENTITY) < 1e-3);
    }

    #[test]
    fn scraping_does_not_pump_kick_spring() {
        let mut shake = ImpactShake::default();
        for _ in 0..30 {
            shake.register_impact(15.0, Vec2::Y);
        }
        let mut single = ImpactShake::default();
        single.register_impact(15.0, Vec2::Y);
        assert_eq!(shake.kick_vel, single.kick_vel);
    }

    #[test]
    fn wide_and_overview_ground_spans_meet_visibility_targets() {
        let aspect = 16.0 / 9.0;
        let (wide_x0, wide_zn0, wide_zf0) = ground_view_spans(
            CameraPreset::Wide.base_offset(),
            CameraPreset::Wide.fov_radians(),
            aspect,
        );
        assert!(
            wide_x0 * 2.0 > 100.0,
            "Wide standstill X span should exceed 100m, got {:.1}",
            wide_x0 * 2.0
        );
        assert!(
            wide_zn0 + wide_zf0 > 65.0,
            "Wide standstill Z span should exceed 65m, got {:.1}",
            wide_zn0 + wide_zf0
        );

        let track = Track::stuttgart_cup_ring();
        let mut fast_car = CarState::at_start(&track);
        fast_car.vel = Vec2::new(52.8, 0.0);
        fast_car.speed_kmh = 190.0;
        let fast_wide = compute_desired_framing(&fast_car, &track, CameraPreset::Wide, aspect);
        let (wide_x_fast, _, _) = ground_view_spans(fast_wide.offset, fast_wide.fov, aspect);
        assert!(
            wide_x_fast * 2.0 > 140.0,
            "Wide 190 km/h X span should exceed 140m, got {:.1}",
            wide_x_fast * 2.0
        );

        let (close_x, close_zn, close_zf) = ground_view_spans(
            CameraPreset::Close.base_offset(),
            CameraPreset::Close.fov_radians(),
            aspect,
        );
        let (ov_x, ov_zn, ov_zf) = ground_view_spans(
            CameraPreset::Overview.base_offset(),
            CameraPreset::Overview.fov_radians(),
            aspect,
        );
        assert!(ov_x > wide_x0 && wide_x0 > close_x);
        assert!(
            (ov_zn + ov_zf) > (wide_zn0 + wide_zf0)
                && (wide_zn0 + wide_zf0) > (close_zn + close_zf)
        );
    }

    #[test]
    fn lookahead_leans_into_upcoming_corner_and_stays_screen_safe() {
        let track = Track::stuttgart_cup_ring();
        let aspect = 16.0 / 9.0;

        // Approach T1 Nordkurve along the main straight (+X toward +Z right turn).
        let straight_end = track.sample_at_s(110.0);
        let mut car = CarState::at_start(&track);
        car.pos = straight_end.pos;
        car.vel = straight_end.tangent * 45.0;
        car.speed_kmh = 45.0 * 3.6;

        let framing = compute_desired_framing(&car, &track, CameraPreset::Wide, aspect);
        let delta_x = framing.look_target.x - car.pos.x;
        let delta_z = framing.look_target.z - car.pos.y;
        assert!(
            delta_x > 10.0,
            "Expected strong forward lookahead, got delta_x={delta_x:.2}"
        );
        assert!(
            delta_z > 0.5,
            "Expected lookahead to bend toward upcoming right turn (+Z), got delta_z={delta_z:.2}"
        );

        // Verify asymmetric Z clamping holds for both south (+Z) and north (-Z) travel.
        let (x_half, z_near, z_far) = ground_view_spans(framing.offset, framing.fov, aspect);
        assert!(delta_x.abs() <= x_half * 0.36 + 1e-4);
        assert!(delta_z >= -z_near * 0.32 - 1e-4 && delta_z <= z_far * 0.36 + 1e-4);

        // Test fast northward (-Z) and southward (+Z) velocities to verify both clamp limits.
        let mut north_car = CarState::at_start(&track);
        north_car.vel = Vec2::new(0.0, -55.0);
        north_car.speed_kmh = 55.0 * 3.6;
        let north_framing = compute_desired_framing(&north_car, &track, CameraPreset::Wide, aspect);
        let (_, n_z_near, _) = ground_view_spans(north_framing.offset, north_framing.fov, aspect);
        let north_dz = north_framing.look_target.z - north_car.pos.y;
        assert!(
            north_dz >= -n_z_near * 0.32 - 1e-4 && north_dz < 0.0,
            "Northward lookahead should stay within near-edge bound, got {north_dz:.2} (limit {:.2})",
            -n_z_near * 0.32
        );

        let mut south_car = CarState::at_start(&track);
        south_car.vel = Vec2::new(0.0, 55.0);
        south_car.speed_kmh = 55.0 * 3.6;
        let south_framing = compute_desired_framing(&south_car, &track, CameraPreset::Wide, aspect);
        let (_, _, s_z_far) = ground_view_spans(south_framing.offset, south_framing.fov, aspect);
        let south_dz = south_framing.look_target.z - south_car.pos.y;
        assert!(
            south_dz <= s_z_far * 0.36 + 1e-4 && south_dz > 0.0,
            "Southward lookahead should stay within far-edge bound, got {south_dz:.2} (limit {:.2})",
            s_z_far * 0.36
        );
    }

    #[test]
    fn velocity_step_does_not_introduce_spurious_camera_yaw() {
        #[derive(Resource)]
        struct TestInput(CarState, Track);

        let track = Track::stuttgart_cup_ring();
        let start_s = sim::GameSession::flying_start_s(&track);
        let car = CarState::at_track_s(&track, start_s, 43.0);

        let mut world = World::new();
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
        world.insert_resource(time);

        let initial_car = CarState::at_track_s(&track, start_s, 0.0);
        let framing0 =
            compute_desired_framing(&initial_car, &track, CameraPreset::Wide, 16.0 / 9.0);
        world.spawn((
            Camera3d::default(),
            Projection::Perspective(PerspectiveProjection {
                fov: framing0.fov,
                ..default()
            }),
            Transform::from_translation(framing0.look_target + framing0.offset)
                .looking_at(framing0.look_target, Vec3::Y),
            ChaseCamera {
                look_target: framing0.look_target,
                current_offset: framing0.offset,
                applied_shake: Vec3::ZERO,
            },
        ));

        world.insert_resource(TestInput(car, track));

        let mut sched = Schedule::default();
        sched.add_systems(
            |time: Res<Time>,
             input: Res<TestInput>,
             query: Query<(&mut Transform, &mut Projection, &Camera, &mut ChaseCamera)>| {
                update_generally_camera(
                    time,
                    &input.0,
                    &input.1,
                    CameraPreset::Wide,
                    &ImpactShake::default(),
                    query,
                );
            },
        );
        sched.run(&mut world);

        let (tf, cam) = world
            .query::<(&Transform, &ChaseCamera)>()
            .single(&world)
            .unwrap();
        assert!(
            (tf.translation.x - cam.look_target.x).abs() < 1e-4,
            "Camera X should stay aligned with look_target.x (tf.x={}, look_x={})",
            tf.translation.x,
            cam.look_target.x
        );
    }

    #[test]
    fn ready_state_framing_matches_flying_start_launch() {
        let track = Track::stuttgart_cup_ring();
        let ready_session = sim::GameSession::new(track.clone(), None);
        let ready_car = framing_car_for_session(&ready_session, &ready_session.car);
        let ready_framing =
            compute_desired_framing(&ready_car, &track, CameraPreset::Overview, 16.0 / 9.0);

        let mut launch_session = ready_session.clone();
        launch_session.step(
            sim::CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 0.0,
            },
            0.0,
        );
        let launch_car = framing_car_for_session(&launch_session, &launch_session.car);
        let launch_framing =
            compute_desired_framing(&launch_car, &track, CameraPreset::Overview, 16.0 / 9.0);

        assert!(
            (ready_framing.look_target - launch_framing.look_target).length() < 1e-4,
            "Ready look_target should match launch look_target"
        );
        assert!(
            (ready_framing.offset - launch_framing.offset).length() < 1e-4,
            "Ready offset should match launch offset"
        );
    }
}
