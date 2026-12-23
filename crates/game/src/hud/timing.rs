//! Current/best/last lap timer, live ghost delta, and new-best banner HUD systems.

use bevy::prelude::*;
use sim::{GameSession, RunState, Track};

use crate::SimSessionResource;

use super::{ACCENT_RED, Cached, PANEL_BG, SUBTLE_BORDER, SUBTLE_TEXT, visibility_from_bool};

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
pub struct FlyingStartBanner;

#[derive(Default)]
pub struct TimingHudCache {
    lap_time_bucket: Option<u64>,
    best_time_ms: Cached<Option<u64>>,
    last_time_ms: Cached<Option<u64>>,
    delta_centis: Cached<Option<(bool, u32)>>,
    lap_text_invalidated: Option<bool>,
    last_lap_invalidated: Option<bool>,
    run_state: Option<RunState>,
    new_best_visible: Option<bool>,
    invalid_banner_visible: Option<bool>,
    flying_start_visible: Option<bool>,
}

/// Spawns the top-left timing card and floating status banners below it.
pub(super) fn spawn_timing_hud(commands: &mut Commands, track: &Track) {
    commands
        .spawn((
            crate::TrackSceneEntity,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(16.0),
                left: Val::Px(18.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: Val::Px(8.0),
                ..default()
            },
        ))
        .with_children(|root| {
            spawn_timing_card(root, track);
            spawn_status_banners(root);
        });
}

fn spawn_timing_card(root: &mut ChildSpawnerCommands, track: &Track) {
    root.spawn((
        Node {
            padding: UiRect::axes(Val::Px(16.0), Val::Px(12.0)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            border: UiRect {
                left: Val::Px(3.0),
                top: Val::Px(1.0),
                right: Val::Px(1.0),
                bottom: Val::Px(1.0),
            },
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        BorderColor {
            left: ACCENT_RED,
            top: SUBTLE_BORDER,
            right: SUBTLE_BORDER,
            bottom: SUBTLE_BORDER,
        },
        BackgroundColor(PANEL_BG),
    ))
    .with_children(|col| {
        col.spawn((
            Text::new(track.name.to_uppercase()),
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
            TextColor(SUBTLE_TEXT),
        ));
    });
}

fn spawn_status_banners(root: &mut ChildSpawnerCommands) {
    root.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(4.0),
        ..default()
    })
    .with_children(|banners| {
        banners.spawn((
            NewBestBanner,
            Node {
                display: Display::None,
                ..default()
            },
            Text::new("NEW BEST LAP!"),
            TextFont {
                font_size: FontSize::Px(16.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.84, 0.18)),
            Visibility::Hidden,
        ));
        banners.spawn((
            LapInvalidBanner,
            Node {
                display: Display::None,
                ..default()
            },
            Text::new("LAP INVALID - CORNER CUT"),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(0.98, 0.28, 0.24)),
            Visibility::Hidden,
        ));
        banners.spawn((
            FlyingStartBanner,
            Node {
                display: Display::None,
                ..default()
            },
            Text::new("FLYING START"),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::srgb(0.32, 0.86, 0.98)),
            Visibility::Hidden,
        ));
    });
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

fn lap_time_bucket(lap_ms: u64, run_state: RunState) -> u64 {
    if run_state == RunState::Racing && lap_ms > 0 {
        1 + lap_ms / 33
    } else {
        lap_ms
    }
}

fn lap_time_color(lap_invalidated: bool, run_state: RunState) -> Color {
    if lap_invalidated {
        Color::srgb(0.98, 0.28, 0.24)
    } else if run_state != RunState::Racing {
        Color::srgb(0.62, 0.68, 0.76)
    } else {
        Color::WHITE
    }
}

fn delta_key(ghost_delta: Option<f32>) -> Option<(bool, u32)> {
    ghost_delta.map(|d| (d <= 0.0, (d.abs() * 100.0).round() as u32))
}

fn format_delta(ahead: bool, centis: u32) -> String {
    let sign = if ahead { "-" } else { "+" };
    format!("{sign}{:.2}s", centis as f32 / 100.0)
}

fn delta_color(ahead: bool) -> Color {
    if ahead {
        Color::srgb(0.24, 0.94, 0.45)
    } else {
        Color::srgb(0.98, 0.30, 0.28)
    }
}

