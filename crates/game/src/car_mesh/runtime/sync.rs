//! Per-frame player and ghost car transforms, wheel spin, brake glow, and exhaust flames.

use bevy::prelude::*;
use sim::{CarState, GhostSample};

const DEFAULT_WHEEL_RADIUS: f32 = 0.34;
use super::components::{
    BrakeGlowDecal, BrakeGlowLight, BrakeLightMaterial, CarBodyTilt, ExhaustFlame, FrontWheelPivot,
    GhostCarRoot, GhostCarTilt, PlayerCarRoot, WheelSpin,
};
use super::materials::{BRAKE_GLOW_INTENSITY, apply_brake_lens_colors};

fn update_exhaust_flame_timer(brake_mat: &mut BrakeLightMaterial, car: &CarState, dt: f32) -> f32 {
    let downshift = car.gear < brake_mat.last_gear && car.speed_kmh > 30.0;
    let lift_pop = brake_mat.last_throttle > 0.65 && car.throttle < 0.1 && car.rpm > 4800.0;
    if downshift || lift_pop {
        brake_mat.flame_timer = 0.12;
    } else {
        brake_mat.flame_timer = (brake_mat.flame_timer - dt).max(0.0);
    }
    brake_mat.last_gear = car.gear;
    brake_mat.last_throttle = car.throttle;
    (brake_mat.flame_timer / 0.12).clamp(0.0, 1.0)
}

pub fn sync_player_car(
    car: &CarState,
    dt: f32,
    mut queries: ParamSet<(
        Query<(&mut Transform, &mut BrakeLightMaterial), With<PlayerCarRoot>>,
        Query<&mut Transform, With<CarBodyTilt>>,
        Query<(&mut Transform, &FrontWheelPivot)>,
        Query<(&mut Transform, &mut WheelSpin)>,
        Query<&mut PointLight, With<BrakeGlowLight>>,
        Query<(&mut Transform, &mut Visibility), With<BrakeGlowDecal>>,
        Query<&mut Transform, With<ExhaustFlame>>,
    )>,
    materials: &mut Assets<StandardMaterial>,
) {
    let mut braking_changed = false;
    let mut glow_intensity = BRAKE_GLOW_INTENSITY;
    let mut wheel_radius = DEFAULT_WHEEL_RADIUS;
    let mut flame_pulse = 0.0f32;
    for (mut transform, mut brake_mat) in queries.p0().iter_mut() {
        transform.translation = Vec3::new(car.pos.x, car.elevation, car.pos.y);
        transform.rotation = Quat::from_rotation_y(car.heading)
            * Quat::from_rotation_z(car.road_pitch)
            * Quat::from_rotation_x(car.road_roll);
        glow_intensity = brake_mat.glow_intensity;
        wheel_radius = brake_mat.wheel_radius;
        flame_pulse = update_exhaust_flame_timer(&mut brake_mat, car, dt);

        if car.is_braking != brake_mat.last_braking {
            brake_mat.last_braking = car.is_braking;
            braking_changed = true;
            if let Some(mut mat) = materials.get_mut(&brake_mat.handle) {
                apply_brake_lens_colors(
                    &mut mat,
                    car.is_braking,
                    brake_mat.off_base,
                    brake_mat.off_emissive,
                    brake_mat.on_base,
                    brake_mat.on_emissive,
                );
            }
        }
    }

    if braking_changed {
        for mut light in queries.p4().iter_mut() {
            light.intensity = if car.is_braking { glow_intensity } else { 0.0 };
        }
        let (decal_scale, decal_vis) = if car.is_braking {
            (Vec3::ONE, Visibility::Inherited)
        } else {
            (Vec3::ZERO, Visibility::Hidden)
        };
        for (mut tf, mut vis) in queries.p5().iter_mut() {
            tf.scale = decal_scale;
            *vis = decal_vis;
        }
    }

    let flame_scale = if flame_pulse > 0.01 {
        Vec3::new(
            0.75 + 0.45 * flame_pulse,
            0.7 + 0.75 * flame_pulse,
            0.75 + 0.45 * flame_pulse,
        )
    } else {
        Vec3::ZERO
    };
    for mut flame_tf in queries.p6().iter_mut() {
        flame_tf.scale = flame_scale;
    }

    for mut tilt in queries.p1().iter_mut() {
        tilt.rotation = Quat::from_rotation_z(car.pitch) * Quat::from_rotation_x(car.roll);
    }

    for (mut wheel_tf, pivot) in queries.p2().iter_mut() {
        wheel_tf.rotation = Quat::from_rotation_y(pivot.base_yaw + car.steer_angle);
    }

    let forward_speed = car.vel.dot(car.forward());
    let delta_spin = -(forward_speed / wheel_radius.max(0.10)) * dt;
    for (mut spin_tf, mut spin) in queries.p3().iter_mut() {
        spin.angle = (spin.angle + delta_spin).rem_euclid(std::f32::consts::TAU);
        spin_tf.rotation = Quat::from_rotation_z(spin.angle);
    }
}

