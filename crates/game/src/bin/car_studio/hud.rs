//! On-screen studio controls overlay HUD for interactive `car_studio` sessions.

use bevy::prelude::*;
use game::car_mesh::CarDesignHotReload;

use crate::camera::StudioCameraState;

#[derive(Component)]
pub(crate) struct StudioHudRoot;

#[derive(Component)]
pub(crate) struct StudioHeaderText;

#[derive(Component)]
pub(crate) struct StudioStatusText;

#[derive(Component)]
pub(crate) struct StudioStateText;

pub(crate) fn spawn_studio_hud(mut commands: Commands) {
    commands
        .spawn((
            StudioHudRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                top: Val::Px(14.0),
                padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.07, 0.10, 0.82)),
        ))
        .with_children(|panel| {
            panel.spawn((
                StudioHeaderText,
                Text::new("Car Design Studio"),
                TextFont {
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.97, 1.0)),
            ));
            panel.spawn((
                StudioStatusText,
                Text::new("LIVE"),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(Color::srgb(0.40, 0.92, 0.56)),
            ));
            panel.spawn((
                StudioStateText,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(Color::srgb(0.78, 0.84, 0.92)),
            ));
            panel.spawn((
                Text::new(
                    "Drag: Orbit | Scroll / +/-: Zoom | 1-6: Angles | Space: Turntable | B: Brakes | S: Steer | R: Reload",
                ),
                TextFont {
                    font_size: FontSize::Px(11.5),
                    ..default()
                },
                TextColor(Color::srgb(0.58, 0.65, 0.75)),
            ));
        });
}

pub(crate) fn studio_hud_update_system(
    studio: Res<StudioCameraState>,
    hot_reload: Res<CarDesignHotReload>,
    mut texts: ParamSet<(
        Query<&mut Text, With<StudioHeaderText>>,
        Query<(&mut Text, &mut TextColor), With<StudioStatusText>>,
        Query<&mut Text, With<StudioStateText>>,
    )>,
) {
    for mut t in texts.p0().iter_mut() {
        let number = if hot_reload.design.livery.racing_number.is_empty() {
            "--"
        } else {
            &hot_reload.design.livery.racing_number
        };
        t.0 = format!(
            "{}   |   #{}   |   {}",
            hot_reload.design.name,
            number,
            hot_reload.spec_label()
        );
    }
    for (mut t, mut c) in texts.p1().iter_mut() {
        if let Some(ref err) = hot_reload.last_error {
            t.0 = format!("JSON ERROR (keeping last valid car): {err}");
            c.0 = Color::srgb(1.0, 0.38, 0.36);
        } else if hot_reload.spec_path.is_some() {
            t.0 = format!(
                "LIVE HOT-RELOAD ACTIVE  (reloads: {})",
                hot_reload.reload_count
            );
            c.0 = Color::srgb(0.40, 0.92, 0.56);
        } else {
            t.0 = "EMBEDDED DEFAULT (no spec file found on disk)".to_string();
            c.0 = Color::srgb(0.95, 0.78, 0.35);
        }
    }
    for mut t in texts.p2().iter_mut() {
        t.0 = format!(
            "View: {}  (dist {:.1}m)   |   Brakes: {}   |   Steer: {}   |   Turntable: {}",
            studio.angle.hud_name(),
            studio.distance,
            if studio.brakes_on { "ON" } else { "OFF" },
            studio.steer_mode.label(),
            if studio.auto_orbit { "ON" } else { "OFF" },
        );
    }
}
