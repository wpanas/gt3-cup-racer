//! Unit and ECS schedule tests for the pause menu and track selector.

use super::*;
use sim::{GameSession, Track};

fn setup_pause_test_world(track: Track) -> World {
    let mut world = World::new();
    world.insert_resource(SimSessionResource(GameSession::new(track, None)));
    world.insert_resource(TrackPersistenceEnabled(false));
    world.insert_resource(PendingTrackSwitch::default());
    world.insert_resource(PendingCarSwitch::default());
    world.insert_resource(PendingRestart::default());
    world.insert_resource(CarDesignHotReload::default_watch());
    world.insert_resource(PauseMenuState::default());
    world.insert_resource(ResumeCountdown::default());
    world.insert_resource(ButtonInput::<KeyCode>::default());
    world.insert_resource(ButtonInput::<MouseButton>::default());
    world.insert_resource(Time::<()>::default());
    world.insert_resource(State::new(PauseState::Paused));
    world.insert_resource(NextState::<PauseState>::default());
    world.insert_resource(Messages::<AppExit>::default());
    world
}

fn step_key(world: &mut World, sched: &mut Schedule, key: Option<KeyCode>) {
    let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
    keys.reset_all();
    if let Some(k) = key {
        keys.press(k);
    }
    sched.run(world);
}

fn count_entities<T: Component>(world: &mut World) -> usize {
    world
        .query_filtered::<Entity, With<T>>()
        .iter(world)
        .count()
}

#[test]
fn pause_menu_item_navigates_and_formats() {
    assert_eq!(PauseMenuItem::Resume.next(), PauseMenuItem::Restart);
    assert_eq!(PauseMenuItem::Restart.next(), PauseMenuItem::ChangeTrack);
    assert_eq!(PauseMenuItem::ChangeTrack.next(), PauseMenuItem::ChangeCar);
    assert_eq!(PauseMenuItem::ChangeCar.next(), PauseMenuItem::Quit);
    assert_eq!(PauseMenuItem::Quit.next(), PauseMenuItem::Resume);
    assert_eq!(PauseMenuItem::Resume.prev(), PauseMenuItem::Quit);
    assert_eq!(PauseMenuItem::Quit.prev(), PauseMenuItem::ChangeCar);
    assert_eq!(PauseMenuItem::ChangeCar.prev(), PauseMenuItem::ChangeTrack);
    assert_eq!(PauseMenuItem::ChangeTrack.prev(), PauseMenuItem::Restart);
    assert_eq!(PauseMenuItem::Restart.prev(), PauseMenuItem::Resume);
    assert_eq!(PauseMenuItem::Resume.label(), "RESUME");
    assert_eq!(PauseMenuItem::Restart.label(), "RESTART");
    assert_eq!(PauseMenuItem::ChangeTrack.label(), "CHANGE TRACK");
    assert_eq!(PauseMenuItem::ChangeCar.label(), "CHANGE CAR");
    assert_eq!(PauseMenuItem::Quit.label(), "QUIT");
}

#[test]
fn resume_state_toggle_keys_and_countdown_work() {
    assert_eq!(next_state_on_resume(RunState::Ready), PauseState::Running);
    assert_eq!(next_state_on_resume(RunState::RunUp), PauseState::Countdown);
    assert_eq!(
        next_state_on_resume(RunState::Racing),
        PauseState::Countdown
    );

    let mut keys = ButtonInput::<KeyCode>::default();
    assert!(!is_pause_toggle_pressed(&keys));
    keys.press(KeyCode::KeyQ);
    assert!(is_pause_toggle_pressed(&keys));
    keys.reset_all();
    keys.press(KeyCode::Escape);
    assert!(is_pause_toggle_pressed(&keys));

    let mut cd = ResumeCountdown {
        remaining_secs: COUNTDOWN_DURATION_SECS,
        last_announced_digit: 3,
    };
    assert_eq!(
        (
            countdown_digit(3.0),
            countdown_digit(2.0),
            countdown_digit(1.0)
        ),
        (3, 2, 1)
    );
    assert_eq!(advance_countdown(&mut cd, 0.5), CountdownTick::None);
    assert_eq!(advance_countdown(&mut cd, 0.55), CountdownTick::Beep(2));
    assert_eq!(advance_countdown(&mut cd, 0.85), CountdownTick::None);
    assert_eq!(advance_countdown(&mut cd, 0.2), CountdownTick::Beep(1));
    assert_eq!(advance_countdown(&mut cd, 1.0), CountdownTick::Go);
}

