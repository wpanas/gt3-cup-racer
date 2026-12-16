use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    pbr::ExtendedMaterial,
    prelude::*,
};
use sim::{Track, TrackSample};

use crate::{
    textures,
    wet_asphalt::{WetAsphaltExtension, WetAsphaltMaterial, WetAsphaltMaterialHandle},
};

pub fn spawn_track_scene(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    wet_materials: &mut Assets<WetAsphaltMaterial>,
    images: &mut Assets<Image>,
    track: &Track,
) {
    let pbr = textures::create_track_pbr_textures(images);

    // 1. Expansive night-lit mowed stadium grass ground plane.
    let grass_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.68, 0.78, 0.70),
        base_color_texture: Some(pbr.grass_albedo),
        normal_map_texture: Some(pbr.grass_normal),
        perceptual_roughness: 0.90,
        reflectance: 0.10,
        ..default()
    });
    let mut grass_mesh = Plane3d::default().mesh().size(2200.0, 2200.0).build();
    if let Some(VertexAttributeValues::Float32x2(uvs)) = grass_mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
    {
        for uv in uvs.iter_mut() {
            uv[0] *= 85.0;
            uv[1] *= 85.0;
        }
    }
    let _ = grass_mesh.generate_tangents();
    commands.spawn((
        Mesh3d(meshes.add(grass_mesh)),
        MeshMaterial3d(grass_mat),
        Transform::from_xyz(0.0, -0.05, 0.0),
        NotShadowCaster,
    ));

    // 2. Post-rain wet racing asphalt ribbon with custom WESL puddle reflection shader.
    let asphalt_mat = wet_materials.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::srgb(0.85, 0.88, 0.94),
            base_color_texture: Some(pbr.asphalt_albedo),
            metallic_roughness_texture: Some(pbr.asphalt_metallic_roughness),
            normal_map_texture: Some(pbr.asphalt_normal),
            metallic: 0.0,
            perceptual_roughness: 1.0,
            reflectance: 0.68,
            ..default()
        },
        extension: WetAsphaltExtension::initial(),
    });
    commands.insert_resource(WetAsphaltMaterialHandle(asphalt_mat.clone()));
    let asphalt_mesh = build_closed_ribbon_mesh(
        &track.samples,
        0.0,
        24.0,
        |s| (-s.half_width, s.half_width),
    );
    commands.spawn((
        Mesh3d(meshes.add(asphalt_mesh)),
        MeshMaterial3d(asphalt_mat),
        NotShadowCaster,
    ));

    // 3. Crisp white track-edge lines.
    let white_line_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.94, 0.97),
        perceptual_roughness: 0.42,
        reflectance: 0.45,
        ..default()
    });
    let left_line = build_closed_ribbon_mesh(&track.samples, 0.008, 12.0, |s| {
        (s.half_width - 0.32, s.half_width - 0.06)
    });
    let right_line = build_closed_ribbon_mesh(&track.samples, 0.008, 12.0, |s| {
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

    // 4. Raked gravel runoff traps at sharp braking corners.
    let gravel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.85, 0.82, 0.78),
        base_color_texture: Some(pbr.gravel_albedo),
        normal_map_texture: Some(pbr.gravel_normal),
        perceptual_roughness: 0.94,
        reflectance: 0.08,
        ..default()
    });
    if let Some(left_gravel) = build_conditional_ribbon_mesh(
        &track.samples,
        -0.015,
        8.0,
        |s| s.left_gravel,
        |s| {
            let outer_base = if s.left_curb {
                s.half_width + track.curb_width
            } else {
                s.half_width
            };
            (s.half_width, outer_base + track.gravel_width)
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
        8.0,
        |s| s.right_gravel,
        |s| {
            let outer_base = if s.right_curb {
                s.half_width + track.curb_width
            } else {
                s.half_width
            };
            (-(outer_base + track.gravel_width), -s.half_width)
        },
    ) {
        commands.spawn((
            Mesh3d(meshes.add(right_gravel)),
            MeshMaterial3d(gravel_mat),
            NotShadowCaster,
        ));
    }

    // 5. Raised alternating red & white weathered apex curbs.
    let red_curb_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.86, 0.14, 0.15),
        base_color_texture: Some(pbr.curb_albedo.clone()),
        perceptual_roughness: 0.48,
        reflectance: 0.42,
        ..default()
    });
    let white_curb_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.93, 0.94, 0.96),
        base_color_texture: Some(pbr.curb_albedo),
        perceptual_roughness: 0.48,
        reflectance: 0.42,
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

    // Starting grid boxes & dark rubbered-in braking-zone patches.
    spawn_track_markings(commands, meshes, materials, track);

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

    // 7. Start/Finish checkered strip & illuminated GT Cup gantry + sector bridges.
    spawn_start_gantry(commands, meshes, materials, track);
    spawn_sector_gantries(commands, meshes, materials, track);

    // 8. FIA painted corner runoff aprons & grip stripes.
    spawn_fia_runoff_aprons(commands, meshes, materials, track);

    // 9. Stadium floodlight towers casting glowing pools across the wet asphalt.
    spawn_floodlight_towers(commands, meshes, materials, images, track);

    // 10. Pit complex, timing tower, grandstands, marshal LEDs, chevrons, reflectors, and pine groves.
    spawn_scenic_props(commands, meshes, materials, track);
}

