//! Scrolling track elevation profile HUD strip, grade/camber readout, and shared height palette.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use sim::Track;

use crate::SimSessionResource;

use super::{Cached, PANEL_BG, SUBTLE_BORDER, SUBTLE_TEXT, visibility_from_bool};

pub(super) const PROFILE_WIDTH_PX: usize = 160;
pub(super) const PROFILE_HEIGHT_PX: usize = 48;
pub(super) const LOOKBEHIND_M: f32 = 30.0;
pub(super) const LOOKAHEAD_M: f32 = 250.0;
pub(super) const WINDOW_M: f32 = LOOKBEHIND_M + LOOKAHEAD_M;
const TOP_PAD_PX: f32 = 6.0;
const BOTTOM_PAD_PX: f32 = 5.0;
pub(super) const CAR_X_PX: f32 = (LOOKBEHIND_M / WINDOW_M) * (PROFILE_WIDTH_PX - 1) as f32;

/// Handle to the dynamically updated RGBA elevation-profile strip texture.
#[derive(Resource, Clone)]
pub struct ElevationProfileImage(pub Handle<Image>);

#[derive(Component)]
pub struct ElevationGradeText;

#[derive(Component)]
pub struct ElevationBankBar;

#[derive(Component)]
pub struct ElevationBankText;

#[derive(Component)]
pub struct ElevationPlayerDot;

#[derive(Component)]
pub struct ElevationGhostDot;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CamberState {
    Flat,
    Banked,
    OffCamber,
}

#[derive(Default)]
pub struct ElevationHudCache {
    car_s_half_m: Option<i32>,
    grade_pct: Option<i32>,
    camber_key: Option<(i8, CamberState)>,
    player_y_half_px: Option<i16>,
    ghost_half_px: Cached<Option<(i16, i16)>>,
}

/// Maps normalized elevation `elev_t` in `[0.0, 1.0]` to an `[r, g, b]` color in `0.0..=255.0`:
/// cool blue-cyan valleys -> crisp silver mid-elevation -> warm amber-gold crests.
pub(super) fn elevation_palette_rgb(elev_t: f32) -> [f32; 3] {
    let t = elev_t.clamp(0.0, 1.0);
    let low = [66.0, 158.0, 245.0];
    let mid = [210.0, 224.0, 236.0];
    let high = [250.0, 178.0, 56.0];
    if t <= 0.5 {
        let u = t * 2.0;
        [
            low[0] + (mid[0] - low[0]) * u,
            low[1] + (mid[1] - low[1]) * u,
            low[2] + (mid[2] - low[2]) * u,
        ]
    } else {
        let u = (t - 0.5) * 2.0;
        [
            mid[0] + (high[0] - mid[0]) * u,
            mid[1] + (high[1] - mid[1]) * u,
            mid[2] + (high[2] - mid[2]) * u,
        ]
    }
}

pub(super) fn elev_to_norm(elev: f32, min_e: f32, max_e: f32) -> f32 {
    let span = max_e - min_e;
    if span < 0.5 {
        0.5
    } else {
        ((elev - min_e) / span).clamp(0.0, 1.0)
    }
}

pub(super) fn elev_to_y_px(elev: f32, min_e: f32, max_e: f32) -> f32 {
    let norm = elev_to_norm(elev, min_e, max_e);
    let usable_h = (PROFILE_HEIGHT_PX as f32) - TOP_PAD_PX - BOTTOM_PAD_PX;
    TOP_PAD_PX + (1.0 - norm) * usable_h
}

/// Signed shortest arc-length delta `(to_s - from_s)` around a closed loop of `total_len`.
pub(super) fn wrapped_delta_s(from_s: f32, to_s: f32, total_len: f32) -> f32 {
    if total_len <= 1e-4 {
        return 0.0;
    }
    let mut d = (to_s - from_s).rem_euclid(total_len);
    if d > total_len * 0.5 {
        d -= total_len;
    }
    d
}

pub(super) fn delta_s_to_x_px(delta_s: f32) -> f32 {
    ((delta_s + LOOKBEHIND_M) / WINDOW_M) * (PROFILE_WIDTH_PX - 1) as f32
}

