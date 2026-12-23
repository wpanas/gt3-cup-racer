//! Data types for trackside props, impact events, and debris chunks.

use glam::{Quat, Vec2, Vec3};

pub(crate) const INITIAL_RNG_STATE: u64 = 0x5EED_CAFE_BABE_1337;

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

#[derive(Debug, Clone, PartialEq)]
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
    /// Restores this prop to its intact spawn transform, zeroing velocities and lean.
    pub(crate) fn reset_to_spawn(&mut self) {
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

#[derive(Debug, Clone, PartialEq)]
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
pub(crate) struct PropRng(u64);

impl PropRng {
    pub(crate) fn new() -> Self {
        Self(INITIAL_RNG_STATE)
    }

    pub(crate) fn reset(&mut self) {
        self.0 = INITIAL_RNG_STATE;
    }

    pub(crate) fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        ((x >> 40) as f32) / ((1u32 << 24) as f32)
    }

    pub(crate) fn next_range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.next_f32()
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PendingShatter {
    pub origin: Vec3,
    pub rot: Quat,
    pub car_vel: Vec2,
    pub impact_dir: Vec2,
    pub impact_speed: f32,
    pub kind: PropKind,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prop_rng_is_deterministic_and_stays_in_bounds() {
        let mut rng_a = PropRng::new();
        let mut rng_b = PropRng::new();

        for _ in 0..32 {
            let a = rng_a.next_range(-3.5, 4.5);
            let b = rng_b.next_range(-3.5, 4.5);
            assert!((a - b).abs() < f32::EPSILON);
            assert!((-3.5..4.5).contains(&a));
        }

        rng_a.reset();
        let mut fresh = PropRng::new();
        assert!((rng_a.next_f32() - fresh.next_f32()).abs() < f32::EPSILON);
    }

    #[test]
    fn reset_to_spawn_restores_center_height_and_clears_motion() {
        let mut board = TrackProp {
            id: 1,
            kind: PropKind::BrakeBoard,
            state: PropState::Broken,
            variant: 1,
            spawn_pos: Vec2::new(10.0, -20.0),
            spawn_y: 2.0,
            spawn_yaw: 0.5,
            pos: Vec3::new(99.0, 99.0, 99.0),
            vel: Vec3::new(5.0, 2.0, -3.0),
            rot: Quat::IDENTITY,
            ang_vel: Vec3::ONE,
            radius: 0.55,
            half_height: 0.44,
            mass: 3.5,
            sleeping: false,
            post_lean: 1.05,
            post_lean_dir: Vec2::X,
        };
        board.reset_to_spawn();
        assert_eq!(board.state, PropState::Intact);
        assert!((board.pos.y - 3.35).abs() < 1e-5);
        assert_eq!(board.vel, Vec3::ZERO);
        assert_eq!(board.ang_vel, Vec3::ZERO);
        assert!(board.sleeping);
        assert!((board.post_lean - 0.0).abs() < 1e-5);
        assert_eq!(board.post_lean_dir, Vec2::ZERO);

        let mut bollard = board;
        bollard.kind = PropKind::ApexBollard;
        bollard.half_height = 0.38;
        bollard.state = PropState::Knocked;
        bollard.reset_to_spawn();
        assert_eq!(bollard.state, PropState::Intact);
        assert!((bollard.pos.y - 2.38).abs() < 1e-5);
    }
}