pub fn sync_ghost_car(
    ghost_pose: Option<GhostSample>,
    mut queries: ParamSet<(
        Query<(&mut Transform, &mut Visibility), With<GhostCarRoot>>,
        Query<&mut Transform, With<GhostCarTilt>>,
    )>,
) {
    for (mut transform, mut vis) in queries.p0().iter_mut() {
        if let Some(sample) = ghost_pose {
            *vis = Visibility::Inherited;
            transform.translation = Vec3::new(sample.x, sample.y, sample.z);
            transform.rotation = Quat::from_rotation_y(sample.heading)
                * Quat::from_rotation_z(sample.road_pitch)
                * Quat::from_rotation_x(sample.road_roll);
        } else {
            *vis = Visibility::Hidden;
        }
    }
    if let Some(sample) = ghost_pose {
        for mut tilt in queries.p1().iter_mut() {
            tilt.rotation =
                Quat::from_rotation_z(sample.pitch) * Quat::from_rotation_x(sample.roll);
        }
    }
}

/// Aligns a newly spawned player car to the current car pose while paused or in countdown.
pub fn sync_spawned_player_pose_system(
    session: Res<crate::SimSessionResource>,
    visual: Res<crate::VisualSyncState>,
    added_player: Query<(), Added<PlayerCarRoot>>,
    player_queries: ParamSet<(
        Query<(&mut Transform, &mut BrakeLightMaterial), With<PlayerCarRoot>>,
        Query<&mut Transform, With<CarBodyTilt>>,
        Query<(&mut Transform, &FrontWheelPivot)>,
        Query<(&mut Transform, &mut WheelSpin)>,
        Query<&mut PointLight, With<BrakeGlowLight>>,
        Query<(&mut Transform, &mut Visibility), With<BrakeGlowDecal>>,
        Query<&mut Transform, With<ExhaustFlame>>,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !added_player.is_empty() {
        let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
        sync_player_car(car, 0.0, player_queries, &mut materials);
    }
}

/// Aligns a newly spawned ghost car to the current ghost pose while paused or in countdown.
pub fn sync_spawned_ghost_pose_system(
    session: Res<crate::SimSessionResource>,
    added_ghost: Query<(), Added<GhostCarRoot>>,
    ghost_queries: ParamSet<(
        Query<(&mut Transform, &mut Visibility), With<GhostCarRoot>>,
        Query<&mut Transform, With<GhostCarTilt>>,
    )>,
) {
    if !added_ghost.is_empty() {
        sync_ghost_car(session.0.ghost_pose(), ghost_queries);
    }
}

#[cfg(test)]
mod tests {
    use super::super::ghost::spawn_ghost_car;
    use super::super::spawn::spawn_player_car;
    use super::*;
    use bevy::camera::visibility::NoFrustumCulling;
    use sim::CarParams;

    #[derive(Resource)]
    struct TestCar(CarState);

    #[derive(Resource)]
    struct TestGhost(Option<GhostSample>);

    fn sync_test_system(
        car: Res<TestCar>,
        queries: ParamSet<(
            Query<(&mut Transform, &mut BrakeLightMaterial), With<PlayerCarRoot>>,
            Query<&mut Transform, With<CarBodyTilt>>,
            Query<(&mut Transform, &FrontWheelPivot)>,
            Query<(&mut Transform, &mut WheelSpin)>,
            Query<&mut PointLight, With<BrakeGlowLight>>,
            Query<(&mut Transform, &mut Visibility), With<BrakeGlowDecal>>,
            Query<&mut Transform, With<ExhaustFlame>>,
        )>,
        mut materials: ResMut<Assets<StandardMaterial>>,
    ) {
        sync_player_car(&car.0, 1.0 / 60.0, queries, &mut materials);
    }

    fn sync_ghost_test_system(
        ghost: Res<TestGhost>,
        queries: ParamSet<(
            Query<(&mut Transform, &mut Visibility), With<GhostCarRoot>>,
            Query<&mut Transform, With<GhostCarTilt>>,
        )>,
    ) {
        sync_ghost_car(ghost.0, queries);
    }

    use super::super::super::assets::{CarGlbAsset, CarModelAssets};
    use super::super::super::design::CarModelId;

    fn setup_sync_world() -> World {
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
    fn brake_glow_decals_stay_visible_and_toggle_via_scale() {
        let mut world = setup_sync_world();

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
                    .expect("loaded");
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

        let mut decals = world.query_filtered::<(
            &Transform,
            &Visibility,
            Option<&NoFrustumCulling>,
        ), With<BrakeGlowDecal>>();
        let initial: Vec<_> = decals.iter(&world).collect();
        assert_eq!(initial.len(), 1, "expected 1 BrakeGlowDecal entity");
        for (tf, vis, no_cull) in initial {
            assert_eq!(tf.scale, Vec3::ZERO);
            assert_eq!(*vis, Visibility::Hidden);
            assert!(no_cull.is_some(), "expected NoFrustumCulling on decal");
        }

        let mut car = CarState::at_start(&sim::Track::stuttgart_cup_ring());
        car.is_braking = true;
        world.insert_resource(TestCar(car));

        let mut sync_schedule = Schedule::default();
        sync_schedule.add_systems(sync_test_system);
        sync_schedule.run(&mut world);

        let mut decals = world.query_filtered::<(&Transform, &Visibility), With<BrakeGlowDecal>>();
        for (tf, vis) in decals.iter(&world) {
            assert_eq!(tf.scale, Vec3::ONE);
            assert_eq!(*vis, Visibility::Inherited);
        }

        world.resource_mut::<TestCar>().0.is_braking = false;
        sync_schedule.run(&mut world);

        let mut decals = world.query_filtered::<(&Transform, &Visibility), With<BrakeGlowDecal>>();
        for (tf, vis) in decals.iter(&world) {
            assert_eq!(tf.scale, Vec3::ZERO);
            assert_eq!(*vis, Visibility::Hidden);
        }
    }

    #[test]
    fn exhaust_flame_activates_on_downshift_and_decays() {
        let mut world = setup_sync_world();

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
                    .expect("loaded");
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

        let mut car = CarState::at_start(&sim::Track::stuttgart_cup_ring());
        car.gear = 3;
        car.speed_kmh = 120.0;
        world.insert_resource(TestCar(car));

        let mut sync_schedule = Schedule::default();
        sync_schedule.add_systems(sync_test_system);
        sync_schedule.run(&mut world);

        // Downshift from 3 -> 2 at speed triggers backfire flame.
        world.resource_mut::<TestCar>().0.gear = 2;
        sync_schedule.run(&mut world);

        let mut flames = world.query_filtered::<&Transform, With<ExhaustFlame>>();
        let active: Vec<_> = flames.iter(&world).collect();
        assert_eq!(active.len(), 2);
        for tf in active {
            assert!(tf.scale.x > 0.5, "expected flame cone scaled up");
        }
    }

    #[test]
    fn ghost_car_sync_toggles_visibility_and_updates_pose() {
        let mut world = setup_sync_world();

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
                    .expect("loaded");
                spawn_ghost_car(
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

        let sample = GhostSample {
            t: 1.0,
            s: 25.0,
            x: 12.5,
            y: 0.5,
            z: -3.2,
            heading: 0.4,
            pitch: 0.02,
            roll: -0.03,
            road_pitch: 0.01,
            road_roll: 0.0,
            steer: 0.0,
            braking: false,
        };
        world.insert_resource(TestGhost(Some(sample)));

        let mut sync_schedule = Schedule::default();
        sync_schedule.add_systems(sync_ghost_test_system);
        sync_schedule.run(&mut world);

        let mut roots = world.query_filtered::<(&Transform, &Visibility), With<GhostCarRoot>>();
        let (tf, vis) = roots.single(&world).expect("single GhostCarRoot");
        assert_eq!(*vis, Visibility::Inherited);
        assert_eq!(tf.translation, Vec3::new(12.5, 0.5, -3.2));

        world.resource_mut::<TestGhost>().0 = None;
        sync_schedule.run(&mut world);
        let mut roots = world.query_filtered::<&Visibility, With<GhostCarRoot>>();
        assert_eq!(
            *roots.single(&world).expect("single GhostCarRoot"),
            Visibility::Hidden
        );
    }
}
