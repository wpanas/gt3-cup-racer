//! Bevy UI title and track card overlays for `record_proof` showcase clips.

use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;

use crate::cli::{OverlayConfig, OverlayStyle};
use crate::scenario::ProofDriver;

const FADE_SECS: f32 = 0.45;

#[derive(Resource, Clone)]
pub(crate) struct ShowcaseOverlay {
    pub(crate) title: String,
    pub(crate) subtitle: Option<String>,
    pub(crate) style: OverlayStyle,
    pub(crate) icon: Option<PathBuf>,
    pub(crate) duration: f32,
    pub(crate) elapsed: f32,
    pub(crate) height_px: u32,
}

impl ShowcaseOverlay {
    pub(crate) fn from_config(cfg: &OverlayConfig, duration: f32, height_px: u32) -> Self {
        Self {
            title: cfg.title.clone(),
            subtitle: cfg.subtitle.clone(),
            style: cfg.style,
            icon: cfg.icon.clone(),
            duration,
            elapsed: 0.0,
            height_px,
        }
    }
}

#[derive(Component)]
pub(crate) struct ShowcaseOverlayRoot;

#[derive(Component)]
pub(crate) struct OverlayBgAlpha(f32);

#[derive(Component)]
pub(crate) struct OverlayTextAlpha(f32);

#[derive(Component)]
pub(crate) struct OverlayImageAlpha(f32);

/// Computes smooth `[0.0, 1.0]` fade-in / fade-out envelope for an overlay.
pub(crate) fn compute_overlay_alpha(elapsed: f32, duration: f32) -> f32 {
    if duration <= 0.0 || elapsed < 0.0 || elapsed > duration {
        return 0.0;
    }
    let fade = FADE_SECS.min(duration * 0.45).max(0.01);
    let fade_in = (elapsed / fade).clamp(0.0, 1.0);
    let fade_out = ((duration - elapsed) / fade).clamp(0.0, 1.0);
    let t = fade_in.min(fade_out);
    t * t * (3.0 - 2.0 * t)
}

fn load_overlay_icon(path: &Path, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(err) => {
            eprintln!(
                "[record-proof] Warning: failed to read overlay icon {}: {err}",
                path.display()
            );
            return None;
        }
    };
    match Image::from_buffer(
        &bytes,
        ImageType::Extension("jpg"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::default(),
        RenderAssetUsages::RENDER_WORLD,
    ) {
        Ok(img) => Some(images.add(img)),
        Err(err) => {
            eprintln!(
                "[record-proof] Warning: failed to decode overlay icon {}: {err}",
                path.display()
            );
            None
        }
    }
}

pub(crate) fn spawn_showcase_overlay(
    mut commands: Commands,
    overlay: Res<ShowcaseOverlay>,
    mut images: ResMut<Assets<Image>>,
) {
    let scale = (overlay.height_px as f32 / 1080.0).clamp(0.6, 1.25);
    let initial_alpha = compute_overlay_alpha(overlay.elapsed, overlay.duration);
    let icon_handle = overlay
        .icon
        .as_deref()
        .and_then(|p| load_overlay_icon(p, &mut images));

    match overlay.style {
        OverlayStyle::Center => {
            spawn_center_card(&mut commands, &overlay, icon_handle, scale, initial_alpha);
        }
        OverlayStyle::LowerThird => {
            spawn_lower_third_card(&mut commands, &overlay, scale, initial_alpha);
        }
    }
}

fn spawn_card_text_column(
    parent: &mut ChildSpawnerCommands,
    overlay: &ShowcaseOverlay,
    scale: f32,
    alpha: f32,
    has_icon: bool,
) {
    let accent_alpha = 0.95;
    let title_alpha = 0.98;
    let sub_alpha = 0.88;
    let align = if has_icon {
        AlignItems::FlexStart
    } else {
        AlignItems::Center
    };
    let title_size = if has_icon { 54.0 } else { 56.0 };
    let sub_size = if has_icon { 21.0 } else { 22.0 };
    let accent_w = if has_icon { 56.0 } else { 72.0 };

    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: align,
            row_gap: Val::Px(10.0 * scale),
            ..default()
        })
        .with_children(|col| {
            col.spawn((
                BackgroundColor(Color::srgba(0.92, 0.16, 0.16, accent_alpha * alpha)),
                OverlayBgAlpha(accent_alpha),
                Node {
                    width: Val::Px(accent_w * scale),
                    height: Val::Px(4.0 * scale),
                    margin: UiRect::bottom(Val::Px(2.0 * scale)),
                    ..default()
                },
            ));
            col.spawn((
                Text::new(overlay.title.clone()),
                TextFont {
                    font_size: FontSize::Px(title_size * scale),
                    ..default()
                },
                TextColor(Color::srgba(0.97, 0.98, 1.0, title_alpha * alpha)),
                OverlayTextAlpha(title_alpha),
            ));
            if let Some(ref sub) = overlay.subtitle {
                col.spawn((
                    Text::new(sub.clone()),
                    TextFont {
                        font_size: FontSize::Px(sub_size * scale),
                        ..default()
                    },
                    TextColor(Color::srgba(0.84, 0.88, 0.94, sub_alpha * alpha)),
                    OverlayTextAlpha(sub_alpha),
                ));
            }
        });
}

