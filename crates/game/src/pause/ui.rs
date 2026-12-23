//! Pause menu UI spawning and visual synchronization.

use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;

use super::{PauseMenuItem, PauseMenuState};

const BACKDROP_BG: Color = Color::srgba(0.02, 0.03, 0.06, 0.68);
const CARD_BG: Color = Color::srgba(0.078, 0.098, 0.125, 0.96);
const CARD_BORDER: Color = Color::srgba(0.18, 0.22, 0.28, 0.9);
const FOOTER_BORDER: Color = Color::srgba(0.18, 0.22, 0.28, 0.6);
const ACCENT_RED: Color = Color::srgba(0.88, 0.22, 0.22, 1.0);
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
pub struct PauseMenuButton(pub PauseMenuItem);

#[derive(Component)]
pub(super) struct PauseMenuButtonText(pub PauseMenuItem);

#[derive(Component)]
pub(super) struct WebCloseFallbackText;

#[derive(Component)]
pub struct CountdownOverlayRoot;

#[derive(Component)]
pub(super) struct CountdownNumberText;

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

pub(super) fn spawn_pause_menu(commands: &mut Commands) {
    commands
        .spawn((
            PauseMenuRoot,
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
                    width: Val::Px(460.0),
                    max_width: Val::Percent(90.0),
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
                spawn_pause_header(card);
                spawn_pause_buttons(card);
                spawn_pause_footer(card);
            });
        });
}

fn spawn_pause_header(card: &mut ChildSpawnerCommands) {
    card.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(3.0),
        ..default()
    })
    .with_children(|hdr| {
        hdr.spawn((
            Text::new("STUTTGART CUP RING"),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            TextColor(ACCENT_RED),
        ));
        hdr.spawn((
            Text::new("PAUSED"),
            TextFont {
                font_size: FontSize::Px(28.0),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
    });
}

fn spawn_pause_buttons(card: &mut ChildSpawnerCommands) {
    card.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(10.0),
        margin: UiRect::top(Val::Px(4.0)),
        ..default()
    })
    .with_children(|list| {
        for item in [PauseMenuItem::Resume, PauseMenuItem::Quit] {
            let is_selected = item == PauseMenuItem::Resume;
            list.spawn((
                RelativeCursorPosition::default(),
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
                BackgroundColor(if is_selected {
                    BTN_SELECTED_BG
                } else {
                    BTN_UNSELECTED_BG
                }),
                BorderColor::all(if is_selected {
                    ACCENT_RED
                } else {
                    BTN_UNSELECTED_BORDER
                }),
            ))
            .with_children(|btn| {
                btn.spawn((
                    PauseMenuButtonText(item),
                    Text::new(item.label()),
                    TextFont {
                        font_size: FontSize::Px(17.0),
                        ..default()
                    },
                    TextColor(if is_selected {
                        Color::WHITE
                    } else {
                        TEXT_SUBTLE
                    }),
                ));
            });
        }
    });

    card.spawn((
        WebCloseFallbackText,
        Node {
            display: Display::None,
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

fn spawn_pause_footer(card: &mut ChildSpawnerCommands) {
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
            Text::new("W/S or Arrows Select | Enter Confirm | Q/Esc Resume"),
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
    menu_state: Res<PauseMenuState>,
    mut buttons: Query<(&PauseMenuButton, &mut BackgroundColor, &mut BorderColor)>,
    mut texts: Query<(&PauseMenuButtonText, &mut TextColor)>,
    mut fallback: Query<&mut Node, With<WebCloseFallbackText>>,
) {
    for (btn, mut bg, mut border) in &mut buttons {
        let selected = btn.0 == menu_state.selected;
        bg.0 = if selected {
            BTN_SELECTED_BG
        } else {
            BTN_UNSELECTED_BG
        };
        *border = BorderColor::all(if selected {
            ACCENT_RED
        } else {
            BTN_UNSELECTED_BORDER
        });
    }
    for (txt, mut tc) in &mut texts {
        tc.0 = if txt.0 == menu_state.selected {
            Color::WHITE
        } else {
            TEXT_SUBTLE
        };
    }
    for mut node in &mut fallback {
        node.display = if menu_state.web_close_attempted {
            Display::Flex
        } else {
            Display::None
        };
    }
}
