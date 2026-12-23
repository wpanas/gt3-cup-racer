//! Gear, speed, RPM LED bar, slip, throttle, and brake HUD gauge systems.

use bevy::prelude::*;
use sim::CarState;

use crate::SimSessionResource;

use super::{BAR_TRACK_BG, PANEL_BG, SUBTLE_BORDER, SUBTLE_TEXT};

const RPM_LED_COUNT: usize = 14;

#[derive(Component)]
pub struct GearText;

#[derive(Component)]
pub struct SpeedText;

#[derive(Component)]
pub struct RpmLedSegment(pub u8);

#[derive(Component)]
pub struct SlipBarFill;

#[derive(Component)]
pub struct ThrottleBarFill;

#[derive(Component)]
pub struct BrakeBarFill;

#[derive(Default)]
pub struct TelemetryHudCache {
    gear: Option<u8>,
    speed_kmh: Option<i32>,
    rpm_lit_leds: Option<u8>,
    rpm_shift_flash: Option<bool>,
    slip_pct_half: Option<u16>,
    slip_hot: Option<bool>,
    throttle_pct_half: Option<u16>,
    braking: Option<bool>,
}

/// Spawns the bottom-right GT3 Cup telemetry cluster (Gear, KM/H, 14-LED shift bar, Slip & Pedals).
pub(super) fn spawn_telemetry_hud(commands: &mut Commands) {
    commands
        .spawn((
            crate::TrackSceneEntity,
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(18.0),
                right: Val::Px(18.0),
                width: Val::Px(224.0),
                padding: UiRect::axes(Val::Px(14.0), Val::Px(12.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(7.0),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BorderColor::all(SUBTLE_BORDER),
            BackgroundColor(PANEL_BG),
        ))
        .with_children(|box_col| {
            spawn_gear_speed_row(box_col);
            spawn_rpm_strip(box_col);
            spawn_slip_row(box_col);
            spawn_pedals_row(box_col);
        });
}

fn spawn_gear_speed_row(parent: &mut ChildSpawnerCommands) {
    parent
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
}

fn spawn_rpm_strip(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            column_gap: Val::Px(3.0),
            ..default()
        })
        .with_children(|track| {
            for seg_idx in 0..RPM_LED_COUNT {
                track.spawn((
                    RpmLedSegment(seg_idx as u8),
                    Node {
                        flex_grow: 1.0,
                        height: Val::Px(9.0),
                        border_radius: BorderRadius::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.10)),
                ));
            }
        });
}

