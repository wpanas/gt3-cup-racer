use std::f32::consts::{FRAC_PI_2, PI};

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSamplerDescriptor},
    light::NotShadowCaster,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use sim::Track;

use crate::{SimSessionResource, VisualSyncState, track_mesh::merge_transformed_meshes};

/// Placement specification for a circuit grandstand.
#[derive(Debug, Clone, Copy)]
pub struct GrandstandPlacement {
    pub pos: Vec2,
    pub yaw: f32,
    pub length: f32,
    pub depth: f32,
    pub tiers: usize,
    pub has_vip_suites: bool,
    pub has_jumbotron: bool,
    pub is_main: bool,
}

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

/// Trackside team flag that sways in the breeze and waves faster during excitement.
#[derive(Component)]
pub struct GrandstandFlag {
    pub base_rot: Quat,
    pub phase: f32,
    pub stand_center: Vec2,
}

/// Night-time camera flash popper scattered in the grandstand tiers.
#[derive(Component)]
pub struct CameraFlash {
    pub stand_center: Vec2,
    pub rng_state: u32,
    pub cooldown: f32,
    pub active_left: f32,
}

/// Computes deterministic, clearance-checked grandstand placements around the circuit.
pub fn compute_grandstand_placements(track: &Track) -> Vec<GrandstandPlacement> {
    if track.samples.is_empty() || track.id == "test_pad" {
        return Vec::new();
    }

    let mut placements = Vec::with_capacity(5);

    // 1. Main Pit-Straight Grandstand (left/-Z side of main straight, facing +Z toward the grid).
    let main_pos = Vec2::new(8.0, -148.5);
    if has_footprint_clearance(track, main_pos, 0.0, 60.0, 12.5) {
        placements.push(GrandstandPlacement {
            pos: main_pos,
            yaw: 0.0,
            length: 60.0,
            depth: 12.5,
            tiers: 5,
            has_vip_suites: true,
            has_jumbotron: true,
            is_main: true,
        });
    }

    // 2–5. Key corner viewing zones: T1 Nordkurve, T3 Spitzkehre Hairpin, Porsche Esses, T9 Sachs.
    let corner_specs = [
        (0.14f32, 12.0f32, 32.0f32, 9.5f32, 4usize, true),
        (0.34f32, 11.5f32, 32.0f32, 9.5f32, 4usize, true),
        (0.56f32, 10.5f32, 26.0f32, 8.5f32, 3usize, false),
        (0.87f32, 11.5f32, 28.0f32, 9.5f32, 4usize, true),
    ];

    for (s_frac, base_extra, length, depth, tiers, has_jumbotron) in corner_specs {
        let sample = track.sample_at_s(track.total_length * s_frac);
        let side = if sample.curvature.abs() > 0.004 {
            -sample.curvature.signum()
        } else {
            1.0
        };
        let angle = (-sample.tangent.y).atan2(sample.tangent.x);
        let yaw = if side > 0.0 { angle } else { angle + PI };

        let mut chosen_pos = None;
        for nudge in 0..=4 {
            let dist = sample.barrier_offset_for_side(side) + base_extra + nudge as f32 * 2.0;
            let candidate = sample.pos + sample.normal * (side * dist);
            if has_footprint_clearance(track, candidate, yaw, length, depth) {
                chosen_pos = Some(candidate);
                break;
            }
        }

        if let Some(pos) = chosen_pos {
            placements.push(GrandstandPlacement {
                pos,
                yaw,
                length,
                depth,
                tiers,
                has_vip_suites: false,
                has_jumbotron,
                is_main: false,
            });
        }
    }

    placements
}

fn has_footprint_clearance(track: &Track, center: Vec2, yaw: f32, length: f32, depth: f32) -> bool {
    let (sin_y, cos_y) = yaw.sin_cos();
    let local_x = Vec2::new(cos_y, -sin_y);
    let local_z = Vec2::new(sin_y, cos_y);

    let check_offsets = [
        (0.0, 0.0),
        (-length * 0.48, depth * 0.45),
        (length * 0.48, depth * 0.45),
        (-length * 0.48, -depth * 0.45),
        (length * 0.48, -depth * 0.45),
    ];

    for (lx, lz) in check_offsets {
        let pt = center + local_x * lx + local_z * lz;
        let proj = track.project_point(pt);
        if proj.lateral.abs() < proj.barrier_offset + 5.0 {
            return false;
        }
    }
    true
}

/// Returns `true` if a world `(x, z)` point falls within any grandstand's clearance footprint.
pub fn is_inside_any_grandstand_footprint(track: &Track, world_xz: Vec2) -> bool {
    for p in compute_grandstand_placements(track) {
        let d = world_xz - p.pos;
        let (sin_y, cos_y) = p.yaw.sin_cos();
        let lx = d.x * cos_y - d.y * sin_y;
        let lz = d.x * sin_y + d.y * cos_y;
        if lx.abs() <= p.length * 0.5 + 6.5 && lz.abs() <= p.depth * 0.5 + 5.5 {
            return true;
        }
    }
    false
}

