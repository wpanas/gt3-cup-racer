//! Unit and handling-invariant tests for the vehicle physics model.

use glam::Vec2;

use crate::track::{SurfaceType, Track};

use super::{CAR_HALF_LENGTH, CarInput, CarParams, CarState, step_car};

#[test]
fn steering_left_turns_into_minus_z() {
    let track = Track::stuttgart_cup_ring();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    // Give car forward velocity along +X, then steer left (+1.0).
    car.vel = Vec2::new(22.0, 0.0);
    for _ in 0..30 {
        step_car(
            &mut car,
            CarInput {
                throttle: 0.4,
                brake: 0.0,
                steer: 1.0,
            },
            &track,
            &params,
            1.0 / 120.0,
        );
    }
    assert!(
        car.heading > 0.05,
        "Left steer should increase heading, got {}",
        car.heading
    );
    assert!(
        car.pos.y < -120.0,
        "Left turn from +X should move toward -Z, got z={}",
        car.pos.y
    );
}

#[test]
fn car_accelerates_and_brakes_cleanly() {
    let track = Track::stuttgart_cup_ring();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    let dt = 1.0 / 120.0;

    for _ in 0..480 {
        step_car(
            &mut car,
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 0.0,
            },
            &track,
            &params,
            dt,
        );
    }
    assert!(
        car.speed_kmh > 130.0,
        "Car should reach >130 km/h in 4s, got {:.1}",
        car.speed_kmh
    );

    let peak_speed = car.speed_kmh;
    for _ in 0..240 {
        step_car(
            &mut car,
            CarInput {
                throttle: 0.0,
                brake: 1.0,
                steer: 0.0,
            },
            &track,
            &params,
            dt,
        );
    }
    assert!(
        car.speed_kmh < peak_speed * 0.25,
        "Braking should sharply reduce speed, got {:.1}",
        car.speed_kmh
    );
}

#[test]
fn pushing_too_hard_can_lose_the_rear() {
    let track = Track::test_pad();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    // Enter corner fast (~105 km/h) and stay on full throttle + steering -> breaks rear loose.
    car.vel = Vec2::new(29.0, 0.0);
    let dt = 1.0 / 120.0;
    let mut max_rear_slip_deg = 0.0f32;
    let mut max_yaw_rate = 0.0f32;
    let mut hit_wall = false;

    for _ in 0..180 {
        step_car(
            &mut car,
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 1.0,
            },
            &track,
            &params,
            dt,
        );
        max_rear_slip_deg = max_rear_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
        max_yaw_rate = max_yaw_rate.max(car.angular_vel.abs());
        hit_wall |= car.wall_impact > 0.0;
    }

    assert!(
        !hit_wall,
        "Oversteer test on test pad should not hit a barrier"
    );
    assert!(
        max_rear_slip_deg > 18.0,
        "Pushing full throttle + full steer at 105 km/h should break rear loose (>18 deg), got {max_rear_slip_deg:.1} deg"
    );
    assert!(
        max_rear_slip_deg < 60.0,
        "Oversteer should remain progressive and catchable (<60 deg), got {max_rear_slip_deg:.1} deg"
    );
    assert!(
        max_yaw_rate > 0.80,
        "Expected strong yaw rotation during oversteer, got {max_yaw_rate:.2} rad/s"
    );
}

#[test]
fn normal_corner_exit_on_full_throttle_stays_planted() {
    let track = Track::stuttgart_cup_ring();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    car.vel = Vec2::new(17.0, 0.0);
    let dt = 1.0 / 120.0;
    let mut max_rear_slip_deg = 0.0f32;

    for _ in 0..72 {
        step_car(
            &mut car,
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 1.0,
            },
            &track,
            &params,
            dt,
        );
        max_rear_slip_deg = max_rear_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
    }
    for _ in 0..72 {
        step_car(
            &mut car,
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 0.0,
            },
            &track,
            &params,
            dt,
        );
        max_rear_slip_deg = max_rear_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
    }

    let final_rear_slip_deg = car.rear_slip_angle.abs().to_degrees();
    assert!(
        max_rear_slip_deg < 13.0,
        "Normal corner exit should stay planted (<13 deg), got {max_rear_slip_deg:.1} deg"
    );
    assert!(
        final_rear_slip_deg < 4.5,
        "Car should straighten cleanly on exit (<4.5 deg), got {final_rear_slip_deg:.1} deg"
    );
    assert!(
        car.angular_vel.abs() < 0.25,
        "Yaw rate should settle cleanly (<0.25 rad/s), got {:.2}",
        car.angular_vel
    );
}

