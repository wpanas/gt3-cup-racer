//! Persistent grass and gravel wheel-rut ribbon pools and sync system.

use bevy::prelude::*;
use sim::{CarParams, CarState, SurfaceType, Track};

use crate::{SimSessionResource, VisualSyncState};

use super::ClearEffects;
use super::ring_mesh::{QuadRingBuffer, ribbon_quad_corners_sloped};

const MAX_TERRAIN_TRACK_QUADS: usize = 8192;
const GRASS_TRACK_Y: f32 = -0.038;
const GRAVEL_TRACK_Y: f32 = -0.006;
const MIN_TRACK_SEGMENT_LEN: f32 = 0.45;
const MAX_TRACK_SEGMENT_LEN: f32 = 4.0;
const GRASS_TRACK_WIDTHS: (f32, f32) = (0.28, 0.32);
const GRAVEL_TRACK_WIDTHS: (f32, f32) = (0.32, 0.36);

#[derive(Clone, Copy, Debug)]
struct WheelTrackAnchor {
    pos: Vec2,
    y: f32,
    surface: SurfaceType,
    right: Option<Vec2>,
}

/// Persistent ring-buffer pool for grass and gravel wheel ribbon tracks.
#[derive(Resource)]
pub struct TerrainTrackPool {
    grass: QuadRingBuffer,
    gravel: QuadRingBuffer,
    wheel_anchors: [Option<WheelTrackAnchor>; 4],
}

fn spawn_layer(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    color: Color,
    roughness: f32,
    reflectance: f32,
) -> QuadRingBuffer {
    let mat = materials.add(StandardMaterial {
        base_color: color,
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: roughness,
        reflectance,
        ..default()
    });
    QuadRingBuffer::spawn(commands, meshes, mat, MAX_TERRAIN_TRACK_QUADS, false)
}

/// Spawns grass and gravel track layers and inserts [`TerrainTrackPool`].
pub(super) fn spawn_terrain_tracks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let grass = spawn_layer(
        commands,
        meshes,
        materials,
        Color::srgba(0.20, 0.17, 0.09, 0.72),
        0.98,
        0.04,
    );
    let gravel = spawn_layer(
        commands,
        meshes,
        materials,
        Color::srgba(0.36, 0.30, 0.20, 0.72),
        0.99,
        0.03,
    );
    commands.insert_resource(TerrainTrackPool {
        grass,
        gravel,
        wheel_anchors: [None; 4],
    });
}

/// Updates persistent grass and gravel wheel ribbon tracks for all four wheels.
pub fn update_terrain_tracks(
    car: &CarState,
    params: &CarParams,
    track: &Track,
    pool: &mut TerrainTrackPool,
    meshes: &mut Assets<Mesh>,
) {
    let wheels = car.wheel_positions(params);
    for (wi, &wpos) in wheels.iter().enumerate() {
        let proj = track.project_point(wpos);
        let surface = proj.surface;
        let (y_off, widths) = match surface {
            SurfaceType::Grass => (GRASS_TRACK_Y, GRASS_TRACK_WIDTHS),
            SurfaceType::Gravel => (GRAVEL_TRACK_Y, GRAVEL_TRACK_WIDTHS),
            SurfaceType::Asphalt | SurfaceType::Curb => {
                pool.wheel_anchors[wi] = None;
                continue;
            }
        };
        let curr_y = proj.elevation + y_off;
        let half_width = if wi < 2 { widths.0 } else { widths.1 } * 0.5;

        match pool.wheel_anchors[wi] {
            Some(prev) if prev.surface == surface => {
                let delta = wpos - prev.pos;
                let dist = delta.length();
                if dist > MAX_TRACK_SEGMENT_LEN {
                    pool.wheel_anchors[wi] = Some(WheelTrackAnchor {
                        pos: wpos,
                        y: curr_y,
                        surface,
                        right: None,
                    });
                } else if dist >= MIN_TRACK_SEGMENT_LEN {
                    let fwd = delta / dist;
                    let right = Vec2::new(-fwd.y, fwd.x);
                    let right0 = match prev.right {
                        Some(r) if r.dot(right) >= 0.2 => r,
                        _ => right,
                    };
                    let corners = ribbon_quad_corners_sloped(
                        prev.pos, prev.y, wpos, curr_y, right0, right, half_width,
                    );
                    let layer = match surface {
                        SurfaceType::Grass => &mut pool.grass,
                        SurfaceType::Gravel => &mut pool.gravel,
                        SurfaceType::Asphalt | SurfaceType::Curb => unreachable!(),
                    };
                    layer.stamp(meshes, corners);
                    pool.wheel_anchors[wi] = Some(WheelTrackAnchor {
                        pos: wpos,
                        y: curr_y,
                        surface,
                        right: Some(right),
                    });
                }
            }
            _ => {
                pool.wheel_anchors[wi] = Some(WheelTrackAnchor {
                    pos: wpos,
                    y: curr_y,
                    surface,
                    right: None,
                });
            }
        }
    }
}

