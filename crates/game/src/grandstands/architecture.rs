//! Stepped grandstand seating, roof canopy, VIP box, and stair geometry builders.

use bevy::{light::NotShadowCaster, prelude::*};

use super::{
    materials::GrandstandMaterials,
    placement::{GrandstandPlacement, GrandstandStyle},
};
use crate::track_mesh::merge_transformed_meshes;

/// Derived structural dimensions and aisle layout for a single grandstand.
pub(super) struct StandMetrics {
    pub plinth_h: f32,
    pub tier_rise: f32,
    pub tier_run: f32,
    pub front_z: f32,
    pub back_z: f32,
    pub top_tier_y: f32,
    pub aisle_w: f32,
    pub aisle_xs: Vec<f32>,
}

impl StandMetrics {
    pub(super) fn from_placement(p: &GrandstandPlacement) -> Self {
        let plinth_h = if p.is_main { 2.0 } else { 1.6 };
        let tier_rise = 0.72;
        let tier_run = (p.depth - 1.8) / p.tiers as f32;
        let front_z = p.depth * 0.5;
        let back_z = -p.depth * 0.5;
        let top_tier_y = plinth_h + p.tiers as f32 * tier_rise;
        let num_aisles = if p.is_main { 3 } else { 2 };
        let aisle_w = 1.5;
        let aisle_xs = (0..num_aisles)
            .map(|a| {
                let frac = (a as f32 + 1.0) / (num_aisles as f32 + 1.0);
                -p.length * 0.5 + frac * p.length
            })
            .collect();

        Self {
            plinth_h,
            tier_rise,
            tier_run,
            front_z,
            back_z,
            top_tier_y,
            aisle_w,
            aisle_xs,
        }
    }
}