pub(super) fn grade_display(grade: f32) -> (i32, String, Color) {
    let pct = (grade * 100.0).round() as i32;
    let label = match pct.cmp(&0) {
        std::cmp::Ordering::Greater => format!("+{pct}%"),
        std::cmp::Ordering::Less => format!("{pct}%"),
        std::cmp::Ordering::Equal => "0%".to_string(),
    };
    let color = if pct >= 2 {
        Color::srgb(0.98, 0.74, 0.24)
    } else if pct <= -2 {
        Color::srgb(0.96, 0.36, 0.28)
    } else {
        SUBTLE_TEXT
    };
    (pct, label, color)
}

pub(super) fn camber_display(
    bank_rad: f32,
    curvature: f32,
) -> (CamberState, i8, f32, String, Color) {
    let bank_deg = bank_rad.to_degrees();
    if bank_deg.abs() < 0.8 {
        return (CamberState::Flat, 0, 0.0, "0 deg".to_string(), SUBTLE_TEXT);
    }
    let rounded = bank_deg.round() as i8;
    let off_camber = curvature.abs() > 0.004 && bank_rad * curvature < 0.0;
    let state = if off_camber {
        CamberState::OffCamber
    } else {
        CamberState::Banked
    };
    let visual_rad = (-(bank_deg * 4.0).to_radians()).clamp(-0.42, 0.42);
    let color = match state {
        CamberState::OffCamber => Color::srgb(0.98, 0.42, 0.24),
        CamberState::Banked => Color::srgb(0.28, 0.84, 0.98),
        CamberState::Flat => SUBTLE_TEXT,
    };
    (
        state,
        rounded,
        visual_rad,
        format!("{} deg", rounded.abs()),
        color,
    )
}

fn blend_pixel(data: &mut [u8], x: usize, y: usize, rgb: [f32; 3], alpha: f32) {
    if x >= PROFILE_WIDTH_PX || y >= PROFILE_HEIGHT_PX || alpha <= 0.0 {
        return;
    }
    let idx = (y * PROFILE_WIDTH_PX + x) * 4;
    let src_a = alpha.clamp(0.0, 1.0);
    let dst_a = f32::from(data[idx + 3]) / 255.0;
    let out_a = src_a + dst_a * (1.0 - src_a);
    if out_a <= 1e-5 {
        return;
    }
    for c in 0..3 {
        let dst_c = f32::from(data[idx + c]);
        let out_c = (rgb[c] * src_a + dst_c * dst_a * (1.0 - src_a)) / out_a;
        data[idx + c] = out_c.clamp(0.0, 255.0).round() as u8;
    }
    data[idx + 3] = (out_a * 255.0).clamp(0.0, 255.0).round() as u8;
}

/// Renders the scrolling elevation curve (`[car_s - 30m, car_s + 250m]`) into an RGBA buffer.
pub(super) fn render_elevation_profile_pixels(track: &Track, car_s: f32, data: &mut [u8]) {
    data.fill(0);
    if track.samples.len() < 2 {
        return;
    }

    let (min_e, max_e) = track.elevation_bounds();
    let mid_y =
        f32::midpoint(TOP_PAD_PX, PROFILE_HEIGHT_PX as f32 - BOTTOM_PAD_PX).round() as usize;
    let bot_y = (PROFILE_HEIGHT_PX as f32 - BOTTOM_PAD_PX).round() as usize;
    for y_grid in [TOP_PAD_PX as usize, mid_y, bot_y.min(PROFILE_HEIGHT_PX - 1)] {
        for x in 0..PROFILE_WIDTH_PX {
            blend_pixel(data, x, y_grid, [255.0, 255.0, 255.0], 0.07);
        }
    }

    for x in 0..PROFILE_WIDTH_PX {
        let frac = x as f32 / (PROFILE_WIDTH_PX - 1) as f32;
        let delta_s = -LOOKBEHIND_M + frac * WINDOW_M;
        let sample = track.sample_at_s(car_s + delta_s);
        let elev_t = elev_to_norm(sample.elevation, min_e, max_e);
        let curve_y = elev_to_y_px(sample.elevation, min_e, max_e);
        let rgb = elevation_palette_rgb(elev_t);

        let fill_span = ((PROFILE_HEIGHT_PX as f32 - 1.0) - curve_y).max(1.0);
        let y_start = curve_y.floor().max(0.0) as usize;
        for y in y_start..PROFILE_HEIGHT_PX {
            let depth = ((y as f32 - curve_y) / fill_span).clamp(0.0, 1.0);
            let fill_a = 0.38 * (1.0 - depth * 0.78);
            blend_pixel(data, x, y, rgb, fill_a);
        }

        let stroke_lo = (curve_y - 2.0).floor().max(0.0) as usize;
        let stroke_hi = (curve_y + 2.0).ceil().min((PROFILE_HEIGHT_PX - 1) as f32) as usize;
        for y in stroke_lo..=stroke_hi {
            let dist = (y as f32 - curve_y).abs();
            if dist <= 1.5 {
                let stroke_a = ((1.5 - dist) / 1.05).clamp(0.0, 1.0) * 0.96;
                blend_pixel(data, x, y, rgb, stroke_a);
            }
        }
    }

    let car_x = CAR_X_PX.round() as usize;
    for y in 2..(PROFILE_HEIGHT_PX - 2) {
        blend_pixel(data, car_x, y, [255.0, 255.0, 255.0], 0.22);
    }

    let sf_delta = wrapped_delta_s(car_s, 0.0, track.total_length);
    if (-LOOKBEHIND_M..=LOOKAHEAD_M).contains(&sf_delta) {
        let sf_x = delta_s_to_x_px(sf_delta).round() as usize;
        for y in 2..(PROFILE_HEIGHT_PX - 2) {
            blend_pixel(data, sf_x, y, [245.0, 52.0, 56.0], 0.75);
        }
    }
}

