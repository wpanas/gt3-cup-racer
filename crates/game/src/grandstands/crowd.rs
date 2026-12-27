//! Procedural vertex-colored crowd, batched flag, and batched camera-flash spawners.

use std::f32::consts::FRAC_PI_2;

use bevy::{
    asset::RenderAssetUsages, camera::visibility::NoFrustumCulling, light::NotShadowCaster,
    prelude::*,
};

use super::{
    animation::CrowdWaveGroup,
    architecture::{ArchitectureBatches, StandMetrics},
    batch::{
        FlagBatchItem, FlashBatchItem, GrandstandFlagsBatch, GrandstandFlashesBatch,
        build_flags_batch_mesh, build_idle_flash_mesh, merge_colored_meshes,
    },
    hash_u32,
    materials::GrandstandMaterials,
    placement::{GrandstandPlacement, GrandstandStyle},
};

/// Shared unit meshes for spectators, flags, and camera flashes.
pub(super) struct CrowdPrototypes {
    pub torso: Mesh,
    pub head: Mesh,
    pub flag_pole: Mesh,
    pub flag_pennant: Mesh,
    pub flash: Mesh,
}

impl CrowdPrototypes {
    pub(super) fn create() -> Self {
        Self {
            torso: Mesh::from(Cuboid::new(0.36, 0.52, 0.24)),
            head: Mesh::from(Cuboid::new(0.22, 0.22, 0.22)),
            flag_pole: Cylinder::new(0.035, 2.1).mesh().resolution(6).build(),
            flag_pennant: Mesh::from(Cuboid::new(0.95, 0.56, 0.04)),
            flash: Mesh::from(Cuboid::new(0.26, 0.26, 0.26)),
        }
    }
}

pub(super) struct FlagSpawnSpec {
    pub pole_tf: Transform,
    pub pennant_tf: Transform,
    pub color_idx: usize,
    pub phase: f32,
}

pub(super) struct FlashSpawnSpec {
    pub transform: Transform,
    pub rng_state: u32,
    pub cooldown: f32,
}

pub(super) type PhaseBodyBatches<'a> = [Vec<Vec<(&'a Mesh, Transform)>>; 4];
pub(super) type PhaseHeadBatches<'a> = [Vec<(&'a Mesh, Transform)>; 4];

pub(super) fn select_fan_color_index(style: GrandstandStyle, hash: u32, fan_count: usize) -> usize {
    match style {
        GrandstandStyle::Standard | GrandstandStyle::StuttgartArena => {
            ((hash >> 22) & 0x3) as usize % fan_count
        }
        GrandstandStyle::ZandvoortCoastal => {
            let bucket = (hash >> 22) & 0xF;
            let idx = match bucket {
                0..=7 => 0,
                8..=10 => 1,
                11..=13 => 2,
                _ => 3,
            };
            idx % fan_count
        }
    }
}

pub(super) fn collect_stand_crowd<'a>(
    stand_idx: usize,
    p: &GrandstandPlacement,
    base_tf: Transform,
    m: &StandMetrics,
    protos: &'a CrowdPrototypes,
    fan_count: usize,
) -> (PhaseBodyBatches<'a>, PhaseHeadBatches<'a>) {
    let mut phase_bodies: PhaseBodyBatches<'a> = Default::default();
    let mut phase_heads: PhaseHeadBatches<'a> = Default::default();

    for t in 0..p.tiers {
        let ty = m.plinth_h + (t as f32 + 0.5) * m.tier_rise + 0.42;
        let tz = m.front_z - 1.1 - (t as f32 + 0.5) * m.tier_run;

        let mut x = -p.length * 0.5 + 1.2;
        let mut seat_counter = 0usize;
        while x < p.length * 0.5 - 1.2 {
            seat_counter += 1;
            if m.aisle_xs
                .iter()
                .any(|&ax| (x - ax).abs() < m.aisle_w * 0.58)
            {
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
                let color_idx = select_fan_color_index(p.style, hash, fan_count);

                if phase_bodies[phase_idx].is_empty() {
                    phase_bodies[phase_idx] = vec![Vec::new(); fan_count];
                }
                let spec_tf = base_tf
                    * Transform::from_xyz(x + jitter_x, ty, tz + jitter_z)
                        .with_scale(Vec3::new(1.0, scale_y, 1.0));
                phase_bodies[phase_idx][color_idx].push((&protos.torso, spec_tf));
                phase_heads[phase_idx]
                    .push((&protos.head, spec_tf * Transform::from_xyz(0.0, 0.38, 0.0)));
            }
            x += 0.94;
        }
    }

    (phase_bodies, phase_heads)
}

