use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use sim::{CarParams, CarState, SurfaceType, Track};

const MAX_SKIDMARKS: usize = 360;
const MAX_TERRAIN_TRACK_QUADS: usize = 8192;
const MAX_SMOKE_PUFFS: usize = 32;
const SMOKE_OPACITY_LEVELS: usize = 8;

const GRASS_TRACK_Y: f32 = -0.038;
const GRAVEL_TRACK_Y: f32 = -0.006;
const MIN_TRACK_SEGMENT_LEN: f32 = 0.45;
const MAX_TRACK_SEGMENT_LEN: f32 = 4.0;
const GRASS_TRACK_WIDTHS: (f32, f32) = (0.28, 0.32);
const GRAVEL_TRACK_WIDTHS: (f32, f32) = (0.32, 0.36);

#[derive(Component)]
pub struct SmokePuff {
    pub age: f32,
    pub max_age: f32,
    pub velocity: Vec3,
    pub opacity_bucket: u8,
}

#[derive(Clone)]
struct TerrainTrackLayer {
    mesh: Handle<Mesh>,
    cursor: usize,
}

#[derive(Clone, Copy, Debug)]
struct WheelTrackAnchor {
    pos: Vec2,
    surface: SurfaceType,
    right: Option<Vec2>,
}

#[derive(Resource)]
pub struct EffectsPool {
    skid_mesh: Handle<Mesh>,
    skid_cursor: usize,
    skid_cooldown: f32,
    grass_tracks: TerrainTrackLayer,
    gravel_tracks: TerrainTrackLayer,
    wheel_anchors: [Option<WheelTrackAnchor>; 4],
    smoke_entities: Vec<Entity>,
    smoke_palette: Vec<Handle<StandardMaterial>>,
    smoke_cursor: usize,
    smoke_cooldown: f32,
}

/// Builds a pre-allocated ring-buffer mesh of `max_quads` degenerate horizontal quads.
fn build_quad_ring_mesh(max_quads: usize) -> Mesh {
    let positions = vec![[0.0, -10.0, 0.0]; max_quads * 4];
    let normals = vec![[0.0, 1.0, 0.0]; max_quads * 4];
    let mut uvs = Vec::with_capacity(max_quads * 4);
    let mut indices = Vec::with_capacity(max_quads * 6);

    for i in 0..max_quads {
        let base = (i * 4) as u32;
        uvs.extend([[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]]);
        indices.extend([base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

fn spawn_terrain_track_layer(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    color: Color,
    roughness: f32,
    reflectance: f32,
) -> TerrainTrackLayer {
    let mesh = meshes.add(build_quad_ring_mesh(MAX_TERRAIN_TRACK_QUADS));
    let mat = materials.add(StandardMaterial {
        base_color: color,
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: roughness,
        reflectance,
        ..default()
    });
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(mat),
        Transform::default(),
        Visibility::Inherited,
        NotShadowCaster,
        NoFrustumCulling,
    ));
    TerrainTrackLayer { mesh, cursor: 0 }
}

pub fn setup_effects_pool(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let skid_mesh = meshes.add(build_quad_ring_mesh(MAX_SKIDMARKS));
    let skid_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.04, 0.04, 0.05, 0.62),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.95,
        ..default()
    });

    commands.spawn((
        Mesh3d(skid_mesh.clone()),
        MeshMaterial3d(skid_mat),
        Transform::default(),
        Visibility::Inherited,
        NotShadowCaster,
        NoFrustumCulling,
    ));

    let grass_tracks = spawn_terrain_track_layer(
        &mut commands,
        &mut meshes,
        &mut materials,
        Color::srgba(0.20, 0.17, 0.09, 0.72),
        0.98,
        0.04,
    );
    let gravel_tracks = spawn_terrain_track_layer(
        &mut commands,
        &mut meshes,
        &mut materials,
        Color::srgba(0.36, 0.30, 0.20, 0.72),
        0.99,
        0.03,
    );

    let smoke_palette: Vec<Handle<StandardMaterial>> = (0..SMOKE_OPACITY_LEVELS)
        .map(|b| {
            let alpha = ((b as f32 + 1.0) / SMOKE_OPACITY_LEVELS as f32) * 0.42;
            materials.add(StandardMaterial {
                base_color: Color::srgba(0.86, 0.88, 0.91, alpha),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 1.0,
                ..default()
            })
        })
        .collect();

    let smoke_mesh = meshes.add(
        Sphere::new(0.45)
            .mesh()
            .ico(1)
            .expect("ico(1) sphere mesh should succeed"),
    );
    let default_smoke_mat = smoke_palette[SMOKE_OPACITY_LEVELS - 1].clone();
    let mut smoke_entities = Vec::with_capacity(MAX_SMOKE_PUFFS);
    for _ in 0..MAX_SMOKE_PUFFS {
        let e = commands
            .spawn((
                SmokePuff {
                    age: 1.0,
                    max_age: 0.65,
                    velocity: Vec3::ZERO,
                    opacity_bucket: (SMOKE_OPACITY_LEVELS - 1) as u8,
                },
                Mesh3d(smoke_mesh.clone()),
                MeshMaterial3d(default_smoke_mat.clone()),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
                NotShadowReceiver,
            ))
            .id();
        smoke_entities.push(e);
    }

    commands.insert_resource(EffectsPool {
        skid_mesh,
        skid_cursor: 0,
        skid_cooldown: 0.0,
        grass_tracks,
        gravel_tracks,
        wheel_anchors: [None; 4],
        smoke_entities,
        smoke_palette,
        smoke_cursor: 0,
        smoke_cooldown: 0.0,
    });
}

