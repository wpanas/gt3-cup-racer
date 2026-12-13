use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use sim::{Track, TrackSample};

pub fn spawn_track_scene(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    // 1. Expansive lush grass ground plane.
    let grass_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.36, 0.14),
        perceptual_roughness: 0.95,
        reflectance: 0.08,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(2200.0, 2200.0))),
        MeshMaterial3d(grass_mat),
        Transform::from_xyz(0.0, -0.05, 0.0),
        NotShadowCaster,
    ));

    // 2. Racing asphalt ribbon.
    let asphalt_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.13, 0.14, 0.16),
        perceptual_roughness: 0.85,
        reflectance: 0.18,
        ..default()
    });
    let asphalt_mesh = build_closed_ribbon_mesh(
        &track.samples,
        0.0,
        |s| (-s.half_width, s.half_width),
    );
    commands.spawn((
        Mesh3d(meshes.add(asphalt_mesh)),
        MeshMaterial3d(asphalt_mat),
        NotShadowCaster,
    ));

    // 3. Crisp white track-edge lines.
    let white_line_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.93, 0.95),
        perceptual_roughness: 0.7,
        ..default()
    });
    let left_line = build_closed_ribbon_mesh(&track.samples, 0.008, |s| {
        (s.half_width - 0.32, s.half_width - 0.06)
    });
    let right_line = build_closed_ribbon_mesh(&track.samples, 0.008, |s| {
        (-s.half_width + 0.06, -s.half_width + 0.32)
    });
    commands.spawn((
        Mesh3d(meshes.add(left_line)),
        MeshMaterial3d(white_line_mat.clone()),
        NotShadowCaster,
    ));
    commands.spawn((
        Mesh3d(meshes.add(right_line)),
        MeshMaterial3d(white_line_mat.clone()),
        NotShadowCaster,
    ));

    // 4. Gravel runoff traps at sharp braking corners.
    let gravel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.66, 0.59, 0.45),
        perceptual_roughness: 0.98,
        reflectance: 0.05,
        ..default()
    });
    if let Some(left_gravel) = build_conditional_ribbon_mesh(
        &track.samples,
        -0.015,
        |s| s.left_gravel,
        |s| {
            let inner = if s.left_curb {
                s.half_width + track.curb_width
            } else {
                s.half_width
            };
            (inner, inner + track.gravel_width)
        },
    ) {
        commands.spawn((
            Mesh3d(meshes.add(left_gravel)),
            MeshMaterial3d(gravel_mat.clone()),
            NotShadowCaster,
        ));
    }
    if let Some(right_gravel) = build_conditional_ribbon_mesh(
        &track.samples,
        -0.015,
        |s| s.right_gravel,
        |s| {
            let inner = if s.right_curb {
                s.half_width + track.curb_width
            } else {
                s.half_width
            };
            (-(inner + track.gravel_width), -inner)
        },
    ) {
        commands.spawn((
            Mesh3d(meshes.add(right_gravel)),
            MeshMaterial3d(gravel_mat),
            NotShadowCaster,
        ));
    }

    // 5. Raised alternating red & white apex curbs.
    let red_curb_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.84, 0.14, 0.14),
        perceptual_roughness: 0.72,
        ..default()
    });
    let white_curb_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.93, 0.93, 0.93),
        perceptual_roughness: 0.72,
        ..default()
    });

    for (want_red, mat) in [(true, red_curb_mat), (false, white_curb_mat)] {
        if let Some(mesh) = build_curb_mesh(&track.samples, track.curb_width, want_red) {
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(mat),
                NotShadowCaster,
            ));
        }
    }

    // 6. Outer barriers / guardrails along barrier_offset.
    let barrier_silver = materials.add(StandardMaterial {
        base_color: Color::srgb(0.75, 0.78, 0.82),
        metallic: 0.55,
        perceptual_roughness: 0.38,
        ..default()
    });
    let barrier_red = materials.add(StandardMaterial {
        base_color: Color::srgb(0.82, 0.15, 0.15),
        perceptual_roughness: 0.65,
        ..default()
    });
    let barrier_white = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.92, 0.94),
        perceptual_roughness: 0.65,
        ..default()
    });

    for side in [-1.0f32, 1.0f32] {
        let wall = build_barrier_wall_mesh(&track.samples, side);
        commands.spawn((
            Mesh3d(meshes.add(wall)),
            MeshMaterial3d(barrier_silver.clone()),
        ));
    }

    // Tire-stack accent blocks at sharp corner outer barriers (merged per material).
    let tire_block_proto = Mesh::from(Cuboid::new(2.6, 0.85, 1.2));
    let mut red_blocks = Vec::new();
    let mut white_blocks = Vec::new();
    let n_samples = track.samples.len();
    for (idx, s) in track.samples.iter().enumerate().step_by(3) {
        if !(s.left_gravel || s.right_gravel) {
            continue;
        }
        let side = if s.left_gravel { 1.0 } else { -1.0 };
        let prev = &track.samples[(idx + n_samples - 1) % n_samples];
        let next = &track.samples[(idx + 1) % n_samples];
        let p_prev = prev.pos + prev.normal * (side * prev.barrier_offset_for_side(side));
        let p_curr = s.pos + s.normal * (side * s.barrier_offset_for_side(side));
        let p_next = next.pos + next.normal * (side * next.barrier_offset_for_side(side));
        let mut b_tan = (p_next - p_prev).normalize_or_zero();
        if b_tan.length_squared() < 1e-6 {
            b_tan = s.tangent;
        }
        let b_inward = Vec2::new(b_tan.y, -b_tan.x) * (-side);
        let pos = p_curr + b_inward * 0.65;
        let angle = (-b_tan.y).atan2(b_tan.x);
        let tf = Transform::from_xyz(pos.x, 0.42, pos.y)
            .with_rotation(Quat::from_rotation_y(angle));
        if (idx / 3).is_multiple_of(2) {
            red_blocks.push((&tire_block_proto, tf));
        } else {
            white_blocks.push((&tire_block_proto, tf));
        }
    }
    if let Some(red_mesh) = merge_transformed_meshes(&red_blocks) {
        commands.spawn((Mesh3d(meshes.add(red_mesh)), MeshMaterial3d(barrier_red)));
    }
    if let Some(white_mesh) = merge_transformed_meshes(&white_blocks) {
        commands.spawn((
            Mesh3d(meshes.add(white_mesh)),
            MeshMaterial3d(barrier_white),
        ));
    }

    // 7. Start/Finish checkered strip & GT Cup overhead gantry.
    spawn_start_gantry(commands, meshes, materials, track);

    // 8. GeneRally-style pit grandstand and scenic pine trees for speed sense & shadows.
    spawn_scenic_props(commands, meshes, materials, track);
}