#[test]
fn high_speed_lane_change_tap_stays_stable() {
    let track = Track::stuttgart_cup_ring();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    car.vel = Vec2::new(42.0, 0.0);
    let dt = 1.0 / 120.0;
    let mut max_rear_slip_deg = 0.0f32;

    for _ in 0..18 {
        step_car(
            &mut car,
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 1.0,
            },
            &track,
            &params,
            dt,
        );
        max_rear_slip_deg = max_rear_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
    }
    for _ in 0..120 {
        step_car(
            &mut car,
            CarInput {
                throttle: 1.0,
                brake: 0.0,
                steer: 0.0,
            },
            &track,
            &params,
            dt,
        );
        max_rear_slip_deg = max_rear_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
    }

    assert!(
        max_rear_slip_deg < 8.5,
        "High-speed steering tap should stay stable (<8.5 deg), got {max_rear_slip_deg:.1} deg"
    );
    assert!(
        car.angular_vel.abs() < 0.15,
        "Yaw rate should settle after high-speed tap (<0.15 rad/s), got {:.2}",
        car.angular_vel
    );
}

#[test]
fn braking_while_steering_does_not_spin() {
    let track = Track::stuttgart_cup_ring();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    car.vel = Vec2::new(34.0, 0.0);
    let dt = 1.0 / 120.0;
    let mut max_rear_slip_deg = 0.0f32;
    let mut max_yaw_rate = 0.0f32;

    for _ in 0..72 {
        step_car(
            &mut car,
            CarInput {
                throttle: 0.0,
                brake: 1.0,
                steer: 1.0,
            },
            &track,
            &params,
            dt,
        );
        max_rear_slip_deg = max_rear_slip_deg.max(car.rear_slip_angle.abs().to_degrees());
        max_yaw_rate = max_yaw_rate.max(car.angular_vel.abs());
    }

    assert!(
        max_rear_slip_deg < 15.0,
        "Braking while steering should not snap spin (<15 deg), got {max_rear_slip_deg:.1} deg"
    );
    assert!(
        max_yaw_rate < 1.6,
        "Yaw rate under braking + steer should remain controlled (<1.6 rad/s), got {max_yaw_rate:.2}"
    );
}

#[test]
fn oversteer_recovers_when_lifting_throttle() {
    let track = Track::stuttgart_cup_ring();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    car.pos = track.samples[0].pos + Vec2::new(0.0, -4.5);
    car.vel = Vec2::new(26.0, 8.5);
    car.angular_vel = 0.85;
    let dt = 1.0 / 120.0;

    step_car(&mut car, CarInput::default(), &track, &params, dt);
    let initial_slip_deg = car.rear_slip_angle.abs().to_degrees();
    assert!(
        initial_slip_deg > 18.0,
        "Expected initial oversteer slip (>18 deg), got {initial_slip_deg:.1} deg"
    );

    for _ in 0..144 {
        step_car(&mut car, CarInput::default(), &track, &params, dt);
    }

    let final_lat = track.project_point(car.pos).lateral.abs();
    let recovered_slip_deg = car.rear_slip_angle.abs().to_degrees();
    assert!(
        final_lat < 12.0,
        "Car should recover on track without hitting barrier, got lateral {final_lat:.2} m"
    );
    assert!(
        recovered_slip_deg < 4.5,
        "Lifting throttle and straightening should recover rear (<4.5 deg), got {recovered_slip_deg:.1} deg"
    );
    assert!(
        car.angular_vel.abs() < 0.25,
        "Yaw rate should settle after recovery (<0.25 rad/s), got {:.2}",
        car.angular_vel
    );
}

#[test]
fn audio_telemetry_fields_populate_correctly() {
    let track = Track::stuttgart_cup_ring();
    let params = CarParams::default();
    let mut car = CarState::at_start(&track);
    let dt = 1.0 / 120.0;

    // Start on grid: asphalt under all 4 wheels, zero throttle, zero wall impact.
    assert_eq!(car.throttle, 0.0);
    assert_eq!(car.wall_impact, 0.0);
    assert_eq!(car.wheel_surfaces, [SurfaceType::Asphalt; 4]);

    // Step with clamped throttle > 1.0 to verify clamping and asphalt surface tracking.
    step_car(
        &mut car,
        CarInput {
            throttle: 1.5,
            brake: 0.0,
            steer: 0.0,
        },
        &track,
        &params,
        dt,
    );
    assert!((car.throttle - 1.0).abs() < 1e-6);
    assert_eq!(car.wall_impact, 0.0);
    assert_eq!(car.wheel_surfaces, [SurfaceType::Asphalt; 4]);

    // Place car off-track and drive into outer barrier to verify wheel_surfaces and wall_impact.
    let sample = &track.samples[0];
    car.pos = sample.pos + sample.normal * (sample.left_barrier_offset - 0.8);
    car.vel = sample.normal * 12.0;
    step_car(&mut car, CarInput::default(), &track, &params, dt);
    assert!(
        car.wall_impact > 5.0,
        "Expected wall_impact > 5.0 m/s on barrier hit, got {}",
        car.wall_impact
    );
    assert!(
        car.wheel_surfaces
            .iter()
            .any(|&s| s != SurfaceType::Asphalt),
        "Expected off-asphalt wheel surfaces near barrier, got {:?}",
        car.wheel_surfaces
    );

    // Next step with no barrier collision clears wall_impact back to 0.0.
    car.pos = sample.pos;
    car.vel = sample.tangent * 10.0;
    step_car(&mut car, CarInput::default(), &track, &params, dt);
    assert_eq!(car.wall_impact, 0.0);
}

