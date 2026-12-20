use glam::{Quat, Vec2, Vec3};

use crate::car::{CAR_BOUNDING_RADIUS, CAR_HALF_LENGTH, CAR_HALF_WIDTH, CarState};
use crate::track::Track;

const GRAVITY: f32 = 15.0;
const AIR_DRAG: f32 = 0.65;
const GROUND_FRICTION: f32 = 5.5;
const ANGULAR_DAMPING_AIR: f32 = 0.85;
const ANGULAR_DAMPING_GROUND: f32 = 6.5;
const LIGHT_TAP_THRESHOLD_MPS: f32 = 11.0;
const CAR_MASS_KG: f32 = 1260.0;
const MAX_BOARD_CHUNKS: usize = 64;
const MAX_FOAM_SHARDS: usize = 64;
const INITIAL_RNG_STATE: u64 = 0x5EED_CAFE_BABE_1337;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropKind {
    BrakeBoard,
    ApexBollard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropState {
    Intact,
    Knocked,
    Broken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebrisKind {
    BoardChunk,
    FoamShard,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PropImpactEvent {
    pub pos: Vec2,
    pub dir: Vec2,
    pub speed: f32,
    pub kind: PropKind,
    pub broke: bool,
}

#[derive(Debug, Clone)]
pub struct TrackProp {
    pub id: u32,
    pub kind: PropKind,
    pub state: PropState,
    /// `0`/`1`/`2` for 50/100/150m boards; `0`/`1` for bollard/cone.
    pub variant: u8,
    pub spawn_pos: Vec2,
    pub spawn_y: f32,
    pub spawn_yaw: f32,
    pub pos: Vec3,
    pub vel: Vec3,
    pub rot: Quat,
    pub ang_vel: Vec3,
    pub radius: f32,
    pub half_height: f32,
    pub mass: f32,
    pub sleeping: bool,
    pub post_lean: f32,
    pub post_lean_dir: Vec2,
}

impl TrackProp {
    fn reset_to_spawn(&mut self) {
        self.state = PropState::Intact;
        let center_y = match self.kind {
            PropKind::BrakeBoard => self.spawn_y + 1.35,
            PropKind::ApexBollard => self.spawn_y + self.half_height,
        };
        self.pos = Vec3::new(self.spawn_pos.x, center_y, self.spawn_pos.y);
        self.vel = Vec3::ZERO;
        self.rot = Quat::from_rotation_y(self.spawn_yaw);
        self.ang_vel = Vec3::ZERO;
        self.sleeping = true;
        self.post_lean = 0.0;
        self.post_lean_dir = Vec2::ZERO;
    }
}

#[derive(Debug, Clone)]
pub struct DebrisChunk {
    pub id: u32,
    pub kind: DebrisKind,
    pub pos: Vec3,
    pub vel: Vec3,
    pub rot: Quat,
    pub ang_vel: Vec3,
    pub half_extents: Vec3,
    pub radius: f32,
    pub color_variant: u8,
    pub age: f32,
    pub max_age: Option<f32>,
    pub sleeping: bool,
}

#[derive(Debug, Clone)]
pub struct PropWorld {
    pub props: Vec<TrackProp>,
    pub chunks: Vec<DebrisChunk>,
    pub last_impacts: Vec<PropImpactEvent>,
    pub generation: u32,
    next_chunk_id: u32,
    rng_state: u64,
}

impl PropWorld {
    /// Generates all trackside braking boards and corner apex bollards/cones for `track`.
    #[expect(
        clippy::too_many_lines,
        reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
    )]
    pub fn for_track(track: &Track) -> Self {
        let mut props = Vec::new();
        let n = track.samples.len();
        if n < 20 {
            return Self {
                props,
                chunks: Vec::new(),
                last_impacts: Vec::new(),
                generation: 0,
                next_chunk_id: 1,
                rng_state: INITIAL_RNG_STATE,
            };
        }

        let mut next_id = 1u32;

        // 1. Braking-zone 50 / 100 / 150 marker boards approaching major corners.
        for i in 0..n {
            let prev_k = track.samples[(i + n - 1) % n].curvature.abs();
            let curr_k = track.samples[i].curvature.abs();
            if prev_k <= 0.0155 && curr_k > 0.0155 {
                let side = -track.samples[i].curvature.signum();
                for (variant, step_back) in [6usize, 11, 16].into_iter().enumerate() {
                    let s_idx = (i + n - step_back) % n;
                    let s = &track.samples[s_idx];
                    let lat = side * (s.half_width + 2.2);
                    let pos = s.pos + s.normal * lat;
                    let proj = track.project_point(pos);
                    if proj.lateral.abs() < proj.half_width + 1.4
                        || proj.lateral.abs() > proj.barrier_offset - 0.8
                    {
                        continue;
                    }
                    let yaw = (-s.tangent.y).atan2(s.tangent.x);
                    let spawn_y = s.surface_height_at_lateral(lat, track.curb_width) - 0.20;
                    let mut prop = TrackProp {
                        id: next_id,
                        kind: PropKind::BrakeBoard,
                        state: PropState::Intact,
                        variant: variant as u8,
                        spawn_pos: pos,
                        spawn_y,
                        spawn_yaw: yaw,
                        pos: Vec3::ZERO,
                        vel: Vec3::ZERO,
                        rot: Quat::IDENTITY,
                        ang_vel: Vec3::ZERO,
                        radius: 0.55,
                        half_height: 0.44,
                        mass: 3.5,
                        sleeping: true,
                        post_lean: 0.0,
                        post_lean_dir: Vec2::ZERO,
                    };
                    prop.reset_to_spawn();
                    props.push(prop);
                    next_id += 1;
                }
            }
        }

        // 2. Apex bollards / cones along inside curbs of sharp corners.
        for i in 0..n {
            let prev_k = track.samples[(i + n - 1) % n].curvature.abs();
            let curr = &track.samples[i];
            let curr_k = curr.curvature.abs();
            let next_k = track.samples[(i + 1) % n].curvature.abs();
            if curr_k > 0.014 && curr_k >= prev_k && curr_k >= next_k {
                let side = curr.curvature.signum();
                for (cluster_i, offset_idx) in [-2isize, 0, 2].into_iter().enumerate() {
                    let s_idx = ((i as isize + offset_idx).rem_euclid(n as isize)) as usize;
                    let s = &track.samples[s_idx];
                    let lat = side * (s.half_width + track.curb_width + 0.55);
                    let pos = s.pos + s.normal * lat;
                    let proj = track.project_point(pos);
                    if proj.lateral.abs() < proj.half_width + track.curb_width + 0.35
                        || proj.lateral.abs() > proj.barrier_offset - 0.8
                    {
                        continue;
                    }
                    if props
                        .iter()
                        .any(|p| p.spawn_pos.distance_squared(pos) < 2.5 * 2.5)
                    {
                        continue;
                    }
                    let yaw = (-s.tangent.y).atan2(s.tangent.x);
                    let spawn_y = s.surface_height_at_lateral(lat, track.curb_width);
                    let mut prop = TrackProp {
                        id: next_id,
                        kind: PropKind::ApexBollard,
                        state: PropState::Intact,
                        variant: (cluster_i % 2) as u8,
                        spawn_pos: pos,
                        spawn_y,
                        spawn_yaw: yaw,
                        pos: Vec3::ZERO,
                        vel: Vec3::ZERO,
                        rot: Quat::IDENTITY,
                        ang_vel: Vec3::ZERO,
                        radius: 0.26,
                        half_height: 0.38,
                        mass: 2.0,
                        sleeping: true,
                        post_lean: 0.0,
                        post_lean_dir: Vec2::ZERO,
                    };
                    prop.reset_to_spawn();
                    props.push(prop);
                    next_id += 1;
                }
            }
        }

        Self {
            props,
            chunks: Vec::new(),
            last_impacts: Vec::new(),
            generation: 0,
            next_chunk_id: 1,
            rng_state: INITIAL_RNG_STATE,
        }
    }

    /// Restores all props to their intact spawn positions and clears all debris chunks.
    pub fn reset(&mut self) {
        for prop in &mut self.props {
            prop.reset_to_spawn();
        }
        self.chunks.clear();
        self.last_impacts.clear();
        self.next_chunk_id = 1;
        self.rng_state = INITIAL_RNG_STATE;
        self.generation = self.generation.wrapping_add(1);
    }

    fn next_rand_f32(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        ((x >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn next_rand_range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.next_rand_f32()
    }

    /// Advances all prop/debris physics and resolves car-prop, ground, barrier, and domino hits.
    #[expect(
        clippy::too_many_lines,
        clippy::cognitive_complexity,
        reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
    )]
    pub fn step(&mut self, car: &mut CarState, track: &Track, dt: f32) {
        self.last_impacts.clear();

        let car_fwd = car.forward();
        let car_left = car.left();
        let car_max_y = car.elevation + 1.35;

        // 1. Car OBB vs intact/knocked TrackProps
        let mut pending_shatters = Vec::new();
        let mut total_scrub = 0.0f32;

        for idx in 0..self.props.len() {
            let prop = &self.props[idx];
            if prop.state == PropState::Broken {
                continue;
            }
            if prop.pos.y - prop.half_height > car_max_y {
                continue;
            }
            let prop_xz = Vec2::new(prop.pos.x, prop.pos.z);
            if prop_xz.distance_squared(car.pos)
                > (CAR_BOUNDING_RADIUS + prop.radius) * (CAR_BOUNDING_RADIUS + prop.radius)
            {
                continue;
            }

            let Some(push_out) =
                obb_circle_penetration(car.pos, car_fwd, car_left, prop_xz, prop.radius)
            else {
                continue;
            };

            let rel_vel = car.vel - Vec2::new(prop.vel.x, prop.vel.z);
            let impact_speed = rel_vel.length();
            if impact_speed < 0.8 && prop.state == PropState::Knocked {
                // Separate gently without re-triggering impact event
                self.props[idx].pos.x += push_out.x;
                self.props[idx].pos.z += push_out.y;
                continue;
            }

            let impact_dir = if car.vel.length_squared() > 0.25 {
                car.vel.normalize()
            } else {
                push_out.normalize_or_zero()
            };

            let is_fast = impact_speed >= LIGHT_TAP_THRESHOLD_MPS;
            let broke = is_fast && prop.kind == PropKind::BrakeBoard;

            let scrub = (prop.mass / CAR_MASS_KG * 1.8).clamp(0.002, 0.012);
            total_scrub += scrub;

            self.last_impacts.push(PropImpactEvent {
                pos: prop_xz,
                dir: impact_dir,
                speed: impact_speed.max(2.0),
                kind: prop.kind,
                broke,
            });

            if broke {
                let p = &mut self.props[idx];
                p.state = PropState::Broken;
                p.sleeping = true;
                p.post_lean = 1.05;
                p.post_lean_dir = impact_dir;
                pending_shatters.push((
                    p.pos + Vec3::new(push_out.x, 0.0, push_out.y),
                    p.rot,
                    car.vel,
                    impact_dir,
                    impact_speed,
                    PropKind::BrakeBoard,
                ));
            } else {
                let rx = self.next_rand_range(-0.35, 0.35);
                let rz = self.next_rand_range(-0.35, 0.35);
                let ry = if is_fast {
                    self.next_rand_range(3.0, 7.0)
                } else {
                    self.next_rand_range(1.2, 2.5)
                };
                let spin_scale = if is_fast { 12.0 } else { 5.5 };
                let spin = Vec3::new(
                    self.next_rand_range(-spin_scale, spin_scale),
                    self.next_rand_range(-spin_scale, spin_scale),
                    self.next_rand_range(-spin_scale, spin_scale),
                );
                let launch_mult = if is_fast { 1.12 } else { 0.96 };
                let push_vel = push_out.normalize_or_zero() * (2.5 + impact_speed * 0.18);

                let p = &mut self.props[idx];
                p.state = PropState::Knocked;
                p.sleeping = false;
                p.pos.x += push_out.x;
                p.pos.z += push_out.y;
                p.vel = Vec3::new(
                    car.vel.x * launch_mult + push_vel.x + rx * impact_speed * 0.12,
                    ry,
                    car.vel.y * launch_mult + push_vel.y + rz * impact_speed * 0.12,
                );
                p.ang_vel = spin;
                if p.kind == PropKind::BrakeBoard {
                    p.post_lean = 0.55;
                    p.post_lean_dir = impact_dir;
                } else if is_fast {
                    pending_shatters.push((
                        p.pos,
                        p.rot,
                        car.vel,
                        impact_dir,
                        impact_speed,
                        PropKind::ApexBollard,
                    ));
                }
            }
        }

        // 2. Car OBB vs persistent BoardChunks
        for idx in 0..self.chunks.len() {
            let chunk = &self.chunks[idx];
            if chunk.kind != DebrisKind::BoardChunk {
                continue;
            }
            if chunk.pos.y - chunk.half_extents.y > car_max_y {
                continue;
            }
            let c_xz = Vec2::new(chunk.pos.x, chunk.pos.z);
            if c_xz.distance_squared(car.pos)
                > (CAR_BOUNDING_RADIUS + chunk.radius) * (CAR_BOUNDING_RADIUS + chunk.radius)
            {
                continue;
            }
            let Some(push_out) =
                obb_circle_penetration(car.pos, car_fwd, car_left, c_xz, chunk.radius)
            else {
                continue;
            };
            let rel_vel = car.vel - Vec2::new(chunk.vel.x, chunk.vel.z);
            let impact_speed = rel_vel.length();
            if impact_speed < 1.2 {
                self.chunks[idx].pos.x += push_out.x;
                self.chunks[idx].pos.z += push_out.y;
                continue;
            }
            total_scrub += 0.002;
            let dir = if car.vel.length_squared() > 0.25 {
                car.vel.normalize()
            } else {
                push_out.normalize_or_zero()
            };
            self.last_impacts.push(PropImpactEvent {
                pos: c_xz,
                dir,
                speed: impact_speed,
                kind: PropKind::BrakeBoard,
                broke: false,
            });
            let ry = self.next_rand_range(1.8, 5.2);
            let spin = Vec3::new(
                self.next_rand_range(-10.0, 10.0),
                self.next_rand_range(-10.0, 10.0),
                self.next_rand_range(-10.0, 10.0),
            );
            let c = &mut self.chunks[idx];
            c.sleeping = false;
            c.pos.x += push_out.x;
            c.pos.z += push_out.y;
            c.vel = Vec3::new(
                car.vel.x * 1.05 + push_out.x * 6.0,
                ry,
                car.vel.y * 1.05 + push_out.y * 6.0,
            );
            c.ang_vel = spin;
        }

        if total_scrub > 0.0 {
            let clamped_scrub = total_scrub.min(0.035);
            car.vel *= 1.0 - clamped_scrub;
        }

        for (origin, rot, car_vel, impact_dir, impact_speed, kind) in pending_shatters {
            match kind {
                PropKind::BrakeBoard => {
                    self.spawn_board_shatter(origin, rot, car_vel, impact_dir, impact_speed);
                }
                PropKind::ApexBollard => {
                    self.spawn_bollard_shards(origin, car_vel, impact_speed);
                }
            }
        }

        // 3. Integrate active Knocked props and DebrisChunks (gravity, ground bounce, barrier bounce)
        for prop in &mut self.props {
            if prop.state != PropState::Knocked || prop.sleeping {
                continue;
            }
            let restitution = match prop.kind {
                PropKind::BrakeBoard => 0.34,
                PropKind::ApexBollard => 0.44,
            };
            let settled = step_rigid_body(
                &mut prop.pos,
                &mut prop.vel,
                &mut prop.rot,
                &mut prop.ang_vel,
                prop.radius,
                prop.half_height,
                restitution,
                track,
                dt,
            );
            if settled {
                prop.sleeping = true;
            }
        }

        for chunk in &mut self.chunks {
            chunk.age += dt;
            if chunk.sleeping {
                continue;
            }
            let restitution = match chunk.kind {
                DebrisKind::BoardChunk => 0.34,
                DebrisKind::FoamShard => 0.38,
            };
            let settled = step_rigid_body(
                &mut chunk.pos,
                &mut chunk.vel,
                &mut chunk.rot,
                &mut chunk.ang_vel,
                chunk.radius,
                chunk.half_extents.y,
                restitution,
                track,
                dt,
            );
            if settled {
                chunk.sleeping = true;
            }
        }

        // 4. Prop-to-prop domino collisions
        self.resolve_domino_collisions();

        // 5. Expire temporary FoamShards
        self.chunks
            .retain(|c| c.max_age.is_none_or(|max| c.age < max));
    }

    fn spawn_board_shatter(
        &mut self,
        origin: Vec3,
        rot: Quat,
        car_vel: Vec2,
        impact_dir: Vec2,
        impact_speed: f32,
    ) {
        let local_offsets = [-0.55f32, 0.0, 0.55];
        for (i, offset_z) in local_offsets.into_iter().enumerate() {
            let world_off = rot * Vec3::new(0.0, self.next_rand_range(-0.15, 0.15), offset_z);
            let spread_x = self.next_rand_range(-3.2, 3.2);
            let spread_z = self.next_rand_range(-3.2, 3.2);
            let vy = self.next_rand_range(2.5, 6.5);
            let vel = Vec3::new(
                car_vel.x * 0.92 + impact_dir.x * 2.5 + spread_x,
                vy,
                car_vel.y * 0.92 + impact_dir.y * 2.5 + spread_z,
            );
            let ang_vel = Vec3::new(
                self.next_rand_range(-14.0, 14.0),
                self.next_rand_range(-14.0, 14.0),
                self.next_rand_range(-14.0, 14.0),
            );
            self.push_chunk(DebrisChunk {
                id: self.next_chunk_id,
                kind: DebrisKind::BoardChunk,
                pos: origin + world_off,
                vel,
                rot,
                ang_vel,
                half_extents: Vec3::new(0.16, 0.34, 0.28),
                radius: 0.32,
                color_variant: (i % 2) as u8,
                age: 0.0,
                max_age: None,
                sleeping: false,
            });
        }

        let shard_count = 5 + usize::from(impact_speed > 24.0);
        for i in 0..shard_count {
            let vel = Vec3::new(
                car_vel.x * 0.75 + self.next_rand_range(-6.0, 6.0),
                self.next_rand_range(3.0, 8.5),
                car_vel.y * 0.75 + self.next_rand_range(-6.0, 6.0),
            );
            let ang_vel = Vec3::new(
                self.next_rand_range(-20.0, 20.0),
                self.next_rand_range(-20.0, 20.0),
                self.next_rand_range(-20.0, 20.0),
            );
            let pos = origin
                + Vec3::new(
                    self.next_rand_range(-0.35, 0.35),
                    self.next_rand_range(-0.2, 0.25),
                    self.next_rand_range(-0.35, 0.35),
                );
            let max_age = self.next_rand_range(2.5, 3.8);
            self.push_chunk(DebrisChunk {
                id: self.next_chunk_id,
                kind: DebrisKind::FoamShard,
                pos,
                vel,
                rot: Quat::IDENTITY,
                ang_vel,
                half_extents: Vec3::new(0.08, 0.05, 0.08),
                radius: 0.09,
                color_variant: (i % 2) as u8,
                age: 0.0,
                max_age: Some(max_age),
                sleeping: false,
            });
        }
    }

    fn spawn_bollard_shards(&mut self, origin: Vec3, car_vel: Vec2, impact_speed: f32) {
        let count = if impact_speed > 22.0 { 3 } else { 2 };
        for _ in 0..count {
            let vel = Vec3::new(
                car_vel.x * 0.7 + self.next_rand_range(-4.5, 4.5),
                self.next_rand_range(2.5, 6.8),
                car_vel.y * 0.7 + self.next_rand_range(-4.5, 4.5),
            );
            let ang_vel = Vec3::new(
                self.next_rand_range(-18.0, 18.0),
                self.next_rand_range(-18.0, 18.0),
                self.next_rand_range(-18.0, 18.0),
            );
            let max_age = self.next_rand_range(2.2, 3.4);
            self.push_chunk(DebrisChunk {
                id: self.next_chunk_id,
                kind: DebrisKind::FoamShard,
                pos: origin + Vec3::new(0.0, 0.15, 0.0),
                vel,
                rot: Quat::IDENTITY,
                ang_vel,
                half_extents: Vec3::new(0.07, 0.05, 0.07),
                radius: 0.08,
                color_variant: 2,
                age: 0.0,
                max_age: Some(max_age),
                sleeping: false,
            });
        }
    }

    fn push_chunk(&mut self, mut chunk: DebrisChunk) {
        chunk.id = self.next_chunk_id;
        self.next_chunk_id += 1;

        let kind = chunk.kind;
        let cap = match kind {
            DebrisKind::BoardChunk => MAX_BOARD_CHUNKS,
            DebrisKind::FoamShard => MAX_FOAM_SHARDS,
        };
        let count = self.chunks.iter().filter(|c| c.kind == kind).count();
        if count >= cap
            && let Some(oldest_idx) = self.chunks.iter().position(|c| c.kind == kind)
        {
            self.chunks.remove(oldest_idx);
        }
        self.chunks.push(chunk);
    }

    fn resolve_domino_collisions(&mut self) {
        let prop_count = self.props.len();
        for i in 0..prop_count {
            if self.props[i].state != PropState::Knocked || self.props[i].sleeping {
                continue;
            }
            for j in 0..prop_count {
                if i == j || self.props[j].state == PropState::Broken {
                    continue;
                }
                let (a_pos, a_vel, a_r, a_hh, a_m) = {
                    let a = &self.props[i];
                    (a.pos, a.vel, a.radius, a.half_height, a.mass)
                };
                let (b_pos, b_vel, b_r, b_hh, b_m, b_state) = {
                    let b = &self.props[j];
                    (b.pos, b.vel, b.radius, b.half_height, b.mass, b.state)
                };
                if (a_pos.y - b_pos.y).abs() > a_hh + b_hh {
                    continue;
                }
                let delta_xz = Vec2::new(b_pos.x - a_pos.x, b_pos.z - a_pos.z);
                let min_dist = a_r + b_r;
                let dist_sq = delta_xz.length_squared();
                if dist_sq >= min_dist * min_dist || dist_sq < 1e-8 {
                    continue;
                }
                let dist = dist_sq.sqrt();
                let n_xz = delta_xz / dist;
                let overlap = min_dist - dist;
                let rel_v_xz = Vec2::new(a_vel.x - b_vel.x, a_vel.z - b_vel.z);
                let approach = rel_v_xz.dot(n_xz);
                if approach <= 0.4 {
                    continue;
                }

                let inv_m_sum = 1.0 / a_m + 1.0 / b_m;
                let impulse = (1.35 * approach) / inv_m_sum;
                let dv_a = -(impulse / a_m) * n_xz;
                let dv_b = (impulse / b_m) * n_xz;

                self.props[i].pos.x -= n_xz.x * overlap * 0.5;
                self.props[i].pos.z -= n_xz.y * overlap * 0.5;
                self.props[i].vel.x += dv_a.x;
                self.props[i].vel.z += dv_a.y;

                let b = &mut self.props[j];
                b.pos.x += n_xz.x * overlap * 0.5;
                b.pos.z += n_xz.y * overlap * 0.5;
                b.vel.x += dv_b.x;
                b.vel.z += dv_b.y;
                b.vel.y = b.vel.y.max(1.2 + approach * 0.15);
                b.ang_vel += Vec3::new(-n_xz.y * 6.0, 4.0, n_xz.x * 6.0);
                b.sleeping = false;
                if b_state == PropState::Intact {
                    b.state = PropState::Knocked;
                    if b.kind == PropKind::BrakeBoard {
                        b.post_lean = 0.55;
                        b.post_lean_dir = n_xz;
                    }
                }
            }
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "tech-debt: pre-existing helper with many parameters; group into config struct"
)]
fn step_rigid_body(
    pos: &mut Vec3,
    vel: &mut Vec3,
    rot: &mut Quat,
    ang_vel: &mut Vec3,
    radius: f32,
    half_height: f32,
    restitution: f32,
    track: &Track,
    dt: f32,
) -> bool {
    vel.y -= GRAVITY * dt;
    let drag = (-AIR_DRAG * dt).exp();
    vel.x *= drag;
    vel.z *= drag;

    *pos += *vel * dt;
    let ang_mag = ang_vel.length();
    if ang_mag > 1e-4 {
        *rot = (Quat::from_scaled_axis(*ang_vel * dt) * *rot).normalize();
    }

    let proj = track.project_point(Vec2::new(pos.x, pos.z));
    let ground_y = proj.elevation;
    let min_y = ground_y + half_height.min(radius);

    let on_ground = pos.y <= min_y + 0.02;
    if pos.y < min_y {
        pos.y = min_y;
        if vel.y < -1.2 {
            vel.y = -vel.y * restitution;
            *ang_vel += Vec3::new(-vel.z * 0.6, 0.0, vel.x * 0.6);
        } else {
            vel.y = 0.0;
        }
    }

    if on_ground {
        let gf = (-GROUND_FRICTION * dt).exp();
        vel.x *= gf;
        vel.z *= gf;
        *ang_vel *= (-ANGULAR_DAMPING_GROUND * dt).exp();
    } else {
        *ang_vel *= (-ANGULAR_DAMPING_AIR * dt).exp();
    }

    // Outer barrier ricochet
    let lat_abs = proj.lateral.abs();
    if lat_abs + radius > proj.barrier_offset {
        let sign = if proj.lateral >= 0.0 { 1.0 } else { -1.0 };
        let clamped_lat = sign * (proj.barrier_offset - radius).max(0.0);
        let sample = track.sample_at_s(proj.s);
        let corrected_xz = sample.pos + sample.normal * clamped_lat;
        pos.x = corrected_xz.x;
        pos.z = corrected_xz.y;

        let outward = proj.normal * sign;
        let v_xz = Vec2::new(vel.x, vel.z);
        let v_out = v_xz.dot(outward);
        if v_out > 0.0 {
            let new_v = v_xz - outward * ((1.0 + 0.45) * v_out);
            vel.x = new_v.x;
            vel.z = new_v.y;
            ang_vel.y += v_out * 1.4;
        }
    }

    on_ground
        && vel.y.abs() < 0.15
        && (vel.x * vel.x + vel.z * vel.z) < 0.04
        && ang_vel.length_squared() < 0.09
}

fn obb_circle_penetration(
    car_pos: Vec2,
    car_fwd: Vec2,
    car_left: Vec2,
    circle_pos: Vec2,
    radius: f32,
) -> Option<Vec2> {
    let rel = circle_pos - car_pos;
    let local_x = rel.dot(car_fwd);
    let local_y = rel.dot(car_left);

    let clamped_x = local_x.clamp(-CAR_HALF_LENGTH, CAR_HALF_LENGTH);
    let clamped_y = local_y.clamp(-CAR_HALF_WIDTH, CAR_HALF_WIDTH);

    let dx = local_x - clamped_x;
    let dy = local_y - clamped_y;
    let dist_sq = dx * dx + dy * dy;

    if dist_sq >= radius * radius {
        return None;
    }

    let push_local = if dist_sq > 1e-6 {
        let dist = dist_sq.sqrt();
        Vec2::new(dx / dist, dy / dist) * (radius - dist)
    } else {
        let pen_x = CAR_HALF_LENGTH - local_x.abs();
        let pen_y = CAR_HALF_WIDTH - local_y.abs();
        if pen_x < pen_y {
            Vec2::new(local_x.signum() * (pen_x + radius), 0.0)
        } else {
            Vec2::new(0.0, local_y.signum() * (pen_y + radius))
        }
    };

    Some(car_fwd * push_local.x + car_left * push_local.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::Track;

    #[test]
    fn props_spawn_safely_off_asphalt_and_inside_barriers() {
        let track = Track::stuttgart_cup_ring();
        let world = PropWorld::for_track(&track);

        let board_count = world
            .props
            .iter()
            .filter(|p| p.kind == PropKind::BrakeBoard)
            .count();
        let bollard_count = world
            .props
            .iter()
            .filter(|p| p.kind == PropKind::ApexBollard)
            .count();

        assert!(
            board_count >= 9,
            "Expected braking boards, got {board_count}"
        );
        assert!(
            bollard_count >= 6,
            "Expected apex bollards, got {bollard_count}"
        );

        for prop in &world.props {
            let proj = track.project_point(prop.spawn_pos);
            assert!(
                proj.lateral.abs() > proj.half_width + 0.3,
                "Prop {} sits on asphalt at lateral {:.2}",
                prop.id,
                proj.lateral
            );
            assert!(
                proj.lateral.abs() < proj.barrier_offset - 0.5,
                "Prop {} sits outside barrier at lateral {:.2} vs {:.2}",
                prop.id,
                proj.lateral,
                proj.barrier_offset
            );
        }
    }

    #[test]
    fn light_tap_knocks_intact_without_shattering() {
        let track = Track::stuttgart_cup_ring();
        let mut world = PropWorld::for_track(&track);
        let board_idx = world
            .props
            .iter()
            .position(|p| p.kind == PropKind::BrakeBoard)
            .unwrap();
        let target_pos = world.props[board_idx].spawn_pos;
        let target_y = world.props[board_idx].spawn_y;

        let mut car = CarState::at_track_s(&track, 0.0, 5.0);
        car.pos = target_pos;
        car.elevation = target_y;
        car.vel = Vec2::new(5.0, 0.0);

        world.step(&mut car, &track, 1.0 / 120.0);

        assert_eq!(world.props[board_idx].state, PropState::Knocked);
        assert!(world.chunks.is_empty());
        assert_eq!(world.last_impacts.len(), 1);
        assert!(!world.last_impacts[0].broke);
    }

    #[test]
    fn fast_hit_shatters_board_into_persistent_chunks_and_fading_shards() {
        let track = Track::stuttgart_cup_ring();
        let mut world = PropWorld::for_track(&track);
        let board_idx = world
            .props
            .iter()
            .position(|p| p.kind == PropKind::BrakeBoard)
            .unwrap();
        let target_pos = world.props[board_idx].spawn_pos;
        let target_y = world.props[board_idx].spawn_y;

        let mut car = CarState::at_track_s(&track, 0.0, 30.0);
        car.pos = target_pos;
        car.elevation = target_y;
        car.vel = Vec2::new(30.0, 0.0);

        let speed_before = car.vel.length();
        world.step(&mut car, &track, 1.0 / 120.0);
        let speed_after = car.vel.length();

        assert_eq!(world.props[board_idx].state, PropState::Broken);
        assert!(
            speed_after < speed_before,
            "Car should feel subtle speed scrub"
        );
        assert!(
            speed_after > speed_before * 0.96,
            "Speed scrub should remain subtle"
        );
        assert_eq!(world.last_impacts.len(), 1);
        assert!(world.last_impacts[0].broke);

        let board_chunks = world
            .chunks
            .iter()
            .filter(|c| c.kind == DebrisKind::BoardChunk)
            .count();
        let shards = world
            .chunks
            .iter()
            .filter(|c| c.kind == DebrisKind::FoamShard)
            .count();
        assert_eq!(board_chunks, 3);
        assert!(shards >= 5);

        // Advance 5 seconds with car far away: shards expire, board chunks persist.
        car.pos = Vec2::new(9999.0, 9999.0);
        for _ in 0..600 {
            world.step(&mut car, &track, 1.0 / 120.0);
        }
        assert_eq!(
            world
                .chunks
                .iter()
                .filter(|c| c.kind == DebrisKind::BoardChunk)
                .count(),
            3
        );
        assert_eq!(
            world
                .chunks
                .iter()
                .filter(|c| c.kind == DebrisKind::FoamShard)
                .count(),
            0
        );

        // Reset restores everything cleanly.
        world.reset();
        assert_eq!(world.props[board_idx].state, PropState::Intact);
        assert!(world.chunks.is_empty());
        assert_eq!(world.generation, 1);
    }

    #[test]
    fn barrier_bounce_and_domino_collision_work() {
        let track = Track::stuttgart_cup_ring();
        let mut world = PropWorld::for_track(&track);
        let s = track.sample_at_s(100.0);

        // Knock prop[0] toward prop[1] and into the outer barrier.
        let p0_pos = s.pos + s.normal * (s.left_barrier_offset - 1.0);
        let p1_pos = p0_pos + s.tangent * 0.45;
        world.props[0].state = PropState::Knocked;
        world.props[0].sleeping = false;
        world.props[0].pos = Vec3::new(p0_pos.x, s.elevation + 0.5, p0_pos.y);
        let launch_xz = s.tangent * 12.0 + s.normal * 10.0;
        world.props[0].vel = Vec3::new(launch_xz.x, 1.0, launch_xz.y);

        world.props[1].state = PropState::Intact;
        world.props[1].pos = Vec3::new(p1_pos.x, s.elevation + 0.5, p1_pos.y);

        let mut car = CarState::at_track_s(&track, 0.0, 0.0);
        for _ in 0..30 {
            world.step(&mut car, &track, 1.0 / 120.0);
        }

        let proj0 = track.project_point(Vec2::new(world.props[0].pos.x, world.props[0].pos.z));
        assert!(
            proj0.lateral.abs() <= proj0.barrier_offset + 0.05,
            "Prop should ricochet off outer barrier"
        );
        assert_eq!(
            world.props[1].state,
            PropState::Knocked,
            "Domino hit should knock neighboring intact prop"
        );
    }
}
