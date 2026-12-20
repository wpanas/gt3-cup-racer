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
const MAX_SMOKE_PUFFS: usize = 220;
const MAX_IMPACT_SPARKS: usize = 36;
const MAX_GHOST_TRAIL_QUADS: usize = 240;
const SMOKE_OPACITY_LEVELS: usize = 16;

const GRASS_TRACK_Y: f32 = -0.038;
const GRAVEL_TRACK_Y: f32 = -0.006;
const MIN_TRACK_SEGMENT_LEN: f32 = 0.45;
const MAX_TRACK_SEGMENT_LEN: f32 = 4.0;
const GRASS_TRACK_WIDTHS: (f32, f32) = (0.28, 0.32);
const GRAVEL_TRACK_WIDTHS: (f32, f32) = (0.32, 0.36);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleKind {
    Spray,
    DriftMist,
    DriftMistBrake,
    FrontSpray,
    Dirt,
}

#[derive(Component)]
pub struct SmokePuff {
    pub age: f32,
    pub max_age: f32,
    pub velocity: Vec3,
    pub yaw: f32,
    pub start_len: f32,
    pub end_len: f32,
    pub start_width: f32,
    pub end_width: f32,
    pub drag: f32,
    pub lift: f32,
    pub fade_in_frac: f32,
    pub peak_opacity: f32,
    pub opacity_bucket: u8,
    pub kind: ParticleKind,
}

#[derive(Component)]
pub struct ImpactSpark {
    pub age: f32,
    pub max_age: f32,
    pub velocity: Vec3,
}

#[derive(Clone, Copy, Debug)]
pub struct PendingSparkBurst {
    pub origin: Vec2,
    pub car_vel: Vec2,
    pub wall_dir: Vec2,
    pub speed_mps: f32,
}

#[derive(Clone)]
struct TerrainTrackLayer {
    mesh: Handle<Mesh>,
    cursor: usize,
}

#[derive(Clone, Copy, Debug)]
struct WheelTrackAnchor {
    pos: Vec2,
    y: f32,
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
    spray_palette: Vec<Handle<StandardMaterial>>,
    drift_mist_palette: Vec<Handle<StandardMaterial>>,
    drift_mist_brake_palette: Vec<Handle<StandardMaterial>>,
    front_spray_palette: Vec<Handle<StandardMaterial>>,
    dirt_palette: Vec<Handle<StandardMaterial>>,
    smoke_cursor: usize,
    drift_mist_cooldown: f32,
    spray_cooldown: f32,
    front_spray_cooldown: f32,
    dirt_cooldown: f32,
    spark_entities: Vec<Entity>,
    spark_cursor: usize,
    spark_seed: u32,
    pending_sparks: Option<PendingSparkBurst>,
    ghost_trail_mesh: Handle<Mesh>,
    ghost_trail_cursor: usize,
    ghost_last_pos: Option<Vec2>,
    ghost_last_y: Option<f32>,
    ghost_last_right: Option<Vec2>,
}

impl EffectsPool {
    /// Queues a barrier impact spark burst to be spawned on the next visual frame.
    pub fn queue_impact_sparks(
        &mut self,
        origin: Vec2,
        car_vel: Vec2,
        wall_dir: Vec2,
        speed_mps: f32,
    ) {
        if speed_mps <= 1.0 {
            return;
        }
        let replace = self
            .pending_sparks
            .is_none_or(|prev| speed_mps > prev.speed_mps);
        if replace {
            self.pending_sparks = Some(PendingSparkBurst {
                origin,
                car_vel,
                wall_dir,
                speed_mps,
            });
        }
    }

    fn palette_for(&self, kind: ParticleKind) -> &[Handle<StandardMaterial>] {
        match kind {
            ParticleKind::Spray => &self.spray_palette,
            ParticleKind::DriftMist => &self.drift_mist_palette,
            ParticleKind::DriftMistBrake => &self.drift_mist_brake_palette,
            ParticleKind::FrontSpray => &self.front_spray_palette,
            ParticleKind::Dirt => &self.dirt_palette,
        }
    }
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
    mut images: ResMut<Assets<Image>>,
) {
    spawn_effects_pool(&mut commands, &mut meshes, &mut materials, &mut images);
}

fn build_unlit_palette(
    materials: &mut Assets<StandardMaterial>,
    texture: &Handle<Image>,
    rgb: [f32; 3],
    max_alpha: f32,
    emissive: [f32; 3],
) -> Vec<Handle<StandardMaterial>> {
    (0..SMOKE_OPACITY_LEVELS)
        .map(|b| {
            let alpha = ((b as f32 + 1.0) / SMOKE_OPACITY_LEVELS as f32) * max_alpha;
            materials.add(StandardMaterial {
                base_color: Color::srgba(rgb[0], rgb[1], rgb[2], alpha),
                base_color_texture: Some(texture.clone()),
                emissive: LinearRgba::rgb(emissive[0], emissive[1], emissive[2]),
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                cull_mode: None,
                unlit: true,
                ..default()
            })
        })
        .collect()
}

