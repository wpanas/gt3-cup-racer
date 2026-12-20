use bevy::prelude::*;

#[cfg(feature = "dev-tools")]
use crate::dev_presets;
use crate::{
    OffscreenRenderTarget, SimSessionResource, camera, car_mesh, hud, props, skidmarks,
    spawn_lighting_and_camera, track_mesh, wet_asphalt,
};

const MIN_LOADING_SECS: f32 = 0.6;
const FADE_OUT_SECS: f32 = 0.25;
const WARMUP_FRAMES: u8 = 2;

#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppState {
    #[default]
    Loading,
    Playing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum LoadingStage {
    #[default]
    LightingAndCamera,
    Track,
    Cars,
    EffectsAndHud,
    Warmup,
    Done,
}

impl LoadingStage {
    fn target_progress(self) -> f32 {
        match self {
            Self::LightingAndCamera => 0.18,
            Self::Track => 0.42,
            Self::Cars => 0.68,
            Self::EffectsAndHud => 0.86,
            Self::Warmup => 0.96,
            Self::Done => 1.0,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::LightingAndCamera => "Initializing lighting & camera...",
            Self::Track => "Building Stuttgart Cup Ring...",
            Self::Cars => "Preparing GT3 Cup car...",
            Self::EffectsAndHud => "Setting up telemetry & effects...",
            Self::Warmup => "Warming up shaders...",
            Self::Done => "Ready for grid",
        }
    }
}

#[derive(Resource, Default)]
struct LoadingProgress {
    stage: LoadingStage,
    elapsed_secs: f32,
    displayed_progress: f32,
    warmup_frames: u8,
    web_overlay_dismissed: bool,
}

#[derive(Resource)]
struct LoadingFadeOut {
    elapsed: f32,
}

#[derive(Component)]
pub struct LoadingOverlayRoot;

#[derive(Component)]
struct LoadingBarFill;

#[derive(Component)]
struct LoadingStageText;

#[derive(Component)]
struct BaseAlpha(f32);

pub struct LoadingPlugin;

