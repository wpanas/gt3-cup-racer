//! Pause menu overlay (`Q` / `Esc`) and 3-second resume countdown.

mod countdown_ui;
mod select_ui;
mod ui;

use bevy::app::AppExit;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use sim::{RunState, TrackId};

use crate::{
    PendingCarSwitch, PendingRestart, PendingTrackSwitch, SimSessionResource,
    TrackPersistenceEnabled,
    audio::AudioControl,
    car_mesh::{CarDesignHotReload, CarModelId},
    loading::AppState,
    persistence,
};

use countdown_ui::{COUNTDOWN_NUM_COLOR, CountdownNumberText, set_countdown_display};
pub use countdown_ui::{CountdownOverlayRoot, spawn_countdown_overlay};
pub use ui::{CarSelectButton, PauseMenuButton, PauseMenuRoot, TrackSelectButton};
use ui::{spawn_pause_menu, sync_pause_menu_visuals_system};

pub const COUNTDOWN_DURATION_SECS: f32 = 3.0;

/// Gameplay pause sub-state under `AppState::Playing`.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PauseState {
    #[default]
    Running,
    Paused,
    Countdown,
}

/// Active sub-view inside the pause menu overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PauseView {
    #[default]
    Main,
    TrackSelect,
    CarSelect,
}

/// Selectable options in the main pause menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PauseMenuItem {
    #[default]
    Resume,
    Restart,
    ChangeTrack,
    ChangeCar,
    Quit,
}

impl PauseMenuItem {
    pub const ALL: [Self; 5] = [
        Self::Resume,
        Self::Restart,
        Self::ChangeTrack,
        Self::ChangeCar,
        Self::Quit,
    ];

    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Resume => Self::Restart,
            Self::Restart => Self::ChangeTrack,
            Self::ChangeTrack => Self::ChangeCar,
            Self::ChangeCar => Self::Quit,
            Self::Quit => Self::Resume,
        }
    }

    #[must_use]
    pub fn prev(self) -> Self {
        match self {
            Self::Resume => Self::Quit,
            Self::Restart => Self::Resume,
            Self::ChangeTrack => Self::Restart,
            Self::ChangeCar => Self::ChangeTrack,
            Self::Quit => Self::ChangeCar,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Resume => "RESUME",
            Self::Restart => "RESTART",
            Self::ChangeTrack => "CHANGE TRACK",
            Self::ChangeCar => "CHANGE CAR",
            Self::Quit => "QUIT",
        }
    }
}

/// Tracks pause menu view, selection, track PBs, and web tab-close fallback state.
#[derive(Resource, Debug, Default)]
pub struct PauseMenuState {
    pub view: PauseView,
    pub selected: PauseMenuItem,
    pub selected_track_index: usize,
    pub selected_car_index: usize,
    pub track_pbs: Vec<Option<f32>>,
    pub web_close_attempted: bool,
}

/// Tracks the 3-second resume countdown.
#[derive(Resource, Debug, Default)]
pub struct ResumeCountdown {
    pub remaining_secs: f32,
    pub last_announced_digit: u8,
}

/// Tick event emitted while advancing [`ResumeCountdown`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountdownTick {
    None,
    Beep(u8),
    Go,
}

/// Plugin registering pause menu, resume countdown, and input/overlay systems.
pub struct PausePlugin;

impl Plugin for PausePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<PauseState>()
            .init_resource::<PauseMenuState>()
            .init_resource::<ResumeCountdown>()
            .add_systems(
                OnEnter(AppState::Playing),
                spawn_countdown_overlay_if_missing,
            )
            .add_systems(OnEnter(PauseState::Paused), enter_paused_system)
            .add_systems(OnExit(PauseState::Paused), despawn_pause_menu_system)
            .add_systems(OnEnter(PauseState::Countdown), enter_countdown_system)
            .add_systems(
                Update,
                (
                    handle_pause_toggle_system,
                    handle_pause_menu_input_system.run_if(in_state(PauseState::Paused)),
                    sync_pause_menu_visuals_system.run_if(in_state(PauseState::Paused)),
                    tick_resume_countdown_system.run_if(in_state(PauseState::Countdown)),
                )
                    .run_if(in_state(AppState::Playing)),
            );
    }
}

/// Converts remaining countdown seconds (`0.0..=3.0`) into display digit `3`, `2`, or `1`.
pub fn countdown_digit(remaining_secs: f32) -> u8 {
    (remaining_secs.ceil() as i32).clamp(1, 3) as u8
}