fn spawn_start_gantry(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let s0 = &track.samples[0];
    let heading = track.start_heading();
    let rot = Quat::from_rotation_y(heading);

    let black_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.08, 0.10),
        perceptual_roughness: 0.7,
        ..default()
    });
    let white_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.94, 0.94, 0.94),
        perceptual_roughness: 0.6,
        ..default()
    });
    let steel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.35, 0.40),
        metallic: 0.7,
        perceptual_roughness: 0.35,
        ..default()
    });
    let red_accent_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.86, 0.10, 0.14),
        perceptual_roughness: 0.35,
        emissive: LinearRgba::rgb(0.35, 0.02, 0.03),
        ..default()
    });

    // Checkered line (2 rows x 14 squares across asphalt, merged per color).
    let square_w = (s0.half_width * 2.0) / 14.0;
    let square_proto = Mesh::from(Cuboid::new(0.85, 0.016, square_w));
    let mut white_squares = Vec::with_capacity(14);
    let mut black_squares = Vec::with_capacity(14);
    for row in 0..2 {
        let x = (row as f32 - 0.5) * 0.85;
        for col in 0..14 {
            let z = -s0.half_width + (col as f32 + 0.5) * square_w;
            let tf = Transform::from_xyz(x, 0.01, z);
            if (row + col) % 2 == 0 {
                white_squares.push((&square_proto, tf));
            } else {
                black_squares.push((&square_proto, tf));
            }
        }
    }
    let white_squares_mesh = merge_transformed_meshes(&white_squares);
    let black_squares_mesh = merge_transformed_meshes(&black_squares);

    commands
        .spawn((
            Transform::from_xyz(s0.pos.x, 0.0, s0.pos.y).with_rotation(rot),
            Visibility::default(),
        ))
        .with_children(|parent| {
            if let Some(mesh) = white_squares_mesh {
                parent.spawn((
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(white_mat),
                    NotShadowCaster,
                ));
            }
            if let Some(mesh) = black_squares_mesh {
                parent.spawn((
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(black_mat.clone()),
                    NotShadowCaster,
                ));
            }

            // Gantry pillars & bridge spanning the track.
            let span_half = s0.half_width + 1.4;
            let pillar_mesh = meshes.add(Cuboid::new(0.6, 5.2, 0.6));
            for z_sign in [-1.0f32, 1.0f32] {
                parent.spawn((
                    Mesh3d(pillar_mesh.clone()),
                    MeshMaterial3d(steel_mat.clone()),
                    Transform::from_xyz(0.0, 2.6, z_sign * span_half),
                ));
            }
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(1.1, 1.25, span_half * 2.0 + 0.8))),
                MeshMaterial3d(black_mat.clone()),
                Transform::from_xyz(0.0, 5.3, 0.0),
            ));
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(1.16, 0.28, span_half * 2.0))),
                MeshMaterial3d(red_accent_mat),
                Transform::from_xyz(0.0, 5.65, 0.0),
            ));
        });
}