pub fn clear_skidmarks(
    pool: &mut EffectsPool,
    meshes: &mut Assets<Mesh>,
    smoke_query: &mut Query<(&mut Visibility, &mut SmokePuff)>,
) {
    pool.skid_cursor = 0;
    pool.skid_cooldown = 0.0;
    pool.wheel_anchors = [None; 4];
    pool.smoke_cursor = 0;
    pool.smoke_cooldown = 0.0;

    if let Some(mut mesh) = meshes.get_mut(&pool.skid_mesh)
        && let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        positions.fill([0.0, -10.0, 0.0]);
    }

    for &e in &pool.smoke_entities {
        if let Ok((mut v, mut p)) = smoke_query.get_mut(e) {
            *v = Visibility::Hidden;
            p.age = p.max_age;
        }
    }
}

/// Stamps one quad into a terrain track ring-buffer mesh at the layer's current cursor.
fn stamp_terrain_quad(
    layer: &mut TerrainTrackLayer,
    meshes: &mut Assets<Mesh>,
    corners: [[f32; 3]; 4],
) {
    let quad_idx = layer.cursor;
    layer.cursor = (layer.cursor + 1) % MAX_TERRAIN_TRACK_QUADS;
    let base = quad_idx * 4;
    if let Some(mut mesh) = meshes.get_mut(&layer.mesh)
        && let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        && base + 3 < positions.len()
    {
        positions[base..base + 4].copy_from_slice(&corners);
    }
}