/// Advances the resume countdown by `dt` seconds and returns any beep/`GO!` transition.
pub fn advance_countdown(state: &mut ResumeCountdown, dt: f32) -> CountdownTick {
    state.remaining_secs = (state.remaining_secs - dt.max(0.0)).max(0.0);
    if state.remaining_secs <= 0.0 {
        return CountdownTick::Go;
    }
    let digit = countdown_digit(state.remaining_secs);
    if digit < state.last_announced_digit {
        state.last_announced_digit = digit;
        return CountdownTick::Beep(digit);
    }
    CountdownTick::None
}

/// Determines the target state when resuming from pause (`Ready` skips the countdown).
pub fn next_state_on_resume(run_state: RunState) -> PauseState {
    if run_state == RunState::Ready {
        PauseState::Running
    } else {
        PauseState::Countdown
    }
}

/// Returns `true` when either `Q` or `Escape` was just pressed.
pub fn is_pause_toggle_pressed(keys: &ButtonInput<KeyCode>) -> bool {
    keys.just_pressed(KeyCode::KeyQ) || keys.just_pressed(KeyCode::Escape)
}

fn current_track_index(track_id: &str) -> usize {
    TrackId::ALL
        .iter()
        .position(|id| id.id() == track_id)
        .unwrap_or(0)
}

fn current_car_index(car_id: CarModelId) -> usize {
    CarModelId::ALL
        .iter()
        .position(|&id| id == car_id)
        .unwrap_or(0)
}

fn collect_track_pbs(
    session: &sim::GameSession,
    car_id: CarModelId,
    persistence_enabled: bool,
) -> Vec<Option<f32>> {
    TrackId::ALL
        .iter()
        .map(|id| {
            if id.id() == session.track.id {
                session.best_lap_time()
            } else if persistence_enabled {
                persistence::load_best_ghost(id.id(), car_id).map(|g| g.lap_time)
            } else {
                None
            }
        })
        .collect()
}

fn spawn_countdown_overlay_if_missing(
    mut commands: Commands,
    existing: Query<Entity, With<CountdownOverlayRoot>>,
) {
    if existing.is_empty() {
        spawn_countdown_overlay(&mut commands);
    }
}

fn enter_paused_system(
    mut commands: Commands,
    session: Res<SimSessionResource>,
    car_design: Option<Res<CarDesignHotReload>>,
    persistence_enabled: Option<Res<TrackPersistenceEnabled>>,
    mut menu_state: ResMut<PauseMenuState>,
    mut countdown_overlay: Query<&mut Visibility, With<CountdownOverlayRoot>>,
) {
    let persist = persistence_enabled.is_some_and(|e| e.0);
    let active_car = car_design
        .as_deref()
        .map_or(CarModelId::default(), |c| c.design.model);
    menu_state.view = PauseView::Main;
    menu_state.selected = PauseMenuItem::Resume;
    menu_state.selected_track_index = current_track_index(&session.0.track.id);
    menu_state.selected_car_index = current_car_index(active_car);
    menu_state.track_pbs = collect_track_pbs(&session.0, active_car, persist);
    menu_state.web_close_attempted = false;
    for mut vis in &mut countdown_overlay {
        *vis = Visibility::Hidden;
    }
    spawn_pause_menu(&mut commands, &menu_state, &session.0, active_car);
}

fn despawn_pause_menu_system(
    mut commands: Commands,
    root_query: Query<Entity, With<PauseMenuRoot>>,
) {
    for entity in &root_query {
        commands.entity(entity).despawn();
    }
}

fn enter_countdown_system(
    mut countdown: ResMut<ResumeCountdown>,
    audio_ctrl: Option<Res<AudioControl>>,
    mut overlay: Query<&mut Visibility, With<CountdownOverlayRoot>>,
    mut num_text: Query<(&mut Text, &mut TextFont, &mut TextColor), With<CountdownNumberText>>,
) {
    countdown.remaining_secs = COUNTDOWN_DURATION_SECS;
    countdown.last_announced_digit = 3;
    if let Some(audio) = audio_ctrl {
        audio.trigger_countdown_beep(false);
    }
    set_countdown_display("3", 76.0, COUNTDOWN_NUM_COLOR, &mut overlay, &mut num_text);
}

fn handle_pause_toggle_system(
    keys: Res<ButtonInput<KeyCode>>,
    pause_state: Res<State<PauseState>>,
    mut next_pause: ResMut<NextState<PauseState>>,
) {
    if matches!(
        pause_state.get(),
        PauseState::Running | PauseState::Countdown
    ) && is_pause_toggle_pressed(&keys)
    {
        next_pause.set(PauseState::Paused);
    }
}