impl Plugin for LoadingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LoadingProgress>()
            .add_systems(OnEnter(AppState::Loading), spawn_loading_screen)
            .add_systems(
                Update,
                (advance_loading_system, animate_loading_bar_system)
                    .chain()
                    .run_if(in_state(AppState::Loading)),
            )
            .add_systems(OnEnter(AppState::Playing), start_loading_fade_out)
            .add_systems(
                Update,
                fade_out_loading_screen.run_if(resource_exists::<LoadingFadeOut>),
            );
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
)]
fn spawn_loading_screen(mut commands: Commands) {
    let bg_color = Color::srgba(0.063, 0.078, 0.094, 1.0);
    let card_bg = Color::srgba(0.078, 0.098, 0.125, 0.96);
    let card_border = Color::srgba(0.18, 0.22, 0.28, 0.9);
    let accent_red = Color::srgba(0.88, 0.22, 0.22, 1.0);
    let track_bg = Color::srgba(0.14, 0.17, 0.22, 1.0);
    let text_primary = Color::srgba(1.0, 1.0, 1.0, 1.0);
    let text_subtle = Color::srgba(0.68, 0.73, 0.80, 1.0);
    let text_muted = Color::srgba(0.50, 0.56, 0.64, 1.0);

    commands
        .spawn((
            LoadingOverlayRoot,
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
            BackgroundColor(bg_color),
            BaseAlpha(1.0),
            ZIndex(100),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(460.0),
                    max_width: Val::Percent(90.0),
                    padding: UiRect::axes(Val::Px(28.0), Val::Px(24.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(14.0),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(10.0)),
                    ..default()
                },
                BackgroundColor(card_bg),
                BorderColor::all(card_border),
                BaseAlpha(0.96),
            ))
            .with_children(|card| {
                // Header block
                card.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(3.0),
                    ..default()
                })
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("STUTTGART CUP RING"),
                        TextFont {
                            font_size: FontSize::Px(12.0),
                            ..default()
                        },
                        TextColor(accent_red),
                        BaseAlpha(1.0),
                    ));
                    hdr.spawn((
                        Text::new("GT3 CUP RACER"),
                        TextFont {
                            font_size: FontSize::Px(28.0),
                            ..default()
                        },
                        TextColor(text_primary),
                        BaseAlpha(1.0),
                    ));
                });

                // Progress bar + stage label
                card.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    margin: UiRect::top(Val::Px(4.0)),
                    ..default()
                })
                .with_children(|prog| {
                    prog.spawn((
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Px(6.0),
                            border_radius: BorderRadius::all(Val::Px(3.0)),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        BackgroundColor(track_bg),
                        BaseAlpha(1.0),
                    ))
                    .with_children(|bar| {
                        bar.spawn((
                            LoadingBarFill,
                            Node {
                                width: Val::Percent(10.0),
                                height: Val::Percent(100.0),
                                border_radius: BorderRadius::all(Val::Px(3.0)),
                                ..default()
                            },
                            BackgroundColor(accent_red),
                            BaseAlpha(1.0),
                        ));
                    });

                    prog.spawn((
                        LoadingStageText,
                        Text::new(LoadingStage::LightingAndCamera.label()),
                        TextFont {
                            font_size: FontSize::Px(13.0),
                            ..default()
                        },
                        TextColor(text_subtle),
                        BaseAlpha(1.0),
                    ));
                });

                // Compact controls hint
                card.spawn((
                    Node {
                        margin: UiRect::top(Val::Px(4.0)),
                        padding: UiRect::top(Val::Px(10.0)),
                        border: UiRect::top(Val::Px(1.0)),
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.18, 0.22, 0.28, 0.6)),
                    BaseAlpha(0.6),
                ))
                .with_children(|footer| {
                    footer.spawn((
                        Text::new("WASD / Arrows Drive  |  C Camera  |  R Reset  |  M Mute"),
                        TextFont {
                            font_size: FontSize::Px(12.0),
                            ..default()
                        },
                        TextColor(text_muted),
                        BaseAlpha(1.0),
                    ));
                });
            });
        });
}

fn advance_loading_system(
    mut commands: Commands,
    time: Res<Time>,
    mut progress: ResMut<LoadingProgress>,
    mut next_state: ResMut<NextState<AppState>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut wet_materials: ResMut<Assets<wet_asphalt::WetAsphaltMaterial>>,
    mut images: ResMut<Assets<Image>>,
    session: Res<SimSessionResource>,
    preset: Res<camera::CameraPreset>,
    offscreen: Option<Res<OffscreenRenderTarget>>,
    car_design: Res<car_mesh::CarDesignHotReload>,
    #[cfg(feature = "dev-tools")] dev_presets: Res<dev_presets::DevHandlingPresets>,
) {
    progress.elapsed_secs += time.delta_secs();

    if !progress.web_overlay_dismissed {
        progress.web_overlay_dismissed = true;
        dismiss_web_loading_overlay();
    }

    match progress.stage {
        LoadingStage::LightingAndCamera => {
            spawn_lighting_and_camera(
                &mut commands,
                &mut images,
                &session.0,
                *preset,
                offscreen.as_deref().map(|t| t.0.clone()),
            );
            progress.stage = LoadingStage::Track;
        }
        LoadingStage::Track => {
            track_mesh::spawn_track_scene(
                &mut commands,
                &mut meshes,
                &mut materials,
                &mut wet_materials,
                &mut images,
                &session.0.track,
            );
            props::spawn_track_props(&mut commands, &mut meshes, &mut materials, &session.0.props);
            progress.stage = LoadingStage::Cars;
        }
        LoadingStage::Cars => {
            car_mesh::spawn_player_car_with_design(
                &mut commands,
                &mut meshes,
                &mut materials,
                &mut images,
                &session.0.params,
                &car_design.design,
            );
            car_mesh::spawn_ghost_car_with_design(
                &mut commands,
                &mut meshes,
                &mut materials,
                &mut images,
                &session.0.params,
                &car_design.design,
            );
            progress.stage = LoadingStage::EffectsAndHud;
        }
        LoadingStage::EffectsAndHud => {
            skidmarks::spawn_effects_pool(&mut commands, &mut meshes, &mut materials, &mut images);
            hud::spawn_hud(&mut commands, &session.0.track, &mut images);
            #[cfg(feature = "dev-tools")]
            dev_presets::spawn_dev_preset_hud(&mut commands, &dev_presets);
            progress.stage = LoadingStage::Warmup;
            progress.warmup_frames = 0;
        }
        LoadingStage::Warmup => {
            progress.warmup_frames = progress.warmup_frames.saturating_add(1);
            if progress.warmup_frames >= WARMUP_FRAMES && progress.elapsed_secs >= MIN_LOADING_SECS
            {
                progress.stage = LoadingStage::Done;
            }
        }
        LoadingStage::Done => {
            if progress.displayed_progress >= 0.99 {
                next_state.set(AppState::Playing);
            }
        }
    }
}