/// Updates persistent grass and gravel wheel ribbon tracks for all four wheels.
fn update_terrain_tracks(
    wheels: &[Vec2; 4],
    wheel_surfaces: &[SurfaceType; 4],
    pool: &mut EffectsPool,
    meshes: &mut Assets<Mesh>,
) {
    for (wi, (&wpos, &surface)) in wheels.iter().zip(wheel_surfaces.iter()).enumerate() {
        let (y, widths) = match surface {
            SurfaceType::Grass => (GRASS_TRACK_Y, GRASS_TRACK_WIDTHS),
            SurfaceType::Gravel => (GRAVEL_TRACK_Y, GRAVEL_TRACK_WIDTHS),
            SurfaceType::Asphalt | SurfaceType::Curb => {
                pool.wheel_anchors[wi] = None;
                continue;
            }
        };

        let half_width = if wi < 2 { widths.0 } else { widths.1 } * 0.5;

        match pool.wheel_anchors[wi] {
            Some(prev) if prev.surface == surface => {
                let delta = wpos - prev.pos;
                let dist = delta.length();
                if dist > MAX_TRACK_SEGMENT_LEN {
                    pool.wheel_anchors[wi] = Some(WheelTrackAnchor {
                        pos: wpos,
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
                    let corners = ribbon_quad_corners(prev.pos, wpos, right0, right, half_width, y);
                    let layer = match surface {
                        SurfaceType::Grass => &mut pool.grass_tracks,
                        SurfaceType::Gravel => &mut pool.gravel_tracks,
                        SurfaceType::Asphalt | SurfaceType::Curb => unreachable!(),
                    };
                    stamp_terrain_quad(layer, meshes, corners);
                    pool.wheel_anchors[wi] = Some(WheelTrackAnchor {
                        pos: wpos,
                        surface,
                        right: Some(right),
                    });
                }
            }
            _ => {
                pool.wheel_anchors[wi] = Some(WheelTrackAnchor {
                    pos: wpos,
                    surface,
                    right: None,
                });
            }
        }
    }
}

pub fn update_effects(
    dt: f32,
    car: &CarState,
    params: &CarParams,
    track: &Track,
    pool: &mut EffectsPool,
    meshes: &mut Assets<Mesh>,
    smoke_query: &mut Query<(
        &mut Transform,
        &mut Visibility,
        &mut SmokePuff,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    // Animate active tire smoke puffs using the shared opacity palette.
    for (mut tf, mut vis, mut puff, mut mat_handle) in smoke_query.iter_mut() {
        if puff.age < puff.max_age {
            puff.age += dt;
            let progress = (puff.age / puff.max_age).clamp(0.0, 1.0);
            if progress >= 1.0 {
                *vis = Visibility::Hidden;
                continue;
            }
            tf.translation += puff.velocity * dt;
            tf.scale = Vec3::splat(0.75 + progress * 2.1);
            let bucket = ((1.0 - progress) * (SMOKE_OPACITY_LEVELS as f32 - 0.001))
                .clamp(0.0, (SMOKE_OPACITY_LEVELS - 1) as f32) as u8;
            if bucket != puff.opacity_bucket {
                puff.opacity_bucket = bucket;
                mat_handle.0 = pool.smoke_palette[bucket as usize].clone();
            }
        }
    }

    let wheels = car.wheel_positions(params);
    let wheel_surfaces = wheels.map(|w| track.project_point(w).surface);
    update_terrain_tracks(&wheels, &wheel_surfaces, pool, meshes);

    let speed = car.vel.length();
    if speed < 3.0 {
        return;
    }

    let move_angle = (-car.vel.y).atan2(car.vel.x);

    // Stamp asphalt skidmarks into the single ring-buffer mesh under slipping legal-surface wheels.
    pool.skid_cooldown -= dt;
    if pool.skid_cooldown <= 0.0 && (car.rear_slip > 0.55 || car.front_slip > 0.62) {
        pool.skid_cooldown = 0.025;
        let wheel_indices = if car.rear_slip > 0.55 && car.front_slip > 0.62 {
            [0usize, 1, 2, 3].as_slice()
        } else if car.rear_slip > 0.55 {
            [2usize, 3].as_slice()
        } else {
            [0usize, 1].as_slice()
        };

        if let Some(mut mesh) = meshes.get_mut(&pool.skid_mesh)
            && let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        {
            for &wi in wheel_indices {
                if !wheel_surfaces[wi].is_legal_track() {
                    continue;
                }
                let quad_idx = pool.skid_cursor;
                pool.skid_cursor = (pool.skid_cursor + 1) % MAX_SKIDMARKS;
                let base = quad_idx * 4;
                if base + 3 < positions.len() {
                    let corners = skid_quad_corners(wheels[wi], move_angle);
                    positions[base..base + 4].copy_from_slice(&corners);
                }
            }
        }
    }

    // Spawn tire smoke when rear tires break loose significantly.
    pool.smoke_cooldown -= dt;
    if pool.smoke_cooldown <= 0.0 && car.rear_slip > 0.95 {
        pool.smoke_cooldown = 0.045;
        let initial_bucket = (SMOKE_OPACITY_LEVELS - 1) as u8;
        let initial_mat = pool.smoke_palette[initial_bucket as usize].clone();
        for wi in [2usize, 3] {
            let e = pool.smoke_entities[pool.smoke_cursor];
            pool.smoke_cursor = (pool.smoke_cursor + 1) % MAX_SMOKE_PUFFS;
            if let Ok((mut tf, mut vis, mut puff, mut mat_handle)) = smoke_query.get_mut(e) {
                let wpos = wheels[wi];
                tf.translation = Vec3::new(wpos.x, 0.25, wpos.y);
                tf.scale = Vec3::splat(0.75);
                puff.age = 0.0;
                puff.max_age = 0.65;
                puff.velocity = Vec3::new(0.0, 1.35, 0.0);
                puff.opacity_bucket = initial_bucket;
                mat_handle.0 = initial_mat.clone();
                *vis = Visibility::Inherited;
            }
        }
    }
}

/// Computes the 4 world-space corners of a connected ribbon segment from `p0` to `p1`
/// with CCW winding when viewed from `+Y` for indices `[0, 1, 2, 2, 1, 3]`.
fn ribbon_quad_corners(
    p0: Vec2,
    p1: Vec2,
    right0: Vec2,
    right1: Vec2,
    half_width: f32,
    y: f32,
) -> [[f32; 3]; 4] {
    [
        [p0.x - right0.x * half_width, y, p0.y - right0.y * half_width],
        [p0.x + right0.x * half_width, y, p0.y + right0.y * half_width],
        [p1.x - right1.x * half_width, y, p1.y - right1.y * half_width],
        [p1.x + right1.x * half_width, y, p1.y + right1.y * half_width],
    ]
}

/// Computes the 4 world-space corners of a `0.75 x 0.28` skidmark quad at `y = 0.014`
/// with CCW winding when viewed from `+Y` for indices `[0, 1, 2, 2, 1, 3]`.
fn skid_quad_corners(wpos: Vec2, move_angle: f32) -> [[f32; 3]; 4] {
    let (s, c) = move_angle.sin_cos();
    let fwd = Vec3::new(c, 0.0, -s) * (0.75 * 0.5);
    let right = Vec3::new(s, 0.0, c) * (0.28 * 0.5);
    let center = Vec3::new(wpos.x, 0.014, wpos.y);
    [
        (center - fwd - right).to_array(),
        (center - fwd + right).to_array(),
        (center + fwd - right).to_array(),
        (center + fwd + right).to_array(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::{RunSystemOnce, SystemState};

    #[test]
    fn skid_quad_winding_faces_up() {
        for deg in (0..360).step_by(30) {
            let angle = (deg as f32).to_radians();
            let q = skid_quad_corners(Vec2::new(10.0, -20.0), angle);
            let v0 = Vec3::from_array(q[0]);
            let v1 = Vec3::from_array(q[1]);
            let v2 = Vec3::from_array(q[2]);
            let v3 = Vec3::from_array(q[3]);

            let n1 = (v1 - v0).cross(v2 - v0);
            let n2 = (v1 - v2).cross(v3 - v2);
            assert!(n1.y > 0.0, "Triangle 1 normal not +Y at {deg} deg: {n1:?}");
            assert!(n2.y > 0.0, "Triangle 2 normal not +Y at {deg} deg: {n2:?}");
        }
    }

    #[test]
    fn ribbon_quad_winding_faces_up() {
        for deg in (0..360).step_by(30) {
            let a0 = (deg as f32).to_radians();
            let a1 = ((deg + 20) as f32).to_radians();
            let fwd0 = Vec2::new(a0.cos(), -a0.sin());
            let fwd1 = Vec2::new(a1.cos(), -a1.sin());
            let right0 = Vec2::new(-fwd0.y, fwd0.x);
            let right1 = Vec2::new(-fwd1.y, fwd1.x);
            let p0 = Vec2::new(5.0, -8.0);
            let p1 = p0 + fwd1 * 0.8;

            let q = ribbon_quad_corners(p0, p1, right0, right1, 0.16, GRASS_TRACK_Y);
            let v0 = Vec3::from_array(q[0]);
            let v1 = Vec3::from_array(q[1]);
            let v2 = Vec3::from_array(q[2]);
            let v3 = Vec3::from_array(q[3]);

            let n1 = (v1 - v0).cross(v2 - v0);
            let n2 = (v1 - v2).cross(v3 - v2);
            assert!(n1.y > 0.0, "Ribbon tri 1 normal not +Y at {deg} deg: {n1:?}");
            assert!(n2.y > 0.0, "Ribbon tri 2 normal not +Y at {deg} deg: {n2:?}");
        }
    }

    fn setup_test_world() -> (World, Track) {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world
            .run_system_once(setup_effects_pool)
            .expect("setup_effects_pool should run");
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

    fn run_effects_step(world: &mut World, track: &Track, car: &CarState, params: &CarParams) {
        let mut state = SystemState::<(
            ResMut<EffectsPool>,
            ResMut<Assets<Mesh>>,
            Query<(
                &mut Transform,
                &mut Visibility,
                &mut SmokePuff,
                &mut MeshMaterial3d<StandardMaterial>,
            )>,
        )>::new(world);
        let (mut pool, mut meshes, mut smoke_query) = state
            .get_mut(world)
            .expect("SystemState::get_mut should succeed");
        update_effects(
            1.0 / 60.0,
            car,
            params,
            track,
            &mut pool,
            &mut meshes,
            &mut smoke_query,
        );
    }

    fn count_active_quads(world: &World, handle: &Handle<Mesh>) -> usize {
        let meshes = world.resource::<Assets<Mesh>>();
        let mesh = meshes.get(handle).expect("mesh exists");
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing positions");
        };
        positions
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|q| q.iter().any(|p| p[1] > -5.0))
            .count()
    }

    #[test]
    fn terrain_tracks_emit_and_persist_across_restart() {
        let (mut world, track) = setup_test_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);

        // Drive slowly across grass (< 3 m/s so asphalt skidmarks wouldn't trigger, yet terrain tracks do).
        let (grass_pt, tangent) = find_surface_point(&track, SurfaceType::Grass);
        car.pos = grass_pt;
        car.heading = (-tangent.y).atan2(tangent.x);
        car.vel = tangent * 1.5;

        run_effects_step(&mut world, &track, &car, &params);
        car.pos += tangent * 0.8;
        run_effects_step(&mut world, &track, &car, &params);

        let grass_handle = world.resource::<EffectsPool>().grass_tracks.mesh.clone();
        let grass_quads_before = count_active_quads(&world, &grass_handle);
        assert!(
            grass_quads_before >= 4,
            "Expected >=4 grass track quads, got {grass_quads_before}"
        );

        // Drive across gravel.
        let (gravel_pt, g_tangent) = find_surface_point(&track, SurfaceType::Gravel);
        car.pos = gravel_pt;
        car.heading = (-g_tangent.y).atan2(g_tangent.x);
        car.vel = g_tangent * 4.0;
        run_effects_step(&mut world, &track, &car, &params);
        car.pos += g_tangent * 0.8;
        run_effects_step(&mut world, &track, &car, &params);

        let gravel_handle = world.resource::<EffectsPool>().gravel_tracks.mesh.clone();
        let gravel_quads_before = count_active_quads(&world, &gravel_handle);
        assert!(
            gravel_quads_before >= 4,
            "Expected >=4 gravel track quads, got {gravel_quads_before}"
        );

        // Simulate a restart ('R'): clear_skidmarks clears asphalt skidmarks and anchors,
        // while preserving grass and gravel tracks.
        {
            let mut state = SystemState::<(
                ResMut<EffectsPool>,
                ResMut<Assets<Mesh>>,
                Query<(&mut Visibility, &mut SmokePuff)>,
            )>::new(&mut world);
            let (mut pool, mut meshes, mut smoke_query) = state
                .get_mut(&mut world)
                .expect("SystemState::get_mut should succeed");
            clear_skidmarks(&mut pool, &mut meshes, &mut smoke_query);
        }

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
                .resource::<EffectsPool>()
                .wheel_anchors
                .iter()
                .all(|a| a.is_none()),
            "Wheel anchors must reset on restart"
        );

        // Teleporting (> MAX_TRACK_SEGMENT_LEN) must not emit a stretched quad.
        car.pos = gravel_pt;
        run_effects_step(&mut world, &track, &car, &params);
        car.pos = gravel_pt + g_tangent * 10.0;
        run_effects_step(&mut world, &track, &car, &params);
        assert_eq!(
            count_active_quads(&world, &gravel_handle),
            gravel_quads_before,
            "Teleporting > MAX_TRACK_SEGMENT_LEN should reset anchor instead of stretching a quad"
        );
    }

    #[test]
    fn asphalt_skidmarks_not_stamped_off_track() {
        let (mut world, track) = setup_test_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);

        let (grass_pt, tangent) = find_surface_point(&track, SurfaceType::Grass);
        car.pos = grass_pt;
        car.heading = (-tangent.y).atan2(tangent.x);
        car.vel = tangent * 15.0;
        car.rear_slip = 1.5;
        car.front_slip = 1.5;

        run_effects_step(&mut world, &track, &car, &params);

        let skid_handle = world.resource::<EffectsPool>().skid_mesh.clone();
        assert_eq!(
            count_active_quads(&world, &skid_handle),
            0,
            "Asphalt skidmarks should not be stamped when all wheels are off-track"
        );
    }
}
