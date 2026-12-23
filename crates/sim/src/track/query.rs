//! Track centerline sampling, point projection, surface classification, and terrain height.

use glam::Vec2;

use super::Track;
use super::types::{SurfaceType, TrackProjection, TrackSample};

impl Track {
    /// Returns `(min_elevation, max_elevation)` in meters across the track centerline.
    pub fn elevation_bounds(&self) -> (f32, f32) {
        (self.min_elevation, self.max_elevation)
    }

    /// Seamless terrain height `y` (meters) at any world `(x, z)` position.
    /// Matches the track + runoff + barrier corridor exactly, then smoothly blends to an
    /// IDW-interpolated infield/outfield surface and gentle outer stadium hills.
    pub fn terrain_height_at(&self, pos: Vec2) -> f32 {
        if (self.max_elevation - self.min_elevation).abs() < 1e-4 && self.min_elevation.abs() < 1e-4
        {
            return 0.0;
        }
        let proj = self.project_point(pos);
        let dist_past_barrier = (proj.lateral.abs() - (proj.barrier_offset + 4.5)).max(0.0);
        if dist_past_barrier <= 0.0 {
            return proj.elevation;
        }

        let idw_reg_sq: f32 = 34.0 * 34.0;
        let mut weight_sum = 0.0f32;
        let mut weighted_h = 0.0f32;
        for &(a_pos, a_elev) in &self.terrain_anchors {
            let d2 = pos.distance_squared(a_pos) + idw_reg_sq;
            let w = 1.0 / (d2 * d2);
            weight_sum += w;
            weighted_h += w * a_elev;
        }
        let idw_h = if weight_sum > 1e-12 {
            weighted_h / weight_sum
        } else {
            proj.elevation
        };

        // Far outside the circuit, gently undulate outer stadium hills.
        let outer_t = ((dist_past_barrier - 35.0) / 140.0).clamp(0.0, 1.0);
        let outer_smooth = outer_t * outer_t * (3.0 - 2.0 * outer_t);
        let outer_wave = ((pos.x * 0.0085).sin() * (pos.y * 0.0095).cos() * 4.2
            + (pos.x * 0.004 - pos.y * 0.005).sin() * 2.6)
            * outer_smooth;
        let bg_h = idw_h + outer_wave;

        let blend_t = (dist_past_barrier / 28.0).clamp(0.0, 1.0);
        let blend = blend_t * blend_t * (3.0 - 2.0 * blend_t);
        proj.elevation + (bg_h - proj.elevation) * blend
    }

    /// Samples track centerline properties at an arbitrary arc-length `s`.
    pub fn sample_at_s(&self, s: f32) -> TrackSample {
        let count = self.samples.len();
        let s_wrapped = s.rem_euclid(self.total_length);
        let f_idx = (s_wrapped / self.total_length) * count as f32;
        let idx0 = (f_idx.floor() as usize) % count;
        let idx1 = (idx0 + 1) % count;
        let t = f_idx - f_idx.floor();

        let a = &self.samples[idx0];
        let b = &self.samples[idx1];
        let tangent = a.tangent.lerp(b.tangent, t).normalize_or_zero();
        let normal = Vec2::new(tangent.y, -tangent.x);

        TrackSample {
            pos: a.pos.lerp(b.pos, t),
            tangent,
            normal,
            s: s_wrapped,
            curvature: a.curvature + (b.curvature - a.curvature) * t,
            half_width: a.half_width + (b.half_width - a.half_width) * t,
            left_barrier_offset: a.left_barrier_offset
                + (b.left_barrier_offset - a.left_barrier_offset) * t,
            right_barrier_offset: a.right_barrier_offset
                + (b.right_barrier_offset - a.right_barrier_offset) * t,
            left_curb: a.left_curb,
            right_curb: a.right_curb,
            left_gravel: a.left_gravel,
            right_gravel: a.right_gravel,
            elevation: a.elevation + (b.elevation - a.elevation) * t,
            grade: a.grade + (b.grade - a.grade) * t,
            vertical_curvature: a.vertical_curvature
                + (b.vertical_curvature - a.vertical_curvature) * t,
            bank: a.bank + (b.bank - a.bank) * t,
        }
    }

