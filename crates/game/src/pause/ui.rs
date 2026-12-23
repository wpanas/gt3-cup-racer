//! Pause menu UI spawning and visual synchronization.

use bevy::prelude::*;
use sim::{GameSession, TrackId};

use crate::SimSessionResource;

use super::{PauseMenuItem, PauseMenuState, PauseView};

const BACKDROP_BG: Color = Color::srgba(0.02, 0.03, 0.06, 0.68);
const CARD_BG: Color = Color::srgba(0.078, 0.098, 0.125, 0.96);
const CARD_BORDER: Color = Color::srgba(0.18, 0.22, 0.28, 0.9);
const FOOTER_BORDER: Color = Color::srgba(0.18, 0.22, 0.28, 0.6);
const ACCENT_RED: Color = Color::srgba(0.88, 0.22, 0.22, 1.0);
const BADGE_BG: Color = Color::srgba(0.88, 0.22, 0.22, 0.22);
const BADGE_BORDER: Color = Color::srgba(0.88, 0.22, 0.22, 0.85);
const BTN_SELECTED_BG: Color = Color::srgba(0.20, 0.12, 0.15, 0.98);
const BTN_UNSELECTED_BG: Color = Color::srgba(0.11, 0.14, 0.18, 0.92);
const BTN_UNSELECTED_BORDER: Color = Color::srgba(0.22, 0.27, 0.34, 0.8);
const TEXT_SUBTLE: Color = Color::srgba(0.68, 0.73, 0.80, 1.0);
const TEXT_MUTED: Color = Color::srgba(0.50, 0.56, 0.64, 1.0);
const COUNTDOWN_PILL_BG: Color = Color::srgba(0.03, 0.05, 0.09, 0.76);
pub(super) const COUNTDOWN_NUM_COLOR: Color = Color::srgb(1.0, 0.86, 0.28);

#[derive(Component)]
pub struct PauseMenuRoot;

#[derive(Component)]
pub(super) struct PauseMenuViewMarker(pub PauseView);

#[derive(Component)]
pub struct PauseMenuButton(pub PauseMenuItem);

#[derive(Component)]
pub(super) struct PauseMenuButtonText(pub PauseMenuItem);

#[derive(Component)]
pub struct TrackSelectButton(pub usize);

#[derive(Component)]
pub(super) struct TrackSelectButtonText(pub usize);

#[derive(Component)]
pub(super) struct WebCloseFallbackText;

#[derive(Component)]
pub struct CountdownOverlayRoot;

#[derive(Component)]
pub(super) struct CountdownNumberText;

/// Formats a personal best lap time in seconds as `PB MM:SS.mmm` or `PB --:--.---`.
pub(super) fn format_pb_label(pb_secs: Option<f32>) -> String {
    let Some(secs) = pb_secs else {
        return "PB --:--.---".to_string();
    };
    let total_ms = (secs.max(0.0) * 1000.0).round() as u64;
    let mins = total_ms / 60_000;
    let rem_secs = (total_ms / 1000) % 60;
    let ms = total_ms % 1000;
    format!("PB {mins:02}:{rem_secs:02}.{ms:03}")
}

/// Spawns the centered, backdrop-free 3-2-1 / `GO!` countdown overlay (hidden by default).
pub fn spawn_countdown_overlay(commands: &mut Commands) {
    commands
        .spawn((
            CountdownOverlayRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            Visibility::Hidden,
            ZIndex(40),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(38.0), Val::Px(22.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(6.0),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(12.0)),
                    ..default()
                },
                BackgroundColor(COUNTDOWN_PILL_BG),
                BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.18)),
            ))
            .with_children(|pill| {
                pill.spawn((
                    CountdownNumberText,
                    Text::new("3"),
                    TextFont {
                        font_size: FontSize::Px(76.0),
                        ..default()
                    },
                    TextColor(COUNTDOWN_NUM_COLOR),
                ));
                pill.spawn((
                    Text::new("GET READY  |  [Q] PAUSE"),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(TEXT_SUBTLE),
                ));
            });
        });
}

pub(super) fn spawn_pause_menu(
    commands: &mut Commands,
    menu_state: &PauseMenuState,
    session: &GameSession,
) {
    let track_title = session.track.name.to_uppercase();
    commands
        .spawn((
            PauseMenuRoot,
            PauseMenuViewMarker(menu_state.view),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(BACKDROP_BG),
            ZIndex(50),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(500.0),
                    max_width: Val::Percent(92.0),
                    padding: UiRect::axes(Val::Px(28.0), Val::Px(24.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(14.0),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(10.0)),
                    ..default()
                },
                BackgroundColor(CARD_BG),
                BorderColor::all(CARD_BORDER),
            ))
            .with_children(|card| {
                spawn_pause_header(card, &track_title, menu_state.view);
                match menu_state.view {
                    PauseView::Main => spawn_main_buttons(card, menu_state),
                    PauseView::TrackSelect => spawn_track_select_buttons(card, menu_state, session),
                }
                spawn_pause_footer(card, menu_state.view);
            });
        });
}

