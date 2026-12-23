//! Racing HUD spawning and per-frame telemetry, timing, and overlay updates.

mod elevation;
mod minimap;
mod overlays;
mod telemetry;
mod timing;
mod vignette;

use bevy::prelude::*;
use sim::Track;

pub use elevation::{ElevationProfileImage, sync_elevation_hud_system};
pub use minimap::{MinimapProjection, sync_minimap_hud_system};
pub use overlays::{StartPromptOverlay, sync_overlays_hud_system};
pub use telemetry::sync_telemetry_hud_system;
pub use timing::sync_timing_hud_system;
pub use vignette::{ImpactVignette, update_impact_vignette};

/// System set grouping all per-widget HUD synchronization systems.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct HudSystems;

pub(super) const PANEL_BG: Color = Color::srgba(0.03, 0.05, 0.09, 0.84);
pub(super) const SUBTLE_BORDER: Color = Color::srgba(1.0, 1.0, 1.0, 0.14);
pub(super) const ACCENT_RED: Color = Color::srgb(0.92, 0.14, 0.16);
pub(super) const SUBTLE_TEXT: Color = Color::srgb(0.68, 0.75, 0.84);
pub(super) const BAR_TRACK_BG: Color = Color::srgba(1.0, 1.0, 1.0, 0.12);

#[derive(Default, PartialEq)]
pub(super) enum Cached<T> {
    #[default]
    Unset,
    Set(T),
}

pub(super) fn visibility_from_bool(visible: bool) -> Visibility {
    if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// Spawns all HUD panels, overlays, minimap, and the underlying impact vignette.
pub fn spawn_hud(commands: &mut Commands, track: &Track, images: &mut Assets<Image>) {
    // Impact vignette must be spawned first so it renders beneath the HUD panels.
    vignette::spawn_impact_vignette(commands);
    timing::spawn_timing_hud(commands, track);
    overlays::spawn_top_right_hints(commands);
    elevation::spawn_elevation_hud(commands, track, images);
    minimap::spawn_minimap_hud(commands, track, images);
    telemetry::spawn_telemetry_hud(commands);
    overlays::spawn_start_prompt(commands);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SimSessionResource, audio::AudioMuted, camera::CameraPreset};
    use sim::GameSession;

    #[test]
    fn hud_spawn_and_update_schedule_runs_without_query_conflicts() {
        let mut world = World::new();
        world.insert_resource(Assets::<Image>::default());
        let track = Track::stuttgart_cup_ring();
        let session = GameSession::new(track.clone(), None);

        let mut spawn_sched = Schedule::default();
        spawn_sched.add_systems(
            move |mut commands: Commands, mut images: ResMut<Assets<Image>>| {
                spawn_hud(&mut commands, &track, &mut images);
            },
        );
        spawn_sched.run(&mut world);

        world.insert_resource(SimSessionResource(session));
        world.insert_resource(CameraPreset::Wide);
        world.insert_resource(AudioMuted(false));

        let mut update_sched = Schedule::default();
        update_sched.add_systems(
            (
                sync_timing_hud_system,
                sync_telemetry_hud_system,
                sync_elevation_hud_system,
                sync_minimap_hud_system,
                sync_overlays_hud_system,
            )
                .in_set(HudSystems),
        );
        update_sched.run(&mut world);
    }
}