/// Spawns Paul Ricard-style dark paved corner shoulders with crimson & cobalt grip stripes.
fn spawn_fia_runoff_aprons(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let apron_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.09, 0.12),
        perceptual_roughness: 0.42,
        reflectance: 0.42,
        ..default()
    });
    let red_stripe_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.82, 0.14, 0.16),
        perceptual_roughness: 0.45,
        reflectance: 0.35,
        ..default()
    });
    let blue_stripe_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.36, 0.82),
        perceptual_roughness: 0.45,
        reflectance: 0.35,
        ..default()
    });

    for (want_left, sign) in [(true, 1.0f32), (false, -1.0f32)] {
        if let Some(apron) = build_conditional_ribbon_mesh(
            &track.samples,
            -0.024,
            12.0,
            |s| {
                if want_left {
                    s.curvature < -0.011 && !s.left_gravel
                } else {
                    s.curvature > 0.011 && !s.right_gravel
                }
            },
            |s| {
                let has_curb = if want_left { s.left_curb } else { s.right_curb };
                let outer_base = s.half_width + if has_curb { track.curb_width } else { 0.0 };
                let outer = (outer_base + 3.4).min(s.barrier_offset_for_side(sign) - 0.3);
                if want_left {
                    (s.half_width, outer)
                } else {
                    (-outer, -s.half_width)
                }
            },
        ) {
            commands.spawn((
                Mesh3d(meshes.add(apron)),
                MeshMaterial3d(apron_mat.clone()),
                NotShadowCaster,
            ));
        }
    }

    // Angled crimson & cobalt traction stripes across the runoff shoulders.
    let stripe_proto = Mesh::from(Cuboid::new(0.95, 0.012, 2.75));
    let mut red_parts = Vec::new();
    let mut blue_parts = Vec::new();
    for (idx, s) in track.samples.iter().enumerate().step_by(2) {
        for (want_left, sign) in [(true, 1.0f32), (false, -1.0f32)] {
            let active = if want_left {
                s.curvature < -0.011 && !s.left_gravel
            } else {
                s.curvature > 0.011 && !s.right_gravel
            };
            if !active {
                continue;
            }
            let has_curb = if want_left { s.left_curb } else { s.right_curb };
            let inner = s.half_width + if has_curb { track.curb_width } else { 0.0 };
            let mid = inner + 1.65;
            if mid + 1.3 > s.barrier_offset_for_side(sign) {
                continue;
            }
            let pos = s.pos + s.normal * (sign * mid);
            let angle = (-s.tangent.y).atan2(s.tangent.x) + sign * 0.42;
            let tf = Transform::from_xyz(pos.x, -0.014, pos.y)
                .with_rotation(Quat::from_rotation_y(angle));
            if (idx / 2).is_multiple_of(2) {
                red_parts.push((&stripe_proto, tf));
            } else {
                blue_parts.push((&stripe_proto, tf));
            }
        }
    }
    if let Some(mesh) = merge_transformed_meshes(&red_parts) {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(red_stripe_mat),
            NotShadowCaster,
        ));
    }
    if let Some(mesh) = merge_transformed_meshes(&blue_parts) {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(blue_stripe_mat),
            NotShadowCaster,
        ));
    }
}

/// Spawns two illuminated overhead sector sponsor bridges around the circuit.
fn spawn_sector_gantries(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let steel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.22, 0.24, 0.29),
        metallic: 0.72,
        perceptual_roughness: 0.36,
        ..default()
    });
    let fascia_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.06, 0.07, 0.10),
        perceptual_roughness: 0.6,
        ..default()
    });
    let flood_strip_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.98, 1.0),
        emissive: LinearRgba::rgb(6.5, 7.2, 8.5),
        ..default()
    });

    let sector_specs = [
        (
            0.44f32,
            Color::srgb(0.18, 0.92, 1.0),
            LinearRgba::rgb(0.6, 4.8, 6.8),
        ),
        (
            0.73f32,
            Color::srgb(1.0, 0.64, 0.12),
            LinearRgba::rgb(6.4, 2.8, 0.3),
        ),
    ];

    for (frac, led_col, led_emissive) in sector_specs {
        let s = track.sample_at_s(track.total_length * frac);
        let angle = (-s.tangent.y).atan2(s.tangent.x);
        let span_half = s.half_width + 1.5;
        let led_mat = materials.add(StandardMaterial {
            base_color: led_col,
            emissive: led_emissive,
            ..default()
        });

        commands
            .spawn((
                Transform::from_xyz(s.pos.x, 0.0, s.pos.y)
                    .with_rotation(Quat::from_rotation_y(angle)),
                Visibility::default(),
            ))
            .with_children(|parent| {
                let pillar = meshes.add(Cuboid::new(0.55, 5.2, 0.55));
                for z_sign in [-1.0f32, 1.0f32] {
                    parent.spawn((
                        Mesh3d(pillar.clone()),
                        MeshMaterial3d(steel_mat.clone()),
                        Transform::from_xyz(0.0, 2.6, z_sign * span_half),
                    ));
                }
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(1.0, 1.15, span_half * 2.0 + 0.8))),
                    MeshMaterial3d(fascia_mat.clone()),
                    Transform::from_xyz(0.0, 5.3, 0.0),
                ));
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(1.08, 0.24, span_half * 2.0))),
                    MeshMaterial3d(led_mat),
                    Transform::from_xyz(0.0, 5.75, 0.0),
                ));
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.28, 0.08, span_half * 1.7))),
                    MeshMaterial3d(flood_strip_mat.clone()),
                    Transform::from_xyz(0.0, 4.68, 0.0),
                ));
            });
    }
}