/// Normalized `[0, 1]` crowd proximity factor for audio swell near grandstands.
pub fn crowd_proximity_at(track: &Track, car_pos: Vec2) -> f32 {
    let mut best = 0.0f32;
    for p in compute_grandstand_placements(track) {
        let dist = car_pos.distance(p.pos);
        let prox = (1.0 - (dist - 15.0) / 60.0).clamp(0.0, 1.0);
        let weight = if p.is_main { 1.0 } else { 0.75 };
        best = best.max(prox * weight);
    }
    best
}

/// Normalized `[0, 1]` anticipation hype as the player approaches the finish line on a valid PB pace.
pub fn finish_approach_hype(session: &sim::GameSession) -> f32 {
    if session.run_state != sim::RunState::Racing
        || session.lap_invalidated
        || session.next_checkpoint < session.track.checkpoints.len()
        || session.track.total_length <= 0.0
    {
        return 0.0;
    }

    let progress = (session.last_s / session.track.total_length).clamp(0.0, 1.0);
    let approach_ramp = ((progress - 0.84) / 0.16).clamp(0.0, 1.0);
    let on_pb_pace = session.best_ghost.is_none() || session.ghost_delta.is_some_and(|d| d < 0.0);
    if on_pb_pace {
        approach_ramp.powf(1.25)
    } else {
        approach_ramp * 0.22
    }
}