fn spawn_scenic_props(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let trunk_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.20, 0.12),
        perceptual_roughness: 0.9,
        ..default()
    });
    let foliage_dark = materials.add(StandardMaterial {
        base_color: Color::srgb(0.09, 0.25, 0.11),
        perceptual_roughness: 0.88,
        ..default()
    });
    let foliage_mid = materials.add(StandardMaterial {
        base_color: Color::srgb(0.13, 0.31, 0.14),
        perceptual_roughness: 0.88,
        ..default()
    });

    let trunk_proto = Cylinder::new(0.28, 1.8).mesh().resolution(8).build();
    let cone_low_proto = Cone::new(1.9, 3.8).mesh().resolution(8).build();
    let cone_high_proto = Cone::new(1.35, 3.0).mesh().resolution(8).build();

    let mut trunk_parts = Vec::new();
    let mut foliage_dark_parts = Vec::new();
    let mut foliage_mid_parts = Vec::new();

    // Place stylized pine clusters outside barriers around the circuit.
    for (idx, sample) in track.samples.iter().enumerate().step_by(14) {
        if idx < 18 || idx > track.samples.len() - 18 {
            continue; // Keep start/finish grandstand zone clear.
        }
        let side = if (idx / 14).is_multiple_of(2) { 1.0 } else { -1.0 };
        let dist = sample.barrier_offset_for_side(side) + 7.0 + ((idx * 17) % 11) as f32;
        let base_pos = sample.pos + sample.normal * (side * dist);

        // Ensure trees never intrude onto another nearby track segment.
        let proj = track.project_point(base_pos);
        if proj.lateral.abs() < proj.barrier_offset + 3.5 {
            continue;
        }

        let scale = 0.85 + ((idx * 7) % 5) as f32 * 0.1;
        let tree_tf = Transform::from_xyz(base_pos.x, 0.0, base_pos.y).with_scale(Vec3::splat(scale));

        trunk_parts.push((&trunk_proto, tree_tf * Transform::from_xyz(0.0, 0.9, 0.0)));
        let target_foliage = if (idx / 14).is_multiple_of(3) {
            &mut foliage_dark_parts
        } else {
            &mut foliage_mid_parts
        };
        target_foliage.push((&cone_low_proto, tree_tf * Transform::from_xyz(0.0, 3.3, 0.0)));
        target_foliage.push((&cone_high_proto, tree_tf * Transform::from_xyz(0.0, 5.1, 0.0)));
    }

    if let Some(mesh) = merge_transformed_meshes(&trunk_parts) {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(trunk_mat)));
    }
    if let Some(mesh) = merge_transformed_meshes(&foliage_dark_parts) {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(foliage_dark)));
    }
    if let Some(mesh) = merge_transformed_meshes(&foliage_mid_parts) {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(foliage_mid)));
    }

    // Pit-straight grandstand overlooking Start/Finish.
    let concrete_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.62, 0.63, 0.66),
        perceptual_roughness: 0.85,
        ..default()
    });
    let roof_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.16, 0.20),
        metallic: 0.4,
        perceptual_roughness: 0.45,
        ..default()
    });
    let seats_red = materials.add(StandardMaterial {
        base_color: Color::srgb(0.78, 0.15, 0.16),
        perceptual_roughness: 0.65,
        ..default()
    });

    commands
        .spawn((
            Transform::from_xyz(12.0, 0.0, -143.0),
            Visibility::default(),
        ))
        .with_children(|parent| {
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(42.0, 2.2, 8.5))),
                MeshMaterial3d(concrete_mat.clone()),
                Transform::from_xyz(0.0, 1.1, 0.0),
            ));
            for tier in 0..3 {
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(40.0, 0.7, 2.2))),
                    MeshMaterial3d(seats_red.clone()),
                    Transform::from_xyz(0.0, 2.5 + tier as f32 * 0.9, 2.5 - tier as f32 * 2.3),
                ));
            }
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(43.5, 0.35, 10.5))),
                MeshMaterial3d(roof_mat),
                Transform::from_xyz(0.0, 6.2, 0.5)
                    .with_rotation(Quat::from_rotation_x(0.12)),
            ));
        });
}