/// Spawns painted starting grid boxes behind S/F.
fn spawn_track_markings(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    // Staggered GT3 starting grid boxes behind S/F.
    let grid_line_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.90, 0.92, 0.95),
        perceptual_roughness: 0.45,
        reflectance: 0.4,
        ..default()
    });
    let side_bar = Mesh::from(Cuboid::new(2.2, 0.012, 0.14));
    let front_bar = Mesh::from(Cuboid::new(0.16, 0.012, 2.0));
    let mut grid_parts = Vec::new();
    for slot in 0..6 {
        let back_dist = 8.0 + slot as f32 * 7.5;
        let s_pos = (track.total_length - back_dist).rem_euclid(track.total_length);
        let sample = track.sample_at_s(s_pos);
        let lat = if slot % 2 == 0 { 2.6 } else { -2.6 };
        let center = sample.pos + sample.normal * lat;
        let angle = (-sample.tangent.y).atan2(sample.tangent.x);
        let rot = Quat::from_rotation_y(angle);
        let base_tf = Transform::from_xyz(center.x, 0.01, center.y).with_rotation(rot);

        grid_parts.push((&front_bar, base_tf * Transform::from_xyz(1.1, 0.0, 0.0)));
        grid_parts.push((&side_bar, base_tf * Transform::from_xyz(0.0, 0.0, 0.93)));
        grid_parts.push((&side_bar, base_tf * Transform::from_xyz(0.0, 0.0, -0.93)));
    }
    if let Some(grid_mesh) = merge_transformed_meshes(&grid_parts) {
        commands.spawn((
            Mesh3d(meshes.add(grid_mesh)),
            MeshMaterial3d(grid_line_mat),
            NotShadowCaster,
        ));
    }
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
        base_color: Color::srgb(0.95, 0.14, 0.16),
        perceptual_roughness: 0.25,
        emissive: LinearRgba::rgb(4.5, 0.35, 0.35),
        ..default()
    });
    let start_light_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.18, 0.12),
        perceptual_roughness: 0.2,
        emissive: LinearRgba::rgb(12.0, 1.1, 0.4),
        ..default()
    });
    let gantry_flood_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.97, 1.0),
        emissive: LinearRgba::rgb(8.0, 8.5, 9.5),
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

            // Gantry pillars & illuminated GT3 truss bridge spanning the track.
            let span_half = s0.half_width + 1.5;
            let pillar_mesh = meshes.add(Cuboid::new(0.65, 5.4, 0.65));
            for z_sign in [-1.0f32, 1.0f32] {
                parent.spawn((
                    Mesh3d(pillar_mesh.clone()),
                    MeshMaterial3d(steel_mat.clone()),
                    Transform::from_xyz(0.0, 2.7, z_sign * span_half),
                ));
            }
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(1.2, 1.3, span_half * 2.0 + 1.0))),
                MeshMaterial3d(black_mat.clone()),
                Transform::from_xyz(0.0, 5.45, 0.0),
            ));
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(1.28, 0.24, span_half * 2.0 + 0.4))),
                MeshMaterial3d(red_accent_mat),
                Transform::from_xyz(0.0, 5.95, 0.0),
            ));
            // Under-bridge LED strip illuminating the checkered line.
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.32, 0.08, span_half * 1.75))),
                MeshMaterial3d(gantry_flood_mat),
                Transform::from_xyz(0.0, 4.78, 0.0),
            ));

            // Five glowing red start-light pods facing the starting grid (-X side of gantry).
            let pod_housing = meshes.add(Cuboid::new(0.24, 0.56, 0.42));
            let pod_lens = meshes.add(Sphere::new(0.12).mesh().ico(1).unwrap());
            for i in 0..5 {
                let z = (i as f32 - 2.0) * 1.15;
                parent.spawn((
                    Mesh3d(pod_housing.clone()),
                    MeshMaterial3d(black_mat.clone()),
                    Transform::from_xyz(-0.68, 5.38, z),
                ));
                parent.spawn((
                    Mesh3d(pod_lens.clone()),
                    MeshMaterial3d(start_light_mat.clone()),
                    Transform::from_xyz(-0.80, 5.38, z),
                ));
            }
        });
}

