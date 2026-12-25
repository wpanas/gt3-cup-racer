//! Zandvoort sunlit Dutch coastal grandstand plinth and open-front canopy geometry.

use bevy::prelude::*;

use super::{
    architecture::{ArchitectureBatches, StandMetrics, append_plinth_shell, push_box},
    placement::GrandstandPlacement,
};

/// Local-space Z and Y bounds for a Zandvoort coastal cantilevered canopy.
#[derive(Debug, Clone, Copy)]
pub(super) struct CoastalCanopyBounds {
    pub y: f32,
    pub front_z: f32,
    pub depth: f32,
    pub center_z: f32,
    pub pitch_x: f32,
}

/// Computes canopy bounds covering only the rear tiers so front spectators stay sunlit and visible.
pub(super) fn coastal_canopy_bounds(
    p: &GrandstandPlacement,
    m: &StandMetrics,
) -> CoastalCanopyBounds {
    let vip_extra_h = if p.has_vip_suites { 2.5 } else { 0.0 };
    let y = m.top_tier_y + 2.3 + vip_extra_h;
    let back_z = m.back_z - 0.6;
    let front_z = m.back_z + p.depth * 0.44;
    let depth = front_z - back_z;
    let center_z = f32::midpoint(front_z, back_z);
    CoastalCanopyBounds {
        y,
        front_z,
        depth,
        center_z,
        pitch_x: -0.14,
    }
}

/// Appends Zandvoort's sunlit light-grey concrete plinth, side wing walls, and Dutch-orange trim.
pub(super) fn append_coastal_plinth_and_parapet<'a>(
    batches: &mut ArchitectureBatches<'a>,
    unit_box: &'a Mesh,
    p: &GrandstandPlacement,
    base_tf: Transform,
    m: &StandMetrics,
) {
    append_plinth_shell(batches, unit_box, p, base_tf, m, 0.0, p.depth);

    // Side concrete wing walls framing the stepped seating tiers.
    let wing_h = m.top_tier_y + 0.6;
    for side in [-1.0f32, 1.0] {
        push_box(
            &mut batches.concrete,
            unit_box,
            base_tf,
            Vec3::new(side * (p.length * 0.5 - 0.22), wing_h * 0.5, 0.0),
            Vec3::new(0.44, wing_h, p.depth),
        );
    }

    // Bold Dutch racing-orange front apron and lower parapet trim.
    push_box(
        &mut batches.trim_accent,
        unit_box,
        base_tf,
        Vec3::new(0.0, m.plinth_h + 0.62, m.front_z + 0.04),
        Vec3::new(p.length + 0.3, 0.22, 0.14),
    );
    push_box(
        &mut batches.trim_accent,
        unit_box,
        base_tf,
        Vec3::new(0.0, m.plinth_h - 0.08, m.front_z + 0.04),
        Vec3::new(p.length + 0.2, 0.14, 0.10),
    );

    // Recessed coastal navy-slate concourse portals along front plinth.
    for &ax in &m.aisle_xs {
        push_box(
            &mut batches.seat_tertiary,
            unit_box,
            base_tf,
            Vec3::new(ax, m.plinth_h * 0.42, m.front_z + 0.02),
            Vec3::new(m.aisle_w * 1.15, m.plinth_h * 0.72, 0.14),
        );
    }

    // Front plinth fascia banner.
    push_box(
        &mut batches.banner,
        unit_box,
        base_tf,
        Vec3::new(0.0, m.plinth_h * 0.68, m.front_z + 0.03),
        Vec3::new(p.length * 0.92, 0.78, 0.06),
    );
}