fn sync_lap_time(
    session: &GameSession,
    cache: &mut TimingHudCache,
    query: &mut Query<(&mut Text, &mut TextColor), With<LapTimeText>>,
) {
    let lap_ms = to_ms(session.lap_time);
    let bucket = lap_time_bucket(lap_ms, session.run_state);
    if cache.lap_time_bucket == Some(bucket)
        && cache.lap_text_invalidated == Some(session.lap_invalidated)
        && cache.run_state == Some(session.run_state)
    {
        return;
    }

    let color_changed = cache.lap_text_invalidated != Some(session.lap_invalidated)
        || cache.run_state != Some(session.run_state);
    cache.lap_time_bucket = Some(bucket);
    cache.lap_text_invalidated = Some(session.lap_invalidated);
    cache.run_state = Some(session.run_state);

    if let Ok((mut txt, mut color)) = query.single_mut() {
        txt.0 = format_ms(lap_ms);
        if color_changed {
            color.0 = lap_time_color(session.lap_invalidated, session.run_state);
        }
    }
}

fn sync_delta(
    session: &GameSession,
    cache: &mut TimingHudCache,
    query: &mut Query<(&mut Text, &mut TextColor), With<DeltaText>>,
) {
    let key = delta_key(session.ghost_delta);
    if cache.delta_centis == Cached::Set(key) {
        return;
    }

    let prev_ahead = match cache.delta_centis {
        Cached::Set(Some((ahead, _))) => Some(ahead),
        _ => None,
    };
    cache.delta_centis = Cached::Set(key);

    if let Ok((mut txt, mut color)) = query.single_mut() {
        if let Some((ahead, centis)) = key {
            txt.0 = format_delta(ahead, centis);
            if prev_ahead != Some(ahead) {
                color.0 = delta_color(ahead);
            }
        } else {
            txt.0.clear();
        }
    }
}

fn set_banner_visible(vis: &mut Visibility, node: &mut Node, visible: bool) {
    *vis = visibility_from_bool(visible);
    node.display = if visible {
        Display::Flex
    } else {
        Display::None
    };
}

fn sync_banners(
    session: &GameSession,
    cache: &mut TimingHudCache,
    visibilities: &mut ParamSet<(
        Query<(&mut Visibility, &mut Node), With<NewBestBanner>>,
        Query<(&mut Visibility, &mut Node), With<LapInvalidBanner>>,
        Query<(&mut Visibility, &mut Node), With<FlyingStartBanner>>,
    )>,
) {
    let new_best_vis = session.new_best_flash_timer > 0.0;
    if cache.new_best_visible != Some(new_best_vis) {
        cache.new_best_visible = Some(new_best_vis);
        if let Ok((mut vis, mut node)) = visibilities.p0().single_mut() {
            set_banner_visible(&mut vis, &mut node, new_best_vis);
        }
    }

    if cache.invalid_banner_visible != Some(session.lap_invalidated) {
        cache.invalid_banner_visible = Some(session.lap_invalidated);
        if let Ok((mut vis, mut node)) = visibilities.p1().single_mut() {
            set_banner_visible(&mut vis, &mut node, session.lap_invalidated);
        }
    }

    let flying_start_vis = session.run_state == RunState::RunUp;
    if cache.flying_start_visible != Some(flying_start_vis) {
        cache.flying_start_visible = Some(flying_start_vis);
        if let Ok((mut vis, mut node)) = visibilities.p2().single_mut() {
            set_banner_visible(&mut vis, &mut node, flying_start_vis);
        }
    }
}

/// Synchronizes the top-left timing card and floating status banners.
pub fn sync_timing_hud_system(
    session: Res<SimSessionResource>,
    mut cache: Local<TimingHudCache>,
    mut texts: ParamSet<(
        Query<(&mut Text, &mut TextColor), With<LapTimeText>>,
        Query<&mut Text, With<BestTimeText>>,
        Query<(&mut Text, &mut TextColor), With<LastTimeText>>,
        Query<(&mut Text, &mut TextColor), With<DeltaText>>,
    )>,
    mut visibilities: ParamSet<(
        Query<(&mut Visibility, &mut Node), With<NewBestBanner>>,
        Query<(&mut Visibility, &mut Node), With<LapInvalidBanner>>,
        Query<(&mut Visibility, &mut Node), With<FlyingStartBanner>>,
    )>,
) {
    let session = &session.0;
    sync_lap_time(session, &mut cache, &mut texts.p0());
    {
        let mut p1 = texts.p1();
        let best_ms = session.best_lap_time().map(to_ms);
        if cache.best_time_ms != Cached::Set(best_ms) {
            cache.best_time_ms = Cached::Set(best_ms);
            if let Ok(mut txt) = p1.single_mut() {
                txt.0 = match best_ms {
                    Some(ms) => format!("BEST  {}", format_ms(ms)),
                    None => "BEST  --:--.---".to_string(),
                };
            }
        }
    }
    sync_last_time(session, &mut cache, &mut texts.p2());
    sync_delta(session, &mut cache, &mut texts.p3());
    sync_banners(session, &mut cache, &mut visibilities);
}

