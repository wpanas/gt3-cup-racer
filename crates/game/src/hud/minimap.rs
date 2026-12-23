//! Track-outline minimap UI projection and player/ghost dot sync.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use sim::Track;

use crate::SimSessionResource;

use super::{Cached, PANEL_BG, SUBTLE_BORDER, visibility_from_bool};

const MINIMAP_SIZE_PX: usize = 160;
const MINIMAP_PADDING_PX: f32 = 16.0;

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

#[derive(Default)]
pub struct MinimapHudCache {
    player_dot_half_px: Option<(i16, i16)>,
    ghost_dot_half_px: Cached<Option<(i16, i16)>>,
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

fn quantize_half_px(px: Vec2) -> (i16, i16) {
    ((px.x * 2.0).round() as i16, (px.y * 2.0).round() as i16)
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

/// Spawns the bottom-left live circuit minimap card and inserts [`MinimapProjection`].
pub(super) fn spawn_minimap_hud(
    commands: &mut Commands,
    track: &Track,
    images: &mut Assets<Image>,
) {
    let minimap_proj =
        MinimapProjection::from_track(track, MINIMAP_SIZE_PX as f32, MINIMAP_PADDING_PX);
    let minimap_handle = images.add(build_minimap_image(track, &minimap_proj));
    let start_dot_px = minimap_proj.world_to_px(track.samples[0].pos);
    commands.insert_resource(minimap_proj);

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
            BorderColor::all(SUBTLE_BORDER),
            BackgroundColor(PANEL_BG),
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
}

/// Synchronizes the player and ghost dot positions on the circuit minimap.
pub fn sync_minimap_hud_system(
    session: Res<SimSessionResource>,
    minimap_proj: Option<Res<MinimapProjection>>,
    mut cache: Local<MinimapHudCache>,
    mut dots: ParamSet<(
        Query<&mut Node, With<MinimapPlayerDot>>,
        Query<(&mut Node, &mut Visibility), With<MinimapGhostDot>>,
    )>,
) {
    let Some(proj) = minimap_proj else {
        return;
    };

    let p_key = quantize_half_px(proj.world_to_px(session.0.car.pos));
    if cache.player_dot_half_px != Some(p_key) {
        cache.player_dot_half_px = Some(p_key);
        if let Ok(mut node) = dots.p0().single_mut() {
            node.left = Val::Px(f32::from(p_key.0) * 0.5 - 5.0);
            node.top = Val::Px(f32::from(p_key.1) * 0.5 - 5.0);
        }
    }

    let ghost_key = session
        .0
        .ghost_pose()
        .map(|g| quantize_half_px(proj.world_to_px(Vec2::new(g.x, g.z))));
    if cache.ghost_dot_half_px != Cached::Set(ghost_key) {
        cache.ghost_dot_half_px = Cached::Set(ghost_key);
        if let Ok((mut node, mut vis)) = dots.p1().single_mut() {
            if let Some(gk) = ghost_key {
                node.left = Val::Px(f32::from(gk.0) * 0.5 - 4.0);
                node.top = Val::Px(f32::from(gk.1) * 0.5 - 4.0);
            }
            *vis = visibility_from_bool(ghost_key.is_some());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{GameSession, GhostRecording, GhostSample};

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
    fn minimap_projection_handles_empty_track() {
        let mut empty = Track::stuttgart_cup_ring();
        empty.samples.clear();
        let proj = MinimapProjection::from_track(&empty, 160.0, 16.0);
        assert_eq!(proj.scale, 1.0);
        assert_eq!(proj.world_to_px(Vec2::ZERO), Vec2::new(80.0, 80.0));
    }

    #[test]
    fn dist_to_segment_and_quantize_half_px_work_for_degenerate_segments() {
        assert!((dist_to_segment(Vec2::new(3.0, 4.0), Vec2::ZERO, Vec2::ZERO) - 5.0).abs() < 1e-5);
        assert!(
            (dist_to_segment(Vec2::new(5.0, 2.0), Vec2::ZERO, Vec2::new(10.0, 0.0)) - 2.0).abs()
                < 1e-5
        );
        assert_eq!(quantize_half_px(Vec2::new(10.26, 20.74)), (21, 41));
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
    fn sync_minimap_updates_player_and_ghost_dots() {
        let mut world = World::new();
        world.insert_resource(Assets::<Image>::default());
        let track = Track::stuttgart_cup_ring();
        let s0 = track.samples[0].pos;
        let mut ghost = GhostRecording::new(track.id.clone());
        ghost.lap_time = 45.0;
        ghost.samples.push(GhostSample {
            t: 0.0,
            s: 0.0,
            x: s0.x,
            y: 0.0,
            z: s0.y,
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
        world.insert_resource(SimSessionResource(session));

        let mut spawn_sched = Schedule::default();
        spawn_sched.add_systems(
            move |mut commands: Commands, mut images: ResMut<Assets<Image>>| {
                spawn_minimap_hud(&mut commands, &track, &mut images);
            },
        );
        spawn_sched.run(&mut world);

        let mut update_sched = Schedule::default();
        update_sched.add_systems(sync_minimap_hud_system);
        update_sched.run(&mut world);

        let ghost_vis = world
            .query_filtered::<&Visibility, With<MinimapGhostDot>>()
            .single(&world)
            .unwrap();
        assert_eq!(*ghost_vis, Visibility::Inherited);
    }
}