/// Spawns all modern European GT grandstands, animated crowds, flags, flashes, and jumbotrons.
#[expect(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
)]
pub fn spawn_grandstands(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    track: &Track,
) {
    let placements = compute_grandstand_placements(track);
    if placements.is_empty() {
        return;
    }

    // Shared architectural PBR materials.
    let concrete_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.42, 0.44, 0.49),
        perceptual_roughness: 0.84,
        reflectance: 0.25,
        ..default()
    });
    let dark_steel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.16, 0.20),
        metallic: 0.75,
        perceptual_roughness: 0.36,
        ..default()
    });
    let roof_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.12, 0.16),
        metallic: 0.52,
        perceptual_roughness: 0.34,
        ..default()
    });
    let glass_railing_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.58, 0.76, 0.92, 0.35),
        alpha_mode: AlphaMode::Blend,
        metallic: 0.15,
        perceptual_roughness: 0.12,
        reflectance: 0.8,
        ..default()
    });
    let vip_glow_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.88, 0.68),
        emissive: LinearRgba::rgb(2.6, 1.85, 0.95),
        perceptual_roughness: 0.2,
        ..default()
    });
    let red_accent_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.14, 0.16),
        emissive: LinearRgba::rgb(3.2, 0.3, 0.25),
        ..default()
    });
    let canopy_light_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.97, 1.0),
        emissive: LinearRgba::rgb(4.8, 5.1, 5.8),
        ..default()
    });

    let seat_red_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.78, 0.13, 0.15),
        perceptual_roughness: 0.58,
        ..default()
    });
    let seat_white_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.88, 0.90, 0.93),
        perceptual_roughness: 0.58,
        ..default()
    });
    let seat_charcoal_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.18, 0.22),
        perceptual_roughness: 0.64,
        ..default()
    });

    let banner_tex = images.add(generate_fascia_banner_texture());
    let banner_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(banner_tex),
        emissive: LinearRgba::rgb(0.55, 0.55, 0.62),
        emissive_texture: None,
        perceptual_roughness: 0.42,
        ..default()
    });

    let screen_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.86, 1.0),
        emissive: LinearRgba::rgb(1.4, 3.6, 4.8),
        perceptual_roughness: 0.18,
        ..default()
    });
    commands.insert_resource(GrandstandAnimState {
        screen_mat: screen_mat.clone(),
    });

    // Spectator & flag materials.
    let fan_mats = [
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.88, 0.14, 0.16),
            perceptual_roughness: 0.72,
            ..default()
        }),
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.14, 0.42, 0.88),
            perceptual_roughness: 0.72,
            ..default()
        }),
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.92, 0.93, 0.95),
            perceptual_roughness: 0.72,
            ..default()
        }),
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.94, 0.72, 0.14),
            perceptual_roughness: 0.70,
            ..default()
        }),
    ];
    let head_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.82, 0.66, 0.55),
        perceptual_roughness: 0.75,
        ..default()
    });
    let flash_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        emissive: LinearRgba::rgb(18.0, 18.0, 20.0),
        ..default()
    });

    // Shared unit prototypes for merging.
    let unit_box = Mesh::from(Cuboid::new(1.0, 1.0, 1.0));
    let torso_proto = Mesh::from(Cuboid::new(0.36, 0.52, 0.24));
    let head_proto = Mesh::from(Cuboid::new(0.22, 0.22, 0.22));
    let flag_pole_proto = Cylinder::new(0.035, 2.1).mesh().resolution(6).build();
    let flag_pennant_mesh = meshes.add(Cuboid::new(0.95, 0.56, 0.04));
    let flash_mesh = meshes.add(Cuboid::new(0.26, 0.26, 0.26));

    // Accumulators for static architecture across all grandstands.
    let mut concrete_parts: Vec<(&Mesh, Transform)> = Vec::new();
    let mut steel_parts: Vec<(&Mesh, Transform)> = Vec::new();
    let mut roof_parts: Vec<(&Mesh, Transform)> = Vec::new();
    let mut glass_parts: Vec<(&Mesh, Transform)> = Vec::new();
    let mut vip_glow_parts: Vec<(&Mesh, Transform)> = Vec::new();
    let mut red_accent_parts: Vec<(&Mesh, Transform)> = Vec::new();
    let mut canopy_light_parts: Vec<(&Mesh, Transform)> = Vec::new();
    let mut seat_red_parts: Vec<(&Mesh, Transform)> = Vec::new();
    let mut seat_white_parts: Vec<(&Mesh, Transform)> = Vec::new();
    let mut seat_charcoal_parts: Vec<(&Mesh, Transform)> = Vec::new();
    let mut banner_parts: Vec<(&Mesh, Transform)> = Vec::new();
    let mut screen_parts: Vec<(&Mesh, Transform)> = Vec::new();

    for (stand_idx, p) in placements.iter().enumerate() {
        let base_y = track.terrain_height_at(p.pos);
        let base_tf = Transform::from_xyz(p.pos.x, base_y, p.pos.y)
            .with_rotation(Quat::from_rotation_y(p.yaw));
        macro_rules! push_box {
            ($list:expr, $pos:expr, $size:expr $(,)?) => {
                $list.push((
                    &unit_box,
                    base_tf * Transform::from_translation($pos).with_scale($size),
                ));
            };
        }

        let plinth_h = if p.is_main { 2.0 } else { 1.6 };
        let tier_rise = 0.72;
        let tier_run = (p.depth - 1.8) / p.tiers as f32;
        let front_z = p.depth * 0.5;
        let back_z = -p.depth * 0.5;

        // 1. Concrete foundation skirt, plinth base, rear structural wall, and front parapet wall.
        push_box!(
            &mut concrete_parts,
            Vec3::new(0.0, -1.75, 0.0),
            Vec3::new(p.length, 3.5, p.depth),
        );
        push_box!(
            &mut concrete_parts,
            Vec3::new(0.0, plinth_h * 0.5, 0.0),
            Vec3::new(p.length, plinth_h, p.depth),
        );
        let top_tier_y = plinth_h + p.tiers as f32 * tier_rise;
        push_box!(
            &mut concrete_parts,
            Vec3::new(0.0, top_tier_y * 0.5 + 0.4, back_z + 0.25),
            Vec3::new(p.length, top_tier_y + 0.8, 0.5),
        );
        // Front parapet wall.
        push_box!(
            &mut concrete_parts,
            Vec3::new(0.0, plinth_h + 0.35, front_z - 0.18),
            Vec3::new(p.length, 0.70, 0.34),
        );
        // Front metallic safety rail + tinted glass balustrade.
        push_box!(
            &mut steel_parts,
            Vec3::new(0.0, plinth_h + 1.05, front_z - 0.18),
            Vec3::new(p.length, 0.08, 0.10),
        );
        push_box!(
            &mut glass_parts,
            Vec3::new(0.0, plinth_h + 0.86, front_z - 0.18),
            Vec3::new(p.length - 0.4, 0.34, 0.05),
        );

        // Concourse tunnel entry portals along front plinth.
        let num_aisles = if p.is_main { 3 } else { 2 };
        let aisle_w = 1.5;
        let mut aisle_xs = Vec::with_capacity(num_aisles);
        for a in 0..num_aisles {
            let frac = (a as f32 + 1.0) / (num_aisles as f32 + 1.0);
            let ax = -p.length * 0.5 + frac * p.length;
            aisle_xs.push(ax);
            push_box!(
                &mut roof_parts,
                Vec3::new(ax, plinth_h * 0.42, front_z + 0.02),
                Vec3::new(aisle_w * 1.15, plinth_h * 0.72, 0.14),
            );
        }

        // Illuminated fascia banner along the front parapet.
        push_box!(
            &mut banner_parts,
            Vec3::new(0.0, plinth_h * 0.68, front_z + 0.03),
            Vec3::new(p.length * 0.92, 0.82, 0.06),
        );

        // 2. Stepped concrete tiers & segmented colored seat banks (skipping stair aisles).
        for t in 0..p.tiers {
            let ty = plinth_h + (t as f32 + 0.5) * tier_rise;
            let tz = front_z - 1.1 - (t as f32 + 0.5) * tier_run;
            push_box!(
                &mut concrete_parts,
                Vec3::new(0.0, ty - tier_rise * 0.25, tz),
                Vec3::new(p.length - 0.5, tier_rise * 0.55, tier_run + 0.15),
            );

            // Build horizontal seat segments between stair aisles.
            let mut seg_edges = Vec::with_capacity(num_aisles + 2);
            seg_edges.push(-p.length * 0.5 + 0.8);
            for &ax in &aisle_xs {
                seg_edges.push(ax - aisle_w * 0.5);
                seg_edges.push(ax + aisle_w * 0.5);
            }
            seg_edges.push(p.length * 0.5 - 0.8);

            for (seg_idx, pair) in seg_edges.as_chunks::<2>().0.iter().enumerate() {
                let x0 = pair[0];
                let x1 = pair[1];
                let seg_w = x1 - x0;
                if seg_w < 1.0 {
                    continue;
                }
                let cx = f32::midpoint(x0, x1);
                let target_seats = match (t + seg_idx) % 3 {
                    0 => &mut seat_red_parts,
                    1 => &mut seat_white_parts,
                    _ => &mut seat_charcoal_parts,
                };
                push_box!(
                    target_seats,
                    Vec3::new(cx, ty + 0.16, tz),
                    Vec3::new(seg_w, 0.28, tier_run * 0.65),
                );
            }
        }

        // 3. Structural steel truss columns & cantilevered canopy roof.
        let vip_extra_h = if p.has_vip_suites { 2.7 } else { 0.0 };
        let roof_y = top_tier_y + 2.4 + vip_extra_h;
        let roof_overhang_front = front_z + 1.2;
        let roof_d = p.depth + 2.2;
        let roof_cz = f32::midpoint(roof_overhang_front, back_z);

        let num_bays = if p.is_main { 7 } else { 5 };
        for b in 0..num_bays {
            let bx = -p.length * 0.48 + (b as f32 / (num_bays - 1) as f32) * (p.length * 0.96);
            // Rear vertical steel column.
            push_box!(
                &mut steel_parts,
                Vec3::new(bx, roof_y * 0.5, back_z + 0.35),
                Vec3::new(0.42, roof_y, 0.42),
            );
            // Cantilevered roof beam under the canopy.
            roof_parts.push((
                &unit_box,
                base_tf
                    * Transform::from_xyz(bx, roof_y - 0.15, roof_cz)
                        .with_rotation(Quat::from_rotation_x(0.08))
                        .with_scale(Vec3::new(0.32, 0.36, roof_d)),
            ));
            // Diagonal steel strut supporting the cantilever.
            steel_parts.push((
                &unit_box,
                base_tf
                    * Transform::from_xyz(bx, roof_y - 1.35, back_z + 2.2)
                        .with_rotation(Quat::from_rotation_x(-0.62))
                        .with_scale(Vec3::new(0.20, 0.22, 4.2)),
            ));
        }

        // Main tilted metallic canopy deck.
        roof_parts.push((
            &unit_box,
            base_tf
                * Transform::from_xyz(0.0, roof_y + 0.15, roof_cz)
                    .with_rotation(Quat::from_rotation_x(0.08))
                    .with_scale(Vec3::new(p.length + 1.6, 0.28, roof_d)),
        ));
        // Roof front fascia banner & crimson LED accent strip.
        push_box!(
            &mut banner_parts,
            Vec3::new(0.0, roof_y - 0.18, roof_overhang_front + 0.04),
            Vec3::new(p.length + 0.8, 0.62, 0.08),
        );
        push_box!(
            &mut red_accent_parts,
            Vec3::new(0.0, roof_y + 0.22, roof_overhang_front + 0.06),
            Vec3::new(p.length + 1.2, 0.14, 0.10),
        );
        // Under-canopy warm-white stadium downlight strip.
        push_box!(
            &mut canopy_light_parts,
            Vec3::new(0.0, roof_y - 0.36, front_z - 0.6),
            Vec3::new(p.length * 0.90, 0.12, 0.32),
        );

        // Optional shadowless warm PointLight on the Main Grandstand to illuminate the crowd & VIP deck.
        if p.is_main {
            let light_world = base_tf.transform_point(Vec3::new(0.0, roof_y - 1.2, front_z + 1.8));
            let intensity = if cfg!(target_arch = "wasm32") {
                2_400_000.0
            } else {
                720_000.0
            };
            commands.spawn((
                PointLight {
                    color: Color::srgb(1.0, 0.94, 0.84),
                    intensity,
                    range: 42.0,
                    radius: 1.5,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(light_world),
            ));
        }

        // 4. Illuminated VIP Hospitality Suites (Main Grandstand upper deck).
        if p.has_vip_suites {
            let vip_y = top_tier_y + 1.35;
            let vip_z = back_z + 2.1;
            let vip_w = p.length * 0.88;
            push_box!(
                &mut vip_glow_parts,
                Vec3::new(0.0, vip_y, vip_z),
                Vec3::new(vip_w - 0.6, 2.2, 3.0),
            );
            push_box!(
                &mut glass_parts,
                Vec3::new(0.0, vip_y, vip_z + 1.55),
                Vec3::new(vip_w, 2.35, 0.08),
            );
            // Vertical steel mullions across the VIP glass facade.
            let mullion_count = 9usize;
            for m in 0..mullion_count {
                let mx = -vip_w * 0.5 + (m as f32 / (mullion_count - 1) as f32) * vip_w;
                push_box!(
                    &mut steel_parts,
                    Vec3::new(mx, vip_y, vip_z + 1.58),
                    Vec3::new(0.18, 2.45, 0.16),
                );
            }
        }

        // 5. Trackside Jumbotron / LED Screen mounted on a steel pylon beside the stand.
        if p.has_jumbotron {
            let jx = p.length * 0.5 + 3.4;
            let jz = front_z - 0.6;
            let screen_w = if p.is_main { 7.8 } else { 5.8 };
            let screen_h = if p.is_main { 4.2 } else { 3.2 };
            let screen_y = 5.4;

            let j_tf = base_tf
                * Transform::from_xyz(jx, 0.0, jz).with_rotation(Quat::from_rotation_y(-0.24));
            steel_parts.push((
                &unit_box,
                j_tf * Transform::from_xyz(0.0, screen_y * 0.5, 0.0)
                    .with_scale(Vec3::new(0.55, screen_y, 0.55)),
            ));
            roof_parts.push((
                &unit_box,
                j_tf * Transform::from_xyz(0.0, screen_y, 0.0).with_scale(Vec3::new(
                    screen_w + 0.55,
                    screen_h + 0.55,
                    0.48,
                )),
            ));
            screen_parts.push((
                &unit_box,
                j_tf * Transform::from_xyz(0.0, screen_y, 0.25)
                    .with_scale(Vec3::new(screen_w, screen_h, 0.06)),
            ));
        }

        // 6. Animated Stylized Crowd (4 phase-batched groups per stand).
        let mut phase_bodies: [Vec<Vec<(&Mesh, Transform)>>; 4] = Default::default();
        let mut phase_heads: [Vec<(&Mesh, Transform)>; 4] = Default::default();

        for t in 0..p.tiers {
            let ty = plinth_h + (t as f32 + 0.5) * tier_rise + 0.42;
            let tz = front_z - 1.1 - (t as f32 + 0.5) * tier_run;

            let mut x = -p.length * 0.5 + 1.2;
            let mut seat_counter = 0usize;
            while x < p.length * 0.5 - 1.2 {
                seat_counter += 1;
                // Skip stair aisles.
                let in_aisle = aisle_xs.iter().any(|&ax| (x - ax).abs() < aisle_w * 0.58);
                if in_aisle {
                    x += 0.95;
                    continue;
                }

                let hash = hash_u32(
                    (stand_idx as u32)
                        .wrapping_mul(73_856_093)
                        .wrapping_add((t as u32).wrapping_mul(19_349_663))
                        .wrapping_add((seat_counter as u32).wrapping_mul(83_492_791)),
                );
                // ~84% occupancy for organic crowd spacing.
                if (hash & 0xFF) < 214 {
                    let jitter_x = (((hash >> 8) & 0xF) as f32 / 15.0 - 0.5) * 0.22;
                    let jitter_z = (((hash >> 12) & 0xF) as f32 / 15.0 - 0.5) * 0.16;
                    let scale_y = 0.88 + (((hash >> 16) & 0xF) as f32 / 15.0) * 0.22;
                    let phase_idx = ((hash >> 20) & 0x3) as usize;
                    let color_idx = ((hash >> 22) & 0x3) as usize;

                    if phase_bodies[phase_idx].is_empty() {
                        phase_bodies[phase_idx] = vec![Vec::new(); fan_mats.len()];
                    }
                    let spec_tf = base_tf
                        * Transform::from_xyz(x + jitter_x, ty, tz + jitter_z)
                            .with_scale(Vec3::new(1.0, scale_y, 1.0));
                    phase_bodies[phase_idx][color_idx].push((&torso_proto, spec_tf));
                    phase_heads[phase_idx]
                        .push((&head_proto, spec_tf * Transform::from_xyz(0.0, 0.38, 0.0)));
                }
                x += 0.94;
            }
        }

        for phase_idx in 0..4 {
            if phase_heads[phase_idx].is_empty() {
                continue;
            }
            let phase = phase_idx as f32 * FRAC_PI_2;
            commands
                .spawn((
                    CrowdWaveGroup {
                        base_y: 0.0,
                        phase,
                        stand_center: Vec2::new(p.pos.x, p.pos.y),
                    },
                    Transform::default(),
                    Visibility::default(),
                ))
                .with_children(|parent| {
                    for (c_idx, parts) in phase_bodies[phase_idx].iter().enumerate() {
                        if let Some(mesh) = merge_transformed_meshes(parts) {
                            parent.spawn((
                                Mesh3d(meshes.add(mesh)),
                                MeshMaterial3d(fan_mats[c_idx].clone()),
                                NotShadowCaster,
                            ));
                        }
                    }
                    if let Some(head_mesh) = merge_transformed_meshes(&phase_heads[phase_idx]) {
                        parent.spawn((
                            Mesh3d(meshes.add(head_mesh)),
                            MeshMaterial3d(head_mat.clone()),
                            NotShadowCaster,
                        ));
                    }
                });
        }

        // 7. Waving Team Flags along the front & upper tiers.
        let num_flags = if p.is_main { 4 } else { 2 };
        for f_idx in 0..num_flags {
            let fx = -p.length * 0.36
                + (f_idx as f32 / (num_flags - 1).max(1) as f32) * (p.length * 0.72);
            let fz = front_z - 0.55;
            let fy = plinth_h + 0.95;

            let pole_tf = base_tf * Transform::from_xyz(fx, fy + 0.95, fz);
            steel_parts.push((&flag_pole_proto, pole_tf));

            let pennant_tf = base_tf * Transform::from_xyz(fx + 0.48, fy + 1.68, fz);
            commands.spawn((
                Mesh3d(flag_pennant_mesh.clone()),
                MeshMaterial3d(fan_mats[(stand_idx + f_idx) % fan_mats.len()].clone()),
                pennant_tf,
                NotShadowCaster,
                GrandstandFlag {
                    base_rot: pennant_tf.rotation,
                    phase: stand_idx as f32 * 1.3 + f_idx as f32 * 1.7,
                    stand_center: Vec2::new(p.pos.x, p.pos.y),
                },
            ));
        }

        // 8. Night-Time Camera Flashes scattered in the crowd.
        let num_flashes = if p.is_main { 6 } else { 3 };
        for fl_idx in 0..num_flashes {
            let seed = hash_u32(
                (stand_idx as u32 + 1)
                    .wrapping_mul(104_729)
                    .wrapping_add((fl_idx as u32 + 1).wrapping_mul(7919)),
            );
            let frac = (fl_idx as f32 + 0.5) / num_flashes as f32;
            let fl_x = -p.length * 0.42 + frac * (p.length * 0.84);
            let tier = (seed as usize) % p.tiers;
            let fl_y = plinth_h + (tier as f32 + 0.5) * tier_rise + 0.75;
            let fl_z = front_z - 1.1 - (tier as f32 + 0.5) * tier_run + 0.18;
            let fl_tf = (base_tf * Transform::from_xyz(fl_x, fl_y, fl_z)).with_scale(Vec3::ZERO);

            commands.spawn((
                Mesh3d(flash_mesh.clone()),
                MeshMaterial3d(flash_mat.clone()),
                fl_tf,
                NotShadowCaster,
                CameraFlash {
                    stand_center: Vec2::new(p.pos.x, p.pos.y),
                    rng_state: seed.max(1),
                    cooldown: 0.3 + ((seed % 100) as f32 / 100.0) * 2.2,
                    active_left: 0.0,
                },
            ));
        }
    }

    // Spawn merged static architectural meshes (1 draw call per material across all 5 stands).
    let static_batches = [
        (concrete_parts, concrete_mat, true),
        (steel_parts, dark_steel_mat, true),
        (roof_parts, roof_mat, true),
        (glass_parts, glass_railing_mat, false),
        (vip_glow_parts, vip_glow_mat, false),
        (red_accent_parts, red_accent_mat, false),
        (canopy_light_parts, canopy_light_mat, false),
        (seat_red_parts, seat_red_mat, false),
        (seat_white_parts, seat_white_mat, false),
        (seat_charcoal_parts, seat_charcoal_mat, false),
        (banner_parts, banner_mat, false),
        (screen_parts, screen_mat, false),
    ];

    for (parts, mat, casts_shadow) in static_batches {
        if let Some(mesh) = merge_transformed_meshes(&parts) {
            let mut entity = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat)));
            if !casts_shadow {
                entity.insert(NotShadowCaster);
            }
        }
    }
}