fn spawn_floodlight_towers(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    track: &Track,
) {
    let n = track.samples.len();
    if n == 0 {
        return;
    }

    let pool_tex = images.add(textures::generate_light_pool_texture(64));
    let pool_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.94, 0.84, 0.14),
        base_color_texture: Some(pool_tex),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        ..default()
    });
    let pool_quad = meshes.add(Plane3d::default().mesh().size(38.0, 38.0));

    let steel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.20, 0.25),
        metallic: 0.72,
        perceptual_roughness: 0.36,
        ..default()
    });
    let lamp_face_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.98, 0.92),
        emissive: LinearRgba::rgb(13.0, 12.2, 10.5),
        ..default()
    });

    let mast_proto = Mesh::from(Cuboid::new(0.38, 12.2, 0.38));
    let arm_proto = Mesh::from(Cuboid::new(0.30, 0.30, 3.8));
    let head_proto = Mesh::from(Cuboid::new(3.4, 0.48, 0.72));
    let face_proto = Mesh::from(Cuboid::new(3.1, 0.36, 0.24));
    let top_glow_proto = Mesh::from(Cuboid::new(3.1, 0.14, 0.48));

    let mut steel_parts = Vec::new();
    let mut face_parts = Vec::new();

    let tower_count = 10usize;
    let point_intensity = if cfg!(target_arch = "wasm32") {
        6_200_000.0
    } else {
        1_850_000.0
    };

    for t_idx in 0..tower_count {
        let idx = (t_idx * n) / tower_count;
        let sample = &track.samples[idx];
        let side = if sample.curvature.abs() > 0.006 {
            -sample.curvature.signum()
        } else if t_idx % 2 == 0 {
            -1.0
        } else {
            1.0
        };
        let tower_dist = sample.barrier_offset_for_side(side) + 2.4;
        let tower_pos = sample.pos + sample.normal * (side * tower_dist);
        let proj = track.project_point(tower_pos);
        if proj.lateral.abs() < proj.barrier_offset + 1.4 {
            continue;
        }

        let angle = (-sample.tangent.y).atan2(sample.tangent.x);
        // Local +Z points toward sample.normal (left); inward toward track is -side * Z.
        let inward_z = -side;
        let base_tf = Transform::from_xyz(tower_pos.x, 0.0, tower_pos.y)
            .with_rotation(Quat::from_rotation_y(angle));

        steel_parts.push((&mast_proto, base_tf * Transform::from_xyz(0.0, 6.1, 0.0)));
        steel_parts.push((
            &arm_proto,
            base_tf * Transform::from_xyz(0.0, 12.1, inward_z * 1.6),
        ));
        steel_parts.push((
            &head_proto,
            base_tf
                * Transform::from_xyz(0.0, 12.15, inward_z * 3.4)
                    .with_rotation(Quat::from_rotation_x(inward_z * 0.48)),
        ));
        face_parts.push((
            &face_proto,
            base_tf
                * Transform::from_xyz(0.0, 12.0, inward_z * 3.68)
                    .with_rotation(Quat::from_rotation_x(inward_z * 0.48)),
        ));
        face_parts.push((
            &top_glow_proto,
            base_tf
                * Transform::from_xyz(0.0, 12.36, inward_z * 3.42)
                    .with_rotation(Quat::from_rotation_x(inward_z * 0.48)),
        ));

        let light_pos = sample.pos + sample.normal * (side * (sample.half_width * 0.45));
        commands.spawn((
            PointLight {
                color: Color::srgb(1.0, 0.94, 0.84),
                intensity: point_intensity,
                range: 56.0,
                radius: 1.6,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_xyz(light_pos.x, 10.5, light_pos.y),
        ));
        commands.spawn((
            Mesh3d(pool_quad.clone()),
            MeshMaterial3d(pool_mat.clone()),
            Transform::from_xyz(light_pos.x, 0.015, light_pos.y),
            NotShadowCaster,
        ));
    }

    if let Some(mesh) = merge_transformed_meshes(&steel_parts) {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(steel_mat)));
    }
    if let Some(mesh) = merge_transformed_meshes(&face_parts) {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(lamp_face_mat),
            NotShadowCaster,
        ));
    }
}