/// Builds a horizontal XZ unit quad (`[-0.5, 0.0, -0.5]` to `[0.5, 0.0, 0.5]`) for ground-skimming vapor sheets.
fn build_particle_mist_mesh() -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-0.5, 0.0, -0.5],
            [0.5, 0.0, -0.5],
            [-0.5, 0.0, 0.5],
            [0.5, 0.0, 0.5],
        ],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 4])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
    )
    .with_inserted_indices(Indices::U32(vec![0, 2, 1, 1, 2, 3]))
}

#[expect(
    clippy::too_many_lines,
    reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
)]
pub fn spawn_effects_pool(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    let wet_mist_tex = images.add(crate::textures::generate_wet_mist_texture(96));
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
        commands,
        meshes,
        materials,
        Color::srgba(0.20, 0.17, 0.09, 0.72),
        0.98,
        0.04,
    );
    let gravel_tracks = spawn_terrain_track_layer(
        commands,
        meshes,
        materials,
        Color::srgba(0.36, 0.30, 0.20, 0.72),
        0.99,
        0.03,
    );

    let spray_palette = build_unlit_palette(
        materials,
        &wet_mist_tex,
        [0.75, 0.87, 1.0],
        0.12,
        [0.04, 0.08, 0.16],
    );
    let drift_mist_palette = build_unlit_palette(
        materials,
        &wet_mist_tex,
        [0.78, 0.89, 1.0],
        0.17,
        [0.06, 0.11, 0.21],
    );
    let drift_mist_brake_palette = build_unlit_palette(
        materials,
        &wet_mist_tex,
        [0.88, 0.68, 0.74],
        0.17,
        [0.18, 0.05, 0.07],
    );
    let front_spray_palette = build_unlit_palette(
        materials,
        &wet_mist_tex,
        [0.80, 0.90, 1.0],
        0.12,
        [0.06, 0.10, 0.18],
    );
    let dirt_palette: Vec<Handle<StandardMaterial>> = (0..SMOKE_OPACITY_LEVELS)
        .map(|b| {
            let alpha = ((b as f32 + 1.0) / SMOKE_OPACITY_LEVELS as f32) * 0.26;
            materials.add(StandardMaterial {
                base_color: Color::srgba(0.56, 0.45, 0.32, alpha),
                base_color_texture: Some(wet_mist_tex.clone()),
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                cull_mode: None,
                perceptual_roughness: 1.0,
                ..default()
            })
        })
        .collect();

    let mist_mesh = meshes.add(build_particle_mist_mesh());
    let default_spray_mat = spray_palette[0].clone();
    let mut smoke_entities = Vec::with_capacity(MAX_SMOKE_PUFFS);
    for _ in 0..MAX_SMOKE_PUFFS {
        let e = commands
            .spawn((
                SmokePuff {
                    age: 1.0,
                    max_age: 0.65,
                    velocity: Vec3::ZERO,
                    yaw: 0.0,
                    start_len: 2.0,
                    end_len: 3.5,
                    start_width: 0.8,
                    end_width: 1.6,
                    drag: 2.4,
                    lift: 0.2,
                    fade_in_frac: 0.18,
                    peak_opacity: 1.0,
                    opacity_bucket: 0,
                    kind: ParticleKind::Spray,
                },
                Mesh3d(mist_mesh.clone()),
                MeshMaterial3d(default_spray_mat.clone()),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
                NotShadowReceiver,
            ))
            .id();
        smoke_entities.push(e);
    }

    let spark_mesh = meshes.add(Cuboid::new(0.62, 0.055, 0.055));
    let spark_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.90, 0.45),
        emissive: LinearRgba::rgb(32.0, 14.5, 3.0),
        ..default()
    });
    let mut spark_entities = Vec::with_capacity(MAX_IMPACT_SPARKS);
    for _ in 0..MAX_IMPACT_SPARKS {
        let e = commands
            .spawn((
                ImpactSpark {
                    age: 1.0,
                    max_age: 0.4,
                    velocity: Vec3::ZERO,
                },
                Mesh3d(spark_mesh.clone()),
                MeshMaterial3d(spark_mat.clone()),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
                NotShadowReceiver,
            ))
            .id();
        spark_entities.push(e);
    }

    let ghost_trail_mesh = meshes.add(build_quad_ring_mesh(MAX_GHOST_TRAIL_QUADS));
    let ghost_trail_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.14, 0.90, 1.0, 0.30),
        emissive: LinearRgba::rgb(0.45, 3.8, 5.5),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    commands.spawn((
        Mesh3d(ghost_trail_mesh.clone()),
        MeshMaterial3d(ghost_trail_mat),
        Transform::default(),
        Visibility::Inherited,
        NotShadowCaster,
        NotShadowReceiver,
        NoFrustumCulling,
    ));

    commands.insert_resource(EffectsPool {
        skid_mesh,
        skid_cursor: 0,
        skid_cooldown: 0.0,
        grass_tracks,
        gravel_tracks,
        wheel_anchors: [None; 4],
        smoke_entities,
        spray_palette,
        drift_mist_palette,
        drift_mist_brake_palette,
        front_spray_palette,
        dirt_palette,
        smoke_cursor: 0,
        drift_mist_cooldown: 0.0,
        spray_cooldown: 0.0,
        front_spray_cooldown: 0.0,
        dirt_cooldown: 0.0,
        spark_entities,
        spark_cursor: 0,
        spark_seed: 0x9E37_79B9,
        pending_sparks: None,
        ghost_trail_mesh,
        ghost_trail_cursor: 0,
        ghost_last_pos: None,
        ghost_last_y: None,
        ghost_last_right: None,
    });
}