/// Builds a closed continuous horizontal ribbon mesh from sample lateral offsets `(right, left)`.
fn build_closed_ribbon_mesh(
    samples: &[TrackSample],
    y: f32,
    offsets: impl Fn(&TrackSample) -> (f32, f32),
) -> Mesh {
    let n = samples.len();
    let mut positions = Vec::with_capacity(n * 4);
    let mut normals = Vec::with_capacity(n * 4);
    let mut uvs = Vec::with_capacity(n * 4);
    let mut indices = Vec::with_capacity(n * 6);

    for i in 0..n {
        let j = (i + 1) % n;
        let a = &samples[i];
        let b = &samples[j];
        let (a_r, a_l) = offsets(a);
        let (b_r, b_l) = offsets(b);

        let l0 = a.pos + a.normal * a_l;
        let r0 = a.pos + a.normal * a_r;
        let l1 = b.pos + b.normal * b_l;
        let r1 = b.pos + b.normal * b_r;

        let base = positions.len() as u32;
        positions.push([l0.x, y, l0.y]);
        positions.push([r0.x, y, r0.y]);
        positions.push([l1.x, y, l1.y]);
        positions.push([r1.x, y, r1.y]);

        normals.extend([[0.0, 1.0, 0.0]; 4]);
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

fn build_conditional_ribbon_mesh(
    samples: &[TrackSample],
    y: f32,
    predicate: impl Fn(&TrackSample) -> bool,
    offsets: impl Fn(&TrackSample) -> (f32, f32),
) -> Option<Mesh> {
    let n = samples.len();
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();

    for i in 0..n {
        let a = &samples[i];
        if !predicate(a) {
            continue;
        }
        let b = &samples[(i + 1) % n];
        let (a_r, a_l) = offsets(a);
        let (b_r, b_l) = offsets(b);

        let l0 = a.pos + a.normal * a_l;
        let r0 = a.pos + a.normal * a_r;
        let l1 = b.pos + b.normal * b_l;
        let r1 = b.pos + b.normal * b_r;

        let base = positions.len() as u32;
        positions.push([l0.x, y, l0.y]);
        positions.push([r0.x, y, r0.y]);
        positions.push([l1.x, y, l1.y]);
        positions.push([r1.x, y, r1.y]);

        normals.extend([[0.0, 1.0, 0.0]; 4]);
        uvs.extend([[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]]);
        indices.extend([base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }

    if positions.is_empty() {
        return None;
    }

    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices)),
    )
}

fn build_curb_mesh(samples: &[TrackSample], curb_width: f32, want_red: bool) -> Option<Mesh> {
    let n = samples.len();
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();
    let y = 0.035;

    for i in 0..n {
        if i.is_multiple_of(2) != want_red {
            continue;
        }
        let a = &samples[i];
        let b = &samples[(i + 1) % n];

        for (enabled, sign) in [(a.left_curb, 1.0f32), (a.right_curb, -1.0f32)] {
            if !enabled {
                continue;
            }
            let (inner_a, outer_a) = (a.half_width * sign, (a.half_width + curb_width) * sign);
            let (inner_b, outer_b) = (b.half_width * sign, (b.half_width + curb_width) * sign);
            let (l_a, r_a) = if sign > 0.0 {
                (outer_a, inner_a)
            } else {
                (inner_a, outer_a)
            };
            let (l_b, r_b) = if sign > 0.0 {
                (outer_b, inner_b)
            } else {
                (inner_b, outer_b)
            };

            let l0 = a.pos + a.normal * l_a;
            let r0 = a.pos + a.normal * r_a;
            let l1 = b.pos + b.normal * l_b;
            let r1 = b.pos + b.normal * r_b;

            let base = positions.len() as u32;
            positions.push([l0.x, y, l0.y]);
            positions.push([r0.x, y, r0.y]);
            positions.push([l1.x, y, l1.y]);
            positions.push([r1.x, y, r1.y]);
            normals.extend([[0.0, 1.0, 0.0]; 4]);
            uvs.extend([[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]]);
            indices.extend([base, base + 1, base + 2, base + 2, base + 1, base + 3]);
        }
    }

    if positions.is_empty() {
        return None;
    }

    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices)),
    )
}