#[test]
fn pause_view_transitions_and_track_selection_work_in_ecs() {
    let mut world = setup_pause_test_world(Track::stuttgart_cup_ring());
    let mut enter_sched = Schedule::default();
    enter_sched.add_systems(enter_paused_system);
    enter_sched.run(&mut world);

    let mut update_sched = Schedule::default();
    update_sched.add_systems((
        handle_pause_menu_input_system,
        sync_pause_menu_visuals_system,
    ));

    step_key(&mut world, &mut update_sched, Some(KeyCode::KeyS));
    assert_eq!(
        world.resource::<PauseMenuState>().selected,
        PauseMenuItem::Restart
    );

    step_key(&mut world, &mut update_sched, Some(KeyCode::KeyS));
    assert_eq!(
        world.resource::<PauseMenuState>().selected,
        PauseMenuItem::ChangeTrack
    );

    step_key(&mut world, &mut update_sched, Some(KeyCode::Enter));
    assert_eq!(
        world.resource::<PauseMenuState>().view,
        PauseView::TrackSelect
    );

    step_key(&mut world, &mut update_sched, None);
    assert_eq!(
        count_entities::<TrackSelectButton>(&mut world),
        TrackId::ALL.len() + 1
    );

    step_key(&mut world, &mut update_sched, Some(KeyCode::ArrowDown));
    assert_eq!(world.resource::<PauseMenuState>().selected_track_index, 1);

    step_key(&mut world, &mut update_sched, Some(KeyCode::Enter));
    assert_eq!(
        world.resource::<PendingTrackSwitch>().0,
        Some(TrackId::Zandvoort)
    );

    step_key(&mut world, &mut update_sched, Some(KeyCode::Escape));
    let state = world.resource::<PauseMenuState>();
    assert_eq!(state.view, PauseView::Main);
    assert_eq!(state.selected, PauseMenuItem::ChangeTrack);
}

#[test]
fn selecting_active_track_resumes_and_schedules_run_cleanly() {
    let mut world = setup_pause_test_world(Track::stuttgart_cup_ring());

    let mut enter_sched = Schedule::default();
    enter_sched.add_systems((spawn_countdown_overlay_if_missing, enter_paused_system));
    enter_sched.run(&mut world);
    assert_eq!(count_entities::<PauseMenuRoot>(&mut world), 1);

    {
        let mut menu = world.resource_mut::<PauseMenuState>();
        menu.view = PauseView::TrackSelect;
        menu.selected_track_index = 0;
    }
    let mut update_sched = Schedule::default();
    update_sched.add_systems((
        handle_pause_toggle_system,
        handle_pause_menu_input_system,
        sync_pause_menu_visuals_system,
        tick_resume_countdown_system,
    ));
    step_key(&mut world, &mut update_sched, Some(KeyCode::Enter));
    assert_eq!(world.resource::<PendingTrackSwitch>().0, None);
    assert!(matches!(
        *world.resource::<NextState<PauseState>>(),
        NextState::Pending(PauseState::Running)
    ));

    let mut exit_sched = Schedule::default();
    exit_sched.add_systems((despawn_pause_menu_system, enter_countdown_system));
    exit_sched.run(&mut world);
    assert_eq!(count_entities::<PauseMenuRoot>(&mut world), 0);
}

#[test]
fn selecting_restart_sets_pending_restart_and_resumes_running() {
    let mut world = setup_pause_test_world(Track::stuttgart_cup_ring());
    let mut enter_sched = Schedule::default();
    enter_sched.add_systems(enter_paused_system);
    enter_sched.run(&mut world);

    let mut update_sched = Schedule::default();
    update_sched.add_systems((
        handle_pause_menu_input_system,
        sync_pause_menu_visuals_system,
    ));

    step_key(&mut world, &mut update_sched, Some(KeyCode::KeyS));
    assert_eq!(
        world.resource::<PauseMenuState>().selected,
        PauseMenuItem::Restart
    );

    step_key(&mut world, &mut update_sched, Some(KeyCode::Enter));
    assert!(world.resource::<PendingRestart>().0);
    assert!(matches!(
        *world.resource::<NextState<PauseState>>(),
        NextState::Pending(PauseState::Running)
    ));
}