/// Bevy system synchronizing grass and gravel wheel tracks from the interpolated display car.
pub fn sync_terrain_tracks_system(
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    mut pool: ResMut<TerrainTrackPool>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    update_terrain_tracks(
        car,
        &session.0.params,
        &session.0.track,
        &mut pool,
        &mut meshes,
    );
}

/// Observer resetting wheel ribbon anchors on [`ClearEffects`] while preserving existing terrain tracks.
pub(super) fn on_clear_terrain_tracks(
    _event: On<ClearEffects>,
    pool: Option<ResMut<TerrainTrackPool>>,
) {
    if let Some(mut pool) = pool {
        pool.wheel_anchors = [None; 4];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::ring_mesh::count_active_quads;

    fn setup_terrain_world() -> (World, Track) {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.add_observer(on_clear_terrain_tracks);
        world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            world.resource_scope(|world, mut materials: Mut<Assets<StandardMaterial>>| {
                let mut commands = world.commands();
                spawn_terrain_tracks(&mut commands, &mut meshes, &mut materials);
            });
        });
        world.flush();
        (world, Track::stuttgart_cup_ring())
    }

    fn find_surface_point(track: &Track, target: SurfaceType) -> (Vec2, Vec2) {
        for s in &track.samples {
            for sign in [1.0f32, -1.0f32] {
                for offset in [
                    s.half_width + 2.0,
                    s.half_width + track.curb_width + 3.0,
                    s.barrier_offset_for_side(sign) + 5.0,
                ] {
                    let pt = s.pos + s.normal * (sign * offset);
                    if track.project_point(pt).surface == target {
                        return (pt, s.tangent);
                    }
                }
            }
        }
        panic!("Expected to find point on surface {target:?}");
    }

    fn step_terrain(world: &mut World, track: &Track, car: &CarState, params: &CarParams) {
        world.resource_scope(|world, mut pool: Mut<TerrainTrackPool>| {
            let mut meshes = world.resource_mut::<Assets<Mesh>>();
            update_terrain_tracks(car, params, track, &mut pool, &mut meshes);
        });
    }

    #[test]
    fn terrain_tracks_emit_and_persist_across_restart() {
        let (mut world, track) = setup_terrain_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);

        let (grass_pt, tangent) = find_surface_point(&track, SurfaceType::Grass);
        car.pos = grass_pt;
        car.heading = (-tangent.y).atan2(tangent.x);
        car.vel = tangent * 1.5;

        step_terrain(&mut world, &track, &car, &params);
        car.pos += tangent * 0.8;
        step_terrain(&mut world, &track, &car, &params);

        let grass_handle = world
            .resource::<TerrainTrackPool>()
            .grass
            .mesh_handle()
            .clone();
        let grass_quads_before = count_active_quads(&world, &grass_handle);
        assert!(
            grass_quads_before >= 4,
            "Expected >=4 grass track quads, got {grass_quads_before}"
        );

        let (gravel_pt, g_tangent) = find_surface_point(&track, SurfaceType::Gravel);
        car.pos = gravel_pt;
        car.heading = (-g_tangent.y).atan2(g_tangent.x);
        car.vel = g_tangent * 4.0;
        step_terrain(&mut world, &track, &car, &params);
        car.pos += g_tangent * 0.8;
        step_terrain(&mut world, &track, &car, &params);

        let gravel_handle = world
            .resource::<TerrainTrackPool>()
            .gravel
            .mesh_handle()
            .clone();
        let gravel_quads_before = count_active_quads(&world, &gravel_handle);
        assert!(
            gravel_quads_before >= 4,
            "Expected >=4 gravel track quads, got {gravel_quads_before}"
        );

        world.trigger(ClearEffects);
        world.flush();

        assert_eq!(
            count_active_quads(&world, &grass_handle),
            grass_quads_before,
            "Grass tracks must persist across restart"
        );
        assert_eq!(
            count_active_quads(&world, &gravel_handle),
            gravel_quads_before,
            "Gravel tracks must persist across restart"
        );
        assert!(
            world
                .resource::<TerrainTrackPool>()
                .wheel_anchors
                .iter()
                .all(Option::is_none),
            "Wheel anchors must reset on restart"
        );

        car.pos = gravel_pt;
        step_terrain(&mut world, &track, &car, &params);
        car.pos = gravel_pt + g_tangent * 10.0;
        step_terrain(&mut world, &track, &car, &params);
        assert_eq!(
            count_active_quads(&world, &gravel_handle),
            gravel_quads_before,
            "Teleporting > MAX_TRACK_SEGMENT_LEN should reset anchor instead of stretching a quad"
        );
    }
}
