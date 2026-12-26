//! Procedural car geometry submodules and ghost-mesh assembly helpers.

pub mod aero;
pub mod body;
pub mod cabin;
pub mod lights;
pub mod livery;
pub mod mesh_builder;
pub mod models;
pub mod wheels;

use models::spec::BodySpec;

pub use models::{
    CarBodyMeshes, CarModelBundle, CarModelLayout, CarWheelMeshes, build_car_model,
    build_ghost_meshes_with_design,
};

pub(super) const BODY_CREASE_RAD: f32 = 0.75; // ~43 deg: smooth clearcoat panels, crisp feature edges
pub(super) const SHARP_CREASE_RAD: f32 = 0.55; // ~31 deg: sharp aero edges

/// Smooth Hermite interpolation in `[0, 1]`.
pub(super) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = edge1 - edge0;
    if denom.abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Evaluates smooth piecewise-cubic bump centered at `center` with half-width `radius`.
pub(super) fn smooth_bump(x: f32, center: f32, radius: f32) -> f32 {
    let d = ((x - center).abs() / radius.max(1e-4)).clamp(0.0, 1.0);
    let u = 1.0 - d;
    u * u * (3.0 - 2.0 * u)
}

pub(super) fn sill_height_at(x: f32, b: &BodySpec) -> f32 {
    let front_rise = smoothstep(b.x_max - 0.50, b.x_max, x) * 0.04;
    let rear_rise = smoothstep(b.x_min + 0.46, b.x_min, x) * 0.09;
    b.sill_height + front_rise + rear_rise
}

pub(super) fn arch_cutout_y(x: f32, front_x: f32, rear_x: f32, b: &BodySpec) -> f32 {
    let df = (x - front_x).abs();
    if df < b.front_arch_radius {
        return b.wheel_center_y
            + (b.front_arch_radius * b.front_arch_radius - df * df)
                .max(0.0)
                .sqrt();
    }
    let dr = (x - rear_x).abs();
    if dr < b.rear_arch_radius {
        return b.wheel_center_y
            + (b.rear_arch_radius * b.rear_arch_radius - dr * dr)
                .max(0.0)
                .sqrt();
    }
    0.0
}

pub(super) fn half_width_at(x: f32, front_x: f32, rear_x: f32, b: &BodySpec) -> f32 {
    let base = b.waist_half_width;
    let front_flare = b.front_fender_flare * smooth_bump(x, front_x - 0.02, 0.62);
    let rear_flare = b.rear_haunch_flare * smooth_bump(x, rear_x + 0.04, 0.72);
    let nose_taper = b.nose_taper * smoothstep(b.x_max - 0.78, b.x_max, x).powf(1.4);
    let tail_taper = b.tail_taper * smoothstep(b.x_min + 0.46, b.x_min, x).powf(1.3);
    (base + front_flare + rear_flare - nose_taper - tail_taper).max(0.35)
}

pub(super) fn shoulder_y_at(x: f32, front_x: f32, rear_x: f32, b: &BodySpec) -> f32 {
    let nose_drop = smoothstep(0.55, b.x_max, x);
    let base_belt = b.beltline_height - b.nose_drop * nose_drop.powf(1.30);
    let front_crown = b.front_fender_crown * smooth_bump(x, front_x + 0.04, 0.68);
    let rear_haunch = b.rear_haunch_crown * smooth_bump(x, rear_x + 0.06, 0.74);
    let rear_taper_drop = -0.065 * smoothstep(b.x_min + 0.42, b.x_min, x);
    base_belt + front_crown + rear_haunch + rear_taper_drop
}

