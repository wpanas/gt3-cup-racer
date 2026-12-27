//! Grandstand jumbotron pulse and batched crowd, flag, and camera-flash animation systems.

use bevy::prelude::*;

use super::{
    batch::{
        FlashBatchItem, GrandstandFlagsBatch, GrandstandFlashesBatch, rebuild_flashes_mesh,
        update_flags_mesh_vertices,
    },
    hash_u32,
    placement::finish_approach_hype,
};
use crate::{SimSessionResource, VisualSyncState};

/// Shared material handles for runtime grandstand screen updates.
#[derive(Resource)]
pub struct GrandstandAnimState {
    pub screen_mat: Handle<StandardMaterial>,
}

/// Batched spectator phase group that bobs/cheers as cars pass or set best laps.
#[derive(Component)]
pub struct CrowdWaveGroup {
    pub base_y: f32,
    pub phase: f32,
    pub stand_center: Vec2,
}

pub(super) fn excitement_at(
    car_pos: Vec2,
    stand_center: Vec2,
    speed_factor: f32,
    celebration: f32,
    finish_hype: f32,
) -> f32 {
    let dist = car_pos.distance(stand_center);
    let prox = (1.0 - (dist - 14.0) / 55.0).clamp(0.0, 1.0);
    let hype_boost = if prox > 0.05 { finish_hype * 0.9 } else { 0.0 };
    (prox * (0.35 + 0.65 * speed_factor))
        .max(celebration)
        .max(hype_boost)
}

pub(super) fn crowd_bob_y(base_y: f32, phase: f32, t: f32, exc: f32) -> f32 {
    let amp = 0.035 + 0.145 * exc;
    let freq = 2.6 + 3.8 * exc;
    base_y + amp * (t * freq + phase).sin().abs()
}

pub(super) fn flag_sway_rotation(base_rot: Quat, phase: f32, t: f32, exc: f32) -> Quat {
    let sway_freq = 3.2 + 4.5 * exc;
    let yaw_sway = (0.14 + 0.28 * exc) * (t * sway_freq + phase).sin();
    let roll_sway = (0.06 + 0.14 * exc) * (t * sway_freq * 1.3 + phase).cos();
    base_rot * Quat::from_euler(EulerRot::YXZ, yaw_sway, 0.0, roll_sway)
}

/// Steps a single flash item's cooldown/duration state; returns `true` if `active` toggled.
pub(super) fn step_camera_flash_item(flash: &mut FlashBatchItem, dt: f32, exc: f32) -> bool {
    if flash.active_left > 0.0 {
        flash.active_left -= dt;
        if flash.active_left <= 0.0 {
            flash.active = false;
            return true;
        }
        return false;
    }

    flash.cooldown -= dt;
    if flash.cooldown <= 0.0 {
        flash.rng_state = hash_u32(flash.rng_state.wrapping_add(1));
        let rand_01 = (flash.rng_state & 0xFFFF) as f32 / 65535.0;
        flash.active_left = 0.075;
        let base_wait = 1.6 - 1.35 * exc;
        flash.cooldown = (0.18 + rand_01 * base_wait).max(0.14);
        flash.active = true;
        return true;
    }
    false
}

pub(super) fn jumbotron_screen_colors(
    new_best_timer: f32,
    invalid_timer: f32,
    finish_hype: f32,
    t: f32,
) -> (Color, LinearRgba) {
    if new_best_timer > 0.0 {
        let pulse = 0.65 + 0.35 * (t * 14.0).sin().abs();
        (
            Color::srgb(1.0, 0.84, 0.22),
            LinearRgba::rgb(6.0 * pulse, 4.4 * pulse, 0.7 * pulse),
        )
    } else if invalid_timer > 0.0 {
        let pulse = 0.65 + 0.35 * (t * 12.0).sin().abs();
        (
            Color::srgb(1.0, 0.26, 0.18),
            LinearRgba::rgb(5.2 * pulse, 0.8 * pulse, 0.4 * pulse),
        )
    } else if finish_hype > 0.25 {
        let pulse = 0.72 + 0.28 * (t * 9.0).sin().abs();
        (
            Color::srgb(0.25 + 0.70 * finish_hype, 0.95, 0.35),
            LinearRgba::rgb(
                (1.6 + 3.6 * finish_hype) * pulse,
                (3.8 + 1.4 * finish_hype) * pulse,
                1.1 * pulse,
            ),
        )
    } else {
        let wave = 0.5 + 0.5 * (t * 1.4).sin();
        (
            Color::srgb(0.20 + 0.35 * wave, 0.84 - 0.30 * wave, 1.0 - 0.25 * wave),
            LinearRgba::rgb(1.2 + 1.8 * wave, 3.2 - 1.2 * wave, 4.6 - 1.4 * wave),
        )
    }
}