#[test]
fn uphill_slows_acceleration_and_crest_unloads_car() {
    let track = Track::stuttgart_cup_ring();
    let params = CarParams::default();
    let dt = 1.0 / 120.0;

    // Find steepest uphill sample and steepest downhill sample.
    let uphill_s = track
        .samples
        .iter()
        .max_by(|a, b| a.grade.partial_cmp(&b.grade).unwrap())
        .unwrap();
    let downhill_s = track
        .samples
        .iter()
        .min_by(|a, b| a.grade.partial_cmp(&b.grade).unwrap())
        .unwrap();
    assert!(uphill_s.grade > 0.04);
    assert!(downhill_s.grade < -0.04);

    let run_half_sec = |s: &crate::track::TrackSample| -> CarState {
        let mut car = CarState::at_start(&track);
        car.pos = s.pos;
        car.heading = (-s.tangent.y).atan2(s.tangent.x);
        car.vel = s.tangent * 25.0;
        for _ in 0..60 {
            step_car(
                &mut car,
                CarInput {
                    throttle: 1.0,
                    brake: 0.0,
                    steer: 0.0,
                },
                &track,
                &params,
                dt,
            );
        }
        car
    };

    let car_up = run_half_sec(uphill_s);
    let car_down = run_half_sec(downhill_s);
    assert!(
        car_down.speed_kmh > car_up.speed_kmh + 1.5,
        "Downhill ({:.1} km/h) should accelerate faster than uphill ({:.1} km/h)",
        car_down.speed_kmh,
        car_up.speed_kmh
    );
    assert!(
        car_up.road_pitch > 0.02,
        "Expected positive road_pitch uphill"
    );
    assert!(
        car_down.road_pitch < -0.02,
        "Expected negative road_pitch downhill"
    );

    // Crest sample (minimum vertical_curvature < 0) should unload vertical_load_factor < 1.0 at speed.
    let crest_s = track
        .samples
        .iter()
        .min_by(|a, b| {
            a.vertical_curvature
                .partial_cmp(&b.vertical_curvature)
                .unwrap()
        })
        .unwrap();
    assert!(crest_s.vertical_curvature < -0.001);
    let mut car_crest = CarState::at_start(&track);
    car_crest.pos = crest_s.pos;
    car_crest.heading = (-crest_s.tangent.y).atan2(crest_s.tangent.x);
    car_crest.vel = crest_s.tangent * 42.0;
    step_car(&mut car_crest, CarInput::default(), &track, &params, dt);
    assert!(
        car_crest.vertical_load_factor < 0.96,
        "Expected crest unloading (<0.96), got {:.3}",
        car_crest.vertical_load_factor
    );
}

#[test]
fn slide_stability_param_controls_oversteer_yaw_damping() {
    let track = Track::test_pad();
    let default_params = CarParams::default();
    let loose_params = CarParams {
        slide_stability: 0.0,
        ..default_params.clone()
    };
    let dt = 1.0 / 120.0;
    let input = CarInput {
        throttle: 1.0,
        brake: 0.0,
        steer: 1.0,
    };

    let mut car_default = CarState::at_start(&track);
    let mut car_loose = CarState::at_start(&track);
    car_default.vel = Vec2::new(29.0, 0.0);
    car_loose.vel = Vec2::new(29.0, 0.0);

    for _ in 0..90 {
        step_car(&mut car_default, input, &track, &default_params, dt);
        step_car(&mut car_loose, input, &track, &loose_params, dt);
    }

    assert!(
        car_loose.angular_vel.abs() > car_default.angular_vel.abs() + 0.1,
        "Expected slide_stability=0.0 to allow stronger yaw rate ({:.3}) than default ({:.3})",
        car_loose.angular_vel.abs(),
        car_default.angular_vel.abs()
    );
    let _ = CAR_HALF_LENGTH;
}