fn sync_last_time(
    session: &GameSession,
    cache: &mut TimingHudCache,
    query: &mut Query<(&mut Text, &mut TextColor), With<LastTimeText>>,
) {
    let last_ms = session.last_lap_time.map(to_ms);
    if cache.last_time_ms == Cached::Set(last_ms)
        && cache.last_lap_invalidated == Some(session.last_lap_invalidated)
    {
        return;
    }

    cache.last_time_ms = Cached::Set(last_ms);
    cache.last_lap_invalidated = Some(session.last_lap_invalidated);
    if let Ok((mut txt, mut color)) = query.single_mut() {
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

#[cfg(test)]
mod tests {
    use super::*;
    use sim::Track;

    #[test]
    fn format_ms_and_delta_format_correctly() {
        assert_eq!(to_ms(-1.5), 0);
        assert_eq!(to_ms(62.345), 62_345);
        assert_eq!(format_ms(62_345), "01:02.345");
        assert_eq!(delta_key(Some(-0.424)), Some((true, 42)));
        assert_eq!(delta_key(Some(1.256)), Some((false, 126)));
        assert_eq!(format_delta(true, 42), "-0.42s");
        assert_eq!(format_delta(false, 126), "+1.26s");
    }

    #[test]
    fn lap_time_bucket_and_colors_match_state() {
        assert_eq!(lap_time_bucket(100, RunState::Ready), 100);
        assert_eq!(lap_time_bucket(100, RunState::Racing), 4);
        assert_eq!(
            lap_time_color(true, RunState::Racing),
            Color::srgb(0.98, 0.28, 0.24)
        );
        assert_eq!(
            lap_time_color(false, RunState::RunUp),
            Color::srgb(0.62, 0.68, 0.76)
        );
        assert_eq!(lap_time_color(false, RunState::Racing), Color::WHITE);
    }

    #[test]
    fn sync_timing_updates_card_and_banners_across_states() {
        let mut world = World::new();
        let track = Track::stuttgart_cup_ring();
        let mut session = GameSession::new(track.clone(), None);
        session.run_state = RunState::RunUp;
        session.lap_invalidated = true;
        session.last_lap_invalidated = true;
        session.new_best_flash_timer = 1.0;
        session.ghost_delta = Some(-0.55);
        world.insert_resource(SimSessionResource(session));

        let mut spawn_sched = Schedule::default();
        spawn_sched.add_systems(move |mut commands: Commands| {
            spawn_timing_hud(&mut commands, &track);
        });
        spawn_sched.run(&mut world);

        let mut update_sched = Schedule::default();
        update_sched.add_systems(sync_timing_hud_system);
        update_sched.run(&mut world);

        let delta = world
            .query_filtered::<&Text, With<DeltaText>>()
            .single(&world)
            .unwrap();
        assert_eq!(delta.0, "-0.55s");
        let last = world
            .query_filtered::<&Text, With<LastTimeText>>()
            .single(&world)
            .unwrap();
        assert_eq!(last.0, "LAST  INVALID");
        let invalid_vis = world
            .query_filtered::<&Visibility, With<LapInvalidBanner>>()
            .single(&world)
            .unwrap();
        assert_eq!(*invalid_vis, Visibility::Inherited);
        let flying_vis = world
            .query_filtered::<&Visibility, With<FlyingStartBanner>>()
            .single(&world)
            .unwrap();
        assert_eq!(*flying_vis, Visibility::Inherited);
        let best_vis = world
            .query_filtered::<&Visibility, With<NewBestBanner>>()
            .single(&world)
            .unwrap();
        assert_eq!(*best_vis, Visibility::Inherited);
    }
}