/// Animates crowd wave/cheering, team flags, camera flashes, and reactive jumbotron screens.
pub fn sync_grandstands_system(
    time: Res<Time>,
    session: Res<SimSessionResource>,
    visual: Res<VisualSyncState>,
    anim_state: Option<Res<GrandstandAnimState>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut crowd_q: Query<
        (&mut Transform, &CrowdWaveGroup),
        (Without<GrandstandFlag>, Without<CameraFlash>),
    >,
    mut flag_q: Query<
        (&mut Transform, &GrandstandFlag),
        (Without<CrowdWaveGroup>, Without<CameraFlash>),
    >,
    mut flash_q: Query<
        (&mut Transform, &mut CameraFlash),
        (Without<CrowdWaveGroup>, Without<GrandstandFlag>),
    >,
) {
    let car = visual.display_car.as_ref().unwrap_or(&session.0.car);
    let car_pos = Vec2::new(car.pos.x, car.pos.y);
    let speed_factor = (car.vel.length() / 45.0).clamp(0.0, 1.0);
    let celebration = (session.0.new_best_flash_timer / 2.5).clamp(0.0, 1.0);
    let finish_hype = finish_approach_hype(&session.0);
    let t = time.elapsed_secs();
    let dt = time.delta_secs();

    let excitement_at = |stand_center: Vec2| -> f32 {
        let dist = car_pos.distance(stand_center);
        let prox = (1.0 - (dist - 14.0) / 55.0).clamp(0.0, 1.0);
        let hype_boost = if prox > 0.05 { finish_hype * 0.9 } else { 0.0 };
        (prox * (0.35 + 0.65 * speed_factor))
            .max(celebration)
            .max(hype_boost)
    };

    for (mut tf, group) in &mut crowd_q {
        let exc = excitement_at(group.stand_center);
        let amp = 0.035 + 0.145 * exc;
        let freq = 2.6 + 3.8 * exc;
        tf.translation.y = group.base_y + amp * (t * freq + group.phase).sin().abs();
    }

    for (mut tf, flag) in &mut flag_q {
        let exc = excitement_at(flag.stand_center);
        let sway_freq = 3.2 + 4.5 * exc;
        let yaw_sway = (0.14 + 0.28 * exc) * (t * sway_freq + flag.phase).sin();
        let roll_sway = (0.06 + 0.14 * exc) * (t * sway_freq * 1.3 + flag.phase).cos();
        tf.rotation = flag.base_rot * Quat::from_euler(EulerRot::YXZ, yaw_sway, 0.0, roll_sway);
    }

    for (mut tf, mut flash) in &mut flash_q {
        if flash.active_left > 0.0 {
            flash.active_left -= dt;
            if flash.active_left <= 0.0 {
                tf.scale = Vec3::ZERO;
            }
            continue;
        }

        flash.cooldown -= dt;
        if flash.cooldown <= 0.0 {
            let exc = excitement_at(flash.stand_center);
            flash.rng_state = hash_u32(flash.rng_state.wrapping_add(1));
            let rand_01 = (flash.rng_state & 0xFFFF) as f32 / 65535.0;
            flash.active_left = 0.075;
            let base_wait = 1.6 - 1.35 * exc;
            flash.cooldown = (0.18 + rand_01 * base_wait).max(0.14);
            tf.scale = Vec3::splat(1.0);
        }
    }

    if let Some(state) = anim_state
        && let Some(mut mat) = materials.get_mut(&state.screen_mat)
    {
        if session.0.new_best_flash_timer > 0.0 {
            let pulse = 0.65 + 0.35 * (t * 14.0).sin().abs();
            mat.base_color = Color::srgb(1.0, 0.84, 0.22);
            mat.emissive = LinearRgba::rgb(6.0 * pulse, 4.4 * pulse, 0.7 * pulse);
        } else if session.0.lap_invalid_flash_timer > 0.0 {
            let pulse = 0.65 + 0.35 * (t * 12.0).sin().abs();
            mat.base_color = Color::srgb(1.0, 0.26, 0.18);
            mat.emissive = LinearRgba::rgb(5.2 * pulse, 0.8 * pulse, 0.4 * pulse);
        } else if finish_hype > 0.25 {
            let pulse = 0.72 + 0.28 * (t * 9.0).sin().abs();
            mat.base_color = Color::srgb(0.25 + 0.70 * finish_hype, 0.95, 0.35);
            mat.emissive = LinearRgba::rgb(
                (1.6 + 3.6 * finish_hype) * pulse,
                (3.8 + 1.4 * finish_hype) * pulse,
                1.1 * pulse,
            );
        } else {
            let wave = 0.5 + 0.5 * (t * 1.4).sin();
            mat.base_color = Color::srgb(0.20 + 0.35 * wave, 0.84 - 0.30 * wave, 1.0 - 0.25 * wave);
            mat.emissive = LinearRgba::rgb(1.2 + 1.8 * wave, 3.2 - 1.2 * wave, 4.6 - 1.4 * wave);
        }
    }
}

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// Generates a crisp 512x64 motorsport fascia banner texture reading "STUTTGART CUP // GT3".
fn generate_fascia_banner_texture() -> Image {
    let w = 512usize;
    let h = 64usize;
    let mut data = vec![0u8; w * h * 4];

    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            // Deep carbon-navy base.
            let mut r = 18u8;
            let mut g = 22u8;
            let mut b = 32u8;

            // Top and bottom crimson racing stripes.
            if y < 6 || y >= h - 6 {
                r = 220;
                g = 28;
                b = 32;
            } else if y == 7 || y == h - 8 {
                r = 235;
                g = 240;
                b = 248;
            }

            // Diagonal checkered accent blocks on left and right ends.
            if (x < 44 || x >= w - 44) && y >= 10 && y < h - 10 {
                let cx = x / 8;
                let cy = y / 8;
                if (cx + cy).is_multiple_of(2) {
                    r = 232;
                    g = 236;
                    b = 242;
                } else {
                    r = 24;
                    g = 28;
                    b = 38;
                }
            }

            data[idx] = r;
            data[idx + 1] = g;
            data[idx + 2] = b;
            data[idx + 3] = 255;
        }
    }

    // Stamp "STUTTGART CUP  GT3" in crisp 5x7 pixel blocks across the center.
    let text = b"STUTTGART CUP  GT3";
    let scale = 4usize;
    let char_adv = 6 * scale;
    let total_w = text.len() * char_adv;
    let start_x = (w.saturating_sub(total_w)) / 2;
    let start_y = (h.saturating_sub(7 * scale)) / 2;

    for (ci, &ch) in text.iter().enumerate() {
        let glyph = glyph_5x7(ch);
        let gx0 = start_x + ci * char_adv;
        for (row, &bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = gx0 + col * scale + sx;
                            let py = start_y + row * scale + sy;
                            if px < w && py < h {
                                let idx = (py * w + px) * 4;
                                data[idx] = 246;
                                data[idx + 1] = 248;
                                data[idx + 2] = 252;
                                data[idx + 3] = 255;
                            }
                        }
                    }
                }
            }
        }
    }

    let mut img = Image::new(
        Extent3d {
            width: w as u32,
            height: h as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    let mut desc = ImageSamplerDescriptor::linear();
    desc.address_mode_u = ImageAddressMode::ClampToEdge;
    desc.address_mode_v = ImageAddressMode::ClampToEdge;
    img.sampler = bevy::image::ImageSampler::Descriptor(desc);
    img
}

fn glyph_5x7(ch: u8) -> [u8; 7] {
    match ch {
        b'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        b'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        b'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        b'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        b'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        b'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        b'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        b'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        b'3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        _ => [0; 7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stuttgart_cup_ring_spawns_five_clear_grandstands() {
        let track = Track::stuttgart_cup_ring();
        let placements = compute_grandstand_placements(&track);
        assert_eq!(placements.len(), 5, "expected 5 grandstands around circuit");

        for (i, p) in placements.iter().enumerate() {
            assert!(
                has_footprint_clearance(&track, p.pos, p.yaw, p.length, p.depth),
                "grandstand {i} at {:?} lacks track clearance",
                p.pos
            );
        }
    }

    #[test]
    fn crowd_proximity_peaks_near_main_grandstand_and_drops_far_away() {
        let track = Track::stuttgart_cup_ring();
        let near_main = crowd_proximity_at(&track, Vec2::new(8.0, -125.0));
        let far_infield = crowd_proximity_at(&track, Vec2::new(0.0, 0.0));
        assert!(
            near_main > 0.75,
            "expected high proximity near main stand, got {near_main}"
        );
        assert!(
            far_infield < 0.05,
            "expected near-zero proximity far from stands, got {far_infield}"
        );
    }

    #[test]
    fn finish_approach_hype_ramps_up_on_pb_pace_and_zeroes_when_invalidated() {
        let track = Track::stuttgart_cup_ring();
        let mut session = sim::GameSession::new(track, None);
        session.run_state = sim::RunState::Racing;
        session.next_checkpoint = session.track.checkpoints.len();

        session.last_s = session.track.total_length * 0.50;
        assert_eq!(finish_approach_hype(&session), 0.0);

        session.best_ghost = Some(sim::GhostRecording::new("stuttgart_cup_ring"));
        session.ghost_delta = Some(-0.4);
        session.last_s = session.track.total_length * 0.86;
        let early = finish_approach_hype(&session);
        session.last_s = session.track.total_length * 0.98;
        let late = finish_approach_hype(&session);
        assert!(
            early > 0.05 && late > early && late > 0.8,
            "early={early}, late={late}"
        );

        session.ghost_delta = Some(0.5);
        let behind = finish_approach_hype(&session);
        assert!(behind < late * 0.35, "behind={behind} vs late={late}");

        session.lap_invalidated = true;
        assert_eq!(finish_approach_hype(&session), 0.0);
    }
}
