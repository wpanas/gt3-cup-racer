//! Centered 3-2-1 resume countdown overlay UI.

use bevy::prelude::*;

const COUNTDOWN_PILL_BG: Color = Color::srgba(0.03, 0.05, 0.09, 0.76);
const TEXT_SUBTLE: Color = Color::srgba(0.68, 0.73, 0.80, 1.0);
pub(super) const COUNTDOWN_NUM_COLOR: Color = Color::srgb(1.0, 0.86, 0.28);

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
