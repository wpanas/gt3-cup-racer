//! Camera preset, framing, and barrier-impact shake plugin exports.

mod framing;
mod preset;
mod shake;

use bevy::{
    core_pipeline::tonemapping::Tonemapping,
    light::EnvironmentMapLight,
    pbr::{DistanceFog, FogFalloff},
    post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter},
    prelude::*,
};
use sim::{CarState, Track};

use crate::textures;

pub use framing::{
    AerialFraming, CameraFraming, compute_aerial_framing, compute_desired_framing,
    framing_car_for_session, ground_view_spans,
};
pub use preset::CameraPreset;
pub use shake::{ImpactShake, MIN_IMPACT_SPEED};

const DEFAULT_ASPECT: f32 = 16.0 / 9.0;
const TARGET_LERP_RATE: f32 = 5.5;
const OFFSET_LERP_RATE: f32 = 3.2;
const REFERENCE_OFFSET_DIST: f32 = 94.0;

#[derive(Component)]
pub struct ChaseCamera {
    pub look_target: Vec3,
    pub current_offset: Vec3,
    /// World-space impact shake translation applied on the previous frame. It is removed
    /// before smoothing so shake never feeds back into the chase-camera lerp.
    pub applied_shake: Vec3,
    /// Unscaled `Overview`-reference linear fog start distance from the active atmosphere.
    pub base_fog_start: f32,
    /// Unscaled `Overview`-reference linear fog end distance from the active atmosphere.
    pub base_fog_end: f32,
    /// Smoothed fog distance multiplier lerped toward [`CameraPreset::fog_distance_scale`].
    pub fog_scale: f32,
}

/// Computes linear [`FogFalloff`] scaled by `scale` so distance-based haze stays
/// consistent across `Close`, `Wide`, and `Overview` camera heights.
#[must_use]
pub fn scaled_fog_falloff(base_start: f32, base_end: f32, scale: f32) -> FogFalloff {
    FogFalloff::Linear {
        start: base_start * scale,
        end: base_end * scale,
    }
}

fn camera_aspect(camera: &Camera) -> f32 {
    camera
        .logical_viewport_size()
        .filter(|s| s.y > 0.0)
        .map_or(DEFAULT_ASPECT, |s| s.x / s.y)
}