fn build_barrier_wall_mesh(samples: &[TrackSample], side: f32) -> Mesh {
    let n = samples.len();
    let mut positions = Vec::with_capacity(n * 8);
    let mut normals = Vec::with_capacity(n * 8);
    let mut uvs = Vec::with_capacity(n * 8);
    let mut indices = Vec::with_capacity(n * 12);
    let height = 0.95;

    for i in 0..n {
        let a = &samples[i];
        let b = &samples[(i + 1) % n];

        let p0 = a.pos + a.normal * (side * a.barrier_offset_for_side(side));
        let p1 = b.pos + b.normal * (side * b.barrier_offset_for_side(side));

        let seg_dir = (p1 - p0).normalize_or_zero();
        let n_in = if seg_dir.length_squared() > 1e-6 {
            Vec2::new(seg_dir.y, -seg_dir.x) * (-side)
        } else {
            a.normal * (-side)
        };
        let n_in_arr = [n_in.x, 0.0, n_in.y];
        let n_out_arr = [-n_in.x, 0.0, -n_in.y];

        // Front (inward-facing) quad.
        let front = positions.len() as u32;
        positions.push([p0.x, height, p0.y]);
        positions.push([p0.x, 0.0, p0.y]);
        positions.push([p1.x, height, p1.y]);
        positions.push([p1.x, 0.0, p1.y]);
        normals.extend([n_in_arr; 4]);
        uvs.extend([[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]]);

        // Back (outward-facing) quad with its own outward normal.
        let back = positions.len() as u32;
        positions.push([p0.x, height, p0.y]);
        positions.push([p0.x, 0.0, p0.y]);
        positions.push([p1.x, height, p1.y]);
        positions.push([p1.x, 0.0, p1.y]);
        normals.extend([n_out_arr; 4]);
        uvs.extend([[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]]);

        if side > 0.0 {
            indices.extend([front, front + 1, front + 2, front + 2, front + 1, front + 3]);
            indices.extend([back, back + 2, back + 1, back + 2, back + 3, back + 1]);
        } else {
            indices.extend([front, front + 2, front + 1, front + 2, front + 3, front + 1]);
            indices.extend([back, back + 1, back + 2, back + 2, back + 1, back + 3]);
        }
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

fn merge_transformed_meshes(parts: &[(&Mesh, Transform)]) -> Option<Mesh> {
    if parts.is_empty() {
        return None;
    }
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for (mesh, tf) in parts {
        let Some(VertexAttributeValues::Float32x3(pos_attr)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let norm_attr = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(n)) => Some(n.as_slice()),
            _ => None,
        };
        let uv_attr = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(u)) => Some(u.as_slice()),
            _ => None,
        };

        let base = positions.len() as u32;
        let inv_scale = Vec3::new(
            if tf.scale.x.abs() > 1e-6 { 1.0 / tf.scale.x } else { 1.0 },
            if tf.scale.y.abs() > 1e-6 { 1.0 / tf.scale.y } else { 1.0 },
            if tf.scale.z.abs() > 1e-6 { 1.0 / tf.scale.z } else { 1.0 },
        );

        for (idx, &p) in pos_attr.iter().enumerate() {
            let wp = tf.transform_point(Vec3::from_array(p));
            positions.push(wp.to_array());

            let n = norm_attr
                .and_then(|arr| arr.get(idx))
                .copied()
                .unwrap_or([0.0, 1.0, 0.0]);
            let wn = (tf.rotation * (Vec3::from_array(n) * inv_scale)).normalize_or_zero();
            normals.push(wn.to_array());

            let uv = uv_attr
                .and_then(|arr| arr.get(idx))
                .copied()
                .unwrap_or([0.0, 0.0]);
            uvs.push(uv);
        }

        match mesh.indices() {
            Some(Indices::U16(idxs)) => {
                indices.extend(idxs.iter().map(|&i| base + i as u32));
            }
            Some(Indices::U32(idxs)) => {
                indices.extend(idxs.iter().map(|&i| base + i));
            }
            None => {
                indices.extend((0..pos_attr.len() as u32).map(|i| base + i));
            }
        }
    }

    if positions.is_empty() {
        return None;
    }

    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices)),
    )
}
