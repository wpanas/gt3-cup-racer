//! Procedural stereo racing audio plugin, constants, and `Bevy` resource exports.

mod bridge;
mod dsp;
mod synth;
mod voices;

use std::sync::Arc;

use bevy::audio::{AddAudioSource, AudioPlayer, PlaybackSettings};
use bevy::prelude::*;

use crate::SimSessionResource;

pub use bridge::{
    AudioControl, AudioMuted, AudioTelemetry, RaceAudioAsset, RaceAudioDecoder, SharedAudioState,
};
pub use synth::RaceAudioSynth;

pub const SAMPLE_RATE: u32 = 44_100;
const CONTROL_BLOCK_FRAMES: usize = 64;

/// Registers the procedural audio source and live sync/mute systems.
/// Must be called after `DefaultPlugins` has been added to `app`.
pub fn add_audio_systems(app: &mut App) {
    let control = AudioControl::default();
    app.add_audio_source::<RaceAudioAsset>()
        .insert_resource(control)
        .add_systems(Startup, setup_audio_system)
        .add_systems(Update, (handle_mute_toggle, sync_audio_system));
}

fn setup_audio_system(
    mut commands: Commands,
    mut assets: ResMut<Assets<RaceAudioAsset>>,
    audio: Res<AudioControl>,
) {
    let handle = assets.add(RaceAudioAsset {
        shared: Arc::clone(&audio.shared),
    });
    commands.spawn((AudioPlayer(handle), PlaybackSettings::ONCE));
}

fn handle_mute_toggle(
    keys: Res<ButtonInput<KeyCode>>,
    mut muted: ResMut<AudioMuted>,
    audio: Res<AudioControl>,
) {
    if keys.just_pressed(KeyCode::KeyM) {
        muted.0 = !muted.0;
        audio.set_muted(muted.0);
    }
}

fn sync_audio_system(
    session: Res<SimSessionResource>,
    muted: Res<AudioMuted>,
    audio: Res<AudioControl>,
    grandstands: Option<Res<crate::grandstands::GrandstandPlacements>>,
    pause_state: Option<Res<State<crate::pause::PauseState>>>,
    atmosphere: Option<Res<crate::atmosphere::ActiveAtmosphere>>,
) {
    let preset = atmosphere.map_or(sim::AtmospherePreset::NightRain, |a| a.0);
    let mut telemetry = match grandstands {
        Some(gs) => AudioTelemetry::from_session_with_grandstands(&session.0, muted.0, &gs.0),
        None => AudioTelemetry::from_session(&session.0, muted.0),
    }
    .with_atmosphere(preset);
    telemetry.paused = matches!(
        pause_state.as_deref().map(|s| *s.get()),
        Some(crate::pause::PauseState::Paused | crate::pause::PauseState::Countdown)
    );
    audio.push_telemetry(telemetry);
}
