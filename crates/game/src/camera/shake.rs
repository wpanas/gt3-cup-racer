//! Barrier-impact camera trauma shake and vignette flash state.

use bevy::prelude::*;

/// Impacts below this barrier normal speed (m/s) are ignored (matches the audio thud).
pub const MIN_IMPACT_SPEED: f32 = 1.0;

/// Trauma-based camera shake + directional kick + screen flash for barrier hits.
///
/// `trauma` decays linearly; visible shake scales with `trauma²` so small scrapes give a
/// subtle rumble while hard hits feel violent. A damped spring adds a one-off jolt of the
/// camera toward the wall, as if the camera overshoots when the car stops dead.
#[derive(Resource, Debug, Clone, Default)]
pub struct ImpactShake {
    pub trauma: f32,
    pub flash: f32,
    kick_pos: Vec2,
    kick_vel: Vec2,
    time: f32,
}

impl ImpactShake {
    const TRAUMA_DECAY_PER_SEC: f32 = 1.45;
    const FLASH_DECAY_SECS: f32 = 0.16;
    const KICK_STIFFNESS: f32 = 355.0; // ~3 Hz spring
    const KICK_DAMPING: f32 = 12.0;

    /// Normalized hit strength `0..=1` for a barrier normal impact speed.
    pub fn strength_for_speed(speed_mps: f32) -> f32 {
        ((speed_mps - MIN_IMPACT_SPEED) / 14.0).clamp(0.0, 1.0)
    }

    /// Registers a barrier impact. `wall_dir` points from the car toward the wall (XZ plane
    /// as sim `Vec2`).
    pub fn register_impact(&mut self, speed_mps: f32, wall_dir: Vec2) {
        if speed_mps <= MIN_IMPACT_SPEED {
            return;
        }
        let s = Self::strength_for_speed(speed_mps);
        self.trauma = self.trauma.max(0.22 + 0.78 * s.powf(0.6));
        self.flash = self.flash.max(s.powf(0.7));

        let dir = wall_dir.normalize_or_zero();
        let impulse = 8.0 + 48.0 * s;
        // Don't keep pumping the spring while scraping along the barrier.
        if self.kick_vel.dot(dir) < impulse * 0.5 {
            self.kick_vel += dir * impulse;
        }
    }

    /// Registers a subtle tactile jolt when knocking or shattering a trackside prop.
    pub fn register_prop_impact(&mut self, speed_mps: f32, dir: Vec2, broke: bool) {
        if speed_mps <= MIN_IMPACT_SPEED {
            return;
        }
        let s = ((speed_mps - MIN_IMPACT_SPEED) / 30.0).clamp(0.15, 1.0);
        let boost = if broke { 1.35 } else { 0.85 };
        let target_trauma = (0.08 + 0.12 * s * boost).clamp(0.08, 0.22);
        self.trauma = self.trauma.max(target_trauma);

        let n_dir = dir.normalize_or_zero();
        let impulse = (2.0 + 4.5 * s) * boost;
        if self.kick_vel.dot(n_dir) < impulse * 0.6 {
            self.kick_vel += n_dir * impulse;
        }
    }

    pub fn tick(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        self.time += dt;
        self.trauma = (self.trauma - Self::TRAUMA_DECAY_PER_SEC * dt).max(0.0);
        self.flash *= (-dt / Self::FLASH_DECAY_SECS).exp();
        if self.flash < 0.002 {
            self.flash = 0.0;
        }
        let accel = -self.kick_pos * Self::KICK_STIFFNESS - self.kick_vel * Self::KICK_DAMPING;
        self.kick_vel += accel * dt;
        self.kick_pos += self.kick_vel * dt;
        if self.kick_pos.length_squared() < 1e-6 && self.kick_vel.length_squared() < 1e-4 {
            self.kick_pos = Vec2::ZERO;
            self.kick_vel = Vec2::ZERO;
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Current shake intensity `0..=1` (`trauma²`).
    pub fn intensity(&self) -> f32 {
        self.trauma * self.trauma
    }

    pub fn is_active(&self) -> bool {
        self.trauma > 0.0 || self.kick_pos != Vec2::ZERO || self.kick_vel != Vec2::ZERO
    }

    /// Deterministic smooth pseudo-noise in `[-1, 1]` for a given channel.
    fn noise(&self, channel: f32) -> f32 {
        let t = self.time;
        0.6 * (t * 87.0 + channel * 12.9898).sin() + 0.4 * (t * 143.0 + channel * 78.233).sin()
    }

    /// Returns `(world translation offset, local rotation)` to layer on top of the camera
    /// pose. `distance_scale` scales translation to the camera's distance from its target.
    pub fn offsets(&self, distance_scale: f32) -> (Vec3, Quat) {
        let shake = self.intensity();
        let kick = Vec3::new(self.kick_pos.x, 0.0, self.kick_pos.y);
        let jitter = Vec3::new(self.noise(1.0), self.noise(2.0) * 0.5, self.noise(3.0)) * 1.6;
        let translation = (kick + jitter * shake) * distance_scale;

        let yaw = self.noise(4.0) * 1.2_f32.to_radians() * shake;
        let pitch = self.noise(5.0) * 1.2_f32.to_radians() * shake;
        let roll = self.noise(6.0) * 2.6_f32.to_radians() * shake;
        (
            translation,
            Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impact_shake_scales_with_speed_and_settles() {
        let mut soft = ImpactShake::default();
        soft.register_impact(0.8, Vec2::X);
        assert!(!soft.is_active(), "Sub-threshold touches should not shake");

        soft.register_impact(2.5, Vec2::X);
        let mut hard = ImpactShake::default();
        hard.register_impact(16.0, Vec2::X);
        assert!(hard.trauma > soft.trauma && hard.flash > soft.flash);
        assert!((hard.trauma - 1.0).abs() < 1e-5);

        // Kick jolts the camera toward the wall (+X) shortly after the hit.
        hard.tick(1.0 / 60.0);
        hard.tick(1.0 / 60.0);
        let (offset, _) = hard.offsets(1.0);
        assert!(
            offset.x > 0.5,
            "Expected camera jolt toward wall, got {offset:?}"
        );

        for _ in 0..120 {
            hard.tick(1.0 / 60.0);
        }
        assert_eq!(hard.trauma, 0.0);
        assert_eq!(hard.flash, 0.0);
        let (offset, rot) = hard.offsets(1.0);
        assert!(
            offset.length() < 0.05,
            "Shake should settle, got {offset:?}"
        );
        assert!(rot.angle_between(Quat::IDENTITY) < 1e-3);
    }

    #[test]
    fn scraping_does_not_pump_kick_spring() {
        let mut shake = ImpactShake::default();
        for _ in 0..30 {
            shake.register_impact(15.0, Vec2::Y);
        }
        let mut single = ImpactShake::default();
        single.register_impact(15.0, Vec2::Y);
        assert_eq!(shake.kick_vel, single.kick_vel);
    }
}