/// Appends Zandvoort's open-front silver-white ribbed canopy framed by Dutch-orange fascia beams.
pub(super) fn append_coastal_canopy<'a>(
    batches: &mut ArchitectureBatches<'a>,
    unit_box: &'a Mesh,
    p: &GrandstandPlacement,
    base_tf: Transform,
    m: &StandMetrics,
) -> Option<Vec3> {
    let bounds = coastal_canopy_bounds(p, m);
    let roof_tilt = Quat::from_rotation_x(bounds.pitch_x);
    let canopy_tf = base_tf
        * Transform::from_xyz(0.0, bounds.y + 0.12, bounds.center_z).with_rotation(roof_tilt);

    let num_bays = if p.is_main { 7 } else { 5 };
    for b in 0..num_bays {
        let bx = -p.length * 0.48 + (b as f32 / (num_bays - 1) as f32) * (p.length * 0.96);
        push_box(
            &mut batches.steel,
            unit_box,
            base_tf,
            Vec3::new(bx, bounds.y * 0.5 - 0.15, m.back_z + 0.35),
            Vec3::new(0.38, bounds.y - 0.3, 0.38),
        );
        push_box(
            &mut batches.steel,
            unit_box,
            canopy_tf,
            Vec3::new(bx, -0.22, 0.0),
            Vec3::new(0.28, 0.28, bounds.depth - 0.1),
        );
        batches.steel.push((
            unit_box,
            base_tf
                * Transform::from_xyz(bx, bounds.y - 1.25, m.back_z + 1.55)
                    .with_rotation(Quat::from_rotation_x(-0.68))
                    .with_scale(Vec3::new(0.18, 0.20, 2.8)),
        ));
    }

    // Main brushed silver-white canopy deck.
    push_box(
        &mut batches.roof,
        unit_box,
        canopy_tf,
        Vec3::ZERO,
        Vec3::new(p.length + 1.2, 0.22, bounds.depth),
    );

    // Longitudinal standing-seam ribs along the silver-white roof.
    let num_ribs = if p.is_main { 15 } else { 9 };
    for r in 0..num_ribs {
        let rx = -(p.length * 0.48) + (r as f32 / (num_ribs - 1) as f32) * (p.length * 0.96);
        push_box(
            &mut batches.steel,
            unit_box,
            canopy_tf,
            Vec3::new(rx, 0.15, 0.0),
            Vec3::new(0.14, 0.10, bounds.depth - 0.2),
        );
    }

    // Bold Dutch racing-orange perimeter fascia beams around all four canopy edges.
    let half_d = bounds.depth * 0.5;
    for z_edge in [half_d + 0.06, -half_d - 0.06] {
        push_box(
            &mut batches.trim_accent,
            unit_box,
            canopy_tf,
            Vec3::new(0.0, 0.04, z_edge),
            Vec3::new(p.length + 1.48, 0.38, 0.26),
        );
    }
    for side in [-1.0f32, 1.0] {
        push_box(
            &mut batches.trim_accent,
            unit_box,
            canopy_tf,
            Vec3::new(side * (p.length * 0.5 + 0.62), 0.04, 0.0),
            Vec3::new(0.28, 0.38, bounds.depth + 0.24),
        );
    }

    // Subtle warm-white soffit strip under the covered rear rows.
    push_box(
        &mut batches.canopy_light,
        unit_box,
        canopy_tf,
        Vec3::new(0.0, -0.22, half_d - 0.7),
        Vec3::new(p.length * 0.88, 0.10, 0.28),
    );

    p.is_main
        .then(|| base_tf.transform_point(Vec3::new(0.0, bounds.y - 1.2, bounds.front_z + 1.5)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grandstands::placement::GrandstandStyle;

    fn sample_coastal_stand(is_main: bool) -> GrandstandPlacement {
        GrandstandPlacement {
            pos: Vec2::new(0.0, 0.0),
            yaw: 0.0,
            length: if is_main { 60.0 } else { 32.0 },
            depth: if is_main { 12.5 } else { 9.5 },
            tiers: if is_main { 5 } else { 4 },
            has_vip_suites: is_main,
            has_jumbotron: true,
            is_main,
            style: GrandstandStyle::ZandvoortCoastal,
        }
    }

    #[test]
    fn coastal_canopy_bounds_leave_front_tiers_open_and_tilt_upward() {
        for is_main in [true, false] {
            let p = sample_coastal_stand(is_main);
            let m = StandMetrics::from_placement(&p);
            let bounds = coastal_canopy_bounds(&p, &m);
            assert!(bounds.front_z < 0.0);
            assert!(bounds.front_z < m.front_z - p.depth * 0.5);
            assert!(bounds.pitch_x < 0.0);
            assert!(bounds.depth > 0.0);
        }
    }

    #[test]
    fn coastal_builders_populate_concrete_steel_roof_and_orange_fascia_batches() {
        let unit_box = Mesh::from(Cuboid::new(1.0, 1.0, 1.0));
        let main = sample_coastal_stand(true);
        let m_main = StandMetrics::from_placement(&main);
        let mut main_batches = ArchitectureBatches::default();
        append_coastal_plinth_and_parapet(
            &mut main_batches,
            &unit_box,
            &main,
            Transform::IDENTITY,
            &m_main,
        );
        let light = append_coastal_canopy(
            &mut main_batches,
            &unit_box,
            &main,
            Transform::IDENTITY,
            &m_main,
        );
        assert!(light.is_some());
        assert_ne!(main_batches.concrete.len(), 0);
        assert_ne!(main_batches.steel.len(), 0);
        assert_eq!(main_batches.roof.len(), 1);
        assert_eq!(main_batches.trim_accent.len(), 6);
        assert_eq!(main_batches.banner.len(), 1);

        let corner = sample_coastal_stand(false);
        let m_corner = StandMetrics::from_placement(&corner);
        let mut corner_batches = ArchitectureBatches::default();
        assert!(
            append_coastal_canopy(
                &mut corner_batches,
                &unit_box,
                &corner,
                Transform::IDENTITY,
                &m_corner,
            )
            .is_none()
        );
    }
}