fn spawn_scenic_props(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let trunk_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.16, 0.10),
        perceptual_roughness: 0.9,
        ..default()
    });
    let foliage_dark = materials.add(StandardMaterial {
        base_color: Color::srgb(0.06, 0.20, 0.10),
        perceptual_roughness: 0.88,
        ..default()
    });
    let foliage_mid = materials.add(StandardMaterial {
        base_color: Color::srgb(0.09, 0.26, 0.13),
        perceptual_roughness: 0.88,
        ..default()
    });
    let foliage_teal = materials.add(StandardMaterial {
        base_color: Color::srgb(0.06, 0.22, 0.17),
        perceptual_roughness: 0.86,
        ..default()
    });

    let trunk_proto = Cylinder::new(0.28, 1.8).mesh().resolution(8).build();
    let cone_low_proto = Cone::new(1.9, 3.8).mesh().resolution(8).build();
    let cone_high_proto = Cone::new(1.35, 3.0).mesh().resolution(8).build();

    let mut trunk_parts = Vec::new();
    let mut foliage_dark_parts = Vec::new();
    let mut foliage_mid_parts = Vec::new();
    let mut foliage_teal_parts = Vec::new();

    // Place layered pine groves outside barriers around the circuit.
    for (idx, sample) in track.samples.iter().enumerate().step_by(11) {
        if idx < 20 || idx > track.samples.len() - 20 {
            continue; // Keep start/finish pit & grandstand corridor clear.
        }
        let side = if (idx / 11).is_multiple_of(2) { 1.0 } else { -1.0 };
        let base_dist = sample.barrier_offset_for_side(side) + 6.5 + ((idx * 17) % 10) as f32;

        for cluster_i in 0..2 {
            let s_off = if cluster_i == 0 { 0.0 } else { 2.8 };
            let d_off = if cluster_i == 0 { 0.0 } else { 3.2 };
            let tree_pos = sample.pos
                + sample.normal * (side * (base_dist + d_off))
                + sample.tangent * s_off;

            let proj = track.project_point(tree_pos);
            if proj.lateral.abs() < proj.barrier_offset + 3.5 {
                continue;
            }

            let scale = 0.82 + (((idx + cluster_i * 5) * 7) % 6) as f32 * 0.11;
            let tree_tf =
                Transform::from_xyz(tree_pos.x, 0.0, tree_pos.y).with_scale(Vec3::splat(scale));

            trunk_parts.push((&trunk_proto, tree_tf * Transform::from_xyz(0.0, 0.9, 0.0)));
            let target_foliage = match (idx / 11 + cluster_i) % 3 {
                0 => &mut foliage_dark_parts,
                1 => &mut foliage_mid_parts,
                _ => &mut foliage_teal_parts,
            };
            target_foliage.push((&cone_low_proto, tree_tf * Transform::from_xyz(0.0, 3.3, 0.0)));
            target_foliage.push((&cone_high_proto, tree_tf * Transform::from_xyz(0.0, 5.1, 0.0)));
        }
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
    if let Some(mesh) = merge_transformed_meshes(&foliage_teal_parts) {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(foliage_teal)));
    }

    // Trackside braking-zone distance boards & glowing cyan/green marshal LED panels.
    spawn_trackside_boards_and_marshals(commands, meshes, materials, track);

    // Illuminated Pit Complex, Race-Control Timing Tower, and Grandstands.
    let concrete_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.45, 0.47, 0.52),
        perceptual_roughness: 0.82,
        ..default()
    });
    let roof_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.11, 0.13, 0.18),
        metallic: 0.48,
        perceptual_roughness: 0.38,
        ..default()
    });
    let seats_red = materials.add(StandardMaterial {
        base_color: Color::srgb(0.76, 0.14, 0.16),
        perceptual_roughness: 0.62,
        ..default()
    });
    let warm_pit_glow = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.86, 0.62),
        emissive: LinearRgba::rgb(5.5, 3.6, 1.8),
        ..default()
    });
    let canopy_light_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.96, 1.0),
        emissive: LinearRgba::rgb(4.5, 4.8, 5.5),
        ..default()
    });
    let tower_cyan_led = materials.add(StandardMaterial {
        base_color: Color::srgb(0.25, 0.90, 1.0),
        emissive: LinearRgba::rgb(0.8, 4.8, 6.8),
        ..default()
    });
    let tower_red_led = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.22, 0.18),
        emissive: LinearRgba::rgb(6.5, 0.8, 0.6),
        ..default()
    });

    // Main Pit-Straight Grandstand (left/-Z side of main straight).
    commands
        .spawn((
            Transform::from_xyz(12.0, 0.0, -143.5),
            Visibility::default(),
        ))
        .with_children(|parent| {
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(44.0, 2.2, 8.8))),
                MeshMaterial3d(concrete_mat.clone()),
                Transform::from_xyz(0.0, 1.1, 0.0),
            ));
            for tier in 0..3 {
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(41.5, 0.7, 2.2))),
                    MeshMaterial3d(seats_red.clone()),
                    Transform::from_xyz(0.0, 2.5 + tier as f32 * 0.9, 2.5 - tier as f32 * 2.3),
                ));
            }
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(45.5, 0.35, 10.8))),
                MeshMaterial3d(roof_mat.clone()),
                Transform::from_xyz(0.0, 6.3, 0.5)
                    .with_rotation(Quat::from_rotation_x(0.12)),
            ));
            // Under-canopy warm-white stadium strip lighting the crowd tiers.
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(42.0, 0.14, 0.32))),
                MeshMaterial3d(canopy_light_mat.clone()),
                Transform::from_xyz(0.0, 5.95, 3.8),
            ));
        });

    // Illuminated GT3 Pit Garages + Pit-Lane Apron + Race-Control Timing Tower on the infield (+Z) side of main straight.
    let pit_check = track.project_point(Vec2::new(10.0, -97.0));
    if pit_check.lateral.abs() >= pit_check.barrier_offset + 3.0 {
        let pit_apron_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.11, 0.12, 0.15),
            perceptual_roughness: 0.34,
            reflectance: 0.55,
            ..default()
        });
        let pit_line_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.78, 0.18),
            emissive: LinearRgba::rgb(0.8, 0.55, 0.08),
            ..default()
        });
        let truck_white_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.86, 0.88, 0.92),
            metallic: 0.3,
            perceptual_roughness: 0.38,
            ..default()
        });
        let truck_red_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.82, 0.14, 0.16),
            metallic: 0.4,
            perceptual_roughness: 0.35,
            ..default()
        });

        commands
            .spawn((
                Transform::from_xyz(8.0, 0.0, -96.5),
                Visibility::default(),
            ))
            .with_children(|parent| {
                // Paved wet pit-lane apron in front of the garages.
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(66.0, 0.04, 10.0))),
                    MeshMaterial3d(pit_apron_mat),
                    Transform::from_xyz(0.0, -0.02, -8.5),
                    NotShadowCaster,
                ));
                // Glowing amber pit-lane speed line & individual pit box dividers.
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(64.0, 0.02, 0.18))),
                    MeshMaterial3d(pit_line_mat.clone()),
                    Transform::from_xyz(0.0, 0.01, -12.6),
                    NotShadowCaster,
                ));
                for bay in 0..6 {
                    let x = -22.5 + bay as f32 * 9.0;
                    parent.spawn((
                        Mesh3d(meshes.add(Cuboid::new(6.8, 0.02, 0.14))),
                        MeshMaterial3d(pit_line_mat.clone()),
                        Transform::from_xyz(x, 0.01, -6.2),
                        NotShadowCaster,
                    ));
                }

                // Main pit building shell.
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(56.0, 4.4, 8.2))),
                    MeshMaterial3d(concrete_mat.clone()),
                    Transform::from_xyz(0.0, 2.2, 0.0),
                ));
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(58.0, 0.4, 11.2))),
                    MeshMaterial3d(roof_mat.clone()),
                    Transform::from_xyz(0.0, 4.6, -1.0),
                ));
                // Six warm-lit open garage bays facing the main straight (-Z).
                let bay_glow = meshes.add(Cuboid::new(6.4, 2.7, 0.25));
                for bay in 0..6 {
                    let x = -22.5 + bay as f32 * 9.0;
                    parent.spawn((
                        Mesh3d(bay_glow.clone()),
                        MeshMaterial3d(warm_pit_glow.clone()),
                        Transform::from_xyz(x, 1.5, -4.08),
                    ));
                }
                // Pit-roof crimson accent LED ribbon.
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(57.8, 0.22, 0.24))),
                    MeshMaterial3d(tower_red_led.clone()),
                    Transform::from_xyz(0.0, 4.7, -6.55),
                ));

                // Paddock team haulers parked behind the pit garages.
                for (ti, tx) in [-18.0f32, -2.0, 14.0].iter().enumerate() {
                    let mat = if ti == 1 {
                        truck_red_mat.clone()
                    } else {
                        truck_white_mat.clone()
                    };
                    parent.spawn((
                        Mesh3d(meshes.add(Cuboid::new(11.5, 3.2, 2.6))),
                        MeshMaterial3d(mat),
                        Transform::from_xyz(*tx, 1.6, 8.5),
                    ));
                }

                // Race-Control Timing Tower at the east end of the pit building.
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(5.6, 13.8, 5.6))),
                    MeshMaterial3d(roof_mat.clone()),
                    Transform::from_xyz(33.5, 6.9, 0.2),
                ));
                // Glowing cyan leaderboard bands & top red timing beacon.
                for band in 0..4 {
                    parent.spawn((
                        Mesh3d(meshes.add(Cuboid::new(5.85, 0.36, 5.85))),
                        MeshMaterial3d(tower_cyan_led.clone()),
                        Transform::from_xyz(33.5, 6.4 + band as f32 * 1.9, 0.2),
                    ));
                }
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(5.9, 0.45, 5.9))),
                    MeshMaterial3d(tower_red_led),
                    Transform::from_xyz(33.5, 13.7, 0.2),
                ));
            });
    }

    // Secondary corner grandstand overlooking Turn 3 Spitzkehre hairpin.
    let hairpin_sample = track.sample_at_s(track.total_length * 0.34);
    let gs2_side = if hairpin_sample.curvature.abs() > 0.004 {
        -hairpin_sample.curvature.signum()
    } else {
        1.0
    };
    let gs2_pos = hairpin_sample.pos
        + hairpin_sample.normal * (gs2_side * (hairpin_sample.barrier_offset_for_side(gs2_side) + 10.5));
    let gs2_proj = track.project_point(gs2_pos);
    if gs2_proj.lateral.abs() >= gs2_proj.barrier_offset + 5.5 {
        let angle = (-hairpin_sample.tangent.y).atan2(hairpin_sample.tangent.x)
            + if gs2_side > 0.0 { 0.0 } else { std::f32::consts::PI };
        commands
            .spawn((
                Transform::from_xyz(gs2_pos.x, 0.0, gs2_pos.y)
                    .with_rotation(Quat::from_rotation_y(angle)),
                Visibility::default(),
            ))
            .with_children(|parent| {
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(26.0, 1.8, 7.0))),
                    MeshMaterial3d(concrete_mat),
                    Transform::from_xyz(0.0, 0.9, 0.0),
                ));
                for tier in 0..3 {
                    parent.spawn((
                        Mesh3d(meshes.add(Cuboid::new(24.0, 0.65, 1.9))),
                        MeshMaterial3d(seats_red.clone()),
                        Transform::from_xyz(0.0, 2.0 + tier as f32 * 0.8, 2.0 - tier as f32 * 1.9),
                    ));
                }
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(27.0, 0.3, 8.8))),
                    MeshMaterial3d(roof_mat),
                    Transform::from_xyz(0.0, 5.2, 0.4)
                        .with_rotation(Quat::from_rotation_x(0.12)),
                ));
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(24.5, 0.14, 0.28))),
                    MeshMaterial3d(canopy_light_mat),
                    Transform::from_xyz(0.0, 4.9, 3.1),
                ));
            });
    }
}