fn spawn_pause_header(card: &mut ChildSpawnerCommands, track_title: &str, view: PauseView) {
    let subtitle = match view {
        PauseView::Main => "PAUSED",
        PauseView::TrackSelect => "SELECT TRACK",
    };
    card.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(3.0),
        ..default()
    })
    .with_children(|hdr| {
        hdr.spawn((
            Text::new(track_title),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            TextColor(ACCENT_RED),
        ));
        hdr.spawn((
            Text::new(subtitle),
            TextFont {
                font_size: FontSize::Px(28.0),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
    });
}

fn button_colors(is_selected: bool) -> (BackgroundColor, BorderColor, Color) {
    if is_selected {
        (
            BackgroundColor(BTN_SELECTED_BG),
            BorderColor::all(ACCENT_RED),
            Color::WHITE,
        )
    } else {
        (
            BackgroundColor(BTN_UNSELECTED_BG),
            BorderColor::all(BTN_UNSELECTED_BORDER),
            TEXT_SUBTLE,
        )
    }
}

fn spawn_main_buttons(card: &mut ChildSpawnerCommands, menu_state: &PauseMenuState) {
    card.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(10.0),
        margin: UiRect::top(Val::Px(4.0)),
        ..default()
    })
    .with_children(|list| {
        for item in PauseMenuItem::ALL {
            let is_selected = item == menu_state.selected;
            let (bg, border, text_color) = button_colors(is_selected);
            list.spawn((
                bevy::ui::RelativeCursorPosition::default(),
                PauseMenuButton(item),
                Node {
                    width: Val::Percent(100.0),
                    padding: UiRect::axes(Val::Px(18.0), Val::Px(12.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(Val::Px(1.5)),
                    border_radius: BorderRadius::all(Val::Px(7.0)),
                    ..default()
                },
                bg,
                border,
            ))
            .with_children(|btn| {
                btn.spawn((
                    PauseMenuButtonText(item),
                    Text::new(item.label()),
                    TextFont {
                        font_size: FontSize::Px(17.0),
                        ..default()
                    },
                    TextColor(text_color),
                ));
            });
        }
    });

    card.spawn((
        WebCloseFallbackText,
        Node {
            display: if menu_state.web_close_attempted {
                Display::Flex
            } else {
                Display::None
            },
            ..default()
        },
        Text::new("Close this browser tab to exit, or press Resume."),
        TextFont {
            font_size: FontSize::Px(12.0),
            ..default()
        },
        TextColor(ACCENT_RED),
    ));
}

fn spawn_track_select_buttons(
    card: &mut ChildSpawnerCommands,
    menu_state: &PauseMenuState,
    session: &GameSession,
) {
    card.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(9.0),
        margin: UiRect::top(Val::Px(4.0)),
        ..default()
    })
    .with_children(|list| {
        for (idx, &track_id) in TrackId::ALL.iter().enumerate() {
            let pb = menu_state.track_pbs.get(idx).copied().flatten();
            let is_current = track_id.id() == session.track.id;
            let is_selected = menu_state.selected_track_index == idx;
            spawn_track_row(list, idx, track_id, pb, is_current, is_selected);
        }
        let back_idx = TrackId::ALL.len();
        spawn_back_button(list, back_idx, menu_state.selected_track_index == back_idx);
    });
}

fn spawn_track_row(
    list: &mut ChildSpawnerCommands,
    idx: usize,
    track_id: TrackId,
    pb: Option<f32>,
    is_current: bool,
    is_selected: bool,
) {
    let (bg, border, text_color) = button_colors(is_selected);
    let length_km = format!("{:.2} KM", track_id.approx_length_m() / 1000.0);
    let pb_label = format_pb_label(pb);

    list.spawn((
        bevy::ui::RelativeCursorPosition::default(),
        TrackSelectButton(idx),
        Node {
            width: Val::Percent(100.0),
            padding: UiRect::axes(Val::Px(16.0), Val::Px(11.0)),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(10.0),
            border: UiRect::all(Val::Px(1.5)),
            border_radius: BorderRadius::all(Val::Px(7.0)),
            ..default()
        },
        bg,
        border,
    ))
    .with_children(|row| {
        row.spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|left| {
            left.spawn((
                TrackSelectButtonText(idx),
                Text::new(track_id.name()),
                TextFont {
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(text_color),
            ));
            if is_current {
                left.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(4.0)),
                        ..default()
                    },
                    BackgroundColor(BADGE_BG),
                    BorderColor::all(BADGE_BORDER),
                ))
                .with_children(|badge| {
                    badge.spawn((
                        Text::new("CURRENT"),
                        TextFont {
                            font_size: FontSize::Px(10.0),
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                });
            }
        });

        row.spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|right| {
            right.spawn((
                Text::new(length_km),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(TEXT_MUTED),
            ));
            right.spawn((
                Text::new(pb_label),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(if pb.is_some() {
                    COUNTDOWN_NUM_COLOR
                } else {
                    TEXT_MUTED
                }),
            ));
        });
    });
}

