//! Stuttgart Cup Ring cantilevered glass-and-steel grandstand pavilion geometry.

use bevy::prelude::*;

use super::{
    architecture::{ArchitectureBatches, StandMetrics, push_box},
    placement::GrandstandPlacement,
};

/// Appends the Stuttgart arena grandstand's lower concourse pit-gallery bays,
/// glass storefronts, warm amber soffits, and continuous red/white LED fascia strips.
pub(super) fn append_arena_plinth_and_bays<'a>(
    batches: &mut ArchitectureBatches<'a>,
    unit_box: &'a Mesh,
    p: &GrandstandPlacement,
    base_tf: Transform,
    m: &StandMetrics,
) {
    // Foundation skirt, plinth core recessed for front bays, rear wall, and parapet.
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
        Vec3::new(0.0, m.plinth_h * 0.5, -0.55),
        Vec3::new(p.length, m.plinth_h, p.depth - 1.1),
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

    // Front metallic safety rail + tinted glass balustrade.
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

    // Six recessed warm-amber-lit concourse / pit-gallery bays with dark-steel piers and glass fronts.
    let bay_count = 6usize;
    let bay_pitch = p.length / bay_count as f32;
    for b in 0..=bay_count {
        let pier_x = -p.length * 0.5 + b as f32 * bay_pitch;
        push_box(
            &mut batches.steel,
            unit_box,
            base_tf,
            Vec3::new(pier_x, m.plinth_h * 0.5, m.front_z - 0.22),
            Vec3::new(0.46, m.plinth_h, 0.62),
        );
    }
    for b in 0..bay_count {
        let bx = -p.length * 0.5 + (b as f32 + 0.5) * bay_pitch;
        let bay_w = bay_pitch - 0.72;
        push_box(
            &mut batches.amber_bay,
            unit_box,
            base_tf,
            Vec3::new(bx, m.plinth_h * 0.48, m.front_z - 0.92),
            Vec3::new(bay_w, m.plinth_h * 0.76, 0.18),
        );
        push_box(
            &mut batches.amber_bay,
            unit_box,
            base_tf,
            Vec3::new(bx, m.plinth_h - 0.12, m.front_z - 0.52),
            Vec3::new(bay_w, 0.10, 0.76),
        );
        push_box(
            &mut batches.glass,
            unit_box,
            base_tf,
            Vec3::new(bx, m.plinth_h * 0.46, m.front_z - 0.14),
            Vec3::new(bay_w, m.plinth_h * 0.78, 0.06),
        );
    }

    // Continuous crimson & cool-white LED fascia strips along the concourse parapet.
    push_box(
        &mut batches.red_accent,
        unit_box,
        base_tf,
        Vec3::new(0.0, m.plinth_h + 0.10, m.front_z + 0.04),
        Vec3::new(p.length + 0.4, 0.16, 0.08),
    );
    push_box(
        &mut batches.canopy_light,
        unit_box,
        base_tf,
        Vec3::new(0.0, m.plinth_h + 0.26, m.front_z + 0.04),
        Vec3::new(p.length + 0.2, 0.09, 0.08),
    );
    push_box(
        &mut batches.banner,
        unit_box,
        base_tf,
        Vec3::new(0.0, m.plinth_h + 0.55, m.front_z + 0.03),
        Vec3::new(p.length * 0.92, 0.42, 0.06),
    );
}

