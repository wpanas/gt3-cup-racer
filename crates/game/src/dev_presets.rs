use std::path::PathBuf;
use std::time::SystemTime;

use bevy::prelude::*;
use sim::presets::DEFAULT_HANDLING_PRESETS_PATH;
use sim::{GameSession, HandlingPreset, HandlingPresetCollection, RunState};

use crate::SimSessionResource;

const HOT_RELOAD_POLL_INTERVAL_SECS: f32 = 0.25;
const RELOAD_FLASH_SECS: f32 = 2.5;

#[derive(Resource)]
pub struct DevHandlingPresets {
    pub collection: HandlingPresetCollection,
    pub active_index: usize,
    pub lap_used_non_stock: bool,
    pub drawer_open: bool,
    pub reload_flash_timer: f32,
    pub reload_error: Option<String>,
    watch_path: Option<PathBuf>,
    last_modified: Option<SystemTime>,
    poll_timer: f32,
}

impl DevHandlingPresets {
    pub fn load_default() -> Self {
        let collection = HandlingPresetCollection::load_default_or_disk();
        let (watch_path, last_modified) = if cfg!(not(target_arch = "wasm32")) {
            let p = PathBuf::from(DEFAULT_HANDLING_PRESETS_PATH);
            let mtime = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
            (Some(p), mtime)
        } else {
            (None, None)
        };

        let active_index = collection.find("stock").map_or(0, |(i, _)| i);
        let lap_used_non_stock =
            !HandlingPresetCollection::is_stock_id(&collection.presets[active_index].id);

        Self {
            collection,
            active_index,
            lap_used_non_stock,
            drawer_open: false,
            reload_flash_timer: 0.0,
            reload_error: None,
            watch_path,
            last_modified,
            poll_timer: 0.0,
        }
    }

    pub fn active(&self) -> &HandlingPreset {
        &self.collection.presets[self.active_index.min(self.collection.presets.len() - 1)]
    }

    pub fn is_pb_save_allowed(&self) -> bool {
        !self.lap_used_non_stock && HandlingPresetCollection::is_stock_id(&self.active().id)
    }

    pub fn select_index(&mut self, idx: usize, session: &mut GameSession) {
        if idx >= self.collection.presets.len() {
            return;
        }
        self.active_index = idx;
        session.params = self.active().params.clone();
        if !HandlingPresetCollection::is_stock_id(&self.active().id) {
            self.lap_used_non_stock = true;
        } else if session.run_state != RunState::Racing {
            self.lap_used_non_stock = false;
        }
    }

    pub fn cycle(&mut self, delta: isize, session: &mut GameSession) {
        let len = self.collection.presets.len() as isize;
        if len <= 0 {
            return;
        }
        let next = ((self.active_index as isize + delta).rem_euclid(len)) as usize;
        self.select_index(next, session);
    }

    pub fn select_by_query(
        &mut self,
        query: &str,
        session: &mut GameSession,
    ) -> Result<(), String> {
        let Some((idx, _)) = self.collection.find(query) else {
            let available: Vec<&str> = self
                .collection
                .presets
                .iter()
                .map(|p| p.id.as_str())
                .collect();
            return Err(format!(
                "Unknown preset '{query}'. Available: {}",
                available.join(", ")
            ));
        };
        self.select_index(idx, session);
        Ok(())
    }

    pub fn on_lap_reset(&mut self) {
        self.lap_used_non_stock = !HandlingPresetCollection::is_stock_id(&self.active().id);
    }
}

#[derive(Component)]
pub struct DevPresetBadgeTitleText;

#[derive(Component)]
pub struct DevPresetBadgeStatusText;

#[derive(Component)]
pub struct DevPresetDrawer;

#[derive(Component)]
pub struct DevPresetDrawerListText;

#[derive(Component)]
pub struct DevPresetDrawerParamsText;

#[derive(Default)]
pub struct DevPresetHudCache {
    title: Option<String>,
    status: Option<(String, Color)>,
    drawer_open: Option<bool>,
    list_text: Option<String>,
    params_text: Option<String>,
}

pub fn handle_dev_preset_input_system(
    keys: Res<ButtonInput<KeyCode>>,
    mut presets: ResMut<DevHandlingPresets>,
    mut session: ResMut<SimSessionResource>,
) {
    let digit_keys = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ];
    for (idx, key) in digit_keys.iter().enumerate() {
        if keys.just_pressed(*key) && idx < presets.collection.presets.len() {
            presets.select_index(idx, &mut session.0);
        }
    }

    if keys.just_pressed(KeyCode::BracketLeft) {
        presets.cycle(-1, &mut session.0);
    }
    if keys.just_pressed(KeyCode::BracketRight) {
        presets.cycle(1, &mut session.0);
    }
    if keys.just_pressed(KeyCode::Tab) || keys.just_pressed(KeyCode::F2) {
        presets.drawer_open = !presets.drawer_open;
    }
}