    /// Projects a world 2D point onto the closest track segment and determines its surface.
    pub fn project_point(&self, pos: Vec2) -> TrackProjection {
        let count = self.samples.len();
        let best_idx = self
            .spatial_grid
            .closest_sample_in_3x3(&self.samples, pos)
            .unwrap_or_else(|| {
                let mut best_i = 0usize;
                let mut best_dist_sq = f32::MAX;
                for (i, sample) in self.samples.iter().enumerate() {
                    let d2 = sample.pos.distance_squared(pos);
                    if d2 < best_dist_sq {
                        best_dist_sq = d2;
                        best_i = i;
                    }
                }
                best_i
            });

        // Refine linearly against neighbor segments.
        let prev_idx = (best_idx + count - 1) % count;
        let next_idx = (best_idx + 1) % count;
        let best_sample = &self.samples[best_idx];
        let delta = pos - best_sample.pos;
        let along = delta.dot(best_sample.tangent);

        let (a_idx, b_idx) = if along >= 0.0 {
            (best_idx, next_idx)
        } else {
            (prev_idx, best_idx)
        };

        let a = &self.samples[a_idx];
        let b = &self.samples[b_idx];
        let seg = b.pos - a.pos;
        let seg_len_sq = seg.length_squared().max(1e-6);
        let t = ((pos - a.pos).dot(seg) / seg_len_sq).clamp(0.0, 1.0);

        let interp_pos = a.pos.lerp(b.pos, t);
        let tangent = a.tangent.lerp(b.tangent, t).normalize_or_zero();
        let normal = Vec2::new(tangent.y, -tangent.x);
        let lateral = (pos - interp_pos).dot(normal);

        let ds = self.total_length / count as f32;
        let s = (a.s + t * ds).rem_euclid(self.total_length);
        let curvature = a.curvature + (b.curvature - a.curvature) * t;
        let half_width = a.half_width + (b.half_width - a.half_width) * t;
        let a_barrier = a.barrier_offset_for_side(lateral);
        let b_barrier = b.barrier_offset_for_side(lateral);
        let barrier_offset = a_barrier + (b_barrier - a_barrier) * t;

        let active = if t < 0.5 { a } else { b };
        let surface = self.classify_surface(active, lateral, half_width);
        let centerline_elevation = a.elevation + (b.elevation - a.elevation) * t;
        let grade = a.grade + (b.grade - a.grade) * t;
        let vertical_curvature =
            a.vertical_curvature + (b.vertical_curvature - a.vertical_curvature) * t;
        let bank = a.bank + (b.bank - a.bank) * t;
        let max_bank_lat = half_width + self.curb_width;
        let elevation =
            centerline_elevation - lateral.clamp(-max_bank_lat, max_bank_lat) * bank.tan();

        TrackProjection {
            sample_index: if t < 0.5 { a_idx } else { b_idx },
            s,
            lateral,
            tangent,
            normal,
            curvature,
            half_width,
            barrier_offset,
            surface,
            elevation,
            centerline_elevation,
            grade,
            vertical_curvature,
            bank,
        }
    }

    fn classify_surface(&self, sample: &TrackSample, lateral: f32, half_width: f32) -> SurfaceType {
        let abs_lat = lateral.abs();
        if abs_lat <= half_width {
            return SurfaceType::Asphalt;
        }
        let curb_outer = half_width + self.curb_width;
        if lateral > 0.0 && sample.left_curb && abs_lat <= curb_outer {
            return SurfaceType::Curb;
        }
        if lateral < 0.0 && sample.right_curb && abs_lat <= curb_outer {
            return SurfaceType::Curb;
        }
        let gravel_start =
            if (lateral > 0.0 && sample.left_curb) || (lateral < 0.0 && sample.right_curb) {
                curb_outer
            } else {
                half_width
            };
        if lateral > 0.0 && sample.left_gravel && abs_lat <= gravel_start + self.gravel_width {
            return SurfaceType::Gravel;
        }
        if lateral < 0.0 && sample.right_gravel && abs_lat <= gravel_start + self.gravel_width {
            return SurfaceType::Gravel;
        }
        SurfaceType::Grass
    }

