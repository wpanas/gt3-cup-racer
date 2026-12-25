//! Unit tests for wet spray, dry tire smoke, and off-track dirt particles.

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

fn step_particles(world: &mut World, dt: f32, track: &Track, car: &CarState, params: &CarParams) {
    let mut state = SystemState::<(
        ResMut<ParticlePool>,
        Query<(
            &mut Transform,
            &mut Visibility,
            &mut SmokePuff,
            &mut MeshMaterial3d<StandardMaterial>,
        )>,
    )>::new(world);
    let (mut pool, mut smoke_query) = state
        .get_mut(world)
        .expect("SystemState::get_mut should succeed");
    let profile = AtmosphereProfile::for_preset(AtmospherePreset::NightRain);
    update_particles_for_profile(
        dt,
        car,
        params,
        track,
        &profile,
        &mut pool,
        &mut smoke_query,
    );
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

    let mut spray_count = 0usize;
    let mut mist_count = 0usize;
    for (vis, puff) in world.query::<(&Visibility, &SmokePuff)>().iter(&world) {
        if *vis != Visibility::Hidden {
            match puff.kind {
                ParticleKind::Spray => spray_count += 1,
                ParticleKind::DriftMist | ParticleKind::DriftMistBrake => mist_count += 1,
                _ => {}
            }
        }
    }
    assert!(
        spray_count >= 1,
        "Expected high-speed Spray alongside drift"
    );
    assert!(mist_count >= 1, "Expected DriftMist during drift");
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
        .query::<(&Visibility, &SmokePuff)>()
        .iter(&world)
        .filter(|(vis, puff)| {
            **vis != Visibility::Hidden && puff.kind == ParticleKind::DriftMistBrake
        })
        .count();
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
        .query::<(&Visibility, &SmokePuff)>()
        .iter(&world)
        .filter(|(vis, puff)| **vis != Visibility::Hidden && puff.kind == ParticleKind::FrontSpray)
        .count();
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

    let dirt_count = world
        .query::<(&Visibility, &SmokePuff)>()
        .iter(&world)
        .filter(|(vis, puff)| **vis != Visibility::Hidden && puff.kind == ParticleKind::Dirt)
        .count();
    assert!(dirt_count >= 1, "Expected Dirt particles off-track");

    world.trigger(ClearEffects);
    world.flush();
    let visible_after = world
        .query::<(&Visibility, &SmokePuff)>()
        .iter(&world)
        .filter(|(vis, _)| **vis != Visibility::Hidden)
        .count();
    assert_eq!(visible_after, 0);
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

    let visible_after = world
        .query::<(&Visibility, &SmokePuff)>()
        .iter(&world)
        .filter(|(vis, _)| **vis != Visibility::Hidden)
        .count();
    assert_eq!(visible_after, 0);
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
        let mut state = SystemState::<(
            ResMut<ParticlePool>,
            Query<(
                &mut Transform,
                &mut Visibility,
                &mut SmokePuff,
                &mut MeshMaterial3d<StandardMaterial>,
            )>,
        )>::new(&mut world);
        let (mut pool, mut q) = state.get_mut(&mut world).expect("SystemState");
        for _ in 0..12 {
            update_particles_for_profile(
                1.0 / 60.0,
                &car,
                &params,
                &track,
                &profile,
                &mut pool,
                &mut q,
            );
        }
        let (mut dry, mut wet) = (0usize, 0usize);
        for (v, p) in world.query::<(&Visibility, &SmokePuff)>().iter(&world) {
            if *v == Visibility::Hidden {
                continue;
            }
            match p.kind {
                ParticleKind::DrySmokeCore
                | ParticleKind::DrySmokePlume
                | ParticleKind::DrySmokeWisp => dry += 1,
                ParticleKind::Spray
                | ParticleKind::DriftMist
                | ParticleKind::DriftMistBrake
                | ParticleKind::FrontSpray => wet += 1,
                ParticleKind::Dirt => {}
            }
        }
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
    let mut state = SystemState::<(
        ResMut<ParticlePool>,
        Query<(
            &mut Transform,
            &mut Visibility,
            &mut SmokePuff,
            &mut MeshMaterial3d<StandardMaterial>,
        )>,
    )>::new(&mut world);
    let (mut pool, mut q) = state.get_mut(&mut world).expect("SystemState");
    for _ in 0..10 {
        update_particles_for_profile(
            1.0 / 60.0,
            &car,
            &params,
            &track,
            &profile,
            &mut pool,
            &mut q,
        );
    }
    car.rear_slip = 1.5;
    car.rear_slip_angle = 0.30;
    for _ in 0..2 {
        update_particles_for_profile(
            1.0 / 60.0,
            &car,
            &params,
            &track,
            &profile,
            &mut pool,
            &mut q,
        );
    }
    let visible_count = world
        .query::<(&Visibility, &SmokePuff)>()
        .iter(&world)
        .filter(|(v, _)| **v != Visibility::Hidden)
        .count();
    assert_eq!(visible_count, 0);
}

#[test]
fn wet_rooster_tail_emits_twin_wheels_and_center_wake_above_55_kmh() {
    let (mut world, track) = setup_particle_world();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    car.speed_kmh = 45.0;
    car.vel = car.forward() * 12.5;
    step_particles(&mut world, 1.0 / 60.0, &track, &car, &params);
    let below_threshold = world
        .query::<(&Visibility, &SmokePuff)>()
        .iter(&world)
        .filter(|(v, _)| **v != Visibility::Hidden)
        .count();
    assert_eq!(below_threshold, 0);

    car.speed_kmh = 115.0;
    car.vel = car.forward() * 31.9;
    step_particles(&mut world, 1.0 / 60.0, &track, &car, &params);
    let spray_count = world
        .query::<(&Visibility, &SmokePuff)>()
        .iter(&world)
        .filter(|(v, p)| **v != Visibility::Hidden && p.kind == ParticleKind::Spray)
        .count();
    assert_eq!(
        spray_count, 3,
        "expected twin rear wheel spray plus center diffuser wake"
    );
}
