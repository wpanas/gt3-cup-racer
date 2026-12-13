use bevy::prelude::*;
use sim::{GameSession, RunState};

use crate::camera::CameraPreset;

#[derive(Component)]
pub struct LapTimeText;

#[derive(Component)]
pub struct BestTimeText;

#[derive(Component)]
pub struct LastTimeText;

#[derive(Component)]
pub struct DeltaText;

#[derive(Component)]
pub struct NewBestBanner;

#[derive(Component)]
pub struct LapInvalidBanner;

#[derive(Component)]
pub struct GearText;

#[derive(Component)]
pub struct SpeedText;

#[derive(Component)]
pub struct RpmBarFill;

#[derive(Component)]
pub struct SlipBarFill;

#[derive(Component)]
pub struct StartPromptOverlay;

#[derive(Component)]
pub struct CameraPresetText;

#[derive(Component)]
pub struct MuteHintText;

#[derive(Resource, Default)]
pub struct HudCache {
    lap_time_bucket: Option<u64>,
    best_time_ms: Option<Option<u64>>,
    last_time_ms: Option<Option<u64>>,
    delta_centis: Option<Option<(bool, u32)>>,
    gear: Option<u8>,
    speed_kmh: Option<i32>,
    camera_preset: Option<CameraPreset>,
    muted: Option<bool>,
    rpm_pct_half: Option<u16>,
    rpm_bucket: Option<u8>,
    slip_pct_half: Option<u16>,
    slip_hot: Option<bool>,
    new_best_visible: Option<bool>,
    lap_invalidated: Option<bool>,
    last_lap_invalidated: Option<bool>,
    start_prompt_visible: Option<bool>,
}

/// Full-screen red edge vignette that flashes on barrier impacts.
#[derive(Component)]
pub struct ImpactVignette;

const VIGNETTE_RGB: (f32, f32, f32) = (0.92, 0.06, 0.04);

fn impact_vignette_gradient(flash: f32) -> BackgroundGradient {
    let (r, g, b) = VIGNETTE_RGB;
    let alpha = (flash * 0.62).clamp(0.0, 0.62);
    BackgroundGradient::from(RadialGradient::new(
        UiPosition::CENTER,
        RadialGradientShape::FarthestCorner,
        vec![
            ColorStop::new(Color::srgba(r, g, b, 0.0), Val::Percent(48.0)),
            ColorStop::new(Color::srgba(r, g, b, alpha * 0.45), Val::Percent(78.0)),
            ColorStop::new(Color::srgba(r, g, b, alpha), Val::Percent(100.0)),
        ],
    ))
}

/// Updates the impact vignette's strength (`flash` in `0..=1`).
pub fn update_impact_vignette(
    flash: f32,
    query: &mut Query<(&mut BackgroundGradient, &mut Visibility), With<ImpactVignette>>,
) {
    for (mut gradient, mut vis) in query.iter_mut() {
        if flash > 0.0 {
            *gradient = impact_vignette_gradient(flash);
            vis.set_if_neq(Visibility::Inherited);
        } else {
            vis.set_if_neq(Visibility::Hidden);
        }
    }
}