/// Spawns one vertex-colored `Mesh3d` per `(stand, phase)` so crowd bobbing uses only `Transform`.
pub(super) fn spawn_stand_crowd(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &GrandstandMaterials,
    stand_idx: usize,
    p: &GrandstandPlacement,
    base_tf: Transform,
    metrics: &StandMetrics,
    protos: &CrowdPrototypes,
) {
    let (phase_bodies, phase_heads) = collect_stand_crowd(
        stand_idx,
        p,
        base_tf,
        metrics,
        protos,
        mats.fan_colors.len(),
    );

    for phase_idx in 0..4 {
        if phase_heads[phase_idx].is_empty() {
            continue;
        }
        let mut groups: Vec<(&[(&Mesh, Transform)], [f32; 4])> =
            Vec::with_capacity(mats.fan_colors.len() + 1);
        for (c_idx, parts) in phase_bodies[phase_idx].iter().enumerate() {
            if !parts.is_empty() {
                groups.push((parts.as_slice(), mats.fan_colors[c_idx]));
            }
        }
        groups.push((phase_heads[phase_idx].as_slice(), mats.head_color));

        if let Some(mesh) = merge_colored_meshes(&groups, RenderAssetUsages::RENDER_WORLD) {
            commands.spawn((
                crate::TrackSceneEntity,
                crate::perf::PerfCategory::Grandstands,
                CrowdWaveGroup {
                    base_y: 0.0,
                    phase: phase_idx as f32 * FRAC_PI_2,
                    stand_center: Vec2::new(p.pos.x, p.pos.y),
                },
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(mats.crowd_vertex.clone()),
                Transform::default(),
                Visibility::default(),
                NotShadowCaster,
            ));
        }
    }
}

pub(super) fn compute_flag_specs(
    stand_idx: usize,
    p: &GrandstandPlacement,
    base_tf: Transform,
    m: &StandMetrics,
    fan_count: usize,
) -> Vec<FlagSpawnSpec> {
    let num_flags: usize = match (p.style, p.is_main) {
        (GrandstandStyle::ZandvoortCoastal, true) => 6,
        (GrandstandStyle::ZandvoortCoastal, false) | (_, true) => 4,
        (_, false) => 2,
    };
    (0..num_flags)
        .map(|f_idx| {
            let fx = -p.length * 0.38
                + (f_idx as f32 / (num_flags - 1).max(1) as f32) * (p.length * 0.76);
            let (fy, fz) =
                if p.style == GrandstandStyle::ZandvoortCoastal && !f_idx.is_multiple_of(2) {
                    let tier = p.tiers / 2;
                    let ty = m.plinth_h + (tier as f32 + 0.5) * m.tier_rise + 0.35;
                    let tz = m.front_z - 1.1 - (tier as f32 + 0.5) * m.tier_run;
                    (ty, tz)
                } else {
                    (m.plinth_h + 0.95, m.front_z - 0.55)
                };

            let color_idx = if p.style == GrandstandStyle::ZandvoortCoastal && f_idx % 3 != 2 {
                0
            } else {
                (stand_idx + f_idx) % fan_count
            };

            FlagSpawnSpec {
                pole_tf: base_tf * Transform::from_xyz(fx, fy + 0.95, fz),
                pennant_tf: base_tf * Transform::from_xyz(fx + 0.48, fy + 1.68, fz),
                color_idx,
                phase: stand_idx as f32 * 1.3 + f_idx as f32 * 1.7,
            }
        })
        .collect()
}