fn handle_pause_menu_input_system(
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    session: Res<SimSessionResource>,
    car_design: Option<Res<CarDesignHotReload>>,
    mut menu_state: ResMut<PauseMenuState>,
    mut next_pause: ResMut<NextState<PauseState>>,
    mut pending_restart: ResMut<PendingRestart>,
    mut pending_switch: ResMut<PendingTrackSwitch>,
    mut pending_car_switch: ResMut<PendingCarSwitch>,
    main_buttons: Query<(Ref<RelativeCursorPosition>, &PauseMenuButton)>,
    track_buttons: Query<(Ref<RelativeCursorPosition>, &TrackSelectButton)>,
    car_buttons: Query<(Ref<RelativeCursorPosition>, &CarSelectButton)>,
    mut app_exit: MessageWriter<AppExit>,
) {
    let active_car = car_design
        .as_deref()
        .map_or(CarModelId::default(), |c| c.design.model);
    match menu_state.view {
        PauseView::Main => handle_main_menu_input(
            &keys,
            &mouse_buttons,
            &session,
            active_car,
            &mut menu_state,
            &mut next_pause,
            &mut pending_restart,
            &mut pending_car_switch,
            &main_buttons,
            &mut app_exit,
        ),
        PauseView::TrackSelect => handle_track_select_input(
            &keys,
            &mouse_buttons,
            &session,
            &mut menu_state,
            &mut next_pause,
            &mut pending_switch,
            &track_buttons,
        ),
        PauseView::CarSelect => handle_car_select_input(
            &keys,
            &mouse_buttons,
            &session,
            active_car,
            &mut menu_state,
            &mut next_pause,
            &mut pending_car_switch,
            &car_buttons,
        ),
    }
}

fn hovered_or_clicked<C: Component, T: Copy>(
    hovered: &Query<(Ref<RelativeCursorPosition>, &C)>,
    left_clicked: bool,
    extract: fn(&C) -> T,
    current: &mut T,
) -> Option<T> {
    let mut activated = None;
    for (rel_pos, comp) in hovered {
        if rel_pos.cursor_over() {
            let val = extract(comp);
            if rel_pos.is_changed() {
                *current = val;
            }
            if left_clicked {
                activated = Some(val);
            }
        }
    }
    activated
}

fn handle_main_menu_input(
    keys: &ButtonInput<KeyCode>,
    mouse_buttons: &ButtonInput<MouseButton>,
    session: &SimSessionResource,
    active_car: CarModelId,
    menu_state: &mut PauseMenuState,
    next_pause: &mut NextState<PauseState>,
    pending_restart: &mut PendingRestart,
    pending_car_switch: &mut PendingCarSwitch,
    hovered_buttons: &Query<(Ref<RelativeCursorPosition>, &PauseMenuButton)>,
    app_exit: &mut MessageWriter<AppExit>,
) {
    if is_pause_toggle_pressed(keys) {
        pending_car_switch.0 = None;
        next_pause.set(next_state_on_resume(session.0.run_state));
        return;
    }

    if keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::ArrowUp) {
        menu_state.selected = menu_state.selected.prev();
    } else if keys.just_pressed(KeyCode::KeyS) || keys.just_pressed(KeyCode::ArrowDown) {
        menu_state.selected = menu_state.selected.next();
    }

    let mut activated = hovered_or_clicked(
        hovered_buttons,
        mouse_buttons.just_pressed(MouseButton::Left),
        |b| b.0,
        &mut menu_state.selected,
    );
    if activated.is_none()
        && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space))
    {
        activated = Some(menu_state.selected);
    }

    match activated {
        Some(PauseMenuItem::Resume) => {
            pending_car_switch.0 = None;
            next_pause.set(next_state_on_resume(session.0.run_state));
        }
        Some(PauseMenuItem::Restart) => {
            pending_car_switch.0 = None;
            pending_restart.0 = true;
            next_pause.set(PauseState::Running);
        }
        Some(PauseMenuItem::ChangeTrack) => {
            menu_state.view = PauseView::TrackSelect;
            menu_state.selected_track_index = current_track_index(&session.0.track.id);
        }
        Some(PauseMenuItem::ChangeCar) => {
            menu_state.view = PauseView::CarSelect;
            menu_state.selected_car_index = current_car_index(active_car);
        }
        Some(PauseMenuItem::Quit) => trigger_quit(menu_state, app_exit),
        None => {}
    }
}

