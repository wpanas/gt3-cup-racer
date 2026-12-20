use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use sim::{GameSession, RunState, Track};

use crate::camera::CameraPreset;

pub const RPM_LED_COUNT: usize = 14;
const MINIMAP_SIZE_PX: usize = 160;
const MINIMAP_PADDING_PX: f32 = 16.0;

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
pub struct RpmLedSegment(pub u8);

#[derive(Component)]
pub struct SlipBarFill;

#[derive(Component)]
pub struct ThrottleBarFill;

#[derive(Component)]
pub struct BrakeBarFill;

#[derive(Component)]
pub struct MinimapPlayerDot;

#[derive(Component)]
pub struct MinimapGhostDot;

/// Maps 2D world `(x, z)` positions onto `size_px x size_px` minimap pixel coordinates.
#[derive(Resource, Clone, Copy, Debug)]
pub struct MinimapProjection {
    pub center_x: f32,
    pub center_z: f32,
    pub scale: f32,
    pub size_px: f32,
}

impl MinimapProjection {
    pub fn from_track(track: &Track, size_px: f32, padding_px: f32) -> Self {
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_z = f32::INFINITY;
        let mut max_z = f32::NEG_INFINITY;
        for s in &track.samples {
            min_x = min_x.min(s.pos.x);
            max_x = max_x.max(s.pos.x);
            min_z = min_z.min(s.pos.y);
            max_z = max_z.max(s.pos.y);
        }
        if !min_x.is_finite() {
            return Self {
                center_x: 0.0,
                center_z: 0.0,
                scale: 1.0,
                size_px,
            };
        }
        let span_x = (max_x - min_x).max(1.0);
        let span_z = (max_z - min_z).max(1.0);
        let usable = (size_px - padding_px * 2.0).max(16.0);
        Self {
            center_x: f32::midpoint(min_x, max_x),
            center_z: f32::midpoint(min_z, max_z),
            scale: usable / span_x.max(span_z),
            size_px,
        }
    }

    pub fn world_to_px(&self, world_pos: Vec2) -> Vec2 {
        Vec2::new(
            self.size_px * 0.5 + (world_pos.x - self.center_x) * self.scale,
            self.size_px * 0.5 + (world_pos.y - self.center_z) * self.scale,
        )
    }
}

#[derive(Component)]
pub struct StartPromptOverlay;

#[derive(Component)]
pub struct FlyingStartBanner;

#[derive(Component)]
pub struct CameraPresetText;

#[derive(Component)]
pub struct MuteHintText;

#[derive(Default, PartialEq)]
enum Cached<T> {
    #[default]
    Unset,
    Set(T),
}

