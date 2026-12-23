//! Shattered prop debris chunk spawning, lifetime tracking, and cap eviction.

use glam::{Quat, Vec3};

use super::types::{DebrisChunk, DebrisKind, PendingShatter, PropKind, PropRng};

const MAX_BOARD_CHUNKS: usize = 64;
const MAX_FOAM_SHARDS: usize = 64;

/// Spawns debris chunks/shards for a queued prop shatter event.
pub(crate) fn spawn_shatter(
    shatter: PendingShatter,
    chunks: &mut Vec<DebrisChunk>,
    next_chunk_id: &mut u32,
    rng: &mut PropRng,
) {
    match shatter.kind {
        PropKind::BrakeBoard => {
            spawn_board_shatter(shatter, chunks, next_chunk_id, rng);
        }
        PropKind::ApexBollard => {
            spawn_bollard_shards(shatter, chunks, next_chunk_id, rng);
        }
    }
}

/// Appends a debris chunk, evicting the oldest chunk of the same kind if at capacity.
pub(crate) fn push_chunk(
    chunks: &mut Vec<DebrisChunk>,
    next_chunk_id: &mut u32,
    mut chunk: DebrisChunk,
) {
    chunk.id = *next_chunk_id;
    *next_chunk_id += 1;

    let kind = chunk.kind;
    let cap = match kind {
        DebrisKind::BoardChunk => MAX_BOARD_CHUNKS,
        DebrisKind::FoamShard => MAX_FOAM_SHARDS,
    };
    let count = chunks.iter().filter(|c| c.kind == kind).count();
    if count >= cap
        && let Some(oldest_idx) = chunks.iter().position(|c| c.kind == kind)
    {
        chunks.remove(oldest_idx);
    }
    chunks.push(chunk);
}

/// Removes temporary debris chunks whose `max_age` has elapsed.
pub(crate) fn expire_chunks(chunks: &mut Vec<DebrisChunk>) {
    chunks.retain(|c| c.max_age.is_none_or(|max| c.age < max));
}

fn spawn_board_shatter(
    shatter: PendingShatter,
    chunks: &mut Vec<DebrisChunk>,
    next_chunk_id: &mut u32,
    rng: &mut PropRng,
) {
    let local_offsets = [-0.55f32, 0.0, 0.55];
    for (i, offset_z) in local_offsets.into_iter().enumerate() {
        let world_off = shatter.rot * Vec3::new(0.0, rng.next_range(-0.15, 0.15), offset_z);
        let spread_x = rng.next_range(-3.2, 3.2);
        let spread_z = rng.next_range(-3.2, 3.2);
        let vy = rng.next_range(2.5, 6.5);
        let vel = Vec3::new(
            shatter.car_vel.x * 0.92 + shatter.impact_dir.x * 2.5 + spread_x,
            vy,
            shatter.car_vel.y * 0.92 + shatter.impact_dir.y * 2.5 + spread_z,
        );
        let ang_vel = Vec3::new(
            rng.next_range(-14.0, 14.0),
            rng.next_range(-14.0, 14.0),
            rng.next_range(-14.0, 14.0),
        );
        push_chunk(
            chunks,
            next_chunk_id,
            DebrisChunk {
                id: *next_chunk_id,
                kind: DebrisKind::BoardChunk,
                pos: shatter.origin + world_off,
                vel,
                rot: shatter.rot,
                ang_vel,
                half_extents: Vec3::new(0.16, 0.34, 0.28),
                radius: 0.32,
                color_variant: (i % 2) as u8,
                age: 0.0,
                max_age: None,
                sleeping: false,
            },
        );
    }

    let shard_count = 5 + usize::from(shatter.impact_speed > 24.0);
    for i in 0..shard_count {
        let vel = Vec3::new(
            shatter.car_vel.x * 0.75 + rng.next_range(-6.0, 6.0),
            rng.next_range(3.0, 8.5),
            shatter.car_vel.y * 0.75 + rng.next_range(-6.0, 6.0),
        );
        let ang_vel = Vec3::new(
            rng.next_range(-20.0, 20.0),
            rng.next_range(-20.0, 20.0),
            rng.next_range(-20.0, 20.0),
        );
        let pos = shatter.origin
            + Vec3::new(
                rng.next_range(-0.35, 0.35),
                rng.next_range(-0.2, 0.25),
                rng.next_range(-0.35, 0.35),
            );
        let max_age = rng.next_range(2.5, 3.8);
        push_chunk(
            chunks,
            next_chunk_id,
            DebrisChunk {
                id: *next_chunk_id,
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
            },
        );
    }
}