fn spawn_trackside_boards_and_marshals(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let n = track.samples.len();
    if n < 20 {
        return;
    }

    let post_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.18, 0.22),
        metallic: 0.6,
        perceptual_roughness: 0.45,
        ..default()
    });
    let marshal_led_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 0.98, 0.62),
        emissive: LinearRgba::rgb(0.5, 5.2, 2.6),
        ..default()
    });
    let brake_board_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.95, 0.96),
        emissive: LinearRgba::rgb(0.35, 0.35, 0.38),
        perceptual_roughness: 0.4,
        ..default()
    });
    let brake_stripe_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.14, 0.14),
        emissive: LinearRgba::rgb(1.4, 0.12, 0.12),
        ..default()
    });

    let post_proto = Mesh::from(Cuboid::new(0.18, 2.2, 0.18));
    let led_panel_proto = Mesh::from(Cuboid::new(0.28, 0.85, 1.35));
    let board_proto = Mesh::from(Cuboid::new(0.32, 0.88, 1.75));
    let stripe_proto = Mesh::from(Cuboid::new(0.36, 0.24, 1.76));

    let mut post_parts = Vec::new();
    let mut marshal_parts = Vec::new();
    let mut board_parts = Vec::new();
    let mut stripe_parts = Vec::new();

    // Marshal LED light panels evenly spaced outside barriers.
    for m_idx in 0..8 {
        let idx = (m_idx * n) / 8 + 14;
        let sample = &track.samples[idx % n];
        let side = if m_idx % 2 == 0 { 1.0 } else { -1.0 };
        let pos = sample.pos + sample.normal * (side * (sample.barrier_offset_for_side(side) + 1.1));
        let proj = track.project_point(pos);
        if proj.lateral.abs() < proj.barrier_offset + 0.6 {
            continue;
        }
        let angle = (-sample.tangent.y).atan2(sample.tangent.x);
        let tf = Transform::from_xyz(pos.x, 0.0, pos.y).with_rotation(Quat::from_rotation_y(angle));
        post_parts.push((&post_proto, tf * Transform::from_xyz(0.0, 1.1, 0.0)));
        marshal_parts.push((&led_panel_proto, tf * Transform::from_xyz(0.0, 2.05, 0.0)));
    }

    // Braking-zone 150 / 100 / 50 marker boards approaching major corners.
    for i in 0..n {
        let prev_k = track.samples[(i + n - 1) % n].curvature.abs();
        let curr_k = track.samples[i].curvature.abs();
        if prev_k <= 0.0155 && curr_k > 0.0155 {
            let side = -track.samples[i].curvature.signum();
            for step_back in [6usize, 11, 16] {
                let s_idx = (i + n - step_back) % n;
                let s = &track.samples[s_idx];
                let pos = s.pos + s.normal * (side * (s.half_width + 2.2));
                let proj = track.project_point(pos);
                if proj.lateral.abs() < proj.half_width + 1.4 {
                    continue;
                }
                let angle = (-s.tangent.y).atan2(s.tangent.x);
                let tf = Transform::from_xyz(pos.x, 0.0, pos.y)
                    .with_rotation(Quat::from_rotation_y(angle));
                post_parts.push((&post_proto, tf * Transform::from_xyz(0.0, 0.75, 0.0)));
                board_parts.push((&board_proto, tf * Transform::from_xyz(0.0, 1.35, 0.0)));
                stripe_parts.push((&stripe_proto, tf * Transform::from_xyz(0.0, 1.55, 0.0)));
            }
        }
    }

    if let Some(mesh) = merge_transformed_meshes(&post_parts) {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(post_mat)));
    }
    if let Some(mesh) = merge_transformed_meshes(&marshal_parts) {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(marshal_led_mat),
            NotShadowCaster,
        ));
    }
    if let Some(mesh) = merge_transformed_meshes(&board_parts) {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(brake_board_mat)));
    }
    if let Some(mesh) = merge_transformed_meshes(&stripe_parts) {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(brake_stripe_mat),
            NotShadowCaster,
        ));
    }

    // Glowing amber LED corner chevron panels outside sharp braking corners.
    let chevron_panel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.09, 0.12),
        perceptual_roughness: 0.5,
        ..default()
    });
    let chevron_led_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.62, 0.10),
        emissive: LinearRgba::rgb(9.5, 3.4, 0.35),
        ..default()
    });
    let chev_board_proto = Mesh::from(Cuboid::new(1.8, 0.95, 0.22));
    let chev_led_proto = Mesh::from(Cuboid::new(0.42, 0.72, 0.26));
    let mut chev_board_parts = Vec::new();
    let mut chev_led_parts = Vec::new();
    for (idx, s) in track.samples.iter().enumerate().step_by(6) {
        if !(s.left_gravel || s.right_gravel) {
            continue;
        }
        let side = if s.left_gravel { 1.0 } else { -1.0 };
        let pos = s.pos + s.normal * (side * (s.barrier_offset_for_side(side) + 0.45));
        let proj = track.project_point(pos);
        if proj.lateral.abs() < proj.barrier_offset + 0.1 {
            continue;
        }
        let angle = (-s.tangent.y).atan2(s.tangent.x);
        let tf = Transform::from_xyz(pos.x, 1.25, pos.y).with_rotation(Quat::from_rotation_y(angle));
        chev_board_parts.push((&chev_board_proto, tf));
        chev_led_parts.push((
            &chev_led_proto,
            tf * Transform::from_xyz(-0.35, 0.0, 0.0)
                .with_rotation(Quat::from_rotation_z(0.32)),
        ));
        chev_led_parts.push((
            &chev_led_proto,
            tf * Transform::from_xyz(0.35, 0.0, 0.0)
                .with_rotation(Quat::from_rotation_z(0.32)),
        ));
        let _ = idx;
    }
    if let Some(mesh) = merge_transformed_meshes(&chev_board_parts) {
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(chevron_panel_mat)));
    }
    if let Some(mesh) = merge_transformed_meshes(&chev_led_parts) {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(chevron_led_mat),
            NotShadowCaster,
        ));
    }

    // Glowing ice-blue/white barrier edge reflector studs (cat's eyes) framing every corner.
    let reflector_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.86, 0.95, 1.0),
        emissive: LinearRgba::rgb(2.2, 3.2, 4.8),
        ..default()
    });
    let reflector_proto = Mesh::from(Cuboid::new(0.42, 0.12, 0.16));
    let mut reflector_parts = Vec::new();
    for s in track.samples.iter().step_by(5) {
        let angle = (-s.tangent.y).atan2(s.tangent.x);
        for side in [-1.0f32, 1.0f32] {
            let pos = s.pos + s.normal * (side * (s.barrier_offset_for_side(side) - 0.12));
            let tf = Transform::from_xyz(pos.x, 0.92, pos.y)
                .with_rotation(Quat::from_rotation_y(angle));
            reflector_parts.push((&reflector_proto, tf));
        }
    }
    if let Some(mesh) = merge_transformed_meshes(&reflector_parts) {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(reflector_mat),
            NotShadowCaster,
        ));
    }
}