/// Animates crowd wave/cheering, batched team flags, batched camera flashes, and jumbotron screens.
pub fn sync_grandstands_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    anim_state: Option<Res<GrandstandAnimState>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut crowd_q: Query<(&mut Transform, &CrowdWaveGroup)>,
    flags_q: Query<&GrandstandFlagsBatch>,
    mut flashes_q: Query<(&mut GrandstandFlashesBatch, &mut Visibility)>,
) {
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    let car_pos = Vec2::new(car.pos.x, car.pos.y);
    let speed_factor = (car.vel.length() / 45.0).clamp(0.0, 1.0);
    let celebration = (session.0.new_best_flash_timer / 2.5).clamp(0.0, 1.0);
    let finish_hype = finish_approach_hype(&session.0);
    let t = time.elapsed_secs();
    let dt = time.delta_secs();

    for (mut tf, group) in &mut crowd_q {
        let exc = excitement_at(
            car_pos,
            group.stand_center,
            speed_factor,
            celebration,
            finish_hype,
        );
        tf.translation.y = crowd_bob_y(group.base_y, group.phase, t, exc);
    }

    for flags in &flags_q {
        if let Some(mut mesh) = meshes.get_mut(&flags.mesh) {
            update_flags_mesh_vertices(
                &mut mesh,
                &flags.template_pos,
                &flags.template_norm,
                &flags.items,
                |item| {
                    let exc = excitement_at(
                        car_pos,
                        item.stand_center,
                        speed_factor,
                        celebration,
                        finish_hype,
                    );
                    flag_sway_rotation(item.base_rot, item.phase, t, exc)
                },
            );
        }
    }

    for (mut flashes, mut vis) in &mut flashes_q {
        let mut changed = false;
        for item in &mut flashes.items {
            let exc = excitement_at(
                car_pos,
                item.stand_center,
                speed_factor,
                celebration,
                finish_hype,
            );
            changed |= step_camera_flash_item(item, dt, exc);
        }
        if changed && let Some(mut mesh) = meshes.get_mut(&flashes.mesh) {
            let has_geometry = rebuild_flashes_mesh(&mut mesh, &flashes.template, &flashes.items);
            flashes.has_geometry = has_geometry;
            let target = if has_geometry {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if *vis != target {
                *vis = target;
            }
        }
    }

    if let Some(state) = anim_state
        && let Some(mut mat) = materials.get_mut(&state.screen_mat)
    {
        let (base_color, emissive) = jumbotron_screen_colors(
            session.0.new_best_flash_timer,
            session.0.lap_invalid_flash_timer,
            finish_hype,
            t,
        );
        mat.base_color = base_color;
        mat.emissive = emissive;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excitement_and_crowd_bob_respond_to_proximity_and_celebration() {
        let stand = Vec2::new(8.0, -148.5);
        let far = excitement_at(Vec2::new(0.0, 0.0), stand, 1.0, 0.0, 0.0);
        let near = excitement_at(Vec2::new(8.0, -135.0), stand, 1.0, 0.0, 0.0);
        let celeb = excitement_at(Vec2::new(0.0, 0.0), stand, 0.0, 0.9, 0.0);
        assert_eq!(far, 0.0);
        assert!((near - 1.0).abs() < 1e-5);
        assert!((celeb - 0.9).abs() < 1e-5);

        let y_idle = crowd_bob_y(1.0, 0.3, 0.5, 0.0);
        let y_excited = crowd_bob_y(1.0, 0.3, 0.5, 1.0);
        assert!(y_idle >= 1.0);
        assert!(y_excited >= 1.0);

        let rot_a = flag_sway_rotation(Quat::IDENTITY, 0.0, 0.4, 0.0);
        let rot_b = flag_sway_rotation(Quat::IDENTITY, 0.0, 0.4, 1.0);
        assert_ne!(rot_a, rot_b);
    }

    #[test]
    fn camera_flash_cycles_from_cooldown_to_active_and_back_to_inactive() {
        let mut flash = FlashBatchItem {
            base_tf: Transform::IDENTITY,
            stand_center: Vec2::ZERO,
            rng_state: 42,
            cooldown: 0.1,
            active_left: 0.0,
            active: false,
        };
        assert!(!step_camera_flash_item(&mut flash, 0.05, 0.5));
        assert!(!flash.active);
        assert!(step_camera_flash_item(&mut flash, 0.06, 0.5));
        assert!(flash.active);
        assert!(!step_camera_flash_item(&mut flash, 0.02, 0.5));
        assert!(flash.active);
        assert!(step_camera_flash_item(&mut flash, 0.08, 0.5));
        assert!(!flash.active);
    }

    #[test]
    fn jumbotron_screen_colors_cover_all_four_states() {
        let (best_col, best_em) = jumbotron_screen_colors(1.0, 0.0, 0.0, 0.5);
        assert!(best_em.red > best_em.blue);
        assert_eq!(best_col, Color::srgb(1.0, 0.84, 0.22));

        let (inv_col, inv_em) = jumbotron_screen_colors(0.0, 1.0, 0.0, 0.5);
        assert!(inv_em.red > inv_em.green);
        assert_eq!(inv_col, Color::srgb(1.0, 0.26, 0.18));

        let (_hype_col, hype_em) = jumbotron_screen_colors(0.0, 0.0, 0.8, 0.5);
        assert!(hype_em.green > 2.0);

        let (_idle_col, idle_em) = jumbotron_screen_colors(0.0, 0.0, 0.0, 0.5);
        assert!(idle_em.blue > idle_em.red);
    }

    #[test]
    fn sync_grandstands_system_updates_crowd_flags_and_flashes() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(SimSessionResource(sim::GameSession::new(
            sim::Track::stuttgart_cup_ring(),
            None,
        )));
        app.insert_resource(VisualSyncState::default());
        app.insert_resource(Assets::<Mesh>::default());
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.insert_resource(Assets::<Image>::default());
        app.add_systems(Update, sync_grandstands_system);

        {
            let world = app.world_mut();
            let track = sim::Track::stuttgart_cup_ring();
            world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
                world.resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
                    world.resource_scope(|world, mut images: Mut<Assets<Image>>| {
                        let mut commands = world.commands();
                        super::super::spawn_grandstands(
                            &mut commands,
                            &mut meshes,
                            &mut materials,
                            &mut images,
                            &track,
                        );
                    });
                });
            });
        }
        app.update();

        let world = app.world_mut();
        let flag_batches = world.query::<&GrandstandFlagsBatch>().iter(world).count();
        let flash_batches = world.query::<&GrandstandFlashesBatch>().iter(world).count();
        let crowd_groups = world.query::<&CrowdWaveGroup>().iter(world).count();
        assert_eq!(flag_batches, 1);
        assert_eq!(flash_batches, 1);
        assert_eq!(crowd_groups, 20);
        // Trigger flash firing on next tick.
        for mut flashes in world.query::<&mut GrandstandFlashesBatch>().iter_mut(world) {
            flashes.items[0].cooldown = 0.0;
        }
        app.world_mut()
            .resource_mut::<Time<()>>()
            .advance_by(std::time::Duration::from_millis(20));
        app.update();

        let world = app.world_mut();
        let flashes = world
            .query::<&GrandstandFlashesBatch>()
            .single(world)
            .expect("single flash batch");
        assert!(flashes.has_geometry);
    }
}