/// Accumulators for static architectural meshes merged once per material across all grandstands.
#[derive(Default)]
pub(super) struct ArchitectureBatches<'a> {
    pub concrete: Vec<(&'a Mesh, Transform)>,
    pub steel: Vec<(&'a Mesh, Transform)>,
    pub roof: Vec<(&'a Mesh, Transform)>,
    pub glass: Vec<(&'a Mesh, Transform)>,
    pub roof_glass: Vec<(&'a Mesh, Transform)>,
    pub amber_bay: Vec<(&'a Mesh, Transform)>,
    pub vip_glow: Vec<(&'a Mesh, Transform)>,
    pub trim_accent: Vec<(&'a Mesh, Transform)>,
    pub canopy_light: Vec<(&'a Mesh, Transform)>,
    pub seat_primary: Vec<(&'a Mesh, Transform)>,
    pub seat_secondary: Vec<(&'a Mesh, Transform)>,
    pub seat_tertiary: Vec<(&'a Mesh, Transform)>,
    pub banner: Vec<(&'a Mesh, Transform)>,
    pub screen: Vec<(&'a Mesh, Transform)>,
}

pub(super) fn push_box<'a>(
    list: &mut Vec<(&'a Mesh, Transform)>,
    unit_box: &'a Mesh,
    base_tf: Transform,
    pos: Vec3,
    size: Vec3,
) {
    list.push((
        unit_box,
        base_tf * Transform::from_translation(pos).with_scale(size),
    ));
}

/// Appends one grandstand's static geometry into `batches`.
/// Returns the main-stand overhead `PointLight` world position when `p.is_main` is true.
pub(super) fn append_stand_architecture<'a>(
    batches: &mut ArchitectureBatches<'a>,
    unit_box: &'a Mesh,
    p: &GrandstandPlacement,
    base_tf: Transform,
    metrics: &StandMetrics,
) -> Option<Vec3> {
    match p.style {
        GrandstandStyle::StuttgartArena => {
            super::arena::append_arena_plinth_and_bays(batches, unit_box, p, base_tf, metrics);
        }
        GrandstandStyle::ZandvoortCoastal => {
            super::coastal::append_coastal_plinth_and_parapet(
                batches, unit_box, p, base_tf, metrics,
            );
        }
        GrandstandStyle::Standard => {
            append_plinth_and_parapet(batches, unit_box, p, base_tf, metrics);
        }
    }
    append_tiers_and_seats(batches, unit_box, p, base_tf, metrics);
    let light_world = match p.style {
        GrandstandStyle::StuttgartArena => {
            super::arena::append_arena_canopy(batches, unit_box, p, base_tf, metrics)
        }
        GrandstandStyle::ZandvoortCoastal => {
            super::coastal::append_coastal_canopy(batches, unit_box, p, base_tf, metrics)
        }
        GrandstandStyle::Standard => {
            append_canopy_and_truss(batches, unit_box, p, base_tf, metrics)
        }
    };
    if p.has_vip_suites {
        append_vip_suites(batches, unit_box, p, base_tf, metrics);
    }
    if p.has_jumbotron {
        append_jumbotron(batches, unit_box, p, base_tf, metrics);
    }
    light_world
}

/// Appends the shared concrete foundation, plinth, rear wall, parapet, and front balustrade.
pub(super) fn append_plinth_shell<'a>(
    batches: &mut ArchitectureBatches<'a>,
    unit_box: &'a Mesh,
    p: &GrandstandPlacement,
    base_tf: Transform,
    m: &StandMetrics,
    plinth_offset_z: f32,
    plinth_depth: f32,
) {
    push_box(
        &mut batches.concrete,
        unit_box,
        base_tf,
        Vec3::new(0.0, -1.75, 0.0),
        Vec3::new(p.length, 3.5, p.depth),
    );
    push_box(
        &mut batches.concrete,
        unit_box,
        base_tf,
        Vec3::new(0.0, m.plinth_h * 0.5, plinth_offset_z),
        Vec3::new(p.length, m.plinth_h, plinth_depth),
    );
    push_box(
        &mut batches.concrete,
        unit_box,
        base_tf,
        Vec3::new(0.0, m.top_tier_y * 0.5 + 0.4, m.back_z + 0.25),
        Vec3::new(p.length, m.top_tier_y + 0.8, 0.5),
    );
    push_box(
        &mut batches.concrete,
        unit_box,
        base_tf,
        Vec3::new(0.0, m.plinth_h + 0.35, m.front_z - 0.18),
        Vec3::new(p.length, 0.70, 0.34),
    );
    push_box(
        &mut batches.steel,
        unit_box,
        base_tf,
        Vec3::new(0.0, m.plinth_h + 1.05, m.front_z - 0.18),
        Vec3::new(p.length, 0.08, 0.10),
    );
    push_box(
        &mut batches.glass,
        unit_box,
        base_tf,
        Vec3::new(0.0, m.plinth_h + 0.86, m.front_z - 0.18),
        Vec3::new(p.length - 0.4, 0.34, 0.05),
    );
}

fn append_plinth_and_parapet<'a>(
    batches: &mut ArchitectureBatches<'a>,
    unit_box: &'a Mesh,
    p: &GrandstandPlacement,
    base_tf: Transform,
    m: &StandMetrics,
) {
    append_plinth_shell(batches, unit_box, p, base_tf, m, 0.0, p.depth);

    // Concourse tunnel entry portals along front plinth.
    for &ax in &m.aisle_xs {
        push_box(
            &mut batches.roof,
            unit_box,
            base_tf,
            Vec3::new(ax, m.plinth_h * 0.42, m.front_z + 0.02),
            Vec3::new(m.aisle_w * 1.15, m.plinth_h * 0.72, 0.14),
        );
    }

    // Illuminated fascia banner along the front parapet.
    push_box(
        &mut batches.banner,
        unit_box,
        base_tf,
        Vec3::new(0.0, m.plinth_h * 0.68, m.front_z + 0.03),
        Vec3::new(p.length * 0.92, 0.82, 0.06),
    );
}

fn append_tiers_and_seats<'a>(
    batches: &mut ArchitectureBatches<'a>,
    unit_box: &'a Mesh,
    p: &GrandstandPlacement,
    base_tf: Transform,
    m: &StandMetrics,
) {
    let mut seg_edges = Vec::with_capacity(m.aisle_xs.len() * 2 + 2);
    seg_edges.push(-p.length * 0.5 + 0.8);
    for &ax in &m.aisle_xs {
        seg_edges.push(ax - m.aisle_w * 0.5);
        seg_edges.push(ax + m.aisle_w * 0.5);
    }
    seg_edges.push(p.length * 0.5 - 0.8);

    for t in 0..p.tiers {
        let ty = m.plinth_h + (t as f32 + 0.5) * m.tier_rise;
        let tz = m.front_z - 1.1 - (t as f32 + 0.5) * m.tier_run;
        push_box(
            &mut batches.concrete,
            unit_box,
            base_tf,
            Vec3::new(0.0, ty - m.tier_rise * 0.25, tz),
            Vec3::new(p.length - 0.5, m.tier_rise * 0.55, m.tier_run + 0.15),
        );

        for (seg_idx, pair) in seg_edges.as_chunks::<2>().0.iter().enumerate() {
            let (x0, x1) = (pair[0], pair[1]);
            let seg_w = x1 - x0;
            if seg_w < 1.0 {
                continue;
            }
            let cx = f32::midpoint(x0, x1);
            let target_seats = match (t + seg_idx) % 3 {
                0 => &mut batches.seat_primary,
                1 => &mut batches.seat_secondary,
                _ => &mut batches.seat_tertiary,
            };
            push_box(
                target_seats,
                unit_box,
                base_tf,
                Vec3::new(cx, ty + 0.16, tz),
                Vec3::new(seg_w, 0.28, m.tier_run * 0.65),
            );
        }
    }
}

fn append_canopy_and_truss<'a>(
    batches: &mut ArchitectureBatches<'a>,
    unit_box: &'a Mesh,
    p: &GrandstandPlacement,
    base_tf: Transform,
    m: &StandMetrics,
) -> Option<Vec3> {
    let vip_extra_h = if p.has_vip_suites { 2.7 } else { 0.0 };
    let roof_y = m.top_tier_y + 2.4 + vip_extra_h;
    let roof_overhang_front = m.front_z + 1.2;
    let roof_d = p.depth + 2.2;
    let roof_cz = f32::midpoint(roof_overhang_front, m.back_z);

    let num_bays = if p.is_main { 7 } else { 5 };
    for b in 0..num_bays {
        let bx = -p.length * 0.48 + (b as f32 / (num_bays - 1) as f32) * (p.length * 0.96);
        push_box(
            &mut batches.steel,
            unit_box,
            base_tf,
            Vec3::new(bx, roof_y * 0.5, m.back_z + 0.35),
            Vec3::new(0.42, roof_y, 0.42),
        );
        batches.roof.push((
            unit_box,
            base_tf
                * Transform::from_xyz(bx, roof_y - 0.15, roof_cz)
                    .with_rotation(Quat::from_rotation_x(0.08))
                    .with_scale(Vec3::new(0.32, 0.36, roof_d)),
        ));
        batches.steel.push((
            unit_box,
            base_tf
                * Transform::from_xyz(bx, roof_y - 1.35, m.back_z + 2.2)
                    .with_rotation(Quat::from_rotation_x(-0.62))
                    .with_scale(Vec3::new(0.20, 0.22, 4.2)),
        ));
    }

    // Main tilted metallic canopy deck.
    batches.roof.push((
        unit_box,
        base_tf
            * Transform::from_xyz(0.0, roof_y + 0.15, roof_cz)
                .with_rotation(Quat::from_rotation_x(0.08))
                .with_scale(Vec3::new(p.length + 1.6, 0.28, roof_d)),
    ));
    // Roof front fascia banner, crimson LED accent strip, and under-canopy downlight.
    push_box(
        &mut batches.banner,
        unit_box,
        base_tf,
        Vec3::new(0.0, roof_y - 0.18, roof_overhang_front + 0.04),
        Vec3::new(p.length + 0.8, 0.62, 0.08),
    );
    push_box(
        &mut batches.trim_accent,
        unit_box,
        base_tf,
        Vec3::new(0.0, roof_y + 0.22, roof_overhang_front + 0.06),
        Vec3::new(p.length + 1.2, 0.14, 0.10),
    );
    push_box(
        &mut batches.canopy_light,
        unit_box,
        base_tf,
        Vec3::new(0.0, roof_y - 0.36, m.front_z - 0.6),
        Vec3::new(p.length * 0.90, 0.12, 0.32),
    );

    p.is_main
        .then(|| base_tf.transform_point(Vec3::new(0.0, roof_y - 1.2, m.front_z + 1.8)))
}

fn append_vip_suites<'a>(
    batches: &mut ArchitectureBatches<'a>,
    unit_box: &'a Mesh,
    p: &GrandstandPlacement,
    base_tf: Transform,
    m: &StandMetrics,
) {
    let vip_y = m.top_tier_y + 1.35;
    let vip_z = m.back_z + 2.1;
    let vip_w = p.length * 0.88;
    push_box(
        &mut batches.vip_glow,
        unit_box,
        base_tf,
        Vec3::new(0.0, vip_y, vip_z),
        Vec3::new(vip_w - 0.6, 2.2, 3.0),
    );
    push_box(
        &mut batches.glass,
        unit_box,
        base_tf,
        Vec3::new(0.0, vip_y, vip_z + 1.55),
        Vec3::new(vip_w, 2.35, 0.08),
    );
    let mullion_count = 9usize;
    for idx in 0..mullion_count {
        let mx = -vip_w * 0.5 + (idx as f32 / (mullion_count - 1) as f32) * vip_w;
        push_box(
            &mut batches.steel,
            unit_box,
            base_tf,
            Vec3::new(mx, vip_y, vip_z + 1.58),
            Vec3::new(0.18, 2.45, 0.16),
        );
    }
}

fn jumbotron_center_x(length: f32, screen_w: f32, yaw: f32) -> (f32, f32) {
    let frame_w = screen_w + 0.55;
    let frame_d = 0.48;
    let half_x = (frame_w * 0.5) * yaw.cos().abs() + (frame_d * 0.5) * yaw.sin().abs();
    let jx = length * 0.5 + half_x + 1.4;
    (jx, half_x)
}

fn append_jumbotron<'a>(
    batches: &mut ArchitectureBatches<'a>,
    unit_box: &'a Mesh,
    p: &GrandstandPlacement,
    base_tf: Transform,
    m: &StandMetrics,
) {
    let jz = m.front_z - 0.6;
    let screen_w = if p.is_main { 7.8 } else { 5.8 };
    let screen_h = if p.is_main { 4.2 } else { 3.2 };
    let screen_y = 5.4;
    let yaw = -0.24;
    let (jx, _) = jumbotron_center_x(p.length, screen_w, yaw);

    let j_tf = base_tf * Transform::from_xyz(jx, 0.0, jz).with_rotation(Quat::from_rotation_y(yaw));
    batches.steel.push((
        unit_box,
        j_tf * Transform::from_xyz(0.0, screen_y * 0.5, 0.0)
            .with_scale(Vec3::new(0.55, screen_y, 0.55)),
    ));
    batches.roof.push((
        unit_box,
        j_tf * Transform::from_xyz(0.0, screen_y, 0.0).with_scale(Vec3::new(
            screen_w + 0.55,
            screen_h + 0.55,
            0.48,
        )),
    ));
    batches.screen.push((
        unit_box,
        j_tf * Transform::from_xyz(0.0, screen_y, 0.25)
            .with_scale(Vec3::new(screen_w, screen_h, 0.06)),
    ));
}

pub(super) fn spawn_main_stand_light(commands: &mut Commands, light_world: Vec3) {
    let intensity = if cfg!(target_arch = "wasm32") {
        2_400_000.0
    } else {
        720_000.0
    };
    commands.spawn((
        crate::TrackSceneEntity,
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

/// Merges and spawns one entity per static architectural material across all grandstands.
pub(super) fn spawn_static_batches(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    batches: ArchitectureBatches<'_>,
    mats: &GrandstandMaterials,
) {
    let static_batches = [
        (batches.concrete, mats.concrete.clone(), true),
        (batches.steel, mats.steel.clone(), true),
        (batches.roof, mats.roof.clone(), true),
        (batches.glass, mats.glass_railing.clone(), false),
        (batches.roof_glass, mats.roof_glass.clone(), false),
        (batches.amber_bay, mats.amber_bay.clone(), false),
        (batches.vip_glow, mats.vip_glow.clone(), false),
        (batches.trim_accent, mats.trim_accent.clone(), false),
        (batches.canopy_light, mats.canopy_light.clone(), false),
        (batches.banner, mats.banner.clone(), false),
        (batches.screen, mats.screen.clone(), false),
    ];

    for (parts, mat, casts_shadow) in static_batches {
        if let Some(mesh) = merge_transformed_meshes(&parts) {
            let mut entity = commands.spawn((
                crate::TrackSceneEntity,
                crate::perf::PerfCategory::Grandstands,
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(mat),
            ));
            if !casts_shadow {
                entity.insert(NotShadowCaster);
            }
        }
    }

    if let Some(seat_mesh) = super::batch::merge_colored_meshes(
        &[
            (&batches.seat_primary, mats.seat_colors[0]),
            (&batches.seat_secondary, mats.seat_colors[1]),
            (&batches.seat_tertiary, mats.seat_colors[2]),
        ],
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    ) {
        commands.spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Grandstands,
            Mesh3d(meshes.add(seat_mesh)),
            MeshMaterial3d(mats.seats_vertex.clone()),
            NotShadowCaster,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_stand(
        is_main: bool,
        has_vip_suites: bool,
        has_jumbotron: bool,
    ) -> GrandstandPlacement {
        GrandstandPlacement {
            pos: Vec2::new(8.0, -148.5),
            yaw: 0.0,
            length: if is_main { 60.0 } else { 32.0 },
            depth: if is_main { 12.5 } else { 9.5 },
            tiers: if is_main { 5 } else { 4 },
            has_vip_suites,
            has_jumbotron,
            is_main,
            style: GrandstandStyle::Standard,
        }
    }

    #[test]
    fn stand_metrics_computes_aisles_and_dimensions() {
        let main = StandMetrics::from_placement(&sample_stand(true, true, true));
        assert_eq!(main.plinth_h, 2.0);
        assert_eq!(main.aisle_xs.len(), 3);
        assert!((main.front_z - 6.25).abs() < 1e-5);

        let corner = StandMetrics::from_placement(&sample_stand(false, false, false));
        assert_eq!(corner.plinth_h, 1.6);
        assert_eq!(corner.aisle_xs.len(), 2);
    }

    #[test]
    fn append_stand_architecture_populates_expected_batches_by_features() {
        let unit_box = Mesh::from(Cuboid::new(1.0, 1.0, 1.0));
        let main = sample_stand(true, true, true);
        let metrics_main = StandMetrics::from_placement(&main);
        let mut main_batches = ArchitectureBatches::default();
        let light = append_stand_architecture(
            &mut main_batches,
            &unit_box,
            &main,
            Transform::IDENTITY,
            &metrics_main,
        );
        assert!(light.is_some());
        assert_ne!(main_batches.concrete.len(), 0);
        assert_ne!(main_batches.vip_glow.len(), 0);
        assert_eq!(main_batches.screen.len(), 1);
        assert_eq!(main_batches.banner.len(), 2);

        let corner = sample_stand(false, false, false);
        let metrics_corner = StandMetrics::from_placement(&corner);
        let mut corner_batches = ArchitectureBatches::default();
        let corner_light = append_stand_architecture(
            &mut corner_batches,
            &unit_box,
            &corner,
            Transform::IDENTITY,
            &metrics_corner,
        );
        assert!(corner_light.is_none());
        assert_eq!(corner_batches.vip_glow.len(), 0);
        assert_eq!(corner_batches.screen.len(), 0);
        assert_ne!(corner_batches.seat_primary.len(), 0);
    }

    #[test]
    fn jumbotron_clears_grandstand_edge_for_main_and_corner_stands() {
        for (length, screen_w) in [(60.0, 7.8), (32.0, 5.8)] {
            let (jx, half_x) = jumbotron_center_x(length, screen_w, -0.24);
            assert!(
                jx - half_x > length * 0.5 + 1.0,
                "jumbotron left edge {} overlaps stand half-length {}",
                jx - half_x,
                length * 0.5
            );
        }
    }
}
