//! Track-selection and car-selection sub-view rows for the pause menu.

use bevy::prelude::*;
use sim::{GameSession, TrackId};

use crate::car_mesh::CarModelId;

use super::PauseMenuState;
use super::countdown_ui::COUNTDOWN_NUM_COLOR;
use super::ui::{
    BADGE_BG, BADGE_BORDER, CarSelectButton, CarSelectButtonText, TEXT_MUTED, TrackSelectButton,
    TrackSelectButtonText, button_colors,
};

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

pub(super) fn spawn_track_select_buttons(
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
        spawn_back_button(
            list,
            TrackSelectButton(back_idx),
            TrackSelectButtonText(back_idx),
            menu_state.selected_track_index == back_idx,
        );
    });
}

pub(super) fn spawn_car_select_buttons(
    card: &mut ChildSpawnerCommands,
    menu_state: &PauseMenuState,
    active_car: CarModelId,
) {
    card.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(9.0),
        margin: UiRect::top(Val::Px(4.0)),
        ..default()
    })
    .with_children(|list| {
        for (idx, &car_id) in CarModelId::ALL.iter().enumerate() {
            let is_current = car_id == active_car;
            let is_selected = menu_state.selected_car_index == idx;
            spawn_car_row(list, idx, car_id, is_current, is_selected);
        }
        let back_idx = CarModelId::ALL.len();
        spawn_back_button(
            list,
            CarSelectButton(back_idx),
            CarSelectButtonText(back_idx),
            menu_state.selected_car_index == back_idx,
        );
    });
}

fn spawn_current_badge(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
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
                spawn_current_badge(left);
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

fn spawn_car_row(
    list: &mut ChildSpawnerCommands,
    idx: usize,
    car_id: CarModelId,
    is_current: bool,
    is_selected: bool,
) {
    let (bg, border, text_color) = button_colors(is_selected);
    list.spawn((
        bevy::ui::RelativeCursorPosition::default(),
        CarSelectButton(idx),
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
                CarSelectButtonText(idx),
                Text::new(car_id.display_name()),
                TextFont {
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(text_color),
            ));
            if is_current {
                spawn_current_badge(left);
            }
        });
        row.spawn((
            Text::new(car_id.number_badge()),
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            TextColor(COUNTDOWN_NUM_COLOR),
        ));
    });
}

fn spawn_back_button<B: Component, T: Component>(
    list: &mut ChildSpawnerCommands,
    button_marker: B,
    text_marker: T,
    is_selected: bool,
) {
    let (bg, border, text_color) = button_colors(is_selected);
    list.spawn((
        bevy::ui::RelativeCursorPosition::default(),
        button_marker,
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
            text_marker,
            Text::new("BACK"),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(text_color),
        ));
    });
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