pub fn spawn_hud(commands: &mut Commands) {
    let panel_bg = BackgroundColor(Color::srgba(0.06, 0.08, 0.11, 0.78));
    let subtle_text = Color::srgb(0.68, 0.73, 0.80);

    // Impact vignette spawned first so it renders beneath the HUD panels.
    commands.spawn((
        ImpactVignette,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        impact_vignette_gradient(0.0),
        Visibility::Hidden,
    ));

    // Top-left timing & live ghost delta card.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(16.0),
                left: Val::Px(18.0),
                padding: UiRect::axes(Val::Px(16.0), Val::Px(12.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            panel_bg,
        ))
        .with_children(|col| {
            col.spawn((
                Text::new("STUTTGART CUP RING"),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(0.88, 0.22, 0.22)),
            ));
            col.spawn((
                LapTimeText,
                Text::new("00:00.000"),
                TextFont {
                    font_size: FontSize::Px(32.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
            col.spawn((
                DeltaText,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(20.0),
                    ..default()
                },
                TextColor(Color::srgb(0.25, 0.92, 0.45)),
            ));
            col.spawn((
                BestTimeText,
                Text::new("BEST  --:--.---"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.96, 0.82, 0.25)),
            ));
            col.spawn((
                LastTimeText,
                Text::new("LAST  --:--.---"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(subtle_text),
            ));
            col.spawn((
                NewBestBanner,
                Text::new("NEW BEST LAP!"),
                TextFont {
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.84, 0.18)),
                Visibility::Hidden,
            ));
            col.spawn((
                LapInvalidBanner,
                Text::new("LAP INVALID - CORNER CUT"),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(Color::srgb(0.98, 0.28, 0.24)),
                Visibility::Hidden,
            ));
        });

    // Top-right camera preset & restart hints.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(16.0),
                right: Val::Px(18.0),
                padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(14.0),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            panel_bg,
        ))
        .with_children(|row| {
            row.spawn((
                CameraPresetText,
                Text::new("[C] Cam: Wide"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(subtle_text),
            ));
            row.spawn((
                MuteHintText,
                Text::new("[M] SFX: On"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(subtle_text),
            ));
            row.spawn((
                Text::new("[R] Restart"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(subtle_text),
            ));
        });

    // Bottom-right GT3 Cup telemetry cluster (Gear, KM/H, RPM bar, Rear Slip bar).
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(18.0),
                right: Val::Px(18.0),
                width: Val::Px(210.0),
                padding: UiRect::axes(Val::Px(14.0), Val::Px(12.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            panel_bg,
        ))
        .with_children(|box_col| {
            box_col
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Baseline,
                    ..default()
                })
                .with_children(|top_row| {
                    top_row.spawn((
                        GearText,
                        Text::new("G1"),
                        TextFont {
                            font_size: FontSize::Px(30.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.95, 0.78, 0.20)),
                    ));
                    top_row.spawn((
                        SpeedText,
                        Text::new("  0 KM/H"),
                        TextFont {
                            font_size: FontSize::Px(24.0),
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                });

            // RPM bar track
            box_col
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Px(8.0),
                        border_radius: BorderRadius::all(Val::Px(4.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.14)),
                ))
                .with_children(|track| {
                    track.spawn((
                        RpmBarFill,
                        Node {
                            width: Val::Percent(25.0),
                            height: Val::Percent(100.0),
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.22, 0.88, 0.42)),
                    ));
                });

            // Rear tire slip indicator bar (visual limit feedback)
            box_col
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|slip_row| {
                    slip_row.spawn((
                        Text::new("SLIP"),
                        TextFont {
                            font_size: FontSize::Px(11.0),
                            ..default()
                        },
                        TextColor(subtle_text),
                    ));
                    slip_row
                        .spawn((
                            Node {
                                flex_grow: 1.0,
                                height: Val::Px(5.0),
                                border_radius: BorderRadius::all(Val::Px(3.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.12)),
                        ))
                        .with_children(|track| {
                            track.spawn((
                                SlipBarFill,
                                Node {
                                    width: Val::Percent(0.0),
                                    height: Val::Percent(100.0),
                                    border_radius: BorderRadius::all(Val::Px(3.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.95, 0.55, 0.15)),
                            ));
                        });
                });
        });

    // Center ready-to-launch prompt (hidden as soon as player accelerates).
    commands
        .spawn((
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
                        Text::new("A / D Steer   •   S Brake   •   C Camera   •   M Mute   •   R Restart"),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(subtle_text),
                    ));
                });
        });
}

