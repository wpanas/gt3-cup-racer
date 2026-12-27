//! Unit tests for batched wet spray, dry tire smoke, and off-track dirt particles.

use super::*;
use bevy::ecs::system::SystemState;

fn setup_particle_world() -> (World, Track) {
    let mut world = World::new();
    world.insert_resource(Assets::<Mesh>::default());
    world.insert_resource(Assets::<StandardMaterial>::default());
    world.insert_resource(Assets::<Image>::default());
    world.add_observer(on_clear_particles);
    world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
        world.resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
            world.resource_scope(|world, mut images: Mut<Assets<Image>>| {
                let mut commands = world.commands();
                spawn_particles(&mut commands, &mut meshes, &mut materials, &mut images);
            });
        });
    });
    world.flush();
    (world, Track::stuttgart_cup_ring())
}

fn step_particles_with_profile(
    world: &mut World,
    dt: f32,
    track: &Track,
    car: &CarState,
    params: &CarParams,
    profile: &AtmosphereProfile,
) {
    let mut state = SystemState::<(
        ResMut<ParticlePool>,
        ResMut<Assets<Mesh>>,
        Query<&mut Visibility>,
    )>::new(world);
    let (mut pool, mut meshes, mut vis_query) = state
        .get_mut(world)
        .expect("SystemState::get_mut should succeed");
    update_particles_for_profile(
        dt,
        car,
        params,
        track,
        profile,
        &mut pool,
        &mut meshes,
        &mut vis_query,
    );
}

fn step_particles(world: &mut World, dt: f32, track: &Track, car: &CarState, params: &CarParams) {
    let profile = AtmosphereProfile::for_preset(AtmospherePreset::NightRain);
    step_particles_with_profile(world, dt, track, car, params, &profile);
}

#[test]
fn particle_pool_uses_two_batched_meshes_and_two_materials() {
    let (mut world, _track) = setup_particle_world();
    assert_eq!(world.query::<&Mesh3d>().iter(&world).count(), 2);
    assert_eq!(world.resource::<Assets<StandardMaterial>>().len(), 2);
    let pool = world.resource::<ParticlePool>();
    assert!(pool.color_for(ParticleKind::Spray, 0)[3] > 0.0);
    assert!(!pool.vapor_batch.has_geometry());
    assert!(!pool.dirt_batch.has_geometry());
}

#[test]
fn wet_drift_emits_drift_mist_alongside_high_speed_spray() {
    let (mut world, track) = setup_particle_world();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    car.speed_kmh = 120.0;
    car.vel = car.forward() * 33.3 + Vec2::new(-car.forward().y, car.forward().x) * 8.0;
    car.rear_slip = 1.35;
    car.rear_slip_angle = 0.25;

    step_particles(&mut world, 1.0 / 60.0, &track, &car, &params);

    let pool = world.resource::<ParticlePool>();
    let spray_count = pool.count_active_matching(|p| p.kind == ParticleKind::Spray);
    let mist_count = pool.count_active_matching(|p| {
        matches!(
            p.kind,
            ParticleKind::DriftMist | ParticleKind::DriftMistBrake
        )
    });
    assert!(
        spray_count >= 1,
        "Expected high-speed Spray alongside drift"
    );
    assert!(mist_count >= 1, "Expected DriftMist during drift");
    assert!(pool.vapor_batch.has_geometry());
    assert!(!pool.dirt_batch.has_geometry());
}

#[test]
fn braking_drift_emits_taillight_lit_mist() {
    let (mut world, track) = setup_particle_world();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    car.speed_kmh = 95.0;
    car.vel = car.forward() * 26.0 + Vec2::new(-car.forward().y, car.forward().x) * 6.0;
    car.rear_slip = 1.4;
    car.rear_slip_angle = 0.3;
    car.is_braking = true;

    step_particles(&mut world, 1.0 / 60.0, &track, &car, &params);

    let lit_count = world
        .resource::<ParticlePool>()
        .count_active_matching(|p| p.kind == ParticleKind::DriftMistBrake);
    assert!(
        lit_count >= 1,
        "Expected DriftMistBrake when braking while drifting"
    );
}

#[test]
fn front_lockup_emits_front_spray() {
    let (mut world, track) = setup_particle_world();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    car.speed_kmh = 75.0;
    car.vel = car.forward() * 20.8;
    car.front_slip = 1.1;
    car.is_braking = true;

    step_particles(&mut world, 1.0 / 60.0, &track, &car, &params);

    let front_count = world
        .resource::<ParticlePool>()
        .count_active_matching(|p| p.kind == ParticleKind::FrontSpray);
    assert!(front_count >= 1, "Expected FrontSpray on heavy front slip");
}