fn spawn_bollard_shards(
    shatter: PendingShatter,
    chunks: &mut Vec<DebrisChunk>,
    next_chunk_id: &mut u32,
    rng: &mut PropRng,
) {
    let count = if shatter.impact_speed > 22.0 { 3 } else { 2 };
    for _ in 0..count {
        let vel = Vec3::new(
            shatter.car_vel.x * 0.7 + rng.next_range(-4.5, 4.5),
            rng.next_range(2.5, 6.8),
            shatter.car_vel.y * 0.7 + rng.next_range(-4.5, 4.5),
        );
        let ang_vel = Vec3::new(
            rng.next_range(-18.0, 18.0),
            rng.next_range(-18.0, 18.0),
            rng.next_range(-18.0, 18.0),
        );
        let max_age = rng.next_range(2.2, 3.4);
        push_chunk(
            chunks,
            next_chunk_id,
            DebrisChunk {
                id: *next_chunk_id,
                kind: DebrisKind::FoamShard,
                pos: shatter.origin + Vec3::new(0.0, 0.15, 0.0),
                vel,
                rot: Quat::IDENTITY,
                ang_vel,
                half_extents: Vec3::new(0.07, 0.05, 0.07),
                radius: 0.08,
                color_variant: 2,
                age: 0.0,
                max_age: Some(max_age),
                sleeping: false,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec2;

    use super::*;

    fn dummy_chunk(kind: DebrisKind, age: f32, max_age: Option<f32>) -> DebrisChunk {
        DebrisChunk {
            id: 0,
            kind,
            pos: Vec3::ZERO,
            vel: Vec3::ZERO,
            rot: Quat::IDENTITY,
            ang_vel: Vec3::ZERO,
            half_extents: Vec3::splat(0.1),
            radius: 0.1,
            color_variant: 0,
            age,
            max_age,
            sleeping: false,
        }
    }

    #[test]
    fn push_chunk_evicts_oldest_of_same_kind_at_cap() {
        let mut chunks = Vec::new();
        let mut next_id = 1;

        push_chunk(
            &mut chunks,
            &mut next_id,
            dummy_chunk(DebrisKind::FoamShard, 0.0, Some(3.0)),
        );
        for _ in 0..MAX_BOARD_CHUNKS {
            push_chunk(
                &mut chunks,
                &mut next_id,
                dummy_chunk(DebrisKind::BoardChunk, 0.0, None),
            );
        }
        // Adding one more BoardChunk should evict the oldest BoardChunk (id 2), keeping FoamShard (id 1).
        push_chunk(
            &mut chunks,
            &mut next_id,
            dummy_chunk(DebrisKind::BoardChunk, 0.0, None),
        );

        assert_eq!(
            chunks
                .iter()
                .filter(|c| c.kind == DebrisKind::BoardChunk)
                .count(),
            MAX_BOARD_CHUNKS
        );
        assert_eq!(
            chunks
                .iter()
                .filter(|c| c.kind == DebrisKind::FoamShard)
                .count(),
            1
        );
        assert_eq!(chunks[0].id, 1);
        assert!(!chunks.iter().any(|c| c.id == 2));
    }

    #[test]
    fn spawn_shatter_counts_and_expire_chunks_work() {
        let mut rng = PropRng::new();
        let mut chunks = Vec::new();
        let mut next_id = 1;

        spawn_shatter(
            PendingShatter {
                origin: Vec3::ZERO,
                rot: Quat::IDENTITY,
                car_vel: Vec2::new(25.0, 0.0),
                impact_dir: Vec2::X,
                impact_speed: 25.0,
                kind: PropKind::BrakeBoard,
            },
            &mut chunks,
            &mut next_id,
            &mut rng,
        );
        assert_eq!(
            chunks
                .iter()
                .filter(|c| c.kind == DebrisKind::BoardChunk)
                .count(),
            3
        );
        assert_eq!(
            chunks
                .iter()
                .filter(|c| c.kind == DebrisKind::FoamShard)
                .count(),
            6
        );

        let before_bollard = chunks.len();
        spawn_shatter(
            PendingShatter {
                origin: Vec3::ZERO,
                rot: Quat::IDENTITY,
                car_vel: Vec2::new(15.0, 0.0),
                impact_dir: Vec2::X,
                impact_speed: 15.0,
                kind: PropKind::ApexBollard,
            },
            &mut chunks,
            &mut next_id,
            &mut rng,
        );
        assert_eq!(chunks.len() - before_bollard, 2);

        for c in &mut chunks {
            c.age = 10.0;
        }
        expire_chunks(&mut chunks);
        assert_eq!(chunks.len(), 3);
        assert!(chunks.iter().all(|c| c.kind == DebrisKind::BoardChunk));
    }
}
