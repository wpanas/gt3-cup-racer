//! Staged asset/scene initialization state machine (`AppState`) and loading screen UI.

use bevy::prelude::*;

#[cfg(feature = "dev-tools")]
use crate::dev_presets;
use crate::{
    OffscreenRenderTarget, PendingTrackSwitch, SimSessionResource, TrackPersistenceEnabled,
    TrackSceneEntity, VisualSyncState, camera, car_mesh, effects, hud, pause::PauseState, props,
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

    fn label(self, track_name: &str) -> String {
        match self {
            Self::LightingAndCamera => "Initializing lighting & camera...".to_string(),
            Self::Track => format!("Building {track_name}..."),
            Self::Cars => "Preparing GT3 Cup car...".to_string(),
            Self::EffectsAndHud => "Setting up telemetry & effects...".to_string(),
            Self::Warmup => "Warming up shaders...".to_string(),
            Self::Done => "Ready for grid".to_string(),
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
                (
                    handle_pending_track_switch_system
                        .run_if(|pending: Res<PendingTrackSwitch>| pending.0.is_some()),
                    fade_out_loading_screen.run_if(resource_exists::<LoadingFadeOut>),
                ),
            );
    }
}

struct LoadingPalette {
    bg: Color,
    card_bg: Color,
    card_border: Color,
    footer_border: Color,
    accent_red: Color,
    track_bg: Color,
    text_primary: Color,
    text_subtle: Color,
    text_muted: Color,
}

impl Default for LoadingPalette {
    fn default() -> Self {
        Self {
            bg: Color::srgba(0.063, 0.078, 0.094, 1.0),
            card_bg: Color::srgba(0.078, 0.098, 0.125, 0.96),
            card_border: Color::srgba(0.18, 0.22, 0.28, 0.9),
            footer_border: Color::srgba(0.18, 0.22, 0.28, 0.6),
            accent_red: Color::srgba(0.88, 0.22, 0.22, 1.0),
            track_bg: Color::srgba(0.14, 0.17, 0.22, 1.0),
            text_primary: Color::srgba(1.0, 1.0, 1.0, 1.0),
            text_subtle: Color::srgba(0.68, 0.73, 0.80, 1.0),
            text_muted: Color::srgba(0.50, 0.56, 0.64, 1.0),
        }
    }
}

fn spawn_loading_screen(mut commands: Commands, session: Res<SimSessionResource>) {
    let palette = LoadingPalette::default();
    let track_name = session.0.track.name.clone();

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
            BackgroundColor(palette.bg),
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
                BackgroundColor(palette.card_bg),
                BorderColor::all(palette.card_border),
                BaseAlpha(0.96),
            ))
            .with_children(|card| {
                spawn_loading_header(card, &palette, &track_name);
                spawn_loading_progress(card, &palette, &track_name);
                spawn_loading_footer(card, &palette);
            });
        });
}

fn spawn_loading_header(
    card: &mut ChildSpawnerCommands,
    palette: &LoadingPalette,
    track_name: &str,
) {
    card.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(3.0),
        ..default()
    })
    .with_children(|hdr| {
        hdr.spawn((
            Text::new(track_name.to_uppercase()),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            TextColor(palette.accent_red),
            BaseAlpha(1.0),
        ));
        hdr.spawn((
            Text::new("GT3 CUP RACER"),
            TextFont {
                font_size: FontSize::Px(28.0),
                ..default()
            },
            TextColor(palette.text_primary),
            BaseAlpha(1.0),
        ));
    });
}

fn spawn_loading_progress(
    card: &mut ChildSpawnerCommands,
    palette: &LoadingPalette,
    track_name: &str,
) {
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
            BackgroundColor(palette.track_bg),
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
                BackgroundColor(palette.accent_red),
                BaseAlpha(1.0),
            ));
        });

        prog.spawn((
            LoadingStageText,
            Text::new(LoadingStage::LightingAndCamera.label(track_name)),
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            TextColor(palette.text_subtle),
            BaseAlpha(1.0),
        ));
    });
}