pub(super) fn collect_stand_flags<'a>(
    batches: &mut ArchitectureBatches<'a>,
    flag_items: &mut Vec<FlagBatchItem>,
    mats: &GrandstandMaterials,
    stand_idx: usize,
    p: &GrandstandPlacement,
    base_tf: Transform,
    metrics: &StandMetrics,
    protos: &'a CrowdPrototypes,
) {
    for spec in compute_flag_specs(stand_idx, p, base_tf, metrics, mats.fan_colors.len()) {
        batches.steel.push((&protos.flag_pole, spec.pole_tf));
        flag_items.push(FlagBatchItem {
            pos: spec.pennant_tf.translation,
            base_rot: spec.pennant_tf.rotation,
            phase: spec.phase,
            stand_center: Vec2::new(p.pos.x, p.pos.y),
            color: mats.fan_colors[spec.color_idx],
        });
    }
}

pub(super) fn spawn_flags_batch(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &GrandstandMaterials,
    protos: &CrowdPrototypes,
    items: Vec<FlagBatchItem>,
) {
    if let Some((mesh, template_pos, template_norm)) =
        build_flags_batch_mesh(&protos.flag_pennant, &items)
    {
        let mesh_handle = meshes.add(mesh);
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Grandstands,
            Mesh3d(mesh_handle.clone()),
            MeshMaterial3d(mats.crowd_vertex.clone()),
            Transform::default(),
            Visibility::Inherited,
            NotShadowCaster,
            NoFrustumCulling,
            GrandstandFlagsBatch {
                mesh: mesh_handle,
                template_pos,
                template_norm,
                items,
            },
        ));
    }
}

pub(super) fn compute_flash_specs(
    stand_idx: usize,
    p: &GrandstandPlacement,
    base_tf: Transform,
    m: &StandMetrics,
) -> Vec<FlashSpawnSpec> {
    let num_flashes = if p.is_main { 6 } else { 3 };
    (0..num_flashes)
        .map(|fl_idx| {
            let seed = hash_u32(
                (stand_idx as u32 + 1)
                    .wrapping_mul(104_729)
                    .wrapping_add((fl_idx as u32 + 1).wrapping_mul(7919)),
            );
            let frac = (fl_idx as f32 + 0.5) / num_flashes as f32;
            let fl_x = -p.length * 0.42 + frac * (p.length * 0.84);
            let tier = (seed as usize) % p.tiers;
            let fl_y = m.plinth_h + (tier as f32 + 0.5) * m.tier_rise + 0.75;
            let fl_z = m.front_z - 1.1 - (tier as f32 + 0.5) * m.tier_run + 0.18;
            let transform = base_tf * Transform::from_xyz(fl_x, fl_y, fl_z);

            FlashSpawnSpec {
                transform,
                rng_state: seed.max(1),
                cooldown: 0.3 + ((seed % 100) as f32 / 100.0) * 2.2,
            }
        })
        .collect()
}

pub(super) fn collect_stand_flashes(
    flash_items: &mut Vec<FlashBatchItem>,
    stand_idx: usize,
    p: &GrandstandPlacement,
    base_tf: Transform,
    metrics: &StandMetrics,
) {
    for spec in compute_flash_specs(stand_idx, p, base_tf, metrics) {
        flash_items.push(FlashBatchItem {
            base_tf: spec.transform,
            stand_center: Vec2::new(p.pos.x, p.pos.y),
            rng_state: spec.rng_state,
            cooldown: spec.cooldown,
            active_left: 0.0,
            active: false,
        });
    }
}