fn quantize_half_px(px: f32) -> i16 {
    (px * 2.0).round() as i16
}

/// Spawns the scrolling elevation profile strip directly above the bottom-left minimap.
pub(super) fn spawn_elevation_hud(
    commands: &mut Commands,
    track: &Track,
    images: &mut Assets<Image>,
) {
    let mut data = vec![0u8; PROFILE_WIDTH_PX * PROFILE_HEIGHT_PX * 4];
    render_elevation_profile_pixels(track, 0.0, &mut data);
    let image = Image::new(
        Extent3d {
            width: PROFILE_WIDTH_PX as u32,
            height: PROFILE_HEIGHT_PX as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    let handle = images.add(image);
    commands.insert_resource(ElevationProfileImage(handle.clone()));

    let (min_e, max_e) = track.elevation_bounds();
    let start_y = track
        .samples
        .first()
        .map_or(PROFILE_HEIGHT_PX as f32 * 0.5, |s| {
            elev_to_y_px(s.elevation, min_e, max_e)
        });

    commands
        .spawn((
            crate::TrackSceneEntity,
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(198.0),
                left: Val::Px(18.0),
                width: Val::Px(PROFILE_WIDTH_PX as f32 + 12.0),
                padding: UiRect::all(Val::Px(6.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BorderColor::all(SUBTLE_BORDER),
            BackgroundColor(PANEL_BG),
        ))
        .with_children(|card| {
            spawn_elevation_header(card);
            spawn_elevation_canvas(card, handle, start_y);
        });
}

fn spawn_elevation_header(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                ElevationGradeText,
                Text::new("0%"),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(SUBTLE_TEXT),
            ));
            row.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(5.0),
                ..default()
            })
            .with_children(|camber| {
                camber
                    .spawn(Node {
                        width: Val::Px(24.0),
                        height: Val::Px(12.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|wrap| {
                        wrap.spawn((
                            ElevationBankBar,
                            Node {
                                width: Val::Px(20.0),
                                height: Val::Px(3.0),
                                border_radius: BorderRadius::all(Val::Px(1.5)),
                                ..default()
                            },
                            BackgroundColor(SUBTLE_TEXT),
                            UiTransform::from_rotation(Rot2::radians(0.0)),
                        ));
                    });
                camber.spawn((
                    ElevationBankText,
                    Text::new("0 deg"),
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(SUBTLE_TEXT),
                ));
            });
        });
}

fn spawn_elevation_canvas(parent: &mut ChildSpawnerCommands, handle: Handle<Image>, start_y: f32) {
    parent
        .spawn((
            Node {
                width: Val::Px(PROFILE_WIDTH_PX as f32),
                height: Val::Px(PROFILE_HEIGHT_PX as f32),
                ..default()
            },
            ImageNode::new(handle),
        ))
        .with_children(|canvas| {
            canvas.spawn((
                ElevationGhostDot,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(CAR_X_PX - 3.5),
                    top: Val::Px(start_y - 3.5),
                    width: Val::Px(7.0),
                    height: Val::Px(7.0),
                    border_radius: BorderRadius::all(Val::Px(3.5)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.18, 0.92, 1.0)),
                Visibility::Hidden,
            ));
            canvas.spawn((
                ElevationPlayerDot,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(CAR_X_PX - 4.0),
                    top: Val::Px(start_y - 4.0),
                    width: Val::Px(8.0),
                    height: Val::Px(8.0),
                    border: UiRect::all(Val::Px(1.5)),
                    border_radius: BorderRadius::all(Val::Px(4.0)),
                    ..default()
                },
                BorderColor::all(Color::WHITE),
                BackgroundColor(Color::srgb(0.96, 0.18, 0.18)),
            ));
        });
}