    /// Start/finish heading angle matching the coordinate convention:
    /// `forward = (cos(heading), -sin(heading))`.
    pub fn start_heading(&self) -> f32 {
        let t = self.samples[0].tangent;
        (-t.y).atan2(t.x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_line_faces_east_plus_x() {
        let track = Track::stuttgart_cup_ring();
        let h = track.start_heading();
        assert!(h.abs() < 0.05, "Expected start heading ~0, got {h}");
        let proj = track.project_point(track.samples[0].pos);
        assert_eq!(proj.surface, SurfaceType::Asphalt);
        assert!(proj.lateral.abs() < 0.05);
    }

    #[test]
    fn lateral_sign_matches_left_normal() {
        let track = Track::stuttgart_cup_ring();
        let s0 = &track.samples[0];
        // Moving north (-Z) from start line should be positive lateral (left of +X).
        let left_pt = s0.pos + Vec2::new(0.0, -3.0);
        let proj = track.project_point(left_pt);
        assert!(
            proj.lateral > 2.5,
            "Expected positive left lateral, got {}",
            proj.lateral
        );
    }

    #[test]
    fn stuttgart_cup_ring_elevation_profile_and_normals_are_valid() {
        let track = Track::stuttgart_cup_ring();
        let (min_e, max_e) = track.elevation_bounds();
        assert!(
            max_e - min_e >= 13.0 && max_e - min_e <= 20.0,
            "Expected ~14-18m elevation range, got {:.2}m ({min_e:.2}..{max_e:.2})",
            max_e - min_e
        );
        assert!(
            track.samples[0].elevation.abs() < 0.35,
            "Expected level start/finish straight, got {:.2}m",
            track.samples[0].elevation
        );

        let mut max_grade = 0.0f32;
        for (i, s) in track.samples.iter().enumerate() {
            max_grade = max_grade.max(s.grade.abs());
            let n_center = s.surface_normal_3d(0.0, track.curb_width);
            assert!(
                (n_center.length() - 1.0).abs() < 1e-4 && n_center.y > 0.95,
                "Invalid upward surface normal at {i}: {n_center:?}"
            );
            assert!(
                track.terrain_height_at(s.pos).is_finite()
                    && (track.terrain_height_at(s.pos) - s.elevation).abs() < 0.05,
                "Terrain height at centerline {i} should match track elevation"
            );
        }
        assert!(
            max_grade <= 0.13,
            "Expected smooth GT grades <= 13%, got {:.1}%",
            max_grade * 100.0
        );
    }

    #[test]
    fn test_pad_remains_completely_flat() {
        let track = Track::test_pad();
        let (min_e, max_e) = track.elevation_bounds();
        assert_eq!(min_e, 0.0);
        assert_eq!(max_e, 0.0);
        assert_eq!(track.terrain_height_at(Vec2::new(150.0, -40.0)), 0.0);
    }

    #[test]
    fn sample_at_s_wraps_around_negatives_and_over_length() {
        let track = Track::stuttgart_cup_ring();
        let len = track.total_length;
        let a = track.sample_at_s(12.5);
        let b = track.sample_at_s(12.5 + len);
        let c = track.sample_at_s(12.5 - len);
        assert!(a.pos.distance(b.pos) < 1e-3);
        assert!(a.pos.distance(c.pos) < 1e-3);
    }

    #[test]
    fn classify_surface_covers_all_surface_types() {
        let track = Track::stuttgart_cup_ring();
        let mut sample = track.samples[0];
        sample.half_width = 7.2;
        sample.left_curb = true;
        sample.right_curb = true;
        sample.left_gravel = true;
        sample.right_gravel = true;

        assert_eq!(
            track.classify_surface(&sample, 0.0, 7.2),
            SurfaceType::Asphalt
        );
        assert_eq!(track.classify_surface(&sample, 8.0, 7.2), SurfaceType::Curb);
        assert_eq!(
            track.classify_surface(&sample, -8.0, 7.2),
            SurfaceType::Curb
        );
        assert_eq!(
            track.classify_surface(&sample, 10.0, 7.2),
            SurfaceType::Gravel
        );
        assert_eq!(
            track.classify_surface(&sample, -10.0, 7.2),
            SurfaceType::Gravel
        );
        assert_eq!(
            track.classify_surface(&sample, 25.0, 7.2),
            SurfaceType::Grass
        );
        assert_eq!(
            track.classify_surface(&sample, -25.0, 7.2),
            SurfaceType::Grass
        );
    }

    #[test]
    fn terrain_height_at_blends_smoothly_beyond_barriers() {
        let track = Track::stuttgart_cup_ring();
        let h_infield = track.terrain_height_at(Vec2::new(0.0, 0.0));
        let h_far = track.terrain_height_at(Vec2::new(500.0, 500.0));
        assert!(h_infield.is_finite());
        assert!(h_far.is_finite());
    }
}
