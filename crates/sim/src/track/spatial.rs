//! Flat CSR 2D spatial hash grid accelerating closest-sample track lookups.

use glam::Vec2;

use super::types::TrackSample;

/// Flat CSR 2D spatial hash grid accelerating closest-sample lookups.
#[derive(Debug, Clone)]
pub(super) struct TrackSpatialGrid {
    cell_size: f32,
    min_x: f32,
    min_z: f32,
    cols: usize,
    rows: usize,
    cell_offsets: Vec<u32>,
    cell_indices: Vec<u16>,
}

impl TrackSpatialGrid {
    pub(super) fn build(samples: &[TrackSample], cell_size: f32) -> Self {
        assert!(u16::try_from(samples.len()).is_ok());
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_z = f32::INFINITY;
        let mut max_z = f32::NEG_INFINITY;

        for s in samples {
            min_x = min_x.min(s.pos.x);
            max_x = max_x.max(s.pos.x);
            min_z = min_z.min(s.pos.y);
            max_z = max_z.max(s.pos.y);
        }

        if samples.is_empty() {
            return Self {
                cell_size,
                min_x: 0.0,
                min_z: 0.0,
                cols: 1,
                rows: 1,
                cell_offsets: vec![0, 0],
                cell_indices: Vec::new(),
            };
        }

        let cols = (((max_x - min_x) / cell_size).floor() as usize) + 1;
        let rows = (((max_z - min_z) / cell_size).floor() as usize) + 1;
        let num_cells = cols * rows;

        let mut counts = vec![0u32; num_cells];
        for s in samples {
            let cx = (((s.pos.x - min_x) / cell_size).floor() as usize).min(cols - 1);
            let cz = (((s.pos.y - min_z) / cell_size).floor() as usize).min(rows - 1);
            counts[cz * cols + cx] += 1;
        }

        let mut cell_offsets = Vec::with_capacity(num_cells + 1);
        cell_offsets.push(0);
        let mut running = 0u32;
        for &c in &counts {
            running += c;
            cell_offsets.push(running);
        }

        let mut cell_indices = vec![0u16; samples.len()];
        let mut write_cursors = cell_offsets[..num_cells].to_vec();
        for (i, s) in samples.iter().enumerate() {
            let cx = (((s.pos.x - min_x) / cell_size).floor() as usize).min(cols - 1);
            let cz = (((s.pos.y - min_z) / cell_size).floor() as usize).min(rows - 1);
            let cell = cz * cols + cx;
            let dst = write_cursors[cell] as usize;
            cell_indices[dst] = i as u16;
            write_cursors[cell] += 1;
        }

        Self {
            cell_size,
            min_x,
            min_z,
            cols,
            rows,
            cell_offsets,
            cell_indices,
        }
    }

    pub(super) fn closest_sample_in_3x3(
        &self,
        samples: &[TrackSample],
        pos: Vec2,
    ) -> Option<usize> {
        let fx = (pos.x - self.min_x) / self.cell_size;
        let fz = (pos.y - self.min_z) / self.cell_size;
        if fx < 0.0 || fz < 0.0 {
            return None;
        }
        let cx = fx.floor() as usize;
        let cz = fz.floor() as usize;
        if cx >= self.cols || cz >= self.rows {
            return None;
        }

        let mut best_idx = usize::MAX;
        let mut best_dist_sq = f32::MAX;

        let x_start = cx.saturating_sub(1);
        let x_end = (cx + 1).min(self.cols - 1);
        let z_start = cz.saturating_sub(1);
        let z_end = (cz + 1).min(self.rows - 1);

        for nz in z_start..=z_end {
            let row_base = nz * self.cols;
            for nx in x_start..=x_end {
                let cell = row_base + nx;
                let start = self.cell_offsets[cell] as usize;
                let end = self.cell_offsets[cell + 1] as usize;
                for &idx_u16 in &self.cell_indices[start..end] {
                    let i = idx_u16 as usize;
                    let d2 = samples[i].pos.distance_squared(pos);
                    if d2 < best_dist_sq
                        || ((d2 - best_dist_sq).abs() <= f32::EPSILON && i < best_idx)
                    {
                        best_dist_sq = d2;
                        best_idx = i;
                    }
                }
            }
        }

        if best_idx != usize::MAX && best_dist_sq < self.cell_size * self.cell_size {
            Some(best_idx)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::Track;

    #[test]
    fn spatial_grid_projection_matches_linear_scan() {
        let track = Track::stuttgart_cup_ring();
        let linear_best_idx = |pos: Vec2| -> usize {
            let mut best_idx = 0usize;
            let mut best_dist_sq = f32::MAX;
            for (i, sample) in track.samples.iter().enumerate() {
                let d2 = sample.pos.distance_squared(pos);
                if d2 < best_dist_sq {
                    best_dist_sq = d2;
                    best_idx = i;
                }
            }
            best_idx
        };

        // Test along centerline, offsets up to barriers, and points far outside the track.
        for s in (0..track.samples.len()).step_by(3) {
            let sample = &track.samples[s];
            for lat in [-30.0f32, -18.0, -7.2, 0.0, 5.0, 14.0, 26.0] {
                let p = sample.pos + sample.normal * lat;
                let fast = track.project_point(p);
                let expected_idx = linear_best_idx(p);
                assert!(
                    fast.sample_index == expected_idx
                        || fast.sample_index == (expected_idx + 1) % track.samples.len()
                        || fast.sample_index
                            == (expected_idx + track.samples.len() - 1) % track.samples.len(),
                    "Grid projection diverged near sample {s} lat {lat}: got {}, expected near {expected_idx}",
                    fast.sample_index
                );
                if let Some(grid_idx) = track.spatial_grid.closest_sample_in_3x3(&track.samples, p)
                {
                    assert_eq!(
                        grid_idx, expected_idx,
                        "Grid closest index mismatch at ({:.2}, {:.2})",
                        p.x, p.y
                    );
                }
            }
        }

        // Far outside points and grid sweep across bounding area.
        for gx in (-280..=280).step_by(35) {
            for gz in (-200..=220).step_by(35) {
                let p = Vec2::new(gx as f32, gz as f32);
                let expected_idx = linear_best_idx(p);
                if let Some(grid_idx) = track.spatial_grid.closest_sample_in_3x3(&track.samples, p)
                {
                    assert_eq!(grid_idx, expected_idx);
                }
                let fast = track.project_point(p);
                let d_fast = track.samples[fast.sample_index].pos.distance_squared(p);
                let d_exp = track.samples[expected_idx].pos.distance_squared(p);
                assert!(
                    (d_fast - d_exp).abs() < 40.0,
                    "Projected segment too far from linear best at ({gx}, {gz})"
                );
            }
        }
    }

    #[test]
    fn empty_spatial_grid_returns_none() {
        let grid = TrackSpatialGrid::build(&[], 24.0);
        assert_eq!(grid.closest_sample_in_3x3(&[], Vec2::ZERO), None);
        assert_eq!(grid.closest_sample_in_3x3(&[], Vec2::new(-5.0, -5.0)), None);
    }

    #[test]
    fn out_of_bounds_query_returns_none() {
        let track = Track::stuttgart_cup_ring();
        assert_eq!(
            track
                .spatial_grid
                .closest_sample_in_3x3(&track.samples, Vec2::new(-1000.0, 0.0)),
            None
        );
        assert_eq!(
            track
                .spatial_grid
                .closest_sample_in_3x3(&track.samples, Vec2::new(1000.0, 1000.0)),
            None
        );
    }
}
