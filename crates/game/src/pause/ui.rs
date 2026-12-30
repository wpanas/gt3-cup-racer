//! Pause menu UI spawning and visual synchronization.

use bevy::ecs::query::QueryFilter;
use bevy::prelude::*;
use sim::GameSession;

use crate::{
    SimSessionResource,
    car_mesh::{CarDesignHotReload, CarModelId},
};

use super::select_ui::{spawn_car_select_buttons, spawn_track_select_buttons};
use super::{PauseMenuItem, PauseMenuState, PauseView};

const BACKDROP_BG: Color = Color::srgba(0.02, 0.03, 0.06, 0.68);
const CARD_BG: Color = Color::srgba(0.078, 0.098, 0.125, 0.96);
const CARD_BORDER: Color = Color::srgba(0.18, 0.22, 0.28, 0.9);
const FOOTER_BORDER: Color = Color::srgba(0.18, 0.22, 0.28, 0.6);
const ACCENT_RED: Color = Color::srgba(0.88, 0.22, 0.22, 1.0);
pub(super) const BADGE_BG: Color = Color::srgba(0.88, 0.22, 0.22, 0.22);
pub(super) const BADGE_BORDER: Color = Color::srgba(0.88, 0.22, 0.22, 0.85);
const BTN_SELECTED_BG: Color = Color::srgba(0.20, 0.12, 0.15, 0.98);
const BTN_UNSELECTED_BG: Color = Color::srgba(0.11, 0.14, 0.18, 0.92);
const BTN_UNSELECTED_BORDER: Color = Color::srgba(0.22, 0.27, 0.34, 0.8);
const TEXT_SUBTLE: Color = Color::srgba(0.68, 0.73, 0.80, 1.0);
pub(super) const TEXT_MUTED: Color = Color::srgba(0.50, 0.56, 0.64, 1.0);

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
pub struct CarSelectButton(pub usize);

#[derive(Component)]
pub(super) struct CarSelectButtonText(pub usize);

#[derive(Component)]
pub(super) struct WebCloseFallbackText;

pub(super) fn spawn_pause_menu(
    commands: &mut Commands,
    menu_state: &PauseMenuState,
    session: &GameSession,
    active_car: CarModelId,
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
                    PauseView::CarSelect => spawn_car_select_buttons(card, menu_state, active_car),
                }
                spawn_pause_footer(card, menu_state.view);
            });
        });
}

fn spawn_pause_header(card: &mut ChildSpawnerCommands, track_title: &str, view: PauseView) {
    let subtitle = match view {
        PauseView::Main => "PAUSED",
        PauseView::TrackSelect => "SELECT TRACK",
        PauseView::CarSelect => "SELECT CAR",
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

pub(super) fn button_colors(is_selected: bool) -> (BackgroundColor, BorderColor, Color) {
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

fn spawn_pause_footer(card: &mut ChildSpawnerCommands, view: PauseView) {
    let hint = match view {
        PauseView::Main => "W/S or Arrows Select | Enter Confirm | Q/Esc Resume",
        PauseView::TrackSelect | PauseView::CarSelect => {
            "W/S or Arrows Select | Enter Switch | Q/Esc Back"
        }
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

fn sync_index_colors<B: Component, T: Component>(
    selected: usize,
    get_btn: fn(&B) -> usize,
    get_txt: fn(&T) -> usize,
    buttons: &mut Query<(&B, &mut BackgroundColor, &mut BorderColor), impl QueryFilter>,
    texts: &mut Query<(&T, &mut TextColor), impl QueryFilter>,
) {
    for (btn, mut bg, mut border) in buttons {
        let (new_bg, new_border, _) = button_colors(get_btn(btn) == selected);
        *bg = new_bg;
        *border = new_border;
    }
    for (txt, mut tc) in texts {
        let (_, _, text_color) = button_colors(get_txt(txt) == selected);
        tc.0 = text_color;
    }
}

pub(super) fn sync_pause_menu_visuals_system(
    mut commands: Commands,
    session: Res<SimSessionResource>,
    car_design: Option<Res<CarDesignHotReload>>,
    menu_state: Res<PauseMenuState>,
    root_query: Query<(Entity, &PauseMenuViewMarker), With<PauseMenuRoot>>,
    mut main_buttons: Query<
        (&PauseMenuButton, &mut BackgroundColor, &mut BorderColor),
        (Without<TrackSelectButton>, Without<CarSelectButton>),
    >,
    mut main_texts: Query<
        (&PauseMenuButtonText, &mut TextColor),
        (Without<TrackSelectButtonText>, Without<CarSelectButtonText>),
    >,
    mut track_buttons: Query<
        (&TrackSelectButton, &mut BackgroundColor, &mut BorderColor),
        (Without<PauseMenuButton>, Without<CarSelectButton>),
    >,
    mut track_texts: Query<
        (&TrackSelectButtonText, &mut TextColor),
        (Without<PauseMenuButtonText>, Without<CarSelectButtonText>),
    >,
    mut car_buttons: Query<
        (&CarSelectButton, &mut BackgroundColor, &mut BorderColor),
        (Without<PauseMenuButton>, Without<TrackSelectButton>),
    >,
    mut car_texts: Query<
        (&CarSelectButtonText, &mut TextColor),
        (Without<PauseMenuButtonText>, Without<TrackSelectButtonText>),
    >,
    mut fallback: Query<&mut Node, With<WebCloseFallbackText>>,
) {
    let active_car = car_design
        .as_deref()
        .map_or(CarModelId::default(), |c| c.design.model);
    for (entity, marker) in &root_query {
        if marker.0 != menu_state.view {
            commands.entity(entity).despawn();
            spawn_pause_menu(&mut commands, &menu_state, &session.0, active_car);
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
        PauseView::TrackSelect => sync_index_colors(
            menu_state.selected_track_index,
            |b| b.0,
            |t| t.0,
            &mut track_buttons,
            &mut track_texts,
        ),
        PauseView::CarSelect => sync_index_colors(
            menu_state.selected_car_index,
            |b| b.0,
            |t| t.0,
            &mut car_buttons,
            &mut car_texts,
        ),
    }
}