/// Synchronizes the scrolling elevation profile image, grade/camber telemetry, and dots.
pub fn sync_elevation_hud_system(
    session: Res<SimSessionResource>,
    profile_img: Option<Res<ElevationProfileImage>>,
    mut images: ResMut<Assets<Image>>,
    mut cache: Local<ElevationHudCache>,
    mut texts: ParamSet<(
        Query<(&mut Text, &mut TextColor), With<ElevationGradeText>>,
        Query<(&mut Text, &mut TextColor), With<ElevationBankText>>,
    )>,
    mut bank_bar: Query<(&mut UiTransform, &mut BackgroundColor), With<ElevationBankBar>>,
    mut dots: ParamSet<(
        Query<&mut Node, With<ElevationPlayerDot>>,
        Query<(&mut Node, &mut Visibility), With<ElevationGhostDot>>,
    )>,
) {
    let track = &session.0.track;
    if track.samples.len() < 2 {
        return;
    }
    let proj = track.project_point(session.0.car.pos);

    let s_key = (proj.s * 2.0).round() as i32;
    if cache.car_s_half_m != Some(s_key) {
        cache.car_s_half_m = Some(s_key);
        if let Some(handle) = profile_img.as_ref()
            && let Some(mut img) = images.get_mut(&handle.0)
            && let Some(data) = img.data.as_mut()
        {
            render_elevation_profile_pixels(track, proj.s, data);
        }
    }

    let (grade_pct, grade_str, grade_col) = grade_display(proj.grade);
    if cache.grade_pct != Some(grade_pct) {
        cache.grade_pct = Some(grade_pct);
        if let Ok((mut txt, mut col)) = texts.p0().single_mut() {
            txt.0 = grade_str;
            col.0 = grade_col;
        }
    }

    let (camber_state, bank_deg, bank_rot, bank_str, bank_col) =
        camber_display(proj.bank, proj.curvature);
    if cache.camber_key != Some((bank_deg, camber_state)) {
        cache.camber_key = Some((bank_deg, camber_state));
        if let Ok((mut tf, mut bg)) = bank_bar.single_mut() {
            tf.rotation = Rot2::radians(bank_rot);
            bg.0 = bank_col;
        }
        if let Ok((mut txt, mut col)) = texts.p1().single_mut() {
            txt.0 = bank_str;
            col.0 = bank_col;
        }
    }

    let (min_e, max_e) = track.elevation_bounds();
    let player_y_key = quantize_half_px(elev_to_y_px(proj.centerline_elevation, min_e, max_e));
    if cache.player_y_half_px != Some(player_y_key) {
        cache.player_y_half_px = Some(player_y_key);
        if let Ok(mut node) = dots.p0().single_mut() {
            node.top = Val::Px(f32::from(player_y_key) * 0.5 - 4.0);
        }
    }

    let ghost_key = session.0.ghost_pose().and_then(|g| {
        let delta_s = wrapped_delta_s(proj.s, g.s, track.total_length);
        (-LOOKBEHIND_M..=LOOKAHEAD_M).contains(&delta_s).then(|| {
            let gs = track.sample_at_s(g.s);
            (
                quantize_half_px(delta_s_to_x_px(delta_s)),
                quantize_half_px(elev_to_y_px(gs.elevation, min_e, max_e)),
            )
        })
    });
    if cache.ghost_half_px != Cached::Set(ghost_key) {
        cache.ghost_half_px = Cached::Set(ghost_key);
        if let Ok((mut node, mut vis)) = dots.p1().single_mut() {
            if let Some(gk) = ghost_key {
                node.left = Val::Px(f32::from(gk.0) * 0.5 - 3.5);
                node.top = Val::Px(f32::from(gk.1) * 0.5 - 3.5);
            }
            *vis = visibility_from_bool(ghost_key.is_some());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use sim::{GameSession, GhostRecording, GhostSample};

    #[test]
    fn elevation_palette_interpolates_from_blue_to_silver_to_amber() {
        let low = elevation_palette_rgb(-0.5);
        let mid = elevation_palette_rgb(0.5);
        let high = elevation_palette_rgb(1.5);
        assert!(low[2] > low[0] && low[2] > 200.0);
        assert!((mid[0] - 210.0).abs() < 1e-3 && (mid[2] - 236.0).abs() < 1e-3);
        assert!(high[0] > high[2] && high[0] > 240.0);
    }

    #[test]
    fn wrapped_delta_s_handles_loop_wraparound() {
        let total = 1000.0;
        assert!((wrapped_delta_s(950.0, 20.0, total) - 70.0).abs() < 1e-3);
        assert!((wrapped_delta_s(20.0, 950.0, total) - (-70.0)).abs() < 1e-3);
        assert_eq!(wrapped_delta_s(10.0, 20.0, 0.0), 0.0);
    }

    #[test]
    fn grade_and_camber_display_cover_all_states() {
        let (pct_up, txt_up, _) = grade_display(0.064);
        assert_eq!(pct_up, 6);
        assert_eq!(txt_up, "+6%");
        let (pct_dn, txt_dn, _) = grade_display(-0.052);
        assert_eq!(pct_dn, -5);
        assert_eq!(txt_dn, "-5%");
        assert_eq!(grade_display(0.002).1, "0%");

        assert_eq!(camber_display(0.005, 0.02).0, CamberState::Flat);
        let (banked, deg, rot, lbl, _) = camber_display((-5.0_f32).to_radians(), -0.02);
        assert_eq!(banked, CamberState::Banked);
        assert_eq!(deg, -5);
        assert!(rot > 0.0);
        assert_eq!(lbl, "5 deg");
        let (off, deg_off, _, _, _) = camber_display((-2.0_f32).to_radians(), 0.02);
        assert_eq!(off, CamberState::OffCamber);
        assert_eq!(deg_off, -2);
    }

    #[test]
    fn render_elevation_profile_pixels_draws_curve_and_handles_flat_track() {
        let ring = Track::stuttgart_cup_ring();
        let mut buf = vec![0u8; PROFILE_WIDTH_PX * PROFILE_HEIGHT_PX * 4];
        let count_drawn = |b: &[u8]| b.as_chunks::<4>().0.iter().filter(|px| px[3] > 180).count();
        render_elevation_profile_pixels(&ring, 0.0, &mut buf);
        let drawn = count_drawn(&buf);
        assert!(drawn > 100, "Expected visible curve, got {drawn} pixels");

        let pad = Track::test_pad();
        render_elevation_profile_pixels(&pad, 0.0, &mut buf);
        assert!(count_drawn(&buf) > 80);
    }

    #[test]
    fn spawn_and_sync_elevation_hud_updates_telemetry_and_ghost() {
        let mut world = World::new();
        world.insert_resource(Assets::<Image>::default());
        let track = Track::stuttgart_cup_ring();
        let s_ahead = track.sample_at_s(250.0);
        let mut ghost = GhostRecording::new(track.id.clone());
        ghost.lap_time = 45.0;
        ghost.samples.push(GhostSample {
            t: 0.0,
            s: 250.0,
            x: s_ahead.pos.x,
            y: s_ahead.elevation,
            z: s_ahead.pos.y,
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
            road_pitch: 0.0,
            road_roll: 0.0,
            steer: 0.0,
            braking: false,
        });
        let mut session = GameSession::new(track.clone(), Some(ghost));
        session.run_state = sim::RunState::Racing;
        let climb = track.sample_at_s(170.0);
        session.car.pos = climb.pos;
        world.insert_resource(SimSessionResource(session));

        world
            .run_system_once(
                move |mut commands: Commands, mut images: ResMut<Assets<Image>>| {
                    spawn_elevation_hud(&mut commands, &track, &mut images);
                },
            )
            .unwrap();
        world.run_system_once(sync_elevation_hud_system).unwrap();

        let grade = world
            .query_filtered::<&Text, With<ElevationGradeText>>()
            .single(&world)
            .unwrap();
        assert_ne!(grade.0, "0%");
        let ghost_vis = world
            .query_filtered::<&Visibility, With<ElevationGhostDot>>()
            .single(&world)
            .unwrap();
        assert_eq!(*ghost_vis, Visibility::Inherited);
    }
}