#[derive(Resource, Default)]
pub struct HudCache {
    lap_time_bucket: Option<u64>,
    best_time_ms: Cached<Option<u64>>,
    last_time_ms: Cached<Option<u64>>,
    delta_centis: Cached<Option<(bool, u32)>>,
    gear: Option<u8>,
    speed_kmh: Option<i32>,
    camera_preset: Option<CameraPreset>,
    muted: Option<bool>,
    rpm_lit_leds: Option<u8>,
    rpm_shift_flash: Option<bool>,
    slip_pct_half: Option<u16>,
    slip_hot: Option<bool>,
    throttle_pct_half: Option<u16>,
    braking: Option<bool>,
    new_best_visible: Option<bool>,
    lap_invalidated: Option<bool>,
    last_lap_invalidated: Option<bool>,
    start_prompt_visible: Option<bool>,
    flying_start_visible: Option<bool>,
    run_state: Option<RunState>,
    player_dot_half_px: Option<(i16, i16)>,
    ghost_dot_half_px: Cached<Option<(i16, i16)>>,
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

fn dist_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq < 1e-6 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Renders an anti-aliased RGBA minimap of `track` with a highlighted Start/Finish marker.
fn build_minimap_image(track: &Track, proj: &MinimapProjection) -> Image {
    let size = MINIMAP_SIZE_PX;
    let mut data = vec![0u8; size * size * 4];
    let n = track.samples.len();
    if n < 2 {
        return Image::new(
            Extent3d {
                width: size as u32,
                height: size as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
    }

    let pts: Vec<Vec2> = track
        .samples
        .iter()
        .map(|s| proj.world_to_px(s.pos))
        .collect();
    let (min_e, max_e) = track.elevation_bounds();
    let elev_span = max_e - min_e;
    let s0_px = pts[0];
    let n0_px = Vec2::new(track.samples[0].normal.x, track.samples[0].normal.y);
    let sf_a = s0_px - n0_px * 4.5;
    let sf_b = s0_px + n0_px * 4.5;

    for y in 0..size {
        for x in 0..size {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let mut min_d = f32::INFINITY;
            let mut best_i = 0usize;
            for i in 0..n {
                let d = dist_to_segment(p, pts[i], pts[(i + 1) % n]);
                if d < min_d {
                    min_d = d;
                    best_i = i;
                }
            }
            let sf_d = dist_to_segment(p, sf_a, sf_b);

            let idx = (y * size + x) * 4;
            if sf_d <= 1.45 {
                let a = ((1.45 - sf_d) / 0.85).clamp(0.0, 1.0);
                data[idx] = 245;
                data[idx + 1] = 52;
                data[idx + 2] = 56;
                data[idx + 3] = (a * 255.0).round() as u8;
            } else if min_d <= 4.3 {
                let ribbon_alpha = ((2.75 - min_d) / 1.1).clamp(0.0, 1.0);
                let casing_alpha = ((4.3 - min_d) / 1.1).clamp(0.0, 1.0);
                // Subtle elevation tint: cool slate-blue at low valleys -> bright warm silver at high crests.
                let elev_t = if elev_span > 0.5 {
                    ((track.samples[best_i].elevation - min_e) / elev_span).clamp(0.0, 1.0)
                } else {
                    0.5
                };
                let tint_r = 152.0 + elev_t * 88.0;
                let tint_g = 178.0 + elev_t * 54.0;
                let tint_b = 216.0 - elev_t * 16.0;
                let r = 12.0 + ribbon_alpha * (tint_r - 12.0);
                let g = 18.0 + ribbon_alpha * (tint_g - 18.0);
                let b = 30.0 + ribbon_alpha * (tint_b - 30.0);
                let alpha = (casing_alpha * 0.78).max(ribbon_alpha * 0.92);
                data[idx] = r.round() as u8;
                data[idx + 1] = g.round() as u8;
                data[idx + 2] = b.round() as u8;
                data[idx + 3] = (alpha * 255.0).round() as u8;
            }
        }
    }

    Image::new(
        Extent3d {
            width: size as u32,
            height: size as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
)]
pub fn spawn_hud(commands: &mut Commands, track: &Track, images: &mut Assets<Image>) {
    let panel_bg = BackgroundColor(Color::srgba(0.03, 0.05, 0.09, 0.84));
    let subtle_border = Color::srgba(1.0, 1.0, 1.0, 0.14);
    let accent_red = Color::srgb(0.92, 0.14, 0.16);
    let subtle_text = Color::srgb(0.68, 0.75, 0.84);

    let minimap_proj =
        MinimapProjection::from_track(track, MINIMAP_SIZE_PX as f32, MINIMAP_PADDING_PX);
    let minimap_handle = images.add(build_minimap_image(track, &minimap_proj));
    let start_dot_px = minimap_proj.world_to_px(track.samples[0].pos);
    commands.insert_resource(minimap_proj);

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

    // Top-left timing & live ghost delta card with crimson broadcast accent bar.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(16.0),
                left: Val::Px(18.0),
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
                left: accent_red,
                top: subtle_border,
                right: subtle_border,
                bottom: subtle_border,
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
        });

    // Floating status banners directly below the top-left timing card (keeps timing card compact).
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(156.0),
            left: Val::Px(18.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|banners| {
            banners.spawn((
                NewBestBanner,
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
                Text::new("FLYING START"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.32, 0.86, 0.98)),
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
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BorderColor::all(subtle_border),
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

    // Bottom-left live circuit minimap card.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(18.0),
                left: Val::Px(18.0),
                width: Val::Px(MINIMAP_SIZE_PX as f32 + 12.0),
                height: Val::Px(MINIMAP_SIZE_PX as f32 + 12.0),
                padding: UiRect::all(Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BorderColor::all(subtle_border),
            panel_bg,
        ))
        .with_children(|card| {
            card.spawn((
                Node {
                    width: Val::Px(MINIMAP_SIZE_PX as f32),
                    height: Val::Px(MINIMAP_SIZE_PX as f32),
                    ..default()
                },
                ImageNode::new(minimap_handle),
            ))
            .with_children(|map| {
                map.spawn((
                    MinimapGhostDot,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(start_dot_px.x - 4.0),
                        top: Val::Px(start_dot_px.y - 4.0),
                        width: Val::Px(8.0),
                        height: Val::Px(8.0),
                        border_radius: BorderRadius::all(Val::Px(4.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.18, 0.92, 1.0)),
                    Visibility::Hidden,
                ));
                map.spawn((
                    MinimapPlayerDot,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(start_dot_px.x - 5.0),
                        top: Val::Px(start_dot_px.y - 5.0),
                        width: Val::Px(10.0),
                        height: Val::Px(10.0),
                        border: UiRect::all(Val::Px(1.5)),
                        border_radius: BorderRadius::all(Val::Px(5.0)),
                        ..default()
                    },
                    BorderColor::all(Color::WHITE),
                    BackgroundColor(Color::srgb(0.96, 0.18, 0.18)),
                ));
            });
        });

    // Bottom-right GT3 Cup telemetry cluster (Gear, KM/H, 14-LED shift bar, Rear Slip bar).
    commands
        .spawn((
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
            BorderColor::all(subtle_border),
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

            // 14-segment LED shift-light RPM strip
            box_col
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

            // Live Throttle & Brake pedal telemetry bars
            box_col
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|pedals| {
                    pedals.spawn((
                        Text::new("THR"),
                        TextFont {
                            font_size: FontSize::Px(10.0),
                            ..default()
                        },
                        TextColor(subtle_text),
                    ));
                    pedals
                        .spawn((
                            Node {
                                flex_grow: 1.0,
                                height: Val::Px(4.0),
                                border_radius: BorderRadius::all(Val::Px(2.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.12)),
                        ))
                        .with_children(|track| {
                            track.spawn((
                                ThrottleBarFill,
                                Node {
                                    width: Val::Percent(0.0),
                                    height: Val::Percent(100.0),
                                    border_radius: BorderRadius::all(Val::Px(2.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.18, 0.90, 0.46)),
                            ));
                        });
                    pedals.spawn((
                        Text::new("BRK"),
                        TextFont {
                            font_size: FontSize::Px(10.0),
                            ..default()
                        },
                        TextColor(subtle_text),
                    ));
                    pedals
                        .spawn((
                            Node {
                                flex_grow: 1.0,
                                height: Val::Px(4.0),
                                border_radius: BorderRadius::all(Val::Px(2.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.12)),
                        ))
                        .with_children(|track| {
                            track.spawn((
                                BrakeBarFill,
                                Node {
                                    width: Val::Percent(0.0),
                                    height: Val::Percent(100.0),
                                    border_radius: BorderRadius::all(Val::Px(2.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.96, 0.20, 0.18)),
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
                        Text::new(
                            "A / D Steer   •   S Brake   •   C Camera   •   M Mute   •   R Restart",
                        ),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(subtle_text),
                    ));
                });
        });
}

#[expect(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
)]
pub fn update_hud(
    session: &GameSession,
    camera_preset: CameraPreset,
    muted: bool,
    minimap_proj: Option<&MinimapProjection>,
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
    mut leds_and_bars: ParamSet<(
        Query<(&RpmLedSegment, &mut BackgroundColor)>,
        Query<(&mut Node, &mut BackgroundColor), With<SlipBarFill>>,
        Query<&mut Node, With<MinimapPlayerDot>>,
        Query<(&mut Node, &mut Visibility), With<MinimapGhostDot>>,
        Query<&mut Node, With<ThrottleBarFill>>,
        Query<&mut Node, With<BrakeBarFill>>,
    )>,
    mut visibilities: ParamSet<(
        Query<&mut Visibility, (With<NewBestBanner>, Without<MinimapGhostDot>)>,
        Query<&mut Visibility, (With<StartPromptOverlay>, Without<MinimapGhostDot>)>,
        Query<&mut Visibility, (With<LapInvalidBanner>, Without<MinimapGhostDot>)>,
        Query<&mut Visibility, (With<FlyingStartBanner>, Without<MinimapGhostDot>)>,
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
        || cache.run_state != Some(session.run_state)
    {
        let prev_invalid = cache.lap_invalidated;
        let prev_run_state = cache.run_state;
        cache.lap_time_bucket = Some(lap_bucket);
        cache.run_state = Some(session.run_state);
        if let Ok((mut txt, mut color)) = texts.p0().single_mut() {
            txt.0 = format_ms(lap_ms);
            if prev_invalid != Some(session.lap_invalidated)
                || prev_run_state != Some(session.run_state)
            {
                color.0 = if session.lap_invalidated {
                    Color::srgb(0.98, 0.28, 0.24)
                } else if session.run_state != RunState::Racing {
                    Color::srgb(0.62, 0.68, 0.76)
                } else {
                    Color::WHITE
                };
            }
        }
    }

    let best_ms = session.best_lap_time().map(to_ms);
    if cache.best_time_ms != Cached::Set(best_ms) {
        cache.best_time_ms = Cached::Set(best_ms);
        if let Ok(mut txt) = texts.p1().single_mut() {
            txt.0 = match best_ms {
                Some(ms) => format!("BEST  {}", format_ms(ms)),
                None => "BEST  --:--.---".to_string(),
            };
        }
    }

    let last_ms = session.last_lap_time.map(to_ms);
    if cache.last_time_ms != Cached::Set(last_ms)
        || cache.last_lap_invalidated != Some(session.last_lap_invalidated)
    {
        cache.last_time_ms = Cached::Set(last_ms);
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
    if cache.delta_centis != Cached::Set(delta_key) {
        let prev_ahead = match cache.delta_centis {
            Cached::Set(Some((ahead, _))) => Some(ahead),
            _ => None,
        };
        cache.delta_centis = Cached::Set(delta_key);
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
        let pct = ((session.car.rpm - 1800.0) / (8600.0 - 1800.0)).clamp(0.0, 1.0);
        let lit_leds = ((pct * RPM_LED_COUNT as f32).ceil() as u8).clamp(1, RPM_LED_COUNT as u8);
        let shift_flash = pct > 0.92 && (((session.lap_time * 11.0) as u32).is_multiple_of(2));
        if cache.rpm_lit_leds != Some(lit_leds) || cache.rpm_shift_flash != Some(shift_flash) {
            cache.rpm_lit_leds = Some(lit_leds);
            cache.rpm_shift_flash = Some(shift_flash);
            for (seg, mut bg) in leds_and_bars.p0().iter_mut() {
                if seg.0 < lit_leds {
                    bg.0 = if shift_flash && seg.0 >= 10 {
                        Color::srgb(0.68, 0.95, 1.0)
                    } else if seg.0 >= 11 {
                        Color::srgb(0.98, 0.22, 0.20)
                    } else if seg.0 >= 7 {
                        Color::srgb(0.98, 0.76, 0.16)
                    } else {
                        Color::srgb(0.16, 0.90, 0.44)
                    };
                } else {
                    bg.0 = Color::srgba(1.0, 1.0, 1.0, 0.10);
                }
            }
        }
    }

    {
        let slip_pct = (session.car.rear_slip / 1.4).clamp(0.0, 1.0);
        let slip_pct_half = (slip_pct * 200.0).round() as u16;
        let slip_hot = slip_pct > 0.65;
        if cache.slip_pct_half != Some(slip_pct_half) || cache.slip_hot != Some(slip_hot) {
            let mut p1 = leds_and_bars.p1();
            if let Ok((mut node, mut bg)) = p1.single_mut() {
                if cache.slip_pct_half != Some(slip_pct_half) {
                    cache.slip_pct_half = Some(slip_pct_half);
                    node.width = Val::Percent(f32::from(slip_pct_half) * 0.5);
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

    {
        let throttle_half = (session.car.throttle.clamp(0.0, 1.0) * 200.0).round() as u16;
        if cache.throttle_pct_half != Some(throttle_half) {
            cache.throttle_pct_half = Some(throttle_half);
            if let Ok(mut node) = leds_and_bars.p4().single_mut() {
                node.width = Val::Percent(f32::from(throttle_half) * 0.5);
            }
        }
        if cache.braking != Some(session.car.is_braking) {
            cache.braking = Some(session.car.is_braking);
            if let Ok(mut node) = leds_and_bars.p5().single_mut() {
                node.width = Val::Percent(if session.car.is_braking { 100.0 } else { 0.0 });
            }
        }
    }

    if let Some(proj) = minimap_proj {
        let p_px = proj.world_to_px(session.car.pos);
        let p_key = ((p_px.x * 2.0).round() as i16, (p_px.y * 2.0).round() as i16);
        if cache.player_dot_half_px != Some(p_key) {
            cache.player_dot_half_px = Some(p_key);
            if let Ok(mut node) = leds_and_bars.p2().single_mut() {
                node.left = Val::Px(f32::from(p_key.0) * 0.5 - 5.0);
                node.top = Val::Px(f32::from(p_key.1) * 0.5 - 5.0);
            }
        }

        let ghost_key = session.ghost_pose().map(|g| {
            let g_px = proj.world_to_px(Vec2::new(g.x, g.z));
            ((g_px.x * 2.0).round() as i16, (g_px.y * 2.0).round() as i16)
        });
        if cache.ghost_dot_half_px != Cached::Set(ghost_key) {
            cache.ghost_dot_half_px = Cached::Set(ghost_key);
            if let Ok((mut node, mut vis)) = leds_and_bars.p3().single_mut() {
                if let Some(gk) = ghost_key {
                    node.left = Val::Px(f32::from(gk.0) * 0.5 - 4.0);
                    node.top = Val::Px(f32::from(gk.1) * 0.5 - 4.0);
                    *vis = Visibility::Inherited;
                } else {
                    *vis = Visibility::Hidden;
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

    let flying_start_vis = session.run_state == RunState::RunUp;
    if cache.flying_start_visible != Some(flying_start_vis) {
        cache.flying_start_visible = Some(flying_start_vis);
        if let Ok(mut vis) = visibilities.p3().single_mut() {
            *vis = if flying_start_vis {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimap_projection_keeps_all_track_samples_within_padded_bounds() {
        let track = Track::stuttgart_cup_ring();
        let proj =
            MinimapProjection::from_track(&track, MINIMAP_SIZE_PX as f32, MINIMAP_PADDING_PX);
        for s in &track.samples {
            let px = proj.world_to_px(s.pos);
            assert!(
                px.x >= MINIMAP_PADDING_PX - 0.5
                    && px.x <= MINIMAP_SIZE_PX as f32 - MINIMAP_PADDING_PX + 0.5,
                "X out of bounds: {px:?}"
            );
            assert!(
                px.y >= MINIMAP_PADDING_PX - 0.5
                    && px.y <= MINIMAP_SIZE_PX as f32 - MINIMAP_PADDING_PX + 0.5,
                "Y out of bounds: {px:?}"
            );
        }
    }

    #[test]
    fn minimap_image_contains_drawn_track_pixels() {
        let track = Track::stuttgart_cup_ring();
        let proj =
            MinimapProjection::from_track(&track, MINIMAP_SIZE_PX as f32, MINIMAP_PADDING_PX);
        let img = build_minimap_image(&track, &proj);
        let bytes = img.data.as_ref().expect("minimap image bytes");
        let opaque_count = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 200)
            .count();
        assert!(
            opaque_count > 300,
            "Expected visible track ribbon on minimap, got {opaque_count} pixels"
        );
    }

    #[test]
    fn hud_spawn_and_update_schedule_runs_without_query_conflicts() {
        #[derive(Resource)]
        struct TestSession(GameSession);

        fn run_update(
            session: Res<TestSession>,
            proj: Option<Res<MinimapProjection>>,
            mut cache: Local<HudCache>,
            texts: ParamSet<(
                Query<(&mut Text, &mut TextColor), With<LapTimeText>>,
                Query<&mut Text, With<BestTimeText>>,
                Query<(&mut Text, &mut TextColor), With<LastTimeText>>,
                Query<(&mut Text, &mut TextColor), With<DeltaText>>,
                Query<&mut Text, With<GearText>>,
                Query<&mut Text, With<SpeedText>>,
                Query<&mut Text, With<CameraPresetText>>,
                Query<&mut Text, With<MuteHintText>>,
            )>,
            leds_and_bars: ParamSet<(
                Query<(&RpmLedSegment, &mut BackgroundColor)>,
                Query<(&mut Node, &mut BackgroundColor), With<SlipBarFill>>,
                Query<&mut Node, With<MinimapPlayerDot>>,
                Query<(&mut Node, &mut Visibility), With<MinimapGhostDot>>,
                Query<&mut Node, With<ThrottleBarFill>>,
                Query<&mut Node, With<BrakeBarFill>>,
            )>,
            visibilities: ParamSet<(
                Query<&mut Visibility, (With<NewBestBanner>, Without<MinimapGhostDot>)>,
                Query<&mut Visibility, (With<StartPromptOverlay>, Without<MinimapGhostDot>)>,
                Query<&mut Visibility, (With<LapInvalidBanner>, Without<MinimapGhostDot>)>,
                Query<&mut Visibility, (With<FlyingStartBanner>, Without<MinimapGhostDot>)>,
            )>,
        ) {
            update_hud(
                &session.0,
                CameraPreset::Wide,
                false,
                proj.as_deref(),
                &mut cache,
                texts,
                leds_and_bars,
                visibilities,
            );
        }

        let mut world = World::new();
        world.insert_resource(Assets::<Image>::default());
        let track = Track::stuttgart_cup_ring();
        let session = GameSession::new(track.clone(), None);

        let mut spawn_sched = Schedule::default();
        spawn_sched.add_systems(
            move |mut commands: Commands, mut images: ResMut<Assets<Image>>| {
                spawn_hud(&mut commands, &track, &mut images);
            },
        );
        spawn_sched.run(&mut world);

        world.insert_resource(TestSession(session));

        let mut update_sched = Schedule::default();
        update_sched.add_systems(run_update);
        update_sched.run(&mut world);
    }
}
