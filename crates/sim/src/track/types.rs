//! Surface types, track samples, and point-projection result types.

use glam::{Vec2, Vec3};

/// Surface under a tire or car center.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceType {
    Asphalt,
    Curb,
    Grass,
    Gravel,
}

impl SurfaceType {
    /// Lateral/longitudinal tire friction multiplier relative to clean racing asphalt.
    pub fn grip_multiplier(self) -> f32 {
        match self {
            SurfaceType::Asphalt => 1.0,
            SurfaceType::Curb => 0.92,
            SurfaceType::Grass => 0.62,
            SurfaceType::Gravel => 0.45,
        }
    }

    /// Extra rolling resistance coefficient (in `N / N_normal` or accel factor).
    pub fn rolling_drag(self) -> f32 {
        match self {
            SurfaceType::Asphalt => 0.015,
            SurfaceType::Curb => 0.025,
            SurfaceType::Grass => 0.14,
            SurfaceType::Gravel => 0.42,
        }
    }

    /// Returns `true` for surfaces inside legal track limits (asphalt only).
    ///
    /// Curbs may be straddled as long as at least one tire remains on asphalt.
    pub fn is_legal_track(self) -> bool {
        matches!(self, SurfaceType::Asphalt)
    }

    /// Returns `true` for paved surfaces (asphalt and curbs) used for tire marks and spray.
    pub fn is_paved(self) -> bool {
        matches!(self, SurfaceType::Asphalt | SurfaceType::Curb)
    }
}

/// Evenly spaced sample along the closed track centerline.
#[derive(Debug, Clone, Copy)]
pub struct TrackSample {
    /// World 2D position `(x, z)` in meters.
    pub pos: Vec2,
    /// Unit forward tangent in `(x, z)` plane.
    pub tangent: Vec2,
    /// Unit left-hand normal in `(x, z)` plane (pointing toward track left).
    pub normal: Vec2,
    /// Arc-length distance from Start/Finish line in meters.
    pub s: f32,
    /// Signed curvature (positive = left turn, negative = right turn) in `1/m`.
    pub curvature: f32,
    /// Half-width of racing asphalt in meters.
    pub half_width: f32,
    /// Left outer barrier distance from centerline in meters.
    pub left_barrier_offset: f32,
    /// Right outer barrier distance from centerline in meters.
    pub right_barrier_offset: f32,
    pub left_curb: bool,
    pub right_curb: bool,
    pub left_gravel: bool,
    pub right_gravel: bool,
    /// Centerline vertical elevation `y` in meters.
    pub elevation: f32,
    /// Longitudinal slope `dy/ds` (positive = uphill).
    pub grade: f32,
    /// Vertical curvature `d²y/ds²` in `1/m` (negative = crest, positive = dip).
    pub vertical_curvature: f32,
    /// Cross-section banking angle in radians (`> 0` = left-turn banking, right side higher).
    pub bank: f32,
}

impl TrackSample {
    /// Barrier distance from centerline on the requested side (`side >= 0.0` = left, `< 0.0` = right).
    pub fn barrier_offset_for_side(&self, side: f32) -> f32 {
        if side >= 0.0 {
            self.left_barrier_offset
        } else {
            self.right_barrier_offset
        }
    }

    /// True 3D surface height `y` (meters) at a given signed lateral offset from centerline.
    /// Banking applies across asphalt and curbs; runoff/gravel stays level with the outer curb edge.
    pub fn surface_height_at_lateral(&self, lateral: f32, curb_width: f32) -> f32 {
        let max_bank_lat = self.half_width + curb_width;
        let banked_lat = lateral.clamp(-max_bank_lat, max_bank_lat);
        self.elevation - banked_lat * self.bank.tan()
    }

    /// Unit 3D surface normal `(x, y, z)` at a given signed lateral offset from centerline.
    pub fn surface_normal_3d(&self, lateral: f32, curb_width: f32) -> Vec3 {
        compute_surface_normal_3d(
            self.tangent,
            self.normal,
            self.grade,
            self.bank,
            lateral,
            self.half_width + curb_width,
        )
    }
}

/// Closest-point projection onto the track.
#[derive(Debug, Clone, Copy)]
pub struct TrackProjection {
    pub sample_index: usize,
    /// Arc-length `s` along the lap in `[0, total_length)`.
    pub s: f32,
    /// Signed lateral offset from centerline (positive = left, negative = right).
    pub lateral: f32,
    pub tangent: Vec2,
    pub normal: Vec2,
    /// Signed curvature (positive = left turn, negative = right turn) in `1/m`.
    pub curvature: f32,
    pub half_width: f32,
    pub barrier_offset: f32,
    pub surface: SurfaceType,
    /// True banked surface height `y` (meters) at `(s, lateral)`.
    pub elevation: f32,
    /// Centerline elevation `y` (meters) at `s`.
    pub centerline_elevation: f32,
    /// Longitudinal slope `dy/ds` at `s`.
    pub grade: f32,
    /// Vertical curvature `d²y/ds²` at `s`.
    pub vertical_curvature: f32,
    /// Cross-section banking angle in radians at `s`.
    pub bank: f32,
}