pub(super) fn plan_x_pullback(x: f32, z_frac: f32, b: &BodySpec) -> f32 {
    let nose_curve =
        smoothstep(b.x_max - 0.70, b.x_max, x) * (-b.nose_plan_pullback * z_frac * z_frac);
    let tail_curve =
        smoothstep(b.x_min + 0.43, b.x_min, x) * (b.tail_plan_pullback * z_frac * z_frac);
    x + nose_curve + tail_curve
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::design::CarDesign;
    use super::*;
    use bevy::mesh::{Indices, VertexAttributeValues};
    use bevy::prelude::{Mesh, Vec3};
    use models::spec::CarModelSpec;
    use sim::CarParams;

    pub(crate) fn assert_valid_mesh(mesh: &Mesh, label: &str) {
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("{label}: missing positions");
        };
        let Some(VertexAttributeValues::Float32x3(norm)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("{label}: missing normals");
        };
        let Some(Indices::U32(idx)) = mesh.indices() else {
            panic!("{label}: missing U32 indices");
        };
        assert!(!pos.is_empty(), "{label}: empty positions");
        assert!(!idx.is_empty(), "{label}: empty indices");
        assert_eq!(pos.len(), norm.len(), "{label}: pos/norm len mismatch");
        assert_eq!(idx.len() % 3, 0, "{label}: indices not multiple of 3");

        for &i in idx {
            assert!((i as usize) < pos.len(), "{label}: index {i} out of bounds");
        }
        for (vi, (p, n)) in pos.iter().zip(norm.iter()).enumerate() {
            assert!(
                p.iter().all(|v| v.is_finite()),
                "{label}: non-finite position at {vi}"
            );
            assert!(
                n.iter().all(|v| v.is_finite()),
                "{label}: non-finite normal at {vi}"
            );
            let nlen = Vec3::from_array(*n).length();
            assert!(
                (nlen - 1.0).abs() < 1e-3,
                "{label}: normal at {vi} not unit length ({nlen})"
            );
        }
    }

    fn assert_outward_normals(mesh: &Mesh, label: &str, side_threshold: f32) {
        let VertexAttributeValues::Float32x3(pos) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            unreachable!();
        };
        let VertexAttributeValues::Float32x3(norm) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap()
        else {
            unreachable!();
        };

        let max_y = pos.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
        let mut top_sum = 0.0f32;
        let mut top_cnt = 0usize;
        let mut right_sum = 0.0f32;
        let mut right_cnt = 0usize;
        let mut left_sum = 0.0f32;
        let mut left_cnt = 0usize;

        for (p, n) in pos.iter().zip(norm.iter()) {
            if p[1] > max_y - 0.12 {
                top_sum += n[1];
                top_cnt += 1;
            }
            if p[2] > side_threshold {
                right_sum += n[2];
                right_cnt += 1;
            }
            if p[2] < -side_threshold {
                left_sum += n[2];
                left_cnt += 1;
            }
        }

        assert!(
            top_cnt > 0 && top_sum / top_cnt as f32 > 0.45,
            "{label}: top normals not +Y"
        );
        assert!(
            right_cnt > 0 && right_sum / right_cnt as f32 > 0.40,
            "{label}: right flank normals not +Z"
        );
        assert!(
            left_cnt > 0 && (left_sum / left_cnt as f32) < -0.40,
            "{label}: left flank normals not -Z"
        );
    }

    #[test]
    fn procedural_car_meshes_are_valid_and_outward_wound() {
        let design = CarDesign::default();
        let params = CarParams::default();
        let front_x = params.wheelbase * params.rear_weight_bias;
        let rear_x = -params.wheelbase * (1.0 - params.rear_weight_bias);
        let bundle = build_car_model(front_x, rear_x, &design);

        assert_valid_mesh(&bundle.body.body_shell, "body_shell");
        assert_outward_normals(&bundle.body.body_shell, "body_shell", 0.85);

        assert_valid_mesh(&bundle.body.greenhouse_glass, "greenhouse_glass");
        assert_outward_normals(&bundle.body.greenhouse_glass, "greenhouse_glass", 0.65);

        let optional_checks = [
            ("arch_lips", bundle.body.arch_lips.as_ref()),
            ("roof_stripe", bundle.body.roof_stripe.as_ref()),
            ("aero_kit", bundle.body.aero_carbon_kit.as_ref()),
            ("mirrors", bundle.body.mirror_caps.as_ref()),
            ("exhausts", bundle.body.exhaust_tips.as_ref()),
            ("wing_carbon", bundle.body.wing_carbon.as_ref()),
            ("wing_endplates", bundle.body.wing_endplates.as_ref()),
            (
                "headlight_housings",
                bundle.body.headlight_housings.as_ref(),
            ),
            ("headlight_lenses", bundle.body.headlight_lenses.as_ref()),
        ];
        for (name, opt_mesh) in optional_checks {
            let m = opt_mesh.expect(name);
            assert_valid_mesh(m, name);
        }

        let required_checks = [
            ("underbody", &bundle.body.underbody),
            ("roof_pillars", &bundle.body.roof_and_pillars),
            ("window_trim", &bundle.body.window_trim),
            ("rear_panel", &bundle.body.rear_light_panel),
            ("brake_lights", &bundle.body.brake_lights),
            ("front_tire", &bundle.wheels.front_tire),
            ("rear_tire", &bundle.wheels.rear_tire),
            ("front_rim_l", &bundle.wheels.front_rim_l),
            ("front_rim_r", &bundle.wheels.front_rim_r),
            ("rear_rim_l", &bundle.wheels.rear_rim_l),
            ("rear_rim_r", &bundle.wheels.rear_rim_r),
            ("front_lock_l", &bundle.wheels.front_lock_l),
            ("front_lock_r", &bundle.wheels.front_lock_r),
            ("rear_lock_l", &bundle.wheels.rear_lock_l),
            ("rear_lock_r", &bundle.wheels.rear_lock_r),
            ("rotor_l", &bundle.wheels.rotor_l),
            ("rotor_r", &bundle.wheels.rotor_r),
            ("caliper_l", &bundle.wheels.caliper_l),
            ("caliper_r", &bundle.wheels.caliper_r),
        ];
        for (name, m) in required_checks {
            assert_valid_mesh(m, name);
        }
    }

    #[test]
    fn custom_body_spec_builds_valid_body_shell() {
        let mut spec = CarModelSpec::elena_gt3_cup();
        spec.body.waist_half_width = 0.85;
        let params = CarParams::default();
        let front_x = params.wheelbase * params.rear_weight_bias;
        let rear_x = -params.wheelbase * (1.0 - params.rear_weight_bias);
        let body = body::build_body_shell_with_spec(front_x, rear_x, &spec.body);
        assert_valid_mesh(&body, "custom_body_shell");
        assert_outward_normals(&body, "custom_body_shell", 0.70);
    }
}