fn spawn_center_card(
    commands: &mut Commands,
    overlay: &ShowcaseOverlay,
    icon_handle: Option<Handle<Image>>,
    scale: f32,
    alpha: f32,
) {
    let card_alpha = 0.74;
    let has_icon = icon_handle.is_some();
    let pad_x = if has_icon { 40.0 } else { 48.0 };
    let pad_y = if has_icon { 26.0 } else { 28.0 };

    commands
        .spawn((
            ShowcaseOverlayRoot,
            GlobalZIndex(200),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((
                BackgroundColor(Color::srgba(0.03, 0.04, 0.07, card_alpha * alpha)),
                OverlayBgAlpha(card_alpha),
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(pad_x * scale), Val::Px(pad_y * scale)),
                    column_gap: Val::Px(28.0 * scale),
                    border_radius: BorderRadius::all(Val::Px(10.0 * scale)),
                    ..default()
                },
            ))
            .with_children(|card| {
                if let Some(handle) = icon_handle {
                    card.spawn((
                        ImageNode::new(handle).with_color(Color::srgba(1.0, 1.0, 1.0, alpha)),
                        OverlayImageAlpha(1.0),
                        Node {
                            width: Val::Px(108.0 * scale),
                            height: Val::Px(108.0 * scale),
                            border_radius: BorderRadius::all(Val::Px(14.0 * scale)),
                            ..default()
                        },
                    ));
                }
                spawn_card_text_column(card, overlay, scale, alpha, has_icon);
            });
        });
}

fn spawn_lower_third_card(
    commands: &mut Commands,
    overlay: &ShowcaseOverlay,
    scale: f32,
    alpha: f32,
) {
    let card_alpha = 0.78;
    let accent_alpha = 0.95;
    let title_alpha = 0.98;
    let sub_alpha = 0.88;

    commands
        .spawn((
            ShowcaseOverlayRoot,
            GlobalZIndex(200),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(48.0 * scale),
                bottom: Val::Px(48.0 * scale),
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((
                BackgroundColor(Color::srgba(0.03, 0.04, 0.07, card_alpha * alpha)),
                OverlayBgAlpha(card_alpha),
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Stretch,
                    padding: UiRect::axes(Val::Px(22.0 * scale), Val::Px(14.0 * scale)),
                    column_gap: Val::Px(16.0 * scale),
                    border_radius: BorderRadius::all(Val::Px(6.0 * scale)),
                    ..default()
                },
            ))
            .with_children(|card| {
                card.spawn((
                    BackgroundColor(Color::srgba(0.92, 0.16, 0.16, accent_alpha * alpha)),
                    OverlayBgAlpha(accent_alpha),
                    Node {
                        width: Val::Px(4.0 * scale),
                        ..default()
                    },
                ));
                card.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(4.0 * scale),
                    ..default()
                })
                .with_children(|col| {
                    col.spawn((
                        Text::new(overlay.title.clone()),
                        TextFont {
                            font_size: FontSize::Px(30.0 * scale),
                            ..default()
                        },
                        TextColor(Color::srgba(0.97, 0.98, 1.0, title_alpha * alpha)),
                        OverlayTextAlpha(title_alpha),
                    ));
                    if let Some(ref sub) = overlay.subtitle {
                        col.spawn((
                            Text::new(sub.clone()),
                            TextFont {
                                font_size: FontSize::Px(16.0 * scale),
                                ..default()
                            },
                            TextColor(Color::srgba(0.84, 0.88, 0.94, sub_alpha * alpha)),
                            OverlayTextAlpha(sub_alpha),
                        ));
                    }
                });
            });
        });
}

pub(crate) fn update_showcase_overlay(
    time: Res<Time>,
    driver: Res<ProofDriver>,
    mut overlay: ResMut<ShowcaseOverlay>,
    mut bg_query: Query<(&mut BackgroundColor, &OverlayBgAlpha)>,
    mut text_query: Query<(&mut TextColor, &OverlayTextAlpha)>,
    mut img_query: Query<(&mut ImageNode, &OverlayImageAlpha)>,
) {
    if driver.sim_active {
        overlay.elapsed += time.delta_secs();
    }
    let alpha = compute_overlay_alpha(overlay.elapsed, overlay.duration);
    for (mut bg, base) in &mut bg_query {
        bg.0.set_alpha(base.0 * alpha);
    }
    for (mut tc, base) in &mut text_query {
        tc.0.set_alpha(base.0 * alpha);
    }
    for (mut img, base) in &mut img_query {
        img.color.set_alpha(base.0 * alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_alpha_fades_in_holds_and_fades_out() {
        assert_eq!(compute_overlay_alpha(0.0, 4.0), 0.0);
        assert_eq!(compute_overlay_alpha(-0.1, 4.0), 0.0);
        assert!((compute_overlay_alpha(2.0, 4.0) - 1.0).abs() < 1e-5);
        assert!(compute_overlay_alpha(0.2, 4.0) > 0.0 && compute_overlay_alpha(0.2, 4.0) < 1.0);
        assert!(compute_overlay_alpha(3.8, 4.0) > 0.0 && compute_overlay_alpha(3.8, 4.0) < 1.0);
        assert_eq!(compute_overlay_alpha(4.0, 4.0), 0.0);
        assert_eq!(compute_overlay_alpha(4.5, 4.0), 0.0);
    }

    #[test]
    fn overlay_alpha_handles_short_and_zero_durations() {
        assert_eq!(compute_overlay_alpha(0.0, 0.0), 0.0);
        let mid = compute_overlay_alpha(0.2, 0.4);
        assert!((mid - 1.0).abs() < 1e-5);
    }
}