#[allow(clippy::type_complexity)]
pub fn update_hud(
    session: &GameSession,
    camera_preset: CameraPreset,
    muted: bool,
    cache: &mut HudCache,
    mut texts: ParamSet<(
        Query<(&mut Text, &mut TextColor), With<LapTimeText>>,
        Query<&mut Text, With<BestTimeText>>,
        Query<(&mut Text, &mut TextColor), With<LastTimeText>>,
        Query<(&mut Text, &mut TextColor), With<DeltaText>>,
        Query<&mut Text, With<GearText>>,
        Query<&mut Text, With<SpeedText>>,
        Query<&mut Text, With<CameraPresetText>>,
        Query<&mut Text, With<MuteHintText>>,
    )>,
    mut bars: ParamSet<(
        Query<(&mut Node, &mut BackgroundColor), With<RpmBarFill>>,
        Query<(&mut Node, &mut BackgroundColor), With<SlipBarFill>>,
    )>,
    mut visibilities: ParamSet<(
        Query<&mut Visibility, With<NewBestBanner>>,
        Query<&mut Visibility, With<StartPromptOverlay>>,
        Query<&mut Visibility, With<LapInvalidBanner>>,
    )>,
) {
    let lap_ms = to_ms(session.lap_time);
    let lap_bucket = if session.run_state == RunState::Racing && lap_ms > 0 {
        1 + lap_ms / 33
    } else {
        lap_ms
    };
    if cache.lap_time_bucket != Some(lap_bucket)
        || cache.lap_invalidated != Some(session.lap_invalidated)
    {
        let prev_invalid = cache.lap_invalidated;
        cache.lap_time_bucket = Some(lap_bucket);
        if let Ok((mut txt, mut color)) = texts.p0().single_mut() {
            txt.0 = format_ms(lap_ms);
            if prev_invalid != Some(session.lap_invalidated) {
                color.0 = if session.lap_invalidated {
                    Color::srgb(0.98, 0.28, 0.24)
                } else {
                    Color::WHITE
                };
            }
        }
    }

    let best_ms = session.best_lap_time().map(to_ms);
    if cache.best_time_ms != Some(best_ms) {
        cache.best_time_ms = Some(best_ms);
        if let Ok(mut txt) = texts.p1().single_mut() {
            txt.0 = match best_ms {
                Some(ms) => format!("BEST  {}", format_ms(ms)),
                None => "BEST  --:--.---".to_string(),
            };
        }
    }

    let last_ms = session.last_lap_time.map(to_ms);
    if cache.last_time_ms != Some(last_ms)
        || cache.last_lap_invalidated != Some(session.last_lap_invalidated)
    {
        cache.last_time_ms = Some(last_ms);
        cache.last_lap_invalidated = Some(session.last_lap_invalidated);
        if let Ok((mut txt, mut color)) = texts.p2().single_mut() {
            if session.last_lap_invalidated {
                txt.0 = "LAST  INVALID".to_string();
                color.0 = Color::srgb(0.92, 0.36, 0.32);
            } else {
                txt.0 = match last_ms {
                    Some(ms) => format!("LAST  {}", format_ms(ms)),
                    None => "LAST  --:--.---".to_string(),
                };
                color.0 = Color::srgb(0.68, 0.73, 0.80);
            }
        }
    }

    let delta_key = session
        .ghost_delta
        .map(|d| (d <= 0.0, (d.abs() * 100.0).round() as u32));
    if cache.delta_centis != Some(delta_key) {
        let prev_ahead = cache.delta_centis.flatten().map(|(ahead, _)| ahead);
        cache.delta_centis = Some(delta_key);
        let mut p3 = texts.p3();
        if let Ok((mut txt, mut color)) = p3.single_mut() {
            if let Some((ahead, centis)) = delta_key {
                let sign = if ahead { "-" } else { "+" };
                txt.0 = format!("{sign}{:.2}s", centis as f32 / 100.0);
                if prev_ahead != Some(ahead) {
                    color.0 = if ahead {
                        Color::srgb(0.24, 0.94, 0.45)
                    } else {
                        Color::srgb(0.98, 0.30, 0.28)
                    };
                }
            } else {
                txt.0.clear();
            }
        }
    }

    if cache.gear != Some(session.car.gear) {
        cache.gear = Some(session.car.gear);
        if let Ok(mut txt) = texts.p4().single_mut() {
            txt.0 = format!("G{}", session.car.gear);
        }
    }

    let speed_kmh = session.car.speed_kmh.round() as i32;
    if cache.speed_kmh != Some(speed_kmh) {
        cache.speed_kmh = Some(speed_kmh);
        if let Ok(mut txt) = texts.p5().single_mut() {
            txt.0 = format!("{speed_kmh:3} KM/H");
        }
    }

    if cache.camera_preset != Some(camera_preset) {
        cache.camera_preset = Some(camera_preset);
        if let Ok(mut txt) = texts.p6().single_mut() {
            txt.0 = format!("[C] Cam: {}", camera_preset.label());
        }
    }

    if cache.muted != Some(muted) {
        cache.muted = Some(muted);
        if let Ok(mut txt) = texts.p7().single_mut() {
            txt.0 = if muted {
                "[M] SFX: Off".to_string()
            } else {
                "[M] SFX: On".to_string()
            };
        }
    }

    {
        let pct = ((session.car.rpm - 1800.0) / (8600.0 - 1800.0)).clamp(0.05, 1.0);
        let pct_half = (pct * 200.0).round() as u16;
        let bucket = if pct > 0.86 {
            2
        } else if pct > 0.68 {
            1
        } else {
            0
        };
        if cache.rpm_pct_half != Some(pct_half) || cache.rpm_bucket != Some(bucket) {
            let mut p0 = bars.p0();
            if let Ok((mut node, mut bg)) = p0.single_mut() {
                if cache.rpm_pct_half != Some(pct_half) {
                    cache.rpm_pct_half = Some(pct_half);
                    node.width = Val::Percent(pct_half as f32 * 0.5);
                }
                if cache.rpm_bucket != Some(bucket) {
                    cache.rpm_bucket = Some(bucket);
                    bg.0 = match bucket {
                        2 => Color::srgb(0.95, 0.20, 0.18),
                        1 => Color::srgb(0.96, 0.78, 0.18),
                        _ => Color::srgb(0.22, 0.88, 0.42),
                    };
                }
            }
        }
    }

    {
        let slip_pct = (session.car.rear_slip / 1.4).clamp(0.0, 1.0);
        let slip_pct_half = (slip_pct * 200.0).round() as u16;
        let slip_hot = slip_pct > 0.65;
        if cache.slip_pct_half != Some(slip_pct_half) || cache.slip_hot != Some(slip_hot) {
            let mut p1 = bars.p1();
            if let Ok((mut node, mut bg)) = p1.single_mut() {
                if cache.slip_pct_half != Some(slip_pct_half) {
                    cache.slip_pct_half = Some(slip_pct_half);
                    node.width = Val::Percent(slip_pct_half as f32 * 0.5);
                }
                if cache.slip_hot != Some(slip_hot) {
                    cache.slip_hot = Some(slip_hot);
                    bg.0 = if slip_hot {
                        Color::srgb(0.96, 0.22, 0.18)
                    } else {
                        Color::srgb(0.96, 0.65, 0.18)
                    };
                }
            }
        }
    }

    let new_best_vis = session.new_best_flash_timer > 0.0;
    if cache.new_best_visible != Some(new_best_vis) {
        cache.new_best_visible = Some(new_best_vis);
        if let Ok(mut vis) = visibilities.p0().single_mut() {
            *vis = if new_best_vis {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
    }

    let start_prompt_vis = session.run_state == RunState::Ready;
    if cache.start_prompt_visible != Some(start_prompt_vis) {
        cache.start_prompt_visible = Some(start_prompt_vis);
        if let Ok(mut vis) = visibilities.p1().single_mut() {
            *vis = if start_prompt_vis {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
    }

    if cache.lap_invalidated != Some(session.lap_invalidated) {
        cache.lap_invalidated = Some(session.lap_invalidated);
        if let Ok(mut vis) = visibilities.p2().single_mut() {
            *vis = if session.lap_invalidated {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
    }
}

fn to_ms(seconds: f32) -> u64 {
    (seconds.max(0.0) * 1000.0).round() as u64
}

fn format_ms(total_ms: u64) -> String {
    let mins = total_ms / 60_000;
    let secs = (total_ms / 1000) % 60;
    let ms = total_ms % 1000;
    format!("{mins:02}:{secs:02}.{ms:03}")
}