pub fn poll_dev_presets_hot_reload_system(
    time: Res<Time>,
    mut presets: ResMut<DevHandlingPresets>,
    mut session: ResMut<SimSessionResource>,
) {
    if presets.reload_flash_timer > 0.0 {
        presets.reload_flash_timer = (presets.reload_flash_timer - time.delta_secs()).max(0.0);
    }

    let Some(path) = presets.watch_path.clone() else {
        return;
    };

    presets.poll_timer += time.delta_secs();
    if presets.poll_timer < HOT_RELOAD_POLL_INTERVAL_SECS {
        return;
    }
    presets.poll_timer = 0.0;

    let Ok(meta) = std::fs::metadata(&path) else {
        return;
    };
    let Ok(modified) = meta.modified() else {
        return;
    };
    if presets.last_modified == Some(modified) {
        return;
    }
    presets.last_modified = Some(modified);

    let prev_id = presets.active().id.clone();
    match HandlingPresetCollection::load_from_path(&path) {
        Ok(collection) => {
            let next_idx = collection.find(&prev_id).map_or(0, |(i, _)| i);
            presets.collection = collection;
            presets.reload_error = None;
            presets.reload_flash_timer = RELOAD_FLASH_SECS;
            presets.select_index(next_idx, &mut session.0);
        }
        Err(err) => {
            presets.reload_error = Some(err);
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
)]
pub fn spawn_dev_preset_hud(commands: &mut Commands, presets: &DevHandlingPresets) {
    let panel_bg = BackgroundColor(Color::srgba(0.03, 0.05, 0.09, 0.86));
    let subtle_border = Color::srgba(1.0, 1.0, 1.0, 0.14);
    let accent_amber = Color::srgb(0.96, 0.72, 0.18);
    let subtle_text = Color::srgb(0.68, 0.75, 0.84);

    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(62.0),
            right: Val::Px(18.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            row_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|col| {
            // Always-visible compact dev badge.
            col.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(2.0),
                    border: UiRect {
                        left: Val::Px(3.0),
                        top: Val::Px(1.0),
                        right: Val::Px(1.0),
                        bottom: Val::Px(1.0),
                    },
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                BorderColor {
                    left: accent_amber,
                    top: subtle_border,
                    right: subtle_border,
                    bottom: subtle_border,
                },
                panel_bg,
            ))
            .with_children(|badge| {
                badge
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(10.0),
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            DevPresetBadgeTitleText,
                            Text::new(format_badge_title(presets)),
                            TextFont {
                                font_size: FontSize::Px(13.0),
                                ..default()
                            },
                            TextColor(Color::WHITE),
                        ));
                        let (status_str, status_color) = format_badge_status(presets);
                        row.spawn((
                            DevPresetBadgeStatusText,
                            Text::new(status_str),
                            TextFont {
                                font_size: FontSize::Px(11.0),
                                ..default()
                            },
                            TextColor(status_color),
                        ));
                    });
                badge.spawn((
                    Text::new("[1-3] / [ ] Switch  |  [Tab] Details"),
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(subtle_text),
                ));
            });

            // Collapsible detail drawer (toggled with Tab / F2).
            col.spawn((
                DevPresetDrawer,
                Node {
                    width: Val::Px(320.0),
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(10.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                BorderColor::all(subtle_border),
                panel_bg,
                if presets.drawer_open {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
            ))
            .with_children(|drawer| {
                drawer.spawn((
                    DevPresetDrawerListText,
                    Text::new(format_drawer_list(presets)),
                    TextFont {
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
                drawer.spawn((
                    DevPresetDrawerParamsText,
                    Text::new(format_drawer_params(presets)),
                    TextFont {
                        font_size: FontSize::Px(11.5),
                        ..default()
                    },
                    TextColor(subtle_text),
                ));
                drawer.spawn((
                    Text::new(format!("Edit {DEFAULT_HANDLING_PRESETS_PATH} to live-tune")),
                    TextFont {
                        font_size: FontSize::Px(10.5),
                        ..default()
                    },
                    TextColor(accent_amber),
                ));
            });
        });
}

pub fn sync_dev_preset_hud_system(
    presets: Res<DevHandlingPresets>,
    mut cache: Local<DevPresetHudCache>,
    mut title_q: Query<&mut Text, With<DevPresetBadgeTitleText>>,
    mut status_q: Query<
        (&mut Text, &mut TextColor),
        (
            With<DevPresetBadgeStatusText>,
            Without<DevPresetBadgeTitleText>,
        ),
    >,
    mut drawer_q: Query<&mut Visibility, With<DevPresetDrawer>>,
    mut list_q: Query<
        &mut Text,
        (
            With<DevPresetDrawerListText>,
            Without<DevPresetBadgeTitleText>,
            Without<DevPresetBadgeStatusText>,
        ),
    >,
    mut params_q: Query<
        &mut Text,
        (
            With<DevPresetDrawerParamsText>,
            Without<DevPresetBadgeTitleText>,
            Without<DevPresetBadgeStatusText>,
            Without<DevPresetDrawerListText>,
        ),
    >,
) {
    let title = format_badge_title(&presets);
    if cache.title.as_ref() != Some(&title) {
        for mut t in &mut title_q {
            t.0.clone_from(&title);
        }
        cache.title = Some(title);
    }

    let status = format_badge_status(&presets);
    if cache.status.as_ref() != Some(&status) {
        for (mut t, mut c) in &mut status_q {
            t.0.clone_from(&status.0);
            c.0 = status.1;
        }
        cache.status = Some(status);
    }

    if cache.drawer_open != Some(presets.drawer_open) {
        let vis = if presets.drawer_open {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        for mut v in &mut drawer_q {
            v.set_if_neq(vis);
        }
        cache.drawer_open = Some(presets.drawer_open);
    }

    if presets.drawer_open {
        let list_text = format_drawer_list(&presets);
        if cache.list_text.as_ref() != Some(&list_text) {
            for mut t in &mut list_q {
                t.0.clone_from(&list_text);
            }
            cache.list_text = Some(list_text);
        }

        let params_text = format_drawer_params(&presets);
        if cache.params_text.as_ref() != Some(&params_text) {
            for mut t in &mut params_q {
                t.0.clone_from(&params_text);
            }
            cache.params_text = Some(params_text);
        }
    }
}

fn format_badge_title(presets: &DevHandlingPresets) -> String {
    let idx = presets.active_index + 1;
    let total = presets.collection.presets.len();
    format!("DEV [{idx}/{total}] {}", presets.active().name)
}

fn format_badge_status(presets: &DevHandlingPresets) -> (String, Color) {
    if presets.reload_error.is_some() {
        return ("JSON ERR".to_string(), Color::srgb(0.98, 0.30, 0.26));
    }
    if presets.reload_flash_timer > 0.0 {
        return ("RELOADED".to_string(), Color::srgb(0.28, 0.92, 0.48));
    }
    if !presets.is_pb_save_allowed() {
        return ("PB OFF".to_string(), Color::srgb(0.96, 0.72, 0.18));
    }
    ("PB ON".to_string(), Color::srgb(0.50, 0.78, 0.62))
}

fn format_drawer_list(presets: &DevHandlingPresets) -> String {
    let mut lines = Vec::with_capacity(presets.collection.presets.len());
    for (i, p) in presets.collection.presets.iter().enumerate() {
        let marker = if i == presets.active_index { ">" } else { " " };
        lines.push(format!("{marker} [{}] {}", i + 1, p.name));
    }
    lines.join("\n")
}

fn format_drawer_params(presets: &DevHandlingPresets) -> String {
    let active = presets.active();
    let p = &active.params;
    let mut text = format!(
        "{}\n\nSteer lock: {:.2} rad | Hi-spd: {:.3} | Rate: {:.1}\nGrip F/R: {:.2} / {:.2} | Post-peak: {:.2}\nAero DF: {:.1} | Yaw I: {:.0} | Damp: {:.2}\nBrake bias: {:.2} | CS assist: {:.1}",
        active.description,
        p.max_steer_angle,
        p.high_speed_steer_factor,
        p.steer_rate,
        p.lateral_grip_front,
        p.lateral_grip_rear,
        p.post_peak_grip_ratio,
        p.aero_downforce,
        p.yaw_inertia,
        p.yaw_damping,
        p.brake_bias_front,
        p.countersteer_assist,
    );
    if let Some(ref err) = presets.reload_error {
        text.push_str("\n\nReload error: ");
        text.push_str(err);
    }
    text
}