#[test]
fn off_track_emits_dirt_and_clear_hides_active_puffs() {
    let (mut world, track) = setup_particle_world();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    let s = &track.samples[0];
    car.pos = s.pos + s.normal * (s.half_width + track.curb_width + 3.0);
    car.vel = s.tangent * 10.0;

    step_particles(&mut world, 1.0 / 60.0, &track, &car, &params);

    let pool = world.resource::<ParticlePool>();
    let dirt_count = pool.count_active_matching(|p| p.kind == ParticleKind::Dirt);
    assert!(dirt_count >= 1, "Expected Dirt particles off-track");
    assert!(pool.dirt_batch.has_geometry());

    world.trigger(ClearEffects);
    world.flush();
    let pool = world.resource::<ParticlePool>();
    assert_eq!(pool.active_count(), 0);
    assert!(!pool.vapor_batch.has_geometry());
    assert!(!pool.dirt_batch.has_geometry());
}

#[test]
fn particles_animate_fade_and_hide_on_expiry() {
    let (mut world, track) = setup_particle_world();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    car.speed_kmh = 120.0;
    car.vel = car.forward() * 33.3;

    step_particles(&mut world, 1.0 / 60.0, &track, &car, &params);
    car.speed_kmh = 0.0;
    car.vel = Vec2::ZERO;

    for _ in 0..30 {
        step_particles(&mut world, 1.0 / 30.0, &track, &car, &params);
    }

    let pool = world.resource::<ParticlePool>();
    assert_eq!(pool.active_count(), 0);
    assert!(!pool.vapor_batch.has_geometry());
}

#[test]
fn compute_opacity_bucket_envelope() {
    assert_eq!(emitters::compute_opacity_bucket(0.0, 0.2, 1.0), 0);
    assert!(emitters::compute_opacity_bucket(0.2, 0.2, 1.0) >= 14);
    assert_eq!(emitters::compute_opacity_bucket(1.0, 0.2, 1.0), 0);
    assert!(emitters::compute_opacity_bucket(0.0, 0.0, 1.0) >= 14);
}

#[test]
fn golden_morning_emits_dry_smoke_and_night_rain_emits_wet_spray() {
    for (preset, expect_dry) in [
        (AtmospherePreset::GoldenMorning, true),
        (AtmospherePreset::NightRain, false),
    ] {
        let (mut world, track) = setup_particle_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.speed_kmh = 115.0;
        car.vel = car.forward() * 32.0 + Vec2::new(-car.forward().y, car.forward().x) * 7.5;
        car.rear_slip = 1.45;
        car.rear_slip_angle = 0.28;
        car.front_slip = 0.8;
        let profile = AtmosphereProfile::for_preset(preset);
        for _ in 0..12 {
            step_particles_with_profile(&mut world, 1.0 / 60.0, &track, &car, &params, &profile);
        }
        let pool = world.resource::<ParticlePool>();
        let dry = pool.count_active_matching(|p| {
            matches!(
                p.kind,
                ParticleKind::DrySmokeCore
                    | ParticleKind::DrySmokePlume
                    | ParticleKind::DrySmokeWisp
            )
        });
        let wet = pool.count_active_matching(|p| {
            matches!(
                p.kind,
                ParticleKind::Spray
                    | ParticleKind::DriftMist
                    | ParticleKind::DriftMistBrake
                    | ParticleKind::FrontSpray
            )
        });
        assert_eq!(dry > 0, expect_dry, "dry mismatch for {preset:?}");
        assert_eq!(wet > 0, !expect_dry, "wet mismatch for {preset:?}");
    }
}

#[test]
fn golden_morning_ignores_brief_steering_taps_and_short_spikes() {
    let (mut world, track) = setup_particle_world();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    car.speed_kmh = 130.0;
    car.vel = car.forward() * 36.0;
    car.rear_slip = 0.85;
    car.rear_slip_angle = 0.08;
    car.front_slip = 1.05;
    let profile = AtmosphereProfile::for_preset(AtmospherePreset::GoldenMorning);
    for _ in 0..10 {
        step_particles_with_profile(&mut world, 1.0 / 60.0, &track, &car, &params, &profile);
    }
    car.rear_slip = 1.5;
    car.rear_slip_angle = 0.30;
    for _ in 0..2 {
        step_particles_with_profile(&mut world, 1.0 / 60.0, &track, &car, &params, &profile);
    }
    assert_eq!(world.resource::<ParticlePool>().active_count(), 0);
}

#[test]
fn wet_rooster_tail_emits_twin_wheels_and_center_wake_above_55_kmh() {
    let (mut world, track) = setup_particle_world();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    car.speed_kmh = 45.0;
    car.vel = car.forward() * 12.5;
    step_particles(&mut world, 1.0 / 60.0, &track, &car, &params);
    assert_eq!(world.resource::<ParticlePool>().active_count(), 0);

    car.speed_kmh = 115.0;
    car.vel = car.forward() * 31.9;
    step_particles(&mut world, 1.0 / 60.0, &track, &car, &params);
    let spray_count = world
        .resource::<ParticlePool>()
        .count_active_matching(|p| p.kind == ParticleKind::Spray);
    assert_eq!(
        spray_count, 3,
        "expected twin rear wheel spray plus center diffuser wake"
    );
}