impl TrackProjection {
    /// Unit 3D surface normal `(x, y, z)` at the projected point.
    pub fn surface_normal_3d(&self, curb_width: f32) -> Vec3 {
        compute_surface_normal_3d(
            self.tangent,
            self.normal,
            self.grade,
            self.bank,
            self.lateral,
            self.half_width + curb_width,
        )
    }
}

fn compute_surface_normal_3d(
    tangent: Vec2,
    normal: Vec2,
    grade: f32,
    bank: f32,
    lateral: f32,
    max_bank_lat: f32,
) -> Vec3 {
    let t3 = Vec3::new(tangent.x, grade, tangent.y).normalize_or_zero();
    let bank_slope = if lateral.abs() <= max_bank_lat {
        -bank.tan()
    } else {
        0.0
    };
    let l3 = Vec3::new(normal.x, bank_slope, normal.y).normalize_or_zero();
    t3.cross(l3).normalize_or_zero()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curb_grip_is_near_asphalt_and_above_grass() {
        assert!((SurfaceType::Asphalt.grip_multiplier() - 1.0).abs() < 1e-6);
        let curb_grip = SurfaceType::Curb.grip_multiplier();
        assert!(
            (0.90..=0.95).contains(&curb_grip),
            "Expected curb grip in 0.90..=0.95, got {curb_grip}"
        );
        assert!(curb_grip > SurfaceType::Grass.grip_multiplier());
        assert!(SurfaceType::Grass.grip_multiplier() > SurfaceType::Gravel.grip_multiplier());
    }

    #[test]
    fn surface_type_properties_are_consistent() {
        assert!(SurfaceType::Asphalt.is_legal_track());
        assert!(!SurfaceType::Curb.is_legal_track());
        assert!(!SurfaceType::Grass.is_legal_track());
        assert!(!SurfaceType::Gravel.is_legal_track());

        assert!(SurfaceType::Asphalt.is_paved());
        assert!(SurfaceType::Curb.is_paved());
        assert!(!SurfaceType::Grass.is_paved());
        assert!(!SurfaceType::Gravel.is_paved());

        assert!(SurfaceType::Asphalt.rolling_drag() < SurfaceType::Curb.rolling_drag());
        assert!(SurfaceType::Curb.rolling_drag() < SurfaceType::Grass.rolling_drag());
        assert!(SurfaceType::Grass.rolling_drag() < SurfaceType::Gravel.rolling_drag());
    }

    #[test]
    fn surface_height_and_normal_clamp_at_curb_edge() {
        let sample = TrackSample {
            pos: Vec2::ZERO,
            tangent: Vec2::X,
            normal: Vec2::new(0.0, -1.0),
            s: 0.0,
            curvature: 0.0,
            half_width: 7.0,
            left_barrier_offset: 14.0,
            right_barrier_offset: 14.0,
            left_curb: true,
            right_curb: true,
            left_gravel: false,
            right_gravel: false,
            elevation: 5.0,
            grade: 0.0,
            vertical_curvature: 0.0,
            bank: 0.1,
        };
        let curb_width = 1.5;
        let edge_h = sample.surface_height_at_lateral(8.5, curb_width);
        let beyond_h = sample.surface_height_at_lateral(12.0, curb_width);
        assert!((edge_h - beyond_h).abs() < 1e-6);

        let n_in = sample.surface_normal_3d(4.0, curb_width);
        let n_out = sample.surface_normal_3d(10.0, curb_width);
        assert!(n_in.z.abs() > 0.01);
        assert!(n_out.z.abs() < 1e-6);

        let proj = TrackProjection {
            sample_index: 0,
            s: 0.0,
            lateral: 4.0,
            tangent: sample.tangent,
            normal: sample.normal,
            curvature: 0.0,
            half_width: sample.half_width,
            barrier_offset: 14.0,
            surface: SurfaceType::Asphalt,
            elevation: sample.surface_height_at_lateral(4.0, curb_width),
            centerline_elevation: sample.elevation,
            grade: sample.grade,
            vertical_curvature: 0.0,
            bank: sample.bank,
        };
        assert!((proj.surface_normal_3d(curb_width) - n_in).length() < 1e-6);
    }
}