pub fn spawn_generally_camera(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    car: &CarState,
    track: &Track,
    preset: CameraPreset,
    profile: &crate::atmosphere::AtmosphereProfile,
    offscreen_target: Option<Handle<Image>>,
) -> Entity {
    let framing = compute_desired_framing(car, track, preset, DEFAULT_ASPECT);
    let fog_scale = preset.fog_distance_scale(car.speed_kmh);
    let (diffuse_map, specular_map) = textures::create_atmosphere_env_map(images, profile.preset);
    let env_intensity = profile.env_intensity();
    let mut entity = commands.spawn((
        crate::TrackSceneEntity,
        Camera3d::default(),
        bevy::camera::ShadowLodOrigin,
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
            intensity: profile.bloom_intensity,
            low_frequency_boost: 0.65,
            low_frequency_boost_curvature: 0.90,
            high_pass_frequency: 1.0,
            prefilter: BloomPrefilter {
                threshold: profile.bloom_threshold,
                threshold_softness: profile.bloom_threshold_softness,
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
            color: profile.fog_color,
            directional_light_color: profile.fog_directional_color,
            directional_light_exponent: profile.fog_directional_exponent,
            falloff: scaled_fog_falloff(profile.fog_start, profile.fog_end, fog_scale),
        },
        ChaseCamera {
            look_target: framing.look_target,
            current_offset: framing.offset,
            applied_shake: Vec3::ZERO,
            base_fog_start: profile.fog_start,
            base_fog_end: profile.fog_end,
            fog_scale,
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
    mut query: Query<(
        &mut Transform,
        &mut Projection,
        &Camera,
        &mut ChaseCamera,
        Option<&mut DistanceFog>,
    )>,
) {
    let target_fog_scale = preset.fog_distance_scale(car.speed_kmh);
    for (mut transform, mut projection, camera, mut cam, fog_opt) in query.iter_mut() {
        let desired = compute_desired_framing(car, track, preset, camera_aspect(camera));

        cam.look_target = desired.look_target;
        cam.current_offset = desired.offset;
        cam.applied_shake = Vec3::ZERO;
        cam.fog_scale = target_fog_scale;

        if let Projection::Perspective(ref mut persp) = *projection {
            persp.fov = desired.fov;
        }
        if let Some(mut fog) = fog_opt {
            fog.falloff = scaled_fog_falloff(cam.base_fog_start, cam.base_fog_end, cam.fog_scale);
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
    mut query: Query<(
        &mut Transform,
        &mut Projection,
        &Camera,
        &mut ChaseCamera,
        Option<&mut DistanceFog>,
    )>,
) {
    let dt = time.delta_secs().min(0.05);
    let target_blend = 1.0 - (-TARGET_LERP_RATE * dt).exp();
    let offset_blend = 1.0 - (-OFFSET_LERP_RATE * dt).exp();
    let target_fog_scale = preset.fog_distance_scale(car.speed_kmh);

    for (mut transform, mut projection, camera, mut cam, fog_opt) in query.iter_mut() {
        let desired = compute_desired_framing(car, track, preset, camera_aspect(camera));

        cam.look_target = cam.look_target.lerp(desired.look_target, target_blend);
        cam.current_offset = cam.current_offset.lerp(desired.offset, offset_blend);
        cam.fog_scale += (target_fog_scale - cam.fog_scale) * offset_blend;

        if let Projection::Perspective(ref mut persp) = *projection {
            persp.fov = persp.fov + (desired.fov - persp.fov) * offset_blend;
        }
        if let Some(mut fog) = fog_opt {
            fog.falloff = scaled_fog_falloff(cam.base_fog_start, cam.base_fog_end, cam.fog_scale);
        }

        let clean_pos = cam.look_target + cam.current_offset;
        transform.translation = clean_pos;
        transform.look_at(cam.look_target, Vec3::Y);

        let distance_scale = (cam.current_offset.length() / REFERENCE_OFFSET_DIST).clamp(0.4, 2.0);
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
            compute_desired_framing(&initial_car, &track, CameraPreset::Wide, DEFAULT_ASPECT);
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
                base_fog_start: 105.0,
                base_fog_end: 340.0,
                fog_scale: CameraPreset::Wide.fog_distance_scale(initial_car.speed_kmh),
            },
        ));

        world.insert_resource(TestInput(car, track));

        let mut sched = Schedule::default();
        sched.add_systems(
            |time: Res<Time>,
             input: Res<TestInput>,
             query: Query<(
                &mut Transform,
                &mut Projection,
                &Camera,
                &mut ChaseCamera,
                Option<&mut DistanceFog>,
            )>| {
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
    fn spawn_generally_camera_sets_shadow_lod_origin() {
        let track = Track::stuttgart_cup_ring();
        let start_s = sim::GameSession::flying_start_s(&track);
        let car = CarState::at_track_s(&track, start_s, 0.0);

        let mut world = World::new();
        world.insert_resource(Assets::<Image>::default());

        let mut queue = bevy::ecs::world::CommandQueue::default();
        let entity = world.resource_scope(|world, mut images: Mut<Assets<Image>>| {
            let mut commands = Commands::new(&mut queue, world);
            let profile =
                crate::atmosphere::AtmosphereProfile::for_preset(sim::AtmospherePreset::NightRain);
            spawn_generally_camera(
                &mut commands,
                &mut images,
                &car,
                &track,
                CameraPreset::Wide,
                &profile,
                None,
            )
        });
        queue.apply(&mut world);

        assert!(
            world
                .entity(entity)
                .contains::<bevy::camera::ShadowLodOrigin>()
        );
    }

    fn read_linear_fog(world: &World, entity: Entity) -> (f32, f32) {
        let FogFalloff::Linear { start, end } =
            world.entity(entity).get::<DistanceFog>().unwrap().falloff
        else {
            panic!("Expected linear fog falloff");
        };
        (start, end)
    }

    fn read_fog_factor_at_offset(world: &World, entity: Entity) -> f32 {
        let (start, end) = read_linear_fog(world, entity);
        let dist = world
            .entity(entity)
            .get::<ChaseCamera>()
            .unwrap()
            .current_offset
            .length();
        (dist - start) / (end - start)
    }

    #[test]
    fn distance_fog_scales_consistently_across_camera_presets_on_zandvoort() {
        #[derive(Resource)]
        struct SwitchInput(CarState, Track, CameraPreset);

        let track = Track::zandvoort();
        let start_s = sim::GameSession::flying_start_s(&track);
        let car = CarState::at_track_s(&track, start_s, 43.0);
        let speed_kmh = car.speed_kmh;
        let profile =
            crate::atmosphere::AtmosphereProfile::for_preset(sim::AtmospherePreset::GoldenMorning);

        let mut world = World::new();
        world.insert_resource(Assets::<Image>::default());

        let mut queue = bevy::ecs::world::CommandQueue::default();
        let entity = world.resource_scope(|world, mut images: Mut<Assets<Image>>| {
            let mut commands = Commands::new(&mut queue, world);
            spawn_generally_camera(
                &mut commands,
                &mut images,
                &car,
                &track,
                CameraPreset::Overview,
                &profile,
                None,
            )
        });
        queue.apply(&mut world);

        // Overview starts at scale 1.0 (unscaled profile distances).
        let (ov_start, ov_end) = read_linear_fog(&world, entity);
        assert!((ov_start - profile.fog_start).abs() < 1e-4);
        assert!((ov_end - profile.fog_end).abs() < 1e-4);
        let overview_factor = read_fog_factor_at_offset(&world, entity);

        // Switching to Close and updating lerps fog distances down so haze density matches Overview.
        world.insert_resource(Time::<()>::default());
        world.insert_resource(SwitchInput(car, track, CameraPreset::Close));

        let mut sched = Schedule::default();
        sched.add_systems(
            |time: Res<Time>,
             input: Res<SwitchInput>,
             query: Query<(
                &mut Transform,
                &mut Projection,
                &Camera,
                &mut ChaseCamera,
                Option<&mut DistanceFog>,
            )>| {
                update_generally_camera(
                    time,
                    &input.0,
                    &input.1,
                    input.2,
                    &ImpactShake::default(),
                    query,
                );
            },
        );
        for _ in 0..120 {
            world
                .resource_mut::<Time<()>>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / 30.0));
            sched.run(&mut world);
        }

        let (close_start, close_end) = read_linear_fog(&world, entity);
        let close_scale = CameraPreset::Close.fog_distance_scale(speed_kmh);
        assert!((close_start - profile.fog_start * close_scale).abs() < 0.25);
        assert!((close_end - profile.fog_end * close_scale).abs() < 0.5);
        let close_factor = read_fog_factor_at_offset(&world, entity);
        assert!(
            (close_factor - overview_factor).abs() < 1e-3,
            "Close fog factor ({close_factor:.4}) should match Overview ({overview_factor:.4})"
        );

        // Snapping to Wide immediately applies Wide's speed-aware scaled fog falloff.
        world.resource_mut::<SwitchInput>().2 = CameraPreset::Wide;
        let mut snap_sched = Schedule::default();
        snap_sched.add_systems(
            |input: Res<SwitchInput>,
             query: Query<(
                &mut Transform,
                &mut Projection,
                &Camera,
                &mut ChaseCamera,
                Option<&mut DistanceFog>,
            )>| {
                snap_generally_camera(&input.0, &input.1, input.2, query);
            },
        );
        snap_sched.run(&mut world);

        let (wide_start, wide_end) = read_linear_fog(&world, entity);
        let wide_scale = CameraPreset::Wide.fog_distance_scale(speed_kmh);
        assert!((wide_start - profile.fog_start * wide_scale).abs() < 1e-4);
        assert!((wide_end - profile.fog_end * wide_scale).abs() < 1e-4);
        let wide_factor = read_fog_factor_at_offset(&world, entity);
        assert!(
            (wide_factor - overview_factor).abs() < 1e-4,
            "Wide fog factor ({wide_factor:.4}) should match Overview ({overview_factor:.4})"
        );
    }
}