fn animate_loading_bar_system(
    time: Res<Time>,
    mut progress: ResMut<LoadingProgress>,
    mut bar_query: Query<&mut Node, With<LoadingBarFill>>,
    mut text_query: Query<&mut Text, With<LoadingStageText>>,
) {
    let target = progress.stage.target_progress();
    let step = (time.delta_secs() * 4.5).clamp(0.02, 1.0);
    progress.displayed_progress += (target - progress.displayed_progress) * step;
    if (target - progress.displayed_progress).abs() < 0.005 {
        progress.displayed_progress = target;
    }

    for mut node in &mut bar_query {
        node.width = Val::Percent((progress.displayed_progress * 100.0).clamp(5.0, 100.0));
    }
    for mut text in &mut text_query {
        let label = progress.stage.label();
        if text.0 != label {
            text.0 = label.to_string();
        }
    }
}

fn start_loading_fade_out(mut commands: Commands) {
    commands.insert_resource(LoadingFadeOut { elapsed: 0.0 });
}

fn fade_out_loading_screen(
    mut commands: Commands,
    time: Res<Time>,
    mut fade: ResMut<LoadingFadeOut>,
    root_query: Query<Entity, With<LoadingOverlayRoot>>,
    mut bg_query: Query<(&mut BackgroundColor, &BaseAlpha)>,
    mut text_query: Query<(&mut TextColor, &BaseAlpha)>,
    mut border_query: Query<(&mut BorderColor, &BaseAlpha)>,
) {
    fade.elapsed += time.delta_secs();
    let t = (fade.elapsed / FADE_OUT_SECS).clamp(0.0, 1.0);
    let alpha_scale = 1.0 - t;

    for (mut bg, base) in &mut bg_query {
        bg.0 = bg.0.with_alpha(base.0 * alpha_scale);
    }
    for (mut tc, base) in &mut text_query {
        tc.0 = tc.0.with_alpha(base.0 * alpha_scale);
    }
    for (mut bc, base) in &mut border_query {
        let a = base.0 * alpha_scale;
        bc.top = bc.top.with_alpha(a);
        bc.bottom = bc.bottom.with_alpha(a);
        bc.left = bc.left.with_alpha(a);
        bc.right = bc.right.with_alpha(a);
    }

    if t >= 1.0 {
        for entity in &root_query {
            commands.entity(entity).despawn();
        }
        commands.remove_resource::<LoadingFadeOut>();
    }
}

#[cfg(target_arch = "wasm32")]
fn dismiss_web_loading_overlay() {
    if let Some(window) = web_sys::window()
        && let Some(doc) = window.document()
        && let Some(el) = doc.get_element_by_id("loading-overlay")
    {
        let _ = el.set_attribute("data-ready", "true");
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn dismiss_web_loading_overlay() {}
