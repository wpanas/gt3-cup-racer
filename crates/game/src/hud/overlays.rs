//! Start prompt, camera-preset hint, and audio-mute HUD overlay controls.

use bevy::prelude::*;
use sim::RunState;

use crate::{SimSessionResource, audio::AudioMuted, camera::CameraPreset};

use super::{PANEL_BG, SUBTLE_BORDER, SUBTLE_TEXT, visibility_from_bool};

/// Center ready-to-launch prompt overlay (hidden as soon as the player accelerates).
#[derive(Component)]
pub struct StartPromptOverlay;

#[derive(Component)]
pub struct CameraPresetText;

#[derive(Component)]
pub struct MuteHintText;

#[derive(Default)]
pub struct OverlaysHudCache {
    camera_preset: Option<CameraPreset>,
    muted: Option<bool>,
    start_prompt_visible: Option<bool>,
}

/// Spawns the top-right camera preset, SFX mute, and restart hint bar.
pub(super) fn spawn_top_right_hints(commands: &mut Commands) {
    commands
        .spawn((
            crate::TrackSceneEntity,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(16.0),
                right: Val::Px(18.0),
                padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(14.0),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BorderColor::all(SUBTLE_BORDER),
            BackgroundColor(PANEL_BG),
        ))
        .with_children(|row| {
            row.spawn((
                CameraPresetText,
                Text::new("[C] Cam: Wide"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(SUBTLE_TEXT),
            ));
            row.spawn((
                MuteHintText,
                Text::new("[M] SFX: On"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(SUBTLE_TEXT),
            ));
            row.spawn((
                Text::new("[R] Restart"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(SUBTLE_TEXT),
            ));
            row.spawn((
                Text::new("[Q] Pause"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(SUBTLE_TEXT),
            ));
        });
}

/// Spawns the center ready-to-launch prompt overlay.
pub(super) fn spawn_start_prompt(commands: &mut Commands) {
    commands
        .spawn((
            crate::TrackSceneEntity,
            StartPromptOverlay,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                top: Val::Percent(24.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|wrapper| {
            wrapper
                .spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(26.0), Val::Px(16.0)),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(6.0),
                        border_radius: BorderRadius::all(Val::Px(10.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.07, 0.10, 0.84)),
                ))
                .with_children(|card| {
                    card.spawn((
                        Text::new("PRESS W / UP ARROW TO START"),
                        TextFont {
                            font_size: FontSize::Px(22.0),
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                    card.spawn((
                        Text::new(
                            "A / D Steer   •   S Brake   •   C Camera   •   M Mute   •   R Restart   •   Q Pause",
                        ),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(SUBTLE_TEXT),
                    ));
                });
        });
}

fn format_camera_hint(preset: CameraPreset) -> String {
    format!("[C] Cam: {}", preset.label())
}

fn format_mute_hint(muted: bool) -> &'static str {
    if muted { "[M] SFX: Off" } else { "[M] SFX: On" }
}

/// Synchronizes the top-right control hints and center start prompt overlay.
pub fn sync_overlays_hud_system(
    session: Res<SimSessionResource>,
    preset: Res<CameraPreset>,
    muted: Res<AudioMuted>,
    mut cache: Local<OverlaysHudCache>,
    mut texts: ParamSet<(
        Query<&mut Text, With<CameraPresetText>>,
        Query<&mut Text, With<MuteHintText>>,
    )>,
    mut start_prompt: Query<&mut Visibility, With<StartPromptOverlay>>,
) {
    if cache.camera_preset != Some(*preset) {
        cache.camera_preset = Some(*preset);
        if let Ok(mut txt) = texts.p0().single_mut() {
            txt.0 = format_camera_hint(*preset);
        }
    }

    if cache.muted != Some(muted.0) {
        cache.muted = Some(muted.0);
        if let Ok(mut txt) = texts.p1().single_mut() {
            txt.0 = format_mute_hint(muted.0).to_string();
        }
    }

    let start_prompt_vis = session.0.run_state == RunState::Ready;
    if cache.start_prompt_visible != Some(start_prompt_vis) {
        cache.start_prompt_visible = Some(start_prompt_vis);
        if let Ok(mut vis) = start_prompt.single_mut() {
            *vis = visibility_from_bool(start_prompt_vis);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{GameSession, Track};

    #[test]
    fn sync_overlays_updates_hints_and_start_prompt() {
        let mut world = World::new();
        let track = Track::stuttgart_cup_ring();
        let session = GameSession::new(track, None);
        world.insert_resource(SimSessionResource(session));
        world.insert_resource(CameraPreset::Wide);
        world.insert_resource(AudioMuted(false));

        let mut spawn_sched = Schedule::default();
        spawn_sched.add_systems(|mut commands: Commands| {
            spawn_top_right_hints(&mut commands);
            spawn_start_prompt(&mut commands);
        });
        spawn_sched.run(&mut world);

        let mut update_sched = Schedule::default();
        update_sched.add_systems(sync_overlays_hud_system);
        update_sched.run(&mut world);

        let cam_txt = world
            .query_filtered::<&Text, With<CameraPresetText>>()
            .single(&world)
            .unwrap();
        assert_eq!(cam_txt.0, "[C] Cam: Wide");
        let mute_txt = world
            .query_filtered::<&Text, With<MuteHintText>>()
            .single(&world)
            .unwrap();
        assert_eq!(mute_txt.0, "[M] SFX: On");
        let prompt_vis = world
            .query_filtered::<&Visibility, With<StartPromptOverlay>>()
            .single(&world)
            .unwrap();
        assert_eq!(*prompt_vis, Visibility::Inherited);

        *world.resource_mut::<CameraPreset>() = CameraPreset::Close;
        world.resource_mut::<AudioMuted>().0 = true;
        world.resource_mut::<SimSessionResource>().0.run_state = RunState::Racing;
        update_sched.run(&mut world);

        let cam_txt = world
            .query_filtered::<&Text, With<CameraPresetText>>()
            .single(&world)
            .unwrap();
        assert_eq!(
            cam_txt.0,
            format!("[C] Cam: {}", CameraPreset::Close.label())
        );
        let mute_txt = world
            .query_filtered::<&Text, With<MuteHintText>>()
            .single(&world)
            .unwrap();
        assert_eq!(mute_txt.0, "[M] SFX: Off");
        let prompt_vis = world
            .query_filtered::<&Visibility, With<StartPromptOverlay>>()
            .single(&world)
            .unwrap();
        assert_eq!(*prompt_vis, Visibility::Hidden);
    }
}
