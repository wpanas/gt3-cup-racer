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
        let t3 = Vec3::new(self.tangent.x, self.grade, self.tangent.y).normalize_or_zero();
        let bank_slope = if lateral.abs() <= self.half_width + curb_width {
            -self.bank.tan()
        } else {
            0.0
        };
        let l3 = Vec3::new(self.normal.x, bank_slope, self.normal.y).normalize_or_zero();
        t3.cross(l3).normalize_or_zero()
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
        let t3 = Vec3::new(self.tangent.x, self.grade, self.tangent.y).normalize_or_zero();
        let bank_slope = if self.lateral.abs() <= self.half_width + curb_width {
            -self.bank.tan()
        } else {
            0.0
        };
        let l3 = Vec3::new(self.normal.x, bank_slope, self.normal.y).normalize_or_zero();
        t3.cross(l3).normalize_or_zero()
    }
}

/// Flat CSR 2D spatial hash grid accelerating closest-sample lookups.
#[derive(Debug, Clone)]
struct TrackSpatialGrid {
    cell_size: f32,
    min_x: f32,
    min_z: f32,
    cols: usize,
    rows: usize,
    cell_offsets: Vec<u32>,
    cell_indices: Vec<u16>,
}

impl TrackSpatialGrid {
    fn build(samples: &[TrackSample], cell_size: f32) -> Self {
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

    fn closest_sample_in_3x3(&self, samples: &[TrackSample], pos: Vec2) -> Option<usize> {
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

/// Closed GT Cup circuit ("Stuttgart Cup Ring").
#[derive(Debug, Clone)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub samples: Vec<TrackSample>,
    pub total_length: f32,
    pub curb_width: f32,
    pub gravel_width: f32,
    /// Normalized `[0, 1)` progress thresholds that must be crossed in order.
    pub checkpoints: [f32; 4],
    spatial_grid: TrackSpatialGrid,
    terrain_anchors: Vec<(Vec2, f32)>,
    min_elevation: f32,
    max_elevation: f32,
}

#[derive(Clone, Copy)]
struct TrackControlPoint {
    pos: Vec2,
    elevation: f32,
    bank: f32,
}

impl Track {
    /// Builds the Stuttgart Cup Ring: a flowing ~1.3 km GT circuit with a fast sweeper,
    /// uphill T1 climb, downhill T3 braking, cresting Porsche Esses, and banked T9 sweeper.
    pub fn stuttgart_cup_ring() -> Self {
        let control_points = [
            // (x, z, elevation_m, bank_deg; negative bank = right-turn inward banking)
            (0.0, -120.0, 0.0, 0.0),     // Start/Finish straight
            (105.0, -120.0, 1.0, 0.0),   // End of main straight
            (182.0, -106.0, 6.5, -4.5),  // T1 Nordkurve entry (uphill + banked)
            (218.0, -52.0, 12.5, -5.0),  // T1 exit
            (192.0, 12.0, 15.5, -1.0),   // Short chute crest
            (162.0, 62.0, 13.5, 1.5),    // T2 infield flick
            (202.0, 102.0, 7.0, -2.5),   // T3 Spitzkehre hairpin entry (downhill braking)
            (186.0, 146.0, 4.0, -3.5),   // T3 Spitzkehre hairpin exit (compression)
            (124.0, 150.0, 5.5, 0.0),    // Hairpin straightaway
            (62.0, 114.0, 11.0, -2.0),   // T4 Esses right
            (2.0, 66.0, 14.0, -2.0),     // T5 Esses left crest (subtle crest + slight off-camber)
            (-64.0, 96.0, 9.0, 2.5),     // T6 Esses exit (downhill drop)
            (-142.0, 118.0, 7.5, 0.0),   // Back straight entry
            (-204.0, 80.0, 10.5, -2.5),  // T7 GT chicane entry
            (-188.0, 22.0, 8.5, 2.0),    // T8 GT chicane apex
            (-214.0, -44.0, 4.5, -4.5),  // T9 Sachs sweeper entry
            (-176.0, -104.0, 1.2, -5.5), // T9 Sachs sweeper exit (positively banked)
            (-98.0, -120.0, 0.0, 0.0),   // Straight lead-in
        ];
        let pts: Vec<TrackControlPoint> = control_points
            .iter()
            .map(|&(x, z, elev, bank_deg)| TrackControlPoint {
                pos: Vec2::new(x, z),
                elevation: elev,
                bank: (bank_deg as f32).to_radians(),
            })
            .collect();

        Self::from_closed_catmull_rom("stuttgart_cup_ring", "Stuttgart Cup Ring", &pts, 7.2, 560)
    }

    /// Huge, wide, nearly straight asphalt test pad (400 m radius ring, 240 m wide) used by
    /// handling benchmarks so slide-recovery scenarios aren't affected by grass or barriers.
    pub fn test_pad() -> Self {
        let r = 400.0;
        let n = 24;
        let pts: Vec<TrackControlPoint> = (0..n)
            .map(|i| {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                // Counter-clockwise in (x, z) starting at the bottom, heading +X at sample 0.
                TrackControlPoint {
                    pos: Vec2::new(r * a.sin(), -r * a.cos()),
                    elevation: 0.0,
                    bank: 0.0,
                }
            })
            .collect();
        Self::from_closed_catmull_rom("test_pad", "Handling Test Pad", &pts, 120.0, 720)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
    )]
    fn from_closed_catmull_rom(
        id: &str,
        name: &str,
        pts: &[TrackControlPoint],
        half_width: f32,
        target_samples: usize,
    ) -> Self {
        let n = pts.len();
        let dense_per_seg = 48usize;
        let mut dense = Vec::with_capacity(n * dense_per_seg);
        for i in 0..n {
            let p0 = pts[(i + n - 1) % n];
            let p1 = pts[i];
            let p2 = pts[(i + 1) % n];
            let p3 = pts[(i + 2) % n];
            for j in 0..dense_per_seg {
                let t = j as f32 / dense_per_seg as f32;
                dense.push(catmull_rom_3d(p0, p1, p2, p3, t));
            }
        }

        // Compute cumulative arc length along dense polyline (in XZ).
        let m = dense.len();
        let mut cum = Vec::with_capacity(m + 1);
        cum.push(0.0f32);
        let mut total = 0.0f32;
        for i in 0..m {
            let next = dense[(i + 1) % m];
            total += dense[i].pos.distance(next.pos);
            cum.push(total);
        }

        // Resample evenly by arc length.
        let mut raw_pos = Vec::with_capacity(target_samples);
        let mut raw_elev = Vec::with_capacity(target_samples);
        let mut raw_bank = Vec::with_capacity(target_samples);
        let mut cursor = 0usize;
        for k in 0..target_samples {
            let target_s = (k as f32 / target_samples as f32) * total;
            while cursor + 1 < m && cum[cursor + 1] < target_s {
                cursor += 1;
            }
            let s0 = cum[cursor];
            let s1 = cum[cursor + 1];
            let alpha = if (s1 - s0) > 1e-6 {
                ((target_s - s0) / (s1 - s0)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let p_a = dense[cursor];
            let p_b = dense[(cursor + 1) % m];
            raw_pos.push(p_a.pos.lerp(p_b.pos, alpha));
            raw_elev.push(p_a.elevation + (p_b.elevation - p_a.elevation) * alpha);
            raw_bank.push(p_a.bank + (p_b.bank - p_a.bank) * alpha);
        }

        // Light circular 5-tap binomial smoothing on elevation and bank for kink-free grades/vertical curvature.
        let count = raw_pos.len();
        for _ in 0..2 {
            let prev_e = raw_elev.clone();
            let prev_b = raw_bank.clone();
            for i in 0..count {
                let im2 = (i + count - 2) % count;
                let im1 = (i + count - 1) % count;
                let ip1 = (i + 1) % count;
                let ip2 = (i + 2) % count;
                raw_elev[i] = (prev_e[im2]
                    + 4.0 * prev_e[im1]
                    + 6.0 * prev_e[i]
                    + 4.0 * prev_e[ip1]
                    + prev_e[ip2])
                    / 16.0;
                raw_bank[i] = (prev_b[im2]
                    + 4.0 * prev_b[im1]
                    + 6.0 * prev_b[i]
                    + 4.0 * prev_b[ip1]
                    + prev_b[ip2])
                    / 16.0;
            }
        }

        let ds = total / count as f32;
        let grades: Vec<f32> = (0..count)
            .map(|i| {
                let prev_e = raw_elev[(i + count - 1) % count];
                let next_e = raw_elev[(i + 1) % count];
                (next_e - prev_e) / (2.0 * ds).max(1e-4)
            })
            .collect();
        let mut vert_curv: Vec<f32> = (0..count)
            .map(|i| {
                let prev_g = grades[(i + count - 1) % count];
                let next_g = grades[(i + 1) % count];
                (next_g - prev_g) / (2.0 * ds).max(1e-4)
            })
            .collect();
        let vc_prev = vert_curv.clone();
        for i in 0..count {
            vert_curv[i] =
                (vc_prev[(i + count - 1) % count] + 2.0 * vc_prev[i] + vc_prev[(i + 1) % count])
                    * 0.25;
        }

        let curb_width = 1.35f32;
        let gravel_width = 9.5f32;
        let mut samples = Vec::with_capacity(count);
        let mut min_elevation = f32::INFINITY;
        let mut max_elevation = f32::NEG_INFINITY;

        for i in 0..count {
            let prev = raw_pos[(i + count - 1) % count];
            let curr = raw_pos[i];
            let next = raw_pos[(i + 1) % count];
            let tangent = (next - prev).normalize_or_zero();
            // Left normal in (x, z) world: left of +X (1, 0) is -Z (0, -1).
            let normal = Vec2::new(tangent.y, -tangent.x);

            // Signed curvature: positive when turning left (tangent rotating toward normal).
            let t_prev = (curr - prev).normalize_or_zero();
            let t_next = (next - curr).normalize_or_zero();
            // Cross in (x, z) where left is (t.y, -t.x): dot(t_next - t_prev, normal) / ds
            let curvature = (t_next - t_prev).dot(normal) / ds.max(1e-4);

            let elev = raw_elev[i];
            min_elevation = min_elevation.min(elev);
            max_elevation = max_elevation.max(elev);

            samples.push(TrackSample {
                pos: curr,
                tangent,
                normal,
                s: i as f32 * ds,
                curvature,
                half_width,
                left_barrier_offset: half_width + 7.5,
                right_barrier_offset: half_width + 7.5,
                left_curb: false,
                right_curb: false,
                left_gravel: false,
                right_gravel: false,
                elevation: elev,
                grade: grades[i],
                vertical_curvature: vert_curv[i],
                bank: raw_bank[i],
            });
        }

        // Assign gravel traps from 5-sample smoothed curvature so Catmull-Rom jitter
        // never splits a corner's gravel trap into striped bands.
        for i in 0..count {
            let mut sum_k = 0.0f32;
            for d in -2isize..=2 {
                sum_k += samples[(i as isize + d).rem_euclid(count as isize) as usize].curvature;
            }
            let k_smooth = sum_k / 5.0;
            samples[i].left_gravel = k_smooth < -0.0155;
            samples[i].right_gravel = k_smooth > 0.0155;
        }

        // Extend gravel traps 2 samples past tight apexes.
        let base_samples = samples.clone();
        for i in 0..count {
            let p = base_samples[(i + count - 2) % count];
            let n = base_samples[(i + 2) % count];
            if p.left_gravel || n.left_gravel {
                samples[i].left_gravel = true;
            }
            if p.right_gravel || n.right_gravel {
                samples[i].right_gravel = true;
            }
        }

        // Bridge any tiny <= 3-sample gap between adjacent gravel runs on the same side.
        let ext_samples = samples.clone();
        for i in 0..count {
            let has_before = |side_left: bool| -> bool {
                (1..=3).any(|d| {
                    let s = &ext_samples[(i + count - d) % count];
                    if side_left {
                        s.left_gravel
                    } else {
                        s.right_gravel
                    }
                })
            };
            let has_after = |side_left: bool| -> bool {
                (1..=3).any(|d| {
                    let s = &ext_samples[(i + d) % count];
                    if side_left {
                        s.left_gravel
                    } else {
                        s.right_gravel
                    }
                })
            };
            if has_before(true) && has_after(true) {
                samples[i].left_gravel = true;
            }
            if has_before(false) && has_after(false) {
                samples[i].right_gravel = true;
            }
        }

        assign_fia_curbs(&mut samples);

        let left_offsets = compute_smooth_barrier_offsets(&samples, curb_width, gravel_width, 1.0);
        let right_offsets =
            compute_smooth_barrier_offsets(&samples, curb_width, gravel_width, -1.0);
        for i in 0..count {
            samples[i].left_barrier_offset = left_offsets[i];
            samples[i].right_barrier_offset = right_offsets[i];
        }

        let spatial_grid = TrackSpatialGrid::build(&samples, 24.0);
        let terrain_anchors: Vec<(Vec2, f32)> = samples
            .iter()
            .step_by(8)
            .map(|s| (s.pos, s.elevation))
            .collect();

        Self {
            id: id.to_string(),
            name: name.to_string(),
            samples,
            total_length: total,
            curb_width,
            gravel_width,
            checkpoints: [0.20, 0.45, 0.70, 0.90],
            spatial_grid,
            terrain_anchors,
            min_elevation,
            max_elevation,
        }
    }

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

fn catmull_rom_3d(
    p0: TrackControlPoint,
    p1: TrackControlPoint,
    p2: TrackControlPoint,
    p3: TrackControlPoint,
    t: f32,
) -> TrackControlPoint {
    // Centripetal Catmull-Rom (alpha = 0.5) in XZ prevents cusps and tight radius spikes;
    // elevation and bank use the exact same chord-length knot parameterization so 3D stays synced.
    let alpha = 0.5;
    let d01 = p0.pos.distance(p1.pos).max(1e-3).powf(alpha);
    let d12 = p1.pos.distance(p2.pos).max(1e-3).powf(alpha);
    let d23 = p2.pos.distance(p3.pos).max(1e-3).powf(alpha);

    let t0 = 0.0;
    let t1 = t0 + d01;
    let t2 = t1 + d12;
    let t3 = t2 + d23;
    let u = t1 + t * (t2 - t1);

    let interp = |v0: Vec2, v1: Vec2, v2: Vec2, v3: Vec2| -> Vec2 {
        let a1 = v0 * ((t1 - u) / (t1 - t0)) + v1 * ((u - t0) / (t1 - t0));
        let a2 = v1 * ((t2 - u) / (t2 - t1)) + v2 * ((u - t1) / (t2 - t1));
        let a3 = v2 * ((t3 - u) / (t3 - t2)) + v3 * ((u - t2) / (t3 - t2));
        let b1 = a1 * ((t2 - u) / (t2 - t0)) + a2 * ((u - t0) / (t2 - t0));
        let b2 = a2 * ((t3 - u) / (t3 - t1)) + a3 * ((u - t1) / (t3 - t1));
        b1 * ((t2 - u) / (t2 - t1)) + b2 * ((u - t1) / (t2 - t1))
    };

    let pos = interp(p0.pos, p1.pos, p2.pos, p3.pos);
    let eb = interp(
        Vec2::new(p0.elevation, p0.bank),
        Vec2::new(p1.elevation, p1.bank),
        Vec2::new(p2.elevation, p2.bank),
        Vec2::new(p3.elevation, p3.bank),
    );
    TrackControlPoint {
        pos,
        elevation: eb.x,
        bank: eb.y,
    }
}

/// Assigns corner-aware FIA racing-line curbs across a closed track loop:
/// - Inner apex curbs on all corners (including fast sweepers).
/// - Outer exit curbs from around the apex through track-out on all corners.
/// - Outer entry curbs only before heavier braking / tighter corners (`max_abs_k >= ENTRY_PEAK_K`).
#[expect(
    clippy::too_many_lines,
    reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
)]
fn assign_fia_curbs(samples: &mut [TrackSample]) {
    const CORNER_K: f32 = 0.0125;
    const ENTRY_PEAK_K: f32 = 0.036;

    struct CornerRun {
        dir: i8,
        start: usize,
        len: usize,
        max_abs_k: f32,
        apex_offset: usize,
    }

    let count = samples.len();
    if count < 4 {
        return;
    }

    // 5-sample circular moving average eliminates 1-sample Catmull-Rom curvature jitter.
    let smooth_k: Vec<f32> = (0..count)
        .map(|i| {
            let mut sum = 0.0f32;
            for d in -2isize..=2 {
                let idx = (i as isize + d).rem_euclid(count as isize) as usize;
                sum += samples[idx].curvature;
            }
            sum / 5.0
        })
        .collect();

    let dir_at = |i: usize| -> i8 {
        let k = smooth_k[i];
        if k > CORNER_K {
            1
        } else if k < -CORNER_K {
            -1
        } else {
            0
        }
    };

    // Find a starting index where the direction changes so a wrap-around corner isn't split.
    let mut start_offset = 0usize;
    let first_dir = dir_at(0);
    if first_dir != 0 {
        for i in 1..count {
            if dir_at(i) != first_dir {
                start_offset = i;
                break;
            }
        }
    }

    let mut runs = Vec::new();
    let mut pos = 0usize;
    while pos < count {
        let idx = (start_offset + pos) % count;
        let dir = dir_at(idx);
        if dir == 0 {
            pos += 1;
            continue;
        }
        let run_start = idx;
        let mut len = 0usize;
        let mut max_abs_k = 0.0f32;
        let mut apex_offset = 0usize;
        while pos < count {
            let cur_idx = (start_offset + pos) % count;
            if dir_at(cur_idx) != dir {
                break;
            }
            let ak = smooth_k[cur_idx].abs();
            if ak > max_abs_k {
                max_abs_k = ak;
                apex_offset = len;
            }
            len += 1;
            pos += 1;
        }
        if len >= 4 {
            runs.push(CornerRun {
                dir,
                start: run_start,
                len,
                max_abs_k,
                apex_offset,
            });
        }
    }

    let mark_range = |samples: &mut [TrackSample], is_left: bool, from: isize, to: isize| {
        for k in from..=to {
            let idx = k.rem_euclid(count as isize) as usize;
            if is_left {
                samples[idx].left_curb = true;
            } else {
                samples[idx].right_curb = true;
            }
        }
    };

    for run in runs {
        let inner_is_left = run.dir > 0;
        let outer_is_left = !inner_is_left;
        let start = run.start as isize;
        let end = start + run.len as isize - 1;
        let apex = start + run.apex_offset as isize;
        let is_tight = run.max_abs_k >= ENTRY_PEAK_K;

        // Inner apex curb: core corner + 2 samples lead-in/lead-out.
        mark_range(samples, inner_is_left, start - 2, end + 2);

        // Outer exit curb: from late-apex through track-out.
        let exit_start = apex.max(end - 3);
        let exit_ext = if is_tight { 8 } else { 6 };
        mark_range(samples, outer_is_left, exit_start, end + exit_ext);

        // Outer entry curb: only before heavier braking / tighter corners.
        if is_tight {
            mark_range(samples, outer_is_left, start - 7, start + 1);
        }
    }

    // Close tiny 1-2 sample bare notches between consecutive curb runs on the same side.
    for is_left in [true, false] {
        let orig: Vec<bool> = samples
            .iter()
            .map(|s| if is_left { s.left_curb } else { s.right_curb })
            .collect();
        for i in 0..count {
            if orig[i] {
                continue;
            }
            let prev1 = orig[(i + count - 1) % count];
            let prev2 = orig[(i + count - 2) % count];
            let next1 = orig[(i + 1) % count];
            let next2 = orig[(i + 2) % count];
            if (prev1 && (next1 || next2)) || (prev2 && next1) {
                if is_left {
                    samples[i].left_curb = true;
                } else {
                    samples[i].right_curb = true;
                }
            }
        }
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Computes smooth, FIA-inspired asymmetric barrier offsets for one side of the track
/// (`side = 1.0` for left, `-1.0` for right), widening smoothly on outside runoff zones
/// and hugging tighter on inside apexes so barriers never fold or self-intersect.
fn compute_smooth_barrier_offsets(
    samples: &[TrackSample],
    curb_width: f32,
    gravel_width: f32,
    side: f32,
) -> Vec<f32> {
    let count = samples.len();
    if count == 0 {
        return Vec::new();
    }

    let mut min_req = Vec::with_capacity(count);
    let mut max_allow = Vec::with_capacity(count);
    let mut target = Vec::with_capacity(count);

    for s in samples {
        let base_straight = s.half_width + 7.5;
        let max_outer = s.half_width + 13.5;
        let min_inner_base = s.half_width + 4.0;

        let signed_k = side * s.curvature;
        let (has_curb, has_gravel) = if side >= 0.0 {
            (s.left_curb, s.left_gravel)
        } else {
            (s.right_curb, s.right_gravel)
        };

        let edge = s.half_width + if has_curb { curb_width } else { 0.0 };
        let req = if has_gravel {
            edge + gravel_width + 1.2
        } else if has_curb {
            edge + 1.0
        } else {
            s.half_width + 2.2
        };
        let allow = if signed_k > 1e-4 {
            (0.78 / signed_k).max(req)
        } else {
            max_outer + 2.0
        };

        let val = if signed_k < 0.0 {
            let out_t = smoothstep(0.004, 0.024, -signed_k);
            base_straight + (max_outer - base_straight) * out_t
        } else {
            let in_t = smoothstep(0.008, 0.045, signed_k);
            base_straight + (min_inner_base - base_straight) * in_t
        };

        min_req.push(req);
        max_allow.push(allow);
        target.push(val.clamp(req, allow));
    }

    let mut dilated_max = Vec::with_capacity(count);
    for i in 0..count {
        let mut mval = max_allow[i];
        for d in -4isize..=4 {
            let idx = (i as isize + d).rem_euclid(count as isize) as usize;
            mval = mval.min(max_allow[idx]);
        }
        dilated_max.push(mval.max(min_req[i]));
    }

    let mut off = target;
    let mut next = vec![0.0f32; count];

    for _ in 0..120 {
        for i in 0..count {
            let prev = off[(i + count - 1) % count];
            let curr = off[i];
            let nxt = off[(i + 1) % count];
            let v = 0.25 * prev + 0.5 * curr + 0.25 * nxt;
            next[i] = v.clamp(min_req[i], dilated_max[i]);
        }
        std::mem::swap(&mut off, &mut next);
    }

    for _ in 0..8 {
        for i in 0..count {
            let prev = off[(i + count - 1) % count];
            let curr = off[i];
            let nxt = off[(i + 1) % count];
            let v = 0.25 * prev + 0.5 * curr + 0.25 * nxt;
            next[i] = v.clamp(min_req[i], max_allow[i]);
        }
        std::mem::swap(&mut off, &mut next);
    }

    off
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_is_non_self_intersecting_and_valid() {
        let track = Track::stuttgart_cup_ring();
        assert!(track.total_length > 950.0 && track.total_length < 1600.0);

        let n = track.samples.len();
        for i in 0..n {
            for j in (i + 1)..n {
                let wrap_dist = (j - i).min(n - (j - i));
                if wrap_dist > 22 {
                    let dist = track.samples[i].pos.distance(track.samples[j].pos);
                    assert!(
                        dist > 30.0,
                        "Track samples {i} and {j} are too close ({dist:.2} m)"
                    );
                }
            }
        }
    }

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

    fn segments_intersect(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
        let ccw = |p1: Vec2, p2: Vec2, p3: Vec2| -> bool {
            (p3.y - p1.y) * (p2.x - p1.x) > (p2.y - p1.y) * (p3.x - p1.x)
        };
        ccw(a, c, d) != ccw(b, c, d) && ccw(a, b, c) != ccw(a, b, d)
    }

    #[test]
    fn barriers_are_smooth_non_self_intersecting_and_clear_track() {
        let track = Track::stuttgart_cup_ring();
        let n = track.samples.len();

        let mut side_polylines: Vec<Vec<Vec2>> = Vec::new();
        for side in [1.0f32, -1.0f32] {
            let pts: Vec<Vec2> = track
                .samples
                .iter()
                .map(|s| s.pos + s.normal * (side * s.barrier_offset_for_side(side)))
                .collect();

            for i in 0..n {
                let s = &track.samples[i];
                let offset = s.barrier_offset_for_side(side);
                assert!(
                    offset >= s.half_width + 2.0,
                    "Side {side} barrier too close to asphalt at {i}: {offset:.2}"
                );
                let has_curb = if side >= 0.0 {
                    s.left_curb
                } else {
                    s.right_curb
                };
                let has_gravel = if side >= 0.0 {
                    s.left_gravel
                } else {
                    s.right_gravel
                };
                if has_gravel {
                    let gravel_outer = s.half_width
                        + if has_curb { track.curb_width } else { 0.0 }
                        + track.gravel_width;
                    assert!(
                        offset >= gravel_outer + 1.0,
                        "Side {side} barrier overlaps gravel at {i}: {offset:.2} < {gravel_outer:.2}"
                    );
                }

                let prev = pts[(i + n - 1) % n];
                let curr = pts[i];
                let next = pts[(i + 1) % n];
                let seg_next = next - curr;
                assert!(
                    seg_next.dot(s.tangent) > 0.0,
                    "Side {side} barrier reversed direction at sample {i}"
                );

                let u0 = (curr - prev).normalize_or_zero();
                let u1 = seg_next.normalize_or_zero();
                let turn_deg = u0.dot(u1).clamp(-1.0, 1.0).acos().to_degrees();
                assert!(
                    turn_deg < 20.0,
                    "Side {side} barrier has sharp kink {turn_deg:.1} deg at sample {i}"
                );

                for (j, other) in track.samples.iter().enumerate() {
                    let dist = curr.distance(other.pos);
                    assert!(
                        dist >= other.half_width + 1.5,
                        "Side {side} barrier {i} intrudes on centerline {j} ({dist:.2} m)"
                    );
                }
            }

            for i in 0..n {
                let a = pts[i];
                let b = pts[(i + 1) % n];
                for j in (i + 2)..n {
                    if i == 0 && j == n - 1 {
                        continue;
                    }
                    let c = pts[j];
                    let d = pts[(j + 1) % n];
                    assert!(
                        !segments_intersect(a, b, c, d),
                        "Side {side} barrier self-intersects between segments {i} and {j}"
                    );
                }
            }

            side_polylines.push(pts);
        }

        let mut min_lr = f32::MAX;
        for &lp in &side_polylines[0] {
            for &rp in &side_polylines[1] {
                min_lr = min_lr.min(lp.distance(rp));
            }
        }
        assert!(
            min_lr >= 18.0,
            "Left and right barriers pinched too close: {min_lr:.2} m"
        );
    }

    #[test]
    fn test_pad_barriers_remain_wide_and_smooth() {
        let track = Track::test_pad();
        for (i, s) in track.samples.iter().enumerate() {
            assert!(
                s.left_barrier_offset >= s.half_width + 7.0,
                "Test pad left barrier narrowed at {i}: {}",
                s.left_barrier_offset
            );
            assert!(
                s.right_barrier_offset >= s.half_width + 7.0,
                "Test pad right barrier narrowed at {i}: {}",
                s.right_barrier_offset
            );
        }
    }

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
    fn stuttgart_cup_ring_has_fia_racing_line_curbs_and_clean_straights() {
        let track = Track::stuttgart_cup_ring();
        let n = track.samples.len();

        // Start/finish straight (0..60 m) should remain curb-free on both sides.
        for s in &track.samples {
            if s.s < 60.0 {
                assert!(
                    !s.left_curb && !s.right_curb,
                    "Expected clean straight at s={:.1}m, got left={} right={}",
                    s.s,
                    s.left_curb,
                    s.right_curb
                );
            }
        }

        let mut inner_curb_samples = 0usize;
        let mut outer_curb_samples = 0usize;
        let mut any_curb_samples = 0usize;
        let mut bare_samples = 0usize;

        for s in &track.samples {
            if s.left_curb || s.right_curb {
                any_curb_samples += 1;
            } else {
                bare_samples += 1;
            }
            if (s.curvature > 0.0125 && s.left_curb) || (s.curvature < -0.0125 && s.right_curb) {
                inner_curb_samples += 1;
            }
            if (s.curvature > 0.0125 && s.right_curb) || (s.curvature < -0.0125 && s.left_curb) {
                outer_curb_samples += 1;
            }
        }

        assert!(
            inner_curb_samples > 40,
            "Expected inner apex curbs across corners, got {inner_curb_samples}"
        );
        assert!(
            outer_curb_samples > 30,
            "Expected outer entry/exit curbs across corners, got {outer_curb_samples}"
        );
        assert!(
            any_curb_samples * 5 >= n,
            "Expected at least 20% curb coverage, got {any_curb_samples}/{n}"
        );
        assert!(
            bare_samples * 4 >= n,
            "Expected at least 25% bare straights/non-curb sections, got {bare_samples}/{n}"
        );
    }

    #[test]
    fn test_pad_has_no_curbs() {
        let track = Track::test_pad();
        for (i, s) in track.samples.iter().enumerate() {
            assert!(
                !s.left_curb && !s.right_curb,
                "Expected no curbs on test_pad at sample {i}"
            );
        }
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
}