fn spawn_slip_row(parent: &mut ChildSpawnerCommands) {
    parent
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
                TextColor(SUBTLE_TEXT),
            ));
            slip_row
                .spawn((
                    Node {
                        flex_grow: 1.0,
                        height: Val::Px(5.0),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                    BackgroundColor(BAR_TRACK_BG),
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
}

fn spawn_pedals_row(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|pedals| {
            spawn_pedal_bar(
                pedals,
                "THR",
                Color::srgb(0.18, 0.90, 0.46),
                ThrottleBarFill,
            );
            spawn_pedal_bar(pedals, "BRK", Color::srgb(0.96, 0.20, 0.18), BrakeBarFill);
        });
}

fn spawn_pedal_bar<M: Component>(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    fill_color: Color,
    marker: M,
) {
    parent.spawn((
        Text::new(label),
        TextFont {
            font_size: FontSize::Px(10.0),
            ..default()
        },
        TextColor(SUBTLE_TEXT),
    ));
    parent
        .spawn((
            Node {
                flex_grow: 1.0,
                height: Val::Px(4.0),
                border_radius: BorderRadius::all(Val::Px(2.0)),
                ..default()
            },
            BackgroundColor(BAR_TRACK_BG),
        ))
        .with_children(|track| {
            track.spawn((
                marker,
                Node {
                    width: Val::Percent(0.0),
                    height: Val::Percent(100.0),
                    border_radius: BorderRadius::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(fill_color),
            ));
        });
}

fn rpm_led_state(rpm: f32, lap_time: f32) -> (u8, bool) {
    let pct = ((rpm - 1800.0) / (8600.0 - 1800.0)).clamp(0.0, 1.0);
    let lit_leds = ((pct * RPM_LED_COUNT as f32).ceil() as u8).clamp(1, RPM_LED_COUNT as u8);
    let shift_flash = pct > 0.92 && (((lap_time * 11.0) as u32).is_multiple_of(2));
    (lit_leds, shift_flash)
}

fn rpm_led_color(seg_idx: u8, lit_leds: u8, shift_flash: bool) -> Color {
    if seg_idx >= lit_leds {
        return Color::srgba(1.0, 1.0, 1.0, 0.10);
    }
    if shift_flash && seg_idx >= 10 {
        Color::srgb(0.68, 0.95, 1.0)
    } else if seg_idx >= 11 {
        Color::srgb(0.98, 0.22, 0.20)
    } else if seg_idx >= 7 {
        Color::srgb(0.98, 0.76, 0.16)
    } else {
        Color::srgb(0.16, 0.90, 0.44)
    }
}

fn slip_bar_state(rear_slip: f32) -> (u16, bool) {
    let slip_pct = (rear_slip / 1.4).clamp(0.0, 1.0);
    let slip_pct_half = (slip_pct * 200.0).round() as u16;
    let slip_hot = slip_pct > 0.65;
    (slip_pct_half, slip_hot)
}

fn slip_bar_color(slip_hot: bool) -> Color {
    if slip_hot {
        Color::srgb(0.96, 0.22, 0.18)
    } else {
        Color::srgb(0.96, 0.65, 0.18)
    }
}

fn throttle_pct_half(throttle: f32) -> u16 {
    (throttle.clamp(0.0, 1.0) * 200.0).round() as u16
}

fn sync_gear_and_speed(
    car: &CarState,
    cache: &mut TelemetryHudCache,
    texts: &mut ParamSet<(
        Query<&mut Text, With<GearText>>,
        Query<&mut Text, With<SpeedText>>,
    )>,
) {
    if cache.gear != Some(car.gear) {
        cache.gear = Some(car.gear);
        if let Ok(mut txt) = texts.p0().single_mut() {
            txt.0 = format!("G{}", car.gear);
        }
    }

    let speed_kmh = car.speed_kmh.round() as i32;
    if cache.speed_kmh != Some(speed_kmh) {
        cache.speed_kmh = Some(speed_kmh);
        if let Ok(mut txt) = texts.p1().single_mut() {
            txt.0 = format!("{speed_kmh:3} KM/H");
        }
    }
}

fn sync_rpm_leds(
    car: &CarState,
    lap_time: f32,
    cache: &mut TelemetryHudCache,
    query: &mut Query<(&RpmLedSegment, &mut BackgroundColor)>,
) {
    let (lit_leds, shift_flash) = rpm_led_state(car.rpm, lap_time);
    if cache.rpm_lit_leds != Some(lit_leds) || cache.rpm_shift_flash != Some(shift_flash) {
        cache.rpm_lit_leds = Some(lit_leds);
        cache.rpm_shift_flash = Some(shift_flash);
        for (seg, mut bg) in query.iter_mut() {
            bg.0 = rpm_led_color(seg.0, lit_leds, shift_flash);
        }
    }
}

fn sync_slip_bar(
    car: &CarState,
    cache: &mut TelemetryHudCache,
    query: &mut Query<(&mut Node, &mut BackgroundColor), With<SlipBarFill>>,
) {
    let (slip_pct_half, slip_hot) = slip_bar_state(car.rear_slip);
    if cache.slip_pct_half == Some(slip_pct_half) && cache.slip_hot == Some(slip_hot) {
        return;
    }
    if let Ok((mut node, mut bg)) = query.single_mut() {
        if cache.slip_pct_half != Some(slip_pct_half) {
            cache.slip_pct_half = Some(slip_pct_half);
            node.width = Val::Percent(f32::from(slip_pct_half) * 0.5);
        }
        if cache.slip_hot != Some(slip_hot) {
            cache.slip_hot = Some(slip_hot);
            bg.0 = slip_bar_color(slip_hot);
        }
    }
}

/// Synchronizes the bottom-right telemetry cluster (gear, speed, RPM LEDs, slip, pedals).
pub fn sync_telemetry_hud_system(
    session: Res<SimSessionResource>,
    mut cache: Local<TelemetryHudCache>,
    mut texts: ParamSet<(
        Query<&mut Text, With<GearText>>,
        Query<&mut Text, With<SpeedText>>,
    )>,
    mut bars: ParamSet<(
        Query<(&RpmLedSegment, &mut BackgroundColor)>,
        Query<(&mut Node, &mut BackgroundColor), With<SlipBarFill>>,
        Query<&mut Node, With<ThrottleBarFill>>,
        Query<&mut Node, With<BrakeBarFill>>,
    )>,
) {
    let car = &session.0.car;
    sync_gear_and_speed(car, &mut cache, &mut texts);
    sync_rpm_leds(car, session.0.lap_time, &mut cache, &mut bars.p0());
    sync_slip_bar(car, &mut cache, &mut bars.p1());
    {
        let mut p2 = bars.p2();
        // Split borrow not needed: query sequentially via ParamSet.
        let throttle_half = throttle_pct_half(car.throttle);
        if cache.throttle_pct_half != Some(throttle_half) {
            cache.throttle_pct_half = Some(throttle_half);
            if let Ok(mut node) = p2.single_mut() {
                node.width = Val::Percent(f32::from(throttle_half) * 0.5);
            }
        }
    }
    if cache.braking != Some(car.is_braking) {
        cache.braking = Some(car.is_braking);
        if let Ok(mut node) = bars.p3().single_mut() {
            node.width = Val::Percent(if car.is_braking { 100.0 } else { 0.0 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{GameSession, Track};

    #[test]
    fn rpm_led_state_clamps_range_and_flashes_near_redline() {
        assert_eq!(rpm_led_state(900.0, 0.0), (1, false));
        assert_eq!(rpm_led_state(8600.0, 0.0), (14, true));
        assert_eq!(rpm_led_state(8600.0, 0.1), (14, false));
    }

    #[test]
    fn rpm_led_color_matches_expected_bands() {
        let unlit = Color::srgba(1.0, 1.0, 1.0, 0.10);
        assert_eq!(rpm_led_color(5, 5, false), unlit);
        assert_eq!(rpm_led_color(0, 14, false), Color::srgb(0.16, 0.90, 0.44));
        assert_eq!(rpm_led_color(7, 14, false), Color::srgb(0.98, 0.76, 0.16));
        assert_eq!(rpm_led_color(11, 14, false), Color::srgb(0.98, 0.22, 0.20));
        assert_eq!(rpm_led_color(10, 14, true), Color::srgb(0.68, 0.95, 1.0));
    }

    #[test]
    fn slip_and_throttle_helpers_compute_expected_values() {
        assert_eq!(slip_bar_state(0.0), (0, false));
        assert_eq!(slip_bar_state(1.4), (200, true));
        assert_eq!(slip_bar_color(false), Color::srgb(0.96, 0.65, 0.18));
        assert_eq!(slip_bar_color(true), Color::srgb(0.96, 0.22, 0.18));
        assert_eq!(throttle_pct_half(-0.2), 0);
        assert_eq!(throttle_pct_half(0.5), 100);
        assert_eq!(throttle_pct_half(1.5), 200);
    }

    #[test]
    fn sync_telemetry_updates_gear_speed_and_pedals() {
        let mut world = World::new();
        let track = Track::stuttgart_cup_ring();
        let mut session = GameSession::new(track, None);
        session.car.gear = 4;
        session.car.speed_kmh = 182.4;
        session.car.rpm = 7900.0;
        session.car.rear_slip = 1.1;
        session.car.throttle = 0.75;
        session.car.is_braking = true;
        world.insert_resource(SimSessionResource(session));

        let mut spawn_sched = Schedule::default();
        spawn_sched.add_systems(|mut commands: Commands| {
            spawn_telemetry_hud(&mut commands);
        });
        spawn_sched.run(&mut world);

        let mut update_sched = Schedule::default();
        update_sched.add_systems(sync_telemetry_hud_system);
        update_sched.run(&mut world);

        let gear = world
            .query_filtered::<&Text, With<GearText>>()
            .single(&world)
            .unwrap();
        assert_eq!(gear.0, "G4");
        let speed = world
            .query_filtered::<&Text, With<SpeedText>>()
            .single(&world)
            .unwrap();
        assert_eq!(speed.0, "182 KM/H");
        let brk = world
            .query_filtered::<&Node, With<BrakeBarFill>>()
            .single(&world)
            .unwrap();
        assert_eq!(brk.width, Val::Percent(100.0));
    }
}