pub(super) fn spawn_flashes_batch(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &GrandstandMaterials,
    protos: &CrowdPrototypes,
    items: Vec<FlashBatchItem>,
) {
    if items.is_empty() {
        return;
    }
    let mesh_handle = meshes.add(build_idle_flash_mesh());
    commands.spawn((
        crate::TrackSceneEntity,
        crate::perf::PerfCategory::Grandstands,
        Mesh3d(mesh_handle.clone()),
        MeshMaterial3d(mats.flash.clone()),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
        NoFrustumCulling,
        GrandstandFlashesBatch {
            mesh: mesh_handle,
            template: protos.flash.clone(),
            items,
            has_geometry: false,
        },
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_stand(is_main: bool) -> GrandstandPlacement {
        GrandstandPlacement {
            pos: Vec2::new(8.0, -148.5),
            yaw: 0.0,
            length: if is_main { 60.0 } else { 28.0 },
            depth: if is_main { 12.5 } else { 9.5 },
            tiers: if is_main { 5 } else { 4 },
            has_vip_suites: is_main,
            has_jumbotron: is_main,
            is_main,
            style: GrandstandStyle::Standard,
        }
    }

    #[test]
    fn collect_stand_crowd_is_deterministic_and_populates_phases() {
        let protos = CrowdPrototypes::create();
        let p = test_stand(true);
        let m = StandMetrics::from_placement(&p);

        let (bodies_a, heads_a) = collect_stand_crowd(0, &p, Transform::IDENTITY, &m, &protos, 4);
        let (bodies_b, heads_b) = collect_stand_crowd(0, &p, Transform::IDENTITY, &m, &protos, 4);

        for phase in 0..4 {
            assert_eq!(heads_a[phase].len(), heads_b[phase].len());
            assert_eq!(bodies_a[phase].len(), bodies_b[phase].len());
            assert_ne!(heads_a[phase].len(), 0);
            let body_total: usize = bodies_a[phase].iter().map(Vec::len).sum();
            assert_eq!(body_total, heads_a[phase].len());
        }
    }

    #[test]
    fn flag_and_flash_specs_match_main_and_corner_counts() {
        let main = test_stand(true);
        let corner = test_stand(false);
        let m_main = StandMetrics::from_placement(&main);
        let m_corner = StandMetrics::from_placement(&corner);

        assert_eq!(
            compute_flag_specs(0, &main, Transform::IDENTITY, &m_main, 4).len(),
            4
        );
        assert_eq!(
            compute_flag_specs(1, &corner, Transform::IDENTITY, &m_corner, 4).len(),
            2
        );

        let main_flashes = compute_flash_specs(0, &main, Transform::IDENTITY, &m_main);
        assert_eq!(main_flashes.len(), 6);
        assert!(main_flashes.iter().all(|f| f.transform.scale == Vec3::ONE));
        assert!(main_flashes.iter().all(|f| f.cooldown >= 0.3));
        assert_eq!(
            compute_flash_specs(1, &corner, Transform::IDENTITY, &m_corner).len(),
            3
        );
    }

    #[test]
    fn coastal_crowd_favors_orange_and_spawns_extra_flags() {
        let mut orange_count = 0usize;
        let samples = 64u32;
        for i in 0..samples {
            let h = hash_u32(i.wrapping_mul(2_654_435_761));
            if select_fan_color_index(GrandstandStyle::ZandvoortCoastal, h, 4) == 0 {
                orange_count += 1;
            }
            assert_eq!(
                select_fan_color_index(GrandstandStyle::Standard, h, 4),
                ((h >> 22) & 0x3) as usize
            );
        }
        assert!(
            orange_count > (samples as usize) / 3,
            "expected plurality of orange fans, got {orange_count}/{samples}"
        );

        let mut coastal_main = test_stand(true);
        coastal_main.style = GrandstandStyle::ZandvoortCoastal;
        let mut coastal_corner = test_stand(false);
        coastal_corner.style = GrandstandStyle::ZandvoortCoastal;
        assert_eq!(
            compute_flag_specs(
                0,
                &coastal_main,
                Transform::IDENTITY,
                &StandMetrics::from_placement(&coastal_main),
                4
            )
            .len(),
            6
        );
        assert_eq!(
            compute_flag_specs(
                1,
                &coastal_corner,
                Transform::IDENTITY,
                &StandMetrics::from_placement(&coastal_corner),
                4
            )
            .len(),
            4
        );
    }
}
