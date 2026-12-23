//! Pause menu overlay (`Q` / `Esc`) and 3-second resume countdown.

mod ui;

use bevy::app::AppExit;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use sim::RunState;

use crate::{SimSessionResource, audio::AudioControl, loading::AppState};

use ui::{
    COUNTDOWN_NUM_COLOR, CountdownNumberText, set_countdown_display, spawn_pause_menu,
    sync_pause_menu_visuals_system,
};
pub use ui::{CountdownOverlayRoot, PauseMenuButton, PauseMenuRoot, spawn_countdown_overlay};

pub const COUNTDOWN_DURATION_SECS: f32 = 3.0;

/// Gameplay pause sub-state under `AppState::Playing`.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PauseState {
    #[default]
    Running,
    Paused,
    Countdown,
}

/// Selectable options in the pause menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PauseMenuItem {
    #[default]
    Resume,
    Quit,
}

impl PauseMenuItem {
    #[must_use]
    pub fn toggle(self) -> Self {
        match self {
            Self::Resume => Self::Quit,
            Self::Quit => Self::Resume,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Resume => "RESUME",
            Self::Quit => "QUIT",
        }
    }
}

/// Tracks pause menu selection and web tab-close fallback state.
#[derive(Resource, Debug, Default)]
pub struct PauseMenuState {
    pub selected: PauseMenuItem,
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
    mut menu_state: ResMut<PauseMenuState>,
    mut countdown_overlay: Query<&mut Visibility, With<CountdownOverlayRoot>>,
) {
    menu_state.selected = PauseMenuItem::Resume;
    menu_state.web_close_attempted = false;
    for mut vis in &mut countdown_overlay {
        *vis = Visibility::Hidden;
    }
    spawn_pause_menu(&mut commands);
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
    mut menu_state: ResMut<PauseMenuState>,
    mut next_pause: ResMut<NextState<PauseState>>,
    hovered_buttons: Query<(Ref<RelativeCursorPosition>, &PauseMenuButton)>,
    mut app_exit: MessageWriter<AppExit>,
) {
    if is_pause_toggle_pressed(&keys) {
        next_pause.set(next_state_on_resume(session.0.run_state));
        return;
    }

    if keys.just_pressed(KeyCode::KeyW)
        || keys.just_pressed(KeyCode::ArrowUp)
        || keys.just_pressed(KeyCode::KeyS)
        || keys.just_pressed(KeyCode::ArrowDown)
    {
        menu_state.selected = menu_state.selected.toggle();
    }

    let mut activated: Option<PauseMenuItem> = None;
    let left_clicked = mouse_buttons.just_pressed(MouseButton::Left);
    for (rel_pos, btn) in &hovered_buttons {
        if rel_pos.cursor_over() {
            if rel_pos.is_changed() {
                menu_state.selected = btn.0;
            }
            if left_clicked {
                activated = Some(btn.0);
            }
        }
    }

    if activated.is_none()
        && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space))
    {
        activated = Some(menu_state.selected);
    }

    match activated {
        Some(PauseMenuItem::Resume) => {
            next_pause.set(next_state_on_resume(session.0.run_state));
        }
        Some(PauseMenuItem::Quit) => {
            trigger_quit(&mut menu_state, &mut app_exit);
        }
        None => {}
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
mod tests {
    use super::*;
    use sim::{GameSession, Track};

    #[test]
    fn pause_menu_item_toggles_and_formats() {
        assert_eq!(PauseMenuItem::Resume.toggle(), PauseMenuItem::Quit);
        assert_eq!(PauseMenuItem::Quit.toggle(), PauseMenuItem::Resume);
        assert_eq!(PauseMenuItem::Resume.label(), "RESUME");
        assert_eq!(PauseMenuItem::Quit.label(), "QUIT");
    }

    #[test]
    fn next_state_on_resume_skips_countdown_in_ready_state() {
        assert_eq!(next_state_on_resume(RunState::Ready), PauseState::Running);
        assert_eq!(next_state_on_resume(RunState::RunUp), PauseState::Countdown);
        assert_eq!(
            next_state_on_resume(RunState::Racing),
            PauseState::Countdown
        );
    }

    #[test]
    fn advance_countdown_emits_3_2_1_and_go() {
        let mut cd = ResumeCountdown {
            remaining_secs: COUNTDOWN_DURATION_SECS,
            last_announced_digit: 3,
        };
        assert_eq!(countdown_digit(3.0), 3);
        assert_eq!(countdown_digit(2.01), 3);
        assert_eq!(countdown_digit(2.0), 2);
        assert_eq!(countdown_digit(1.0), 1);

        assert_eq!(advance_countdown(&mut cd, 0.5), CountdownTick::None);
        assert_eq!(advance_countdown(&mut cd, 0.55), CountdownTick::Beep(2));
        assert_eq!(advance_countdown(&mut cd, 0.85), CountdownTick::None);
        assert_eq!(advance_countdown(&mut cd, 0.2), CountdownTick::Beep(1));
        assert_eq!(advance_countdown(&mut cd, 1.0), CountdownTick::Go);
    }

    #[test]
    fn is_pause_toggle_pressed_accepts_q_and_escape() {
        let mut keys = ButtonInput::<KeyCode>::default();
        assert!(!is_pause_toggle_pressed(&keys));
        keys.press(KeyCode::KeyQ);
        assert!(is_pause_toggle_pressed(&keys));

        let mut esc_keys = ButtonInput::<KeyCode>::default();
        esc_keys.press(KeyCode::Escape);
        assert!(is_pause_toggle_pressed(&esc_keys));
    }

    #[test]
    fn pause_menu_and_countdown_ecs_schedules_run_without_conflicts() {
        let mut world = World::new();
        let session = GameSession::new(Track::stuttgart_cup_ring(), None);
        world.insert_resource(SimSessionResource(session));
        world.insert_resource(PauseMenuState::default());
        world.insert_resource(ResumeCountdown::default());
        world.insert_resource(ButtonInput::<KeyCode>::default());
        world.insert_resource(ButtonInput::<MouseButton>::default());
        world.insert_resource(Time::<()>::default());
        world.insert_resource(State::new(PauseState::Paused));
        world.insert_resource(NextState::<PauseState>::default());
        world.insert_resource(Messages::<AppExit>::default());

        let mut enter_sched = Schedule::default();
        enter_sched.add_systems((spawn_countdown_overlay_if_missing, enter_paused_system));
        enter_sched.run(&mut world);

        assert_eq!(
            world
                .query_filtered::<Entity, With<PauseMenuRoot>>()
                .iter(&world)
                .count(),
            1
        );
        assert_eq!(
            world
                .query_filtered::<Entity, With<CountdownOverlayRoot>>()
                .iter(&world)
                .count(),
            1
        );

        let mut update_sched = Schedule::default();
        update_sched.add_systems((
            handle_pause_toggle_system,
            handle_pause_menu_input_system,
            sync_pause_menu_visuals_system,
            tick_resume_countdown_system,
        ));
        update_sched.run(&mut world);

        let mut exit_sched = Schedule::default();
        exit_sched.add_systems((despawn_pause_menu_system, enter_countdown_system));
        exit_sched.run(&mut world);

        assert_eq!(
            world
                .query_filtered::<Entity, With<PauseMenuRoot>>()
                .iter(&world)
                .count(),
            0
        );
        let vis = world
            .query_filtered::<&Visibility, With<CountdownOverlayRoot>>()
            .single(&world)
            .unwrap();
        assert_eq!(*vis, Visibility::Inherited);
    }
}