fn spawn_back_button(list: &mut ChildSpawnerCommands, back_idx: usize, is_selected: bool) {
    let (bg, border, text_color) = button_colors(is_selected);
    list.spawn((
        bevy::ui::RelativeCursorPosition::default(),
        TrackSelectButton(back_idx),
        Node {
            width: Val::Percent(100.0),
            margin: UiRect::top(Val::Px(4.0)),
            padding: UiRect::axes(Val::Px(18.0), Val::Px(10.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.5)),
            border_radius: BorderRadius::all(Val::Px(7.0)),
            ..default()
        },
        bg,
        border,
    ))
    .with_children(|btn| {
        btn.spawn((
            TrackSelectButtonText(back_idx),
            Text::new("BACK"),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(text_color),
        ));
    });
}

fn spawn_pause_footer(card: &mut ChildSpawnerCommands, view: PauseView) {
    let hint = match view {
        PauseView::Main => "W/S or Arrows Select | Enter Confirm | Q/Esc Resume",
        PauseView::TrackSelect => "W/S or Arrows Select | Enter Switch | Q/Esc Back",
    };
    card.spawn((
        Node {
            margin: UiRect::top(Val::Px(4.0)),
            padding: UiRect::top(Val::Px(10.0)),
            border: UiRect::top(Val::Px(1.0)),
            ..default()
        },
        BorderColor::all(FOOTER_BORDER),
    ))
    .with_children(|footer| {
        footer.spawn((
            Text::new(hint),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            TextColor(TEXT_MUTED),
        ));
    });
}

pub(super) fn set_countdown_display(
    label: &str,
    font_size: f32,
    color: Color,
    overlay: &mut Query<&mut Visibility, With<CountdownOverlayRoot>>,
    num_text: &mut Query<(&mut Text, &mut TextFont, &mut TextColor), With<CountdownNumberText>>,
) {
    for mut vis in overlay {
        *vis = Visibility::Inherited;
    }
    for (mut txt, mut font, mut tc) in num_text {
        if txt.0 != label {
            txt.0 = label.to_string();
        }
        font.font_size = FontSize::Px(font_size);
        tc.0 = color;
    }
}

pub(super) fn sync_pause_menu_visuals_system(
    mut commands: Commands,
    session: Res<SimSessionResource>,
    menu_state: Res<PauseMenuState>,
    root_query: Query<(Entity, &PauseMenuViewMarker), With<PauseMenuRoot>>,
    mut main_buttons: Query<
        (&PauseMenuButton, &mut BackgroundColor, &mut BorderColor),
        Without<TrackSelectButton>,
    >,
    mut main_texts: Query<(&PauseMenuButtonText, &mut TextColor), Without<TrackSelectButtonText>>,
    mut track_buttons: Query<
        (&TrackSelectButton, &mut BackgroundColor, &mut BorderColor),
        Without<PauseMenuButton>,
    >,
    mut track_texts: Query<(&TrackSelectButtonText, &mut TextColor), Without<PauseMenuButtonText>>,
    mut fallback: Query<&mut Node, With<WebCloseFallbackText>>,
) {
    for (entity, marker) in &root_query {
        if marker.0 != menu_state.view {
            commands.entity(entity).despawn();
            spawn_pause_menu(&mut commands, &menu_state, &session.0);
            return;
        }
    }

    match menu_state.view {
        PauseView::Main => {
            for (btn, mut bg, mut border) in &mut main_buttons {
                let (new_bg, new_border, _) = button_colors(btn.0 == menu_state.selected);
                *bg = new_bg;
                *border = new_border;
            }
            for (txt, mut tc) in &mut main_texts {
                let (_, _, text_color) = button_colors(txt.0 == menu_state.selected);
                tc.0 = text_color;
            }
            for mut node in &mut fallback {
                node.display = if menu_state.web_close_attempted {
                    Display::Flex
                } else {
                    Display::None
                };
            }
        }
        PauseView::TrackSelect => {
            for (btn, mut bg, mut border) in &mut track_buttons {
                let (new_bg, new_border, _) =
                    button_colors(btn.0 == menu_state.selected_track_index);
                *bg = new_bg;
                *border = new_border;
            }
            for (txt, mut tc) in &mut track_texts {
                let (_, _, text_color) = button_colors(txt.0 == menu_state.selected_track_index);
                tc.0 = text_color;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::format_pb_label;

    #[test]
    fn format_pb_label_formats_seconds_and_missing() {
        assert_eq!(format_pb_label(None), "PB --:--.---");
        assert_eq!(format_pb_label(Some(46.12)), "PB 00:46.120");
        assert_eq!(format_pb_label(Some(65.004)), "PB 01:05.004");
    }
}