/// Builds a closed continuous horizontal ribbon mesh from sample lateral offsets `(right, left)`
/// with seamless world-space XZ UVs and precomputed tangents for normal mapping.
fn build_closed_ribbon_mesh(
    samples: &[TrackSample],
    y: f32,
    tile_meters: f32,
    offsets: impl Fn(&TrackSample) -> (f32, f32),
) -> Mesh {
    let n = samples.len();
    let mut positions = Vec::with_capacity(n * 4);
    let mut normals = Vec::with_capacity(n * 4);
    let mut uvs = Vec::with_capacity(n * 4);
    let mut indices = Vec::with_capacity(n * 6);
    let inv_tile = 1.0 / tile_meters.max(0.1);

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
        uvs.extend([
            [l0.x * inv_tile, l0.y * inv_tile],
            [r0.x * inv_tile, r0.y * inv_tile],
            [l1.x * inv_tile, l1.y * inv_tile],
            [r1.x * inv_tile, r1.y * inv_tile],
        ]);
        indices.extend([base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices));
    let _ = mesh.generate_tangents();
    mesh
}

fn build_conditional_ribbon_mesh(
    samples: &[TrackSample],
    y: f32,
    tile_meters: f32,
    predicate: impl Fn(&TrackSample) -> bool,
    offsets: impl Fn(&TrackSample) -> (f32, f32),
) -> Option<Mesh> {
    let n = samples.len();
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();
    let inv_tile = 1.0 / tile_meters.max(0.1);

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
        uvs.extend([
            [l0.x * inv_tile, l0.y * inv_tile],
            [r0.x * inv_tile, r0.y * inv_tile],
            [l1.x * inv_tile, l1.y * inv_tile],
            [r1.x * inv_tile, r1.y * inv_tile],
        ]);
        indices.extend([base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }

    if positions.is_empty() {
        return None;
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices));
    let _ = mesh.generate_tangents();
    Some(mesh)
}