pub fn clear_skidmarks(
    pool: &mut EffectsPool,
    meshes: &mut Assets<Mesh>,
    smoke_query: &mut Query<(&mut Visibility, &mut SmokePuff), Without<ImpactSpark>>,
    spark_query: &mut Query<(&mut Visibility, &mut ImpactSpark), Without<SmokePuff>>,
) {
    pool.skid_cursor = 0;
    pool.skid_cooldown = 0.0;
    pool.wheel_anchors = [None; 4];
    pool.smoke_cursor = 0;
    pool.drift_mist_cooldown = 0.0;
    pool.spray_cooldown = 0.0;
    pool.front_spray_cooldown = 0.0;
    pool.dirt_cooldown = 0.0;
    pool.spark_cursor = 0;
    pool.pending_sparks = None;
    pool.ghost_trail_cursor = 0;
    pool.ghost_last_pos = None;
    pool.ghost_last_y = None;
    pool.ghost_last_right = None;

    if let Some(mut mesh) = meshes.get_mut(&pool.skid_mesh)
        && let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        positions.fill([0.0, -10.0, 0.0]);
    }
    if let Some(mut mesh) = meshes.get_mut(&pool.ghost_trail_mesh)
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
    for &e in &pool.spark_entities {
        if let Ok((mut v, mut s)) = spark_query.get_mut(e) {
            *v = Visibility::Hidden;
            s.age = s.max_age;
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
    wheel_surfaces: [SurfaceType; 4],
    wheel_elevations: &[f32; 4],
    pool: &mut EffectsPool,
    meshes: &mut Assets<Mesh>,
) {
    for (wi, ((&wpos, &surface), &elev)) in wheels
        .iter()
        .zip(wheel_surfaces.iter())
        .zip(wheel_elevations.iter())
        .enumerate()
    {
        let (y_off, widths) = match surface {
            SurfaceType::Grass => (GRASS_TRACK_Y, GRASS_TRACK_WIDTHS),
            SurfaceType::Gravel => (GRAVEL_TRACK_Y, GRAVEL_TRACK_WIDTHS),
            SurfaceType::Asphalt | SurfaceType::Curb => {
                pool.wheel_anchors[wi] = None;
                continue;
            }
        };
        let curr_y = elev + y_off;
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
                        SurfaceType::Grass => &mut pool.grass_tracks,
                        SurfaceType::Gravel => &mut pool.gravel_tracks,
                        SurfaceType::Asphalt | SurfaceType::Curb => unreachable!(),
                    };
                    stamp_terrain_quad(layer, meshes, corners);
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

#[inline]
fn next_rand_unit(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed & 0x00FF_FFFF) as f32 / 16_777_215.0
}

struct ParticleSpec {
    pos: Vec3,
    velocity: Vec3,
    yaw: f32,
    max_age: f32,
    start_len: f32,
    end_len: f32,
    start_width: f32,
    end_width: f32,
    drag: f32,
    lift: f32,
    fade_in_frac: f32,
    peak_opacity: f32,
    kind: ParticleKind,
}

#[inline]
fn compute_opacity_bucket(progress: f32, fade_in_frac: f32, peak_opacity: f32) -> u8 {
    let fade_in = if fade_in_frac > 0.001 {
        (progress / fade_in_frac).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let fade_out_t = if progress > fade_in_frac {
        ((progress - fade_in_frac) / (1.0 - fade_in_frac).max(0.001)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let fade_out = (1.0 - fade_out_t).powf(1.45);
    let alpha_norm = (fade_in * fade_out * peak_opacity).clamp(0.0, 1.0);
    (alpha_norm * (SMOKE_OPACITY_LEVELS as f32 - 0.001))
        .clamp(0.0, (SMOKE_OPACITY_LEVELS - 1) as f32) as u8
}

fn emit_particle(
    pool: &mut EffectsPool,
    smoke_query: &mut Query<
        (
            &mut Transform,
            &mut Visibility,
            &mut SmokePuff,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<ImpactSpark>,
    >,
    spec: ParticleSpec,
) {
    let e = pool.smoke_entities[pool.smoke_cursor];
    pool.smoke_cursor = (pool.smoke_cursor + 1) % MAX_SMOKE_PUFFS;
    let initial_bucket = compute_opacity_bucket(0.0, spec.fade_in_frac, spec.peak_opacity);
    let initial_mat = pool.palette_for(spec.kind)[initial_bucket as usize].clone();
    if let Ok((mut tf, mut vis, mut puff, mut mat_handle)) = smoke_query.get_mut(e) {
        tf.translation = spec.pos;
        tf.rotation = Quat::from_rotation_y(spec.yaw);
        tf.scale = Vec3::new(spec.start_len, 1.0, spec.start_width);
        puff.age = 0.0;
        puff.max_age = spec.max_age;
        puff.velocity = spec.velocity;
        puff.yaw = spec.yaw;
        puff.start_len = spec.start_len;
        puff.end_len = spec.end_len;
        puff.start_width = spec.start_width;
        puff.end_width = spec.end_width;
        puff.drag = spec.drag;
        puff.lift = spec.lift;
        puff.fade_in_frac = spec.fade_in_frac;
        puff.peak_opacity = spec.peak_opacity;
        puff.opacity_bucket = initial_bucket;
        puff.kind = spec.kind;
        mat_handle.0 = initial_mat;
        *vis = Visibility::Inherited;
    }
}

/// Updates the luminous cyan holographic ghost ribbon trail behind the ghost car.
pub fn update_ghost_trail(
    pose: Option<sim::GhostSample>,
    track: &Track,
    pool: &mut EffectsPool,
    meshes: &mut Assets<Mesh>,
) {
    let Some(sample) = pose else {
        pool.ghost_last_pos = None;
        pool.ghost_last_y = None;
        pool.ghost_last_right = None;
        return;
    };

    let (s, c) = sample.heading.sin_cos();
    let fwd = Vec2::new(c, -s);
    let right = Vec2::new(-fwd.y, fwd.x);
    let tail_pos = Vec2::new(sample.x, sample.z) - fwd * 1.9;
    let tail_y = sample.y + 0.06;

    if let (Some(prev_pos), Some(_prev_y)) = (pool.ghost_last_pos, pool.ghost_last_y) {
        let dist = (tail_pos - prev_pos).length();
        if dist > 8.0 {
            pool.ghost_last_pos = Some(tail_pos);
            pool.ghost_last_y = Some(tail_y);
            pool.ghost_last_right = Some(right);
        } else if dist >= 0.55 {
            let right0 = pool
                .ghost_last_right
                .filter(|r| r.dot(right) >= 0.3)
                .unwrap_or(right);
            if let Some(mut mesh) = meshes.get_mut(&pool.ghost_trail_mesh)
                && let Some(VertexAttributeValues::Float32x3(positions)) =
                    mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
            {
                for side_offset in [-0.66f32, 0.66f32] {
                    let p0 = prev_pos + right0 * side_offset;
                    let p1 = tail_pos + right * side_offset;
                    let y0 = track.project_point(p0).elevation + 0.06;
                    let y1 = track.project_point(p1).elevation + 0.06;
                    let quad_idx = pool.ghost_trail_cursor;
                    pool.ghost_trail_cursor = (pool.ghost_trail_cursor + 1) % MAX_GHOST_TRAIL_QUADS;
                    let base = quad_idx * 4;
                    if base + 3 < positions.len() {
                        let corners =
                            ribbon_quad_corners_sloped(p0, y0, p1, y1, right0, right, 0.085);
                        positions[base..base + 4].copy_from_slice(&corners);
                    }
                }
            }
            pool.ghost_last_pos = Some(tail_pos);
            pool.ghost_last_y = Some(tail_y);
            pool.ghost_last_right = Some(right);
        }
    } else {
        pool.ghost_last_pos = Some(tail_pos);
        pool.ghost_last_y = Some(tail_y);
        pool.ghost_last_right = Some(right);
    }
}

#[expect(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
)]
pub fn update_effects(
    dt: f32,
    car: &CarState,
    params: &CarParams,
    track: &Track,
    pool: &mut EffectsPool,
    meshes: &mut Assets<Mesh>,
    smoke_query: &mut Query<
        (
            &mut Transform,
            &mut Visibility,
            &mut SmokePuff,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<ImpactSpark>,
    >,
    spark_query: &mut Query<
        (&mut Transform, &mut Visibility, &mut ImpactSpark),
        Without<SmokePuff>,
    >,
) {
    // 1. Animate active overlapping wet spray / drift vapor / dirt sheets.
    for (mut tf, mut vis, mut puff, mut mat_handle) in smoke_query.iter_mut() {
        if puff.age < puff.max_age {
            puff.age += dt;
            let progress = (puff.age / puff.max_age).clamp(0.0, 1.0);
            if progress >= 1.0 {
                *vis = Visibility::Hidden;
                continue;
            }
            let drag_factor = (1.0 - puff.drag * dt).max(0.0);
            puff.velocity.x *= drag_factor;
            puff.velocity.z *= drag_factor;
            puff.velocity.y += (puff.lift - puff.velocity.y) * 2.5 * dt;
            tf.translation += puff.velocity * dt;
            if tf.translation.y < 0.10 {
                tf.translation.y = 0.10;
            }

            let ease = 1.0 - (1.0 - progress).powi(2);
            let len = puff.start_len + (puff.end_len - puff.start_len) * ease;
            let width = puff.start_width + (puff.end_width - puff.start_width) * ease;
            tf.rotation = Quat::from_rotation_y(puff.yaw);
            tf.scale = Vec3::new(len, 1.0, width);

            let bucket = compute_opacity_bucket(progress, puff.fade_in_frac, puff.peak_opacity);
            if bucket != puff.opacity_bucket {
                puff.opacity_bucket = bucket;
                mat_handle.0 = pool.palette_for(puff.kind)[bucket as usize].clone();
            }
        }
    }

    // 2. Animate barrier impact sparks with gravity & ground bounce.
    for (mut tf, mut vis, mut spark) in spark_query.iter_mut() {
        if spark.age < spark.max_age {
            spark.age += dt;
            let progress = (spark.age / spark.max_age).clamp(0.0, 1.0);
            if progress >= 1.0 {
                *vis = Visibility::Hidden;
                continue;
            }
            spark.velocity.y -= 18.0 * dt;
            tf.translation += spark.velocity * dt;
            let ground_y = track
                .project_point(Vec2::new(tf.translation.x, tf.translation.z))
                .elevation
                + 0.03;
            if tf.translation.y < ground_y {
                tf.translation.y = ground_y;
                spark.velocity.y = spark.velocity.y.abs() * 0.42;
                spark.velocity.x *= 0.85;
                spark.velocity.z *= 0.85;
            }
            let dir = spark.velocity.normalize_or_zero();
            if dir.length_squared() > 1e-4 {
                tf.rotation = Quat::from_rotation_arc(Vec3::X, dir);
            }
            let len_scale = (1.0 - progress * 0.65).max(0.2);
            tf.scale = Vec3::new(len_scale, 1.0 - progress * 0.5, 1.0 - progress * 0.5);
        }
    }

    // Spawn queued barrier impact sparks (or fallback if car.wall_impact > 1.0 directly).
    if pool.pending_sparks.is_none() && car.wall_impact > 1.0 {
        let proj = track.project_point(car.pos);
        let wall_dir = proj.normal * proj.lateral.signum();
        pool.queue_impact_sparks(car.pos, car.vel, wall_dir, car.wall_impact);
    }
    if let Some(burst) = pool.pending_sparks.take() {
        let strength = ((burst.speed_mps - 1.0) / 14.0).clamp(0.15, 1.0);
        let count = (8.0 + strength * 10.0).round() as usize;
        let wall_n = burst.wall_dir.normalize_or_zero();
        let tangent = Vec2::new(-wall_n.y, wall_n.x);
        let tangent_dir = if burst.car_vel.dot(tangent) >= 0.0 {
            tangent
        } else {
            -tangent
        };
        let contact = burst.origin + wall_n * 0.95;

        for _ in 0..count {
            let e = pool.spark_entities[pool.spark_cursor];
            pool.spark_cursor = (pool.spark_cursor + 1) % MAX_IMPACT_SPARKS;
            let r1 = next_rand_unit(&mut pool.spark_seed);
            let r2 = next_rand_unit(&mut pool.spark_seed);
            let r3 = next_rand_unit(&mut pool.spark_seed);
            if let Ok((mut tf, mut vis, mut spark)) = spark_query.get_mut(e) {
                let speed_fwd = burst.car_vel.length().max(6.0) * (0.35 + r1 * 0.55);
                let bounce_in = -wall_n * (2.5 + r2 * 6.5);
                let spray_xz = tangent_dir * speed_fwd + bounce_in;
                spark.age = 0.0;
                spark.max_age = 0.24 + r3 * 0.28;
                spark.velocity = Vec3::new(spray_xz.x, 2.2 + r2 * 5.8, spray_xz.y);
                let contact_y = track.project_point(contact).elevation;
                tf.translation = Vec3::new(contact.x, contact_y + 0.35 + r3 * 0.25, contact.y);
                tf.scale = Vec3::ONE;
                let dir = spark.velocity.normalize_or_zero();
                if dir.length_squared() > 1e-4 {
                    tf.rotation = Quat::from_rotation_arc(Vec3::X, dir);
                }
                *vis = Visibility::Inherited;
            }
        }
    }

    let wheels = car.wheel_positions(params);
    let wheel_projs = wheels.map(|w| track.project_point(w));
    let wheel_surfaces = wheel_projs.map(|p| p.surface);
    let wheel_elevations = wheel_projs.map(|p| p.elevation);
    update_terrain_tracks(&wheels, wheel_surfaces, &wheel_elevations, pool, meshes);

    let speed = car.vel.length();
    if speed < 3.0 {
        return;
    }

    let move_angle = (-car.vel.y).atan2(car.vel.x);
    let car_fwd = car.forward();

    // 3. Stamp asphalt skidmarks into the single ring-buffer mesh under slipping legal-surface wheels.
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
                if !wheel_surfaces[wi].is_paved() {
                    continue;
                }
                let quad_idx = pool.skid_cursor;
                pool.skid_cursor = (pool.skid_cursor + 1) % MAX_SKIDMARKS;
                let base = quad_idx * 4;
                if base + 3 < positions.len() {
                    let corners = skid_quad_corners_on_track(track, wheels[wi], move_angle);
                    positions[base..base + 4].copy_from_slice(&corners);
                }
            }
        }
    }

    // 4. Independent simultaneous emitters: off-track dirt, high-speed water vapor,
    //    rear wet drift vapor, and front braking/lockup spray.
    pool.dirt_cooldown -= dt;
    pool.spray_cooldown -= dt;
    pool.drift_mist_cooldown -= dt;
    pool.front_spray_cooldown -= dt;

    let any_rear_offtrack = !wheel_surfaces[2].is_paved() || !wheel_surfaces[3].is_paved();
    if pool.dirt_cooldown <= 0.0 && any_rear_offtrack && speed > 5.0 {
        pool.dirt_cooldown = 0.024;
        for wi in [2usize, 3] {
            if !wheel_surfaces[wi].is_paved() {
                let wpos = wheels[wi] - car_fwd * 0.45;
                let jx = (next_rand_unit(&mut pool.spark_seed) - 0.5) * 0.5;
                let jz = (next_rand_unit(&mut pool.spark_seed) - 0.5) * 0.5;
                let vel = Vec3::new(
                    car.vel.x * 0.25 - car_fwd.x * 2.5 + jx,
                    0.45,
                    car.vel.y * 0.25 - car_fwd.y * 2.5 + jz,
                );
                emit_particle(
                    pool,
                    smoke_query,
                    ParticleSpec {
                        pos: Vec3::new(wpos.x, wheel_elevations[wi] + 0.16, wpos.y),
                        velocity: vel,
                        yaw: move_angle,
                        max_age: 0.42,
                        start_len: 1.7,
                        end_len: 3.2,
                        start_width: 0.85,
                        end_width: 1.85,
                        drag: 2.4,
                        lift: 0.20,
                        fade_in_frac: 0.18,
                        peak_opacity: 0.90,
                        kind: ParticleKind::Dirt,
                    },
                );
            }
        }
    }

    if pool.spray_cooldown <= 0.0 && car.speed_kmh > 80.0 {
        pool.spray_cooldown = 0.020;
        let speed_norm = ((car.speed_kmh - 80.0) / 140.0).clamp(0.0, 1.0);
        for wi in [2usize, 3] {
            if wheel_surfaces[wi].is_paved() {
                let wpos = wheels[wi] - car_fwd * 0.85;
                let jx = (next_rand_unit(&mut pool.spark_seed) - 0.5) * 0.8;
                let jz = (next_rand_unit(&mut pool.spark_seed) - 0.5) * 0.8;
                let vel = Vec3::new(
                    car.vel.x * 0.45 - car_fwd.x * 3.5 + jx,
                    0.35,
                    car.vel.y * 0.45 - car_fwd.y * 3.5 + jz,
                );
                emit_particle(
                    pool,
                    smoke_query,
                    ParticleSpec {
                        pos: Vec3::new(wpos.x, wheel_elevations[wi] + 0.16, wpos.y),
                        velocity: vel,
                        yaw: move_angle,
                        max_age: 0.36 + 0.06 * speed_norm,
                        start_len: 2.4,
                        end_len: 4.2 + 0.4 * speed_norm,
                        start_width: 0.72,
                        end_width: 1.45 + 0.20 * speed_norm,
                        drag: 2.4,
                        lift: 0.15,
                        fade_in_frac: 0.18,
                        peak_opacity: 0.85,
                        kind: ParticleKind::Spray,
                    },
                );
            }
        }
    }

    let car_right = Vec2::new(-car_fwd.y, car_fwd.x);
    if pool.drift_mist_cooldown <= 0.0 && car.rear_slip > 0.70 && speed > 6.0 {
        pool.drift_mist_cooldown = 0.016;
        let slip_intensity = ((car.rear_slip - 0.70) / 0.85).clamp(0.0, 1.0);
        let lat_speed = car.vel.dot(car_right);
        let slide_out = if lat_speed.abs() > 0.5 {
            car_right * lat_speed.signum()
        } else {
            car_right * car.rear_slip_angle.signum()
        };
        let flow_xz = car.vel * 0.48 + slide_out * (1.4 + 2.4 * slip_intensity)
            - car_fwd * (1.8 + 1.4 * slip_intensity);
        let flow_yaw = if flow_xz.length_squared() > 0.04 {
            (-flow_xz.y).atan2(flow_xz.x)
        } else {
            move_angle
        };
        let kind = if car.is_braking {
            ParticleKind::DriftMistBrake
        } else {
            ParticleKind::DriftMist
        };

        for wi in [2usize, 3] {
            if wheel_surfaces[wi].is_paved() {
                let wpos = wheels[wi] - car_fwd * 0.45 + slide_out * 0.18;
                let jx = (next_rand_unit(&mut pool.spark_seed) - 0.5) * 0.7;
                let jz = (next_rand_unit(&mut pool.spark_seed) - 0.5) * 0.7;
                let jy = next_rand_unit(&mut pool.spark_seed) * 0.10;
                emit_particle(
                    pool,
                    smoke_query,
                    ParticleSpec {
                        pos: Vec3::new(wpos.x, wheel_elevations[wi] + 0.18 + jy, wpos.y),
                        velocity: Vec3::new(
                            flow_xz.x + jx,
                            0.40 + 0.30 * slip_intensity,
                            flow_xz.y + jz,
                        ),
                        yaw: flow_yaw,
                        max_age: 0.48 + 0.16 * slip_intensity,
                        start_len: 2.2 + 0.5 * slip_intensity,
                        end_len: 3.8 + 1.4 * slip_intensity,
                        start_width: 1.05 + 0.45 * slip_intensity,
                        end_width: 2.2 + 1.4 * slip_intensity,
                        drag: 2.5,
                        lift: 0.25,
                        fade_in_frac: 0.20,
                        peak_opacity: 0.70 + 0.30 * slip_intensity,
                        kind,
                    },
                );
            }
        }
    }

    if pool.front_spray_cooldown <= 0.0 && car.front_slip > 0.65 && speed > 8.0 {
        pool.front_spray_cooldown = 0.022;
        let front_intensity = ((car.front_slip - 0.65) / 0.85).clamp(0.0, 1.0);
        for wi in [0usize, 1] {
            if wheel_surfaces[wi].is_paved() {
                let side_sign = if wi == 0 { -1.0 } else { 1.0 };
                let wpos = wheels[wi] - car_fwd * 0.35;
                let spray_xz = car.vel * 0.38 - car_fwd * 2.5
                    + car_right * (side_sign * (1.1 + 0.8 * front_intensity));
                emit_particle(
                    pool,
                    smoke_query,
                    ParticleSpec {
                        pos: Vec3::new(wpos.x, wheel_elevations[wi] + 0.14, wpos.y),
                        velocity: Vec3::new(spray_xz.x, 0.25, spray_xz.y),
                        yaw: move_angle,
                        max_age: 0.30,
                        start_len: 1.6,
                        end_len: 2.9 + 0.3 * front_intensity,
                        start_width: 0.55,
                        end_width: 1.15 + 0.20 * front_intensity,
                        drag: 2.6,
                        lift: 0.10,
                        fade_in_frac: 0.18,
                        peak_opacity: 0.75 + 0.25 * front_intensity,
                        kind: ParticleKind::FrontSpray,
                    },
                );
            }
        }
    }
}

/// Computes the 4 world-space corners of a connected sloped ribbon segment from `(p0, y0)` to `(p1, y1)`
/// with CCW winding when viewed from `+Y` for indices `[0, 1, 2, 2, 1, 3]`.
fn ribbon_quad_corners_sloped(
    p0: Vec2,
    y0: f32,
    p1: Vec2,
    y1: f32,
    right0: Vec2,
    right1: Vec2,
    half_width: f32,
) -> [[f32; 3]; 4] {
    [
        [
            p0.x - right0.x * half_width,
            y0,
            p0.y - right0.y * half_width,
        ],
        [
            p0.x + right0.x * half_width,
            y0,
            p0.y + right0.y * half_width,
        ],
        [
            p1.x - right1.x * half_width,
            y1,
            p1.y - right1.y * half_width,
        ],
        [
            p1.x + right1.x * half_width,
            y1,
            p1.y + right1.y * half_width,
        ],
    ]
}

/// Computes the 4 world-space corners of a connected horizontal ribbon segment from `p0` to `p1`
/// with CCW winding when viewed from `+Y` for indices `[0, 1, 2, 2, 1, 3]`.
#[cfg(test)]
fn ribbon_quad_corners(
    p0: Vec2,
    p1: Vec2,
    right0: Vec2,
    right1: Vec2,
    half_width: f32,
    y: f32,
) -> [[f32; 3]; 4] {
    ribbon_quad_corners_sloped(p0, y, p1, y, right0, right1, half_width)
}

/// Computes the 4 world-space corners of a `0.75 x 0.28` skidmark quad conforming to the track
/// elevation and banking at each corner, with CCW winding when viewed from `+Y`.
fn skid_quad_corners_on_track(track: &Track, wpos: Vec2, move_angle: f32) -> [[f32; 3]; 4] {
    let (s, c) = move_angle.sin_cos();
    let fwd = Vec2::new(c, -s) * (0.75 * 0.5);
    let right = Vec2::new(s, c) * (0.28 * 0.5);
    let pts = [
        wpos - fwd - right,
        wpos - fwd + right,
        wpos + fwd - right,
        wpos + fwd + right,
    ];
    pts.map(|p| [p.x, track.project_point(p).elevation + 0.015, p.y])
}

/// Computes the 4 world-space corners of a `0.75 x 0.28` skidmark quad at `y = 0.014`
/// with CCW winding when viewed from `+Y` for indices `[0, 1, 2, 2, 1, 3]`.
#[cfg(test)]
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
            assert!(
                n1.y > 0.0,
                "Ribbon tri 1 normal not +Y at {deg} deg: {n1:?}"
            );
            assert!(
                n2.y > 0.0,
                "Ribbon tri 2 normal not +Y at {deg} deg: {n2:?}"
            );
        }
    }

    fn setup_test_world() -> (World, Track) {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<Image>::default());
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
            Query<
                (
                    &mut Transform,
                    &mut Visibility,
                    &mut SmokePuff,
                    &mut MeshMaterial3d<StandardMaterial>,
                ),
                Without<ImpactSpark>,
            >,
            Query<(&mut Transform, &mut Visibility, &mut ImpactSpark), Without<SmokePuff>>,
        )>::new(world);
        let (mut pool, mut meshes, mut smoke_query, mut spark_query) = state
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
            &mut spark_query,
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
                Query<(&mut Visibility, &mut SmokePuff), Without<ImpactSpark>>,
                Query<(&mut Visibility, &mut ImpactSpark), Without<SmokePuff>>,
            )>::new(&mut world);
            let (mut pool, mut meshes, mut smoke_query, mut spark_query) = state
                .get_mut(&mut world)
                .expect("SystemState::get_mut should succeed");
            clear_skidmarks(&mut pool, &mut meshes, &mut smoke_query, &mut spark_query);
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
                .all(Option::is_none),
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

    #[test]
    fn wall_impact_spawns_visible_sparks_and_clear_hides_them() {
        let (mut world, track) = setup_test_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.vel = Vec2::new(22.0, 4.0);
        car.wall_impact = 9.5;

        run_effects_step(&mut world, &track, &car, &params);

        let visible_sparks = world
            .query::<(&Visibility, &ImpactSpark)>()
            .iter(&world)
            .filter(|(vis, _)| **vis != Visibility::Hidden)
            .count();
        assert!(
            visible_sparks >= 8,
            "Expected >=8 visible sparks after wall impact, got {visible_sparks}"
        );

        let mut state = SystemState::<(
            ResMut<EffectsPool>,
            ResMut<Assets<Mesh>>,
            Query<(&mut Visibility, &mut SmokePuff), Without<ImpactSpark>>,
            Query<(&mut Visibility, &mut ImpactSpark), Without<SmokePuff>>,
        )>::new(&mut world);
        let (mut pool, mut meshes, mut smoke_query, mut spark_query) =
            state.get_mut(&mut world).unwrap();
        clear_skidmarks(&mut pool, &mut meshes, &mut smoke_query, &mut spark_query);

        let visible_after_clear = world
            .query::<(&Visibility, &ImpactSpark)>()
            .iter(&world)
            .filter(|(vis, _)| **vis != Visibility::Hidden)
            .count();
        assert_eq!(visible_after_clear, 0);
    }

    #[test]
    fn wet_drift_emits_drift_mist_alongside_high_speed_spray() {
        let (mut world, track) = setup_test_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.speed_kmh = 120.0;
        car.vel = car.forward() * 33.3 + Vec2::new(-car.forward().y, car.forward().x) * 8.0;
        car.rear_slip = 1.35;
        car.rear_slip_angle = 0.25;

        run_effects_step(&mut world, &track, &car, &params);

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
            "Expected high-speed Spray alongside drift, got {spray_count}"
        );
        assert!(
            mist_count >= 1,
            "Expected DriftMist during drift, got {mist_count}"
        );
    }

    #[test]
    fn braking_drift_emits_taillight_lit_mist() {
        let (mut world, track) = setup_test_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.speed_kmh = 95.0;
        car.vel = car.forward() * 26.0 + Vec2::new(-car.forward().y, car.forward().x) * 6.0;
        car.rear_slip = 1.4;
        car.rear_slip_angle = 0.3;
        car.is_braking = true;

        run_effects_step(&mut world, &track, &car, &params);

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
        let (mut world, track) = setup_test_world();
        let params = CarParams::default();
        let mut car = CarState::at_start(&track);
        car.speed_kmh = 75.0;
        car.vel = car.forward() * 20.8;
        car.front_slip = 1.1;
        car.is_braking = true;

        run_effects_step(&mut world, &track, &car, &params);

        let front_count = world
            .query::<(&Visibility, &SmokePuff)>()
            .iter(&world)
            .filter(|(vis, puff)| {
                **vis != Visibility::Hidden && puff.kind == ParticleKind::FrontSpray
            })
            .count();
        assert!(front_count >= 1, "Expected FrontSpray on heavy front slip");
    }
}