fn spawn_loading_footer(card: &mut ChildSpawnerCommands, palette: &LoadingPalette) {
    card.spawn((
        Node {
            margin: UiRect::top(Val::Px(4.0)),
            padding: UiRect::top(Val::Px(10.0)),
            border: UiRect::top(Val::Px(1.0)),
            ..default()
        },
        BorderColor::all(palette.footer_border),
        BaseAlpha(0.6),
    ))
    .with_children(|footer| {
        footer.spawn((
            Text::new("WASD/Arrows Drive | C Cam | R Reset | M Mute | Q Pause"),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            TextColor(palette.text_muted),
            BaseAlpha(1.0),
        ));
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
            effects::spawn_effects_pool(&mut commands, &mut meshes, &mut materials, &mut images);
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
    session: Res<SimSessionResource>,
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
    let label = progress.stage.label(&session.0.track.name);
    for mut text in &mut text_query {
        if text.0 != label {
            text.0.clone_from(&label);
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

fn handle_pending_track_switch_system(
    mut commands: Commands,
    mut pending: ResMut<PendingTrackSwitch>,
    persistence_enabled: Res<TrackPersistenceEnabled>,
    mut session: ResMut<SimSessionResource>,
    mut progress: ResMut<LoadingProgress>,
    mut visual_sync: ResMut<VisualSyncState>,
    mut impact_shake: ResMut<camera::ImpactShake>,
    mut next_pause: ResMut<NextState<PauseState>>,
    mut next_app: ResMut<NextState<AppState>>,
    scene_entities: Query<Entity, With<TrackSceneEntity>>,
) {
    let Some(track_id) = pending.0.take() else {
        return;
    };

    for entity in &scene_entities {
        commands.entity(entity).despawn();
    }

    commands.remove_resource::<crate::grandstands::GrandstandPlacements>();
    commands.remove_resource::<crate::grandstands::GrandstandAnimState>();
    commands.remove_resource::<wet_asphalt::WetAsphaltMaterialHandle>();
    commands.remove_resource::<hud::MinimapProjection>();
    commands.remove_resource::<hud::ElevationProfileImage>();
    commands.remove_resource::<LoadingFadeOut>();

    *progress = LoadingProgress {
        stage: LoadingStage::LightingAndCamera,
        web_overlay_dismissed: true,
        elapsed_secs: 0.0,
        displayed_progress: 0.0,
        warmup_frames: 0,
    };

    let new_track = sim::Track::by_id(track_id);
    let best_ghost = if persistence_enabled.0 {
        crate::persistence::load_best_ghost(track_id.id())
    } else {
        None
    };
    let params = session.0.params.clone();
    let mut new_session = sim::GameSession::new(new_track, best_ghost);
    new_session.params = params;
    session.0 = new_session;
    if persistence_enabled.0 {
        crate::persistence::save_last_track(track_id);
    }

    *visual_sync = VisualSyncState::default();
    *impact_shake = camera::ImpactShake::default();
    commands.trigger(effects::ClearEffects);

    next_pause.set(PauseState::Running);
    next_app.set(AppState::Loading);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use sim::{GameSession, Track, TrackId};
    use std::time::Duration;

    fn build_loading_test_app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                50,
            )))
            .insert_resource(Assets::<Mesh>::default())
            .insert_resource(Assets::<StandardMaterial>::default())
            .insert_resource(Assets::<wet_asphalt::WetAsphaltMaterial>::default())
            .insert_resource(Assets::<Image>::default())
            .insert_resource(SimSessionResource(GameSession::new(
                Track::stuttgart_cup_ring(),
                None,
            )))
            .insert_resource(TrackPersistenceEnabled(false))
            .insert_resource(PendingTrackSwitch::default())
            .insert_resource(camera::CameraPreset::default())
            .insert_resource(camera::ImpactShake::default())
            .insert_resource(VisualSyncState::default())
            .insert_resource(car_mesh::CarDesignHotReload::default_watch())
            .init_state::<AppState>()
            .init_state::<PauseState>()
            .add_plugins((effects::EffectsPlugin, LoadingPlugin));
        app
    }

    fn run_until_playing(app: &mut App) {
        for _ in 0..32 {
            app.update();
            if *app.world().resource::<State<AppState>>().get() == AppState::Playing {
                return;
            }
        }
        panic!("app did not reach AppState::Playing within 32 updates");
    }

    fn switch_track_and_run_until_playing(app: &mut App, track_id: TrackId) {
        app.world_mut().resource_mut::<PendingTrackSwitch>().0 = Some(track_id);
        // First update runs handle_pending_track_switch_system in Update;
        // second update applies the StateTransition into AppState::Loading.
        app.update();
        app.update();
        assert_eq!(
            *app.world().resource::<State<AppState>>().get(),
            AppState::Loading
        );
        run_until_playing(app);
    }
    fn count_with<T: Component>(w: &mut World) -> usize {
        w.query_filtered::<Entity, With<T>>().iter(w).count()
    }

    fn assert_active_scene(app: &mut App, expected_track_id: &str) {
        assert_eq!(
            app.world().resource::<SimSessionResource>().0.track.id,
            expected_track_id
        );
        let w = app.world_mut();
        assert_eq!(count_with::<Camera3d>(w), 1);
        assert_eq!(count_with::<hud::ImpactVignette>(w), 1);
        assert_eq!(count_with::<car_mesh::PlayerCarRoot>(w), 1);
    }

    #[test]
    fn switching_tracks_tears_down_scene_and_rebuilds_without_duplicates() {
        let mut app = build_loading_test_app();
        run_until_playing(&mut app);
        assert_active_scene(&mut app, "stuttgart_cup_ring");

        switch_track_and_run_until_playing(&mut app, TrackId::Zandvoort);
        assert_active_scene(&mut app, "zandvoort");

        switch_track_and_run_until_playing(&mut app, TrackId::StuttgartCupRing);
        assert_active_scene(&mut app, "stuttgart_cup_ring");
    }
}