fn build_curb_mesh(samples: &[TrackSample], curb_width: f32, want_red: bool) -> Option<Mesh> {
    let n = samples.len();
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();
    let y_full = 0.035;
    let y_taper = 0.008;

    for i in 0..n {
        if i.is_multiple_of(2) != want_red {
            continue;
        }
        let prev = &samples[(i + n - 1) % n];
        let a = &samples[i];
        let b = &samples[(i + 1) % n];

        for (enabled, prev_enabled, next_enabled, sign) in [
            (a.left_curb, prev.left_curb, b.left_curb, 1.0f32),
            (a.right_curb, prev.right_curb, b.right_curb, -1.0f32),
        ] {
            if !enabled {
                continue;
            }
            let (width_a, y_a) = if !prev_enabled && next_enabled {
                (0.0, y_taper)
            } else {
                (curb_width, y_full)
            };
            let (width_b, y_b) = if prev_enabled && !next_enabled {
                (0.0, y_taper)
            } else {
                (curb_width, y_full)
            };

            let (inner_a, outer_a) = (a.half_width * sign, (a.half_width + width_a) * sign);
            let (inner_b, outer_b) = (b.half_width * sign, (b.half_width + width_b) * sign);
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
            positions.push([l0.x, y_a, l0.y]);
            positions.push([r0.x, y_a, r0.y]);
            positions.push([l1.x, y_b, l1.y]);
            positions.push([r1.x, y_b, r1.y]);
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
