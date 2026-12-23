//! Deterministic trackside prop world state, collisions, and debris simulation.

mod collision;
mod debris;
mod physics;
mod spawn;
mod types;

#[cfg(test)]
mod tests;

use crate::car::CarState;
use crate::track::Track;

use collision::{
    CarCollisionFrame, MAX_TOTAL_SCRUB, resolve_car_chunk_collisions, resolve_car_prop_collisions,
    resolve_domino_collisions,
};
use debris::{expire_chunks, spawn_shatter};
use physics::{integrate_chunks, integrate_props};
use spawn::generate_track_props;
use types::PropRng;

pub use types::{DebrisChunk, DebrisKind, PropImpactEvent, PropKind, PropState, TrackProp};

#[derive(Debug, Clone)]
pub struct PropWorld {
    pub props: Vec<TrackProp>,
    pub chunks: Vec<DebrisChunk>,
    pub last_impacts: Vec<PropImpactEvent>,
    pub generation: u32,
    next_chunk_id: u32,
    rng: PropRng,
}

impl PropWorld {
    /// Generates all trackside braking boards and corner apex bollards/cones for `track`.
    pub fn for_track(track: &Track) -> Self {
        Self {
            props: generate_track_props(track),
            chunks: Vec::new(),
            last_impacts: Vec::new(),
            generation: 0,
            next_chunk_id: 1,
            rng: PropRng::new(),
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
        self.rng.reset();
        self.generation = self.generation.wrapping_add(1);
    }

    /// Advances all prop/debris physics and resolves car-prop, ground, barrier, and domino hits.
    pub fn step(&mut self, car: &mut CarState, track: &Track, dt: f32) {
        self.last_impacts.clear();

        let car_frame = CarCollisionFrame {
            pos: car.pos,
            vel: car.vel,
            fwd: car.forward(),
            left: car.left(),
            max_y: car.elevation + 1.35,
        };

        // 1. Car OBB vs intact/knocked TrackProps
        let hit_outcome = resolve_car_prop_collisions(
            car_frame,
            &mut self.props,
            &mut self.rng,
            &mut self.last_impacts,
        );

        // 2. Car OBB vs persistent BoardChunks
        let chunk_scrub = resolve_car_chunk_collisions(
            car_frame,
            &mut self.chunks,
            &mut self.rng,
            &mut self.last_impacts,
        );

        let total_scrub = hit_outcome.total_scrub + chunk_scrub;
        if total_scrub > 0.0 {
            let clamped_scrub = total_scrub.min(MAX_TOTAL_SCRUB);
            car.vel *= 1.0 - clamped_scrub;
        }

        for shatter in hit_outcome.pending_shatters {
            spawn_shatter(
                shatter,
                &mut self.chunks,
                &mut self.next_chunk_id,
                &mut self.rng,
            );
        }

        // 3. Integrate active Knocked props and DebrisChunks (gravity, ground bounce, barrier bounce)
        integrate_props(&mut self.props, track, dt);
        integrate_chunks(&mut self.chunks, track, dt);

        // 4. Prop-to-prop domino collisions
        resolve_domino_collisions(&mut self.props);

        // 5. Expire temporary FoamShards
        expire_chunks(&mut self.chunks);
    }
}