#[test]
fn car_selection_view_switches_car_and_returns_to_main() {
    let mut world = setup_pause_test_world(Track::stuttgart_cup_ring());
    let mut enter_sched = Schedule::default();
    enter_sched.add_systems(enter_paused_system);
    enter_sched.run(&mut world);

    let mut update_sched = Schedule::default();
    update_sched.add_systems((
        handle_pause_menu_input_system,
        sync_pause_menu_visuals_system,
    ));

    step_key(&mut world, &mut update_sched, Some(KeyCode::KeyS));
    step_key(&mut world, &mut update_sched, Some(KeyCode::KeyS));
    step_key(&mut world, &mut update_sched, Some(KeyCode::KeyS));
    assert_eq!(
        world.resource::<PauseMenuState>().selected,
        PauseMenuItem::ChangeCar
    );

    step_key(&mut world, &mut update_sched, Some(KeyCode::Enter));
    assert_eq!(
        world.resource::<PauseMenuState>().view,
        PauseView::CarSelect
    );

    step_key(&mut world, &mut update_sched, None);
    assert_eq!(
        count_entities::<CarSelectButton>(&mut world),
        CarModelId::ALL.len() + 1
    );

    step_key(&mut world, &mut update_sched, Some(KeyCode::ArrowDown));
    assert_eq!(world.resource::<PauseMenuState>().selected_car_index, 1);

    step_key(&mut world, &mut update_sched, Some(KeyCode::Enter));
    assert_eq!(
        world.resource::<PendingCarSwitch>().0,
        Some(CarModelId::BrennerGt3Cup)
    );

    step_key(&mut world, &mut update_sched, Some(KeyCode::Escape));
    assert_eq!(world.resource::<PendingCarSwitch>().0, None);
    let state = world.resource::<PauseMenuState>();
    assert_eq!(state.view, PauseView::Main);
    assert_eq!(state.selected, PauseMenuItem::ChangeCar);

    // Re-enter CarSelect, trigger a switch, then wrap-up to BACK and cancel via BACK.
    step_key(&mut world, &mut update_sched, Some(KeyCode::Enter));
    assert_eq!(
        world.resource::<PauseMenuState>().view,
        PauseView::CarSelect
    );
    assert_eq!(world.resource::<PauseMenuState>().selected_car_index, 0);
    step_key(&mut world, &mut update_sched, Some(KeyCode::ArrowDown));
    step_key(&mut world, &mut update_sched, Some(KeyCode::Enter));
    assert_eq!(
        world.resource::<PendingCarSwitch>().0,
        Some(CarModelId::BrennerGt3Cup)
    );
    step_key(&mut world, &mut update_sched, Some(KeyCode::ArrowDown));
    assert_eq!(
        world.resource::<PauseMenuState>().selected_car_index,
        CarModelId::ALL.len()
    );
    step_key(&mut world, &mut update_sched, Some(KeyCode::Enter));
    assert_eq!(world.resource::<PendingCarSwitch>().0, None);
    assert_eq!(world.resource::<PauseMenuState>().view, PauseView::Main);
    assert_eq!(
        world.resource::<PauseMenuState>().selected,
        PauseMenuItem::ChangeCar
    );

    // Selecting the currently active car cancels any pending switch and resumes.
    world.resource_mut::<PendingCarSwitch>().0 = Some(CarModelId::BrennerGt3Cup);
    step_key(&mut world, &mut update_sched, Some(KeyCode::Enter));
    step_key(&mut world, &mut update_sched, Some(KeyCode::Enter));
    assert_eq!(world.resource::<PendingCarSwitch>().0, None);
    assert!(matches!(
        *world.resource::<NextState<PauseState>>(),
        NextState::Pending(PauseState::Running)
    ));
}