/// Appends the Stuttgart arena grandstand's cantilevered steel-ribbed smoked-glass roof
/// with continuous crimson and cool-white LED leading-edge fascia strips.
pub(super) fn append_arena_canopy<'a>(
    batches: &mut ArchitectureBatches<'a>,
    unit_box: &'a Mesh,
    p: &GrandstandPlacement,
    base_tf: Transform,
    m: &StandMetrics,
) -> Option<Vec3> {
    let vip_extra_h = if p.has_vip_suites { 2.7 } else { 0.0 };
    let roof_y = m.top_tier_y + 2.4 + vip_extra_h;
    let roof_overhang_front = m.front_z + 2.2;
    let roof_d = p.depth + 3.2;
    let roof_cz = f32::midpoint(roof_overhang_front, m.back_z);
    let roof_tilt = Quat::from_rotation_x(0.08);

    let num_ribs = 9usize;
    let rib_span = p.length * 0.96;
    for r in 0..num_ribs {
        let bx = -rib_span * 0.5 + (r as f32 / (num_ribs - 1) as f32) * rib_span;
        push_box(
            &mut batches.steel,
            unit_box,
            base_tf,
            Vec3::new(bx, roof_y * 0.5, m.back_z + 0.35),
            Vec3::new(0.46, roof_y, 0.46),
        );
        batches.steel.push((
            unit_box,
            base_tf
                * Transform::from_xyz(bx, roof_y - 0.14, roof_cz)
                    .with_rotation(roof_tilt)
                    .with_scale(Vec3::new(0.36, 0.42, roof_d)),
        ));
        batches.steel.push((
            unit_box,
            base_tf
                * Transform::from_xyz(bx, roof_y - 1.4, m.back_z + 2.4)
                    .with_rotation(Quat::from_rotation_x(-0.62))
                    .with_scale(Vec3::new(0.22, 0.24, 4.4)),
        ));
    }

    // Smoked-glass skylight bays between the cantilevered steel ribs.
    let bay_w = rib_span / (num_ribs - 1) as f32;
    for b in 0..(num_ribs - 1) {
        let bx = -rib_span * 0.5 + (b as f32 + 0.5) * bay_w;
        batches.roof_glass.push((
            unit_box,
            base_tf
                * Transform::from_xyz(bx, roof_y + 0.16, roof_cz + 0.3)
                    .with_rotation(roof_tilt)
                    .with_scale(Vec3::new(bay_w - 0.44, 0.12, roof_d - 1.6)),
        ));
    }

    // Rear solid steel fascia deck and front/rear cantilevered steel perimeter beams.
    batches.roof.push((
        unit_box,
        base_tf
            * Transform::from_xyz(0.0, roof_y + 0.18, m.back_z + 0.85)
                .with_rotation(roof_tilt)
                .with_scale(Vec3::new(p.length + 1.8, 0.28, 2.2)),
    ));
    batches.steel.push((
        unit_box,
        base_tf
            * Transform::from_xyz(0.0, roof_y - 0.04, roof_overhang_front - 0.15)
                .with_rotation(roof_tilt)
                .with_scale(Vec3::new(p.length + 1.8, 0.38, 0.45)),
    ));

    // Continuous crimson & cool-white LED leading-edge strips + under-canopy downlight.
    push_box(
        &mut batches.banner,
        unit_box,
        base_tf,
        Vec3::new(0.0, roof_y - 0.22, roof_overhang_front + 0.06),
        Vec3::new(p.length + 0.8, 0.52, 0.08),
    );
    push_box(
        &mut batches.red_accent,
        unit_box,
        base_tf,
        Vec3::new(0.0, roof_y + 0.14, roof_overhang_front + 0.10),
        Vec3::new(p.length + 1.6, 0.16, 0.10),
    );
    push_box(
        &mut batches.canopy_light,
        unit_box,
        base_tf,
        Vec3::new(0.0, roof_y + 0.28, roof_overhang_front + 0.10),
        Vec3::new(p.length + 1.6, 0.09, 0.10),
    );
    push_box(
        &mut batches.canopy_light,
        unit_box,
        base_tf,
        Vec3::new(0.0, roof_y - 0.34, m.front_z + 0.2),
        Vec3::new(p.length * 0.92, 0.12, 0.36),
    );

    p.is_main
        .then(|| base_tf.transform_point(Vec3::new(0.0, roof_y - 1.2, m.front_z + 2.4)))
}

/// Spawns warm amber concourse fill lights along the Stuttgart arena grandstand apron.
pub(super) fn spawn_arena_concourse_lights(
    commands: &mut Commands,
    base_tf: Transform,
    p: &GrandstandPlacement,
    m: &StandMetrics,
) {
    let intensity = if cfg!(target_arch = "wasm32") {
        900_000.0
    } else {
        340_000.0
    };
    for x_frac in [-0.30f32, 0.30] {
        let world_pos = base_tf.transform_point(Vec3::new(
            p.length * x_frac,
            m.plinth_h + 0.4,
            m.front_z + 2.8,
        ));
        commands.spawn((
            crate::TrackSceneEntity,
            PointLight {
                color: Color::srgb(1.0, 0.78, 0.44),
                intensity,
                range: 28.0,
                radius: 1.2,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(world_pos),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arena_pavilion_builders_populate_glass_amber_and_led_batches() {
        let unit_box = Mesh::from(Cuboid::new(1.0, 1.0, 1.0));
        let stand = GrandstandPlacement {
            pos: Vec2::new(8.0, -148.5),
            yaw: 0.0,
            length: 60.0,
            depth: 12.5,
            tiers: 5,
            has_vip_suites: true,
            has_jumbotron: true,
            is_main: true,
            is_arena_pavilion: true,
        };
        let metrics = StandMetrics::from_placement(&stand);
        let mut batches = ArchitectureBatches::default();
        append_arena_plinth_and_bays(
            &mut batches,
            &unit_box,
            &stand,
            Transform::IDENTITY,
            &metrics,
        );
        let light = append_arena_canopy(
            &mut batches,
            &unit_box,
            &stand,
            Transform::IDENTITY,
            &metrics,
        );

        assert!(light.is_some());
        assert_eq!(batches.amber_bay.len(), 12);
        assert_eq!(batches.roof_glass.len(), 8);
        assert_eq!(batches.red_accent.len(), 2);
        assert_eq!(batches.canopy_light.len(), 3);
    }
}