fn handle_track_select_input(
    keys: &ButtonInput<KeyCode>,
    mouse_buttons: &ButtonInput<MouseButton>,
    session: &SimSessionResource,
    menu_state: &mut PauseMenuState,
    next_pause: &mut NextState<PauseState>,
    pending_switch: &mut PendingTrackSwitch,
    hovered_buttons: &Query<(Ref<RelativeCursorPosition>, &TrackSelectButton)>,
) {
    if is_pause_toggle_pressed(keys) {
        menu_state.view = PauseView::Main;
        menu_state.selected = PauseMenuItem::ChangeTrack;
        return;
    }

    let item_count = TrackId::ALL.len() + 1;
    if keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::ArrowUp) {
        menu_state.selected_track_index =
            (menu_state.selected_track_index + item_count - 1) % item_count;
    } else if keys.just_pressed(KeyCode::KeyS) || keys.just_pressed(KeyCode::ArrowDown) {
        menu_state.selected_track_index = (menu_state.selected_track_index + 1) % item_count;
    }

    let mut activated = hovered_or_clicked(
        hovered_buttons,
        mouse_buttons.just_pressed(MouseButton::Left),
        |b| b.0,
        &mut menu_state.selected_track_index,
    );
    if activated.is_none()
        && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space))
    {
        activated = Some(menu_state.selected_track_index);
    }

    let Some(idx) = activated else {
        return;
    };
    if idx == TrackId::ALL.len() {
        menu_state.view = PauseView::Main;
        menu_state.selected = PauseMenuItem::ChangeTrack;
        return;
    }
    if let Some(&track_id) = TrackId::ALL.get(idx) {
        if track_id.id() == session.0.track.id {
            next_pause.set(next_state_on_resume(session.0.run_state));
        } else {
            pending_switch.0 = Some(track_id);
        }
    }
}

fn handle_car_select_input(
    keys: &ButtonInput<KeyCode>,
    mouse_buttons: &ButtonInput<MouseButton>,
    session: &SimSessionResource,
    active_car: CarModelId,
    menu_state: &mut PauseMenuState,
    next_pause: &mut NextState<PauseState>,
    pending_car_switch: &mut PendingCarSwitch,
    hovered_buttons: &Query<(Ref<RelativeCursorPosition>, &CarSelectButton)>,
) {
    if is_pause_toggle_pressed(keys) {
        pending_car_switch.0 = None;
        menu_state.view = PauseView::Main;
        menu_state.selected = PauseMenuItem::ChangeCar;
        return;
    }

    let item_count = CarModelId::ALL.len() + 1;
    if keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::ArrowUp) {
        menu_state.selected_car_index =
            (menu_state.selected_car_index + item_count - 1) % item_count;
    } else if keys.just_pressed(KeyCode::KeyS) || keys.just_pressed(KeyCode::ArrowDown) {
        menu_state.selected_car_index = (menu_state.selected_car_index + 1) % item_count;
    }

    let mut activated = hovered_or_clicked(
        hovered_buttons,
        mouse_buttons.just_pressed(MouseButton::Left),
        |b| b.0,
        &mut menu_state.selected_car_index,
    );
    if activated.is_none()
        && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space))
    {
        activated = Some(menu_state.selected_car_index);
    }

    let Some(idx) = activated else {
        return;
    };
    if idx == CarModelId::ALL.len() {
        pending_car_switch.0 = None;
        menu_state.view = PauseView::Main;
        menu_state.selected = PauseMenuItem::ChangeCar;
        return;
    }
    if let Some(&car_id) = CarModelId::ALL.get(idx) {
        if car_id == active_car {
            pending_car_switch.0 = None;
            next_pause.set(next_state_on_resume(session.0.run_state));
        } else {
            pending_car_switch.0 = Some(car_id);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn trigger_quit(_menu_state: &mut PauseMenuState, app_exit: &mut MessageWriter<AppExit>) {
    app_exit.write(AppExit::Success);
}

#[cfg(target_arch = "wasm32")]
fn trigger_quit(menu_state: &mut PauseMenuState, _app_exit: &mut MessageWriter<AppExit>) {
    if let Some(win) = web_sys::window() {
        let _ = win.close();
    }
    menu_state.web_close_attempted = true;
}

fn tick_resume_countdown_system(
    time: Res<Time>,
    mut countdown: ResMut<ResumeCountdown>,
    mut next_pause: ResMut<NextState<PauseState>>,
    audio_ctrl: Option<Res<AudioControl>>,
    mut overlay: Query<&mut Visibility, With<CountdownOverlayRoot>>,
    mut num_text: Query<(&mut Text, &mut TextFont, &mut TextColor), With<CountdownNumberText>>,
) {
    match advance_countdown(&mut countdown, time.delta_secs()) {
        CountdownTick::None => {}
        CountdownTick::Beep(digit) => {
            if let Some(audio) = audio_ctrl {
                audio.trigger_countdown_beep(false);
            }
            let label = digit.to_string();
            set_countdown_display(
                &label,
                76.0,
                COUNTDOWN_NUM_COLOR,
                &mut overlay,
                &mut num_text,
            );
        }
        CountdownTick::Go => {
            if let Some(audio) = audio_ctrl {
                audio.trigger_countdown_beep(true);
            }
            for mut vis in &mut overlay {
                *vis = Visibility::Hidden;
            }
            next_pause.set(PauseState::Running);
        }
    }
}

#[cfg(test)]
mod tests;
