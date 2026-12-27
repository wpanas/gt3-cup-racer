//! Unit tests for staged loading and circuit switching.

use super::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use sim::{AtmospherePreset, GameSession, Track, TrackId};
use std::time::Duration;

fn build_loading_test_app() -> App {
    use bevy::image::{CompressedImageFormats, ImageLoader};

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        car_mesh::configured_asset_plugin(),
        ImagePlugin::default(),
        car_mesh::CarAssetPlugin,
    ))
    .register_asset_loader(ImageLoader::new(CompressedImageFormats::NONE))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        50,
    )))
    .init_asset::<Mesh>()
    .init_asset::<StandardMaterial>()
    .init_asset::<wet_asphalt::WetAsphaltMaterial>()
    .init_asset::<volumetric_beam::VolumetricBeamMaterial>()
    .init_asset::<coastal_sea::CoastalSeaMaterial>()
    .insert_resource(SimSessionResource(GameSession::new(
        Track::stuttgart_cup_ring(),
        None,
    )))
    .insert_resource(crate::atmosphere::ActiveAtmosphere(
        AtmospherePreset::NightRain,
    ))
    .insert_resource(ClearColor::default())
    .insert_resource(GlobalAmbientLight::default())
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
    for _ in 0..1000 {
        app.update();
        if *app.world().resource::<State<AppState>>().get() == AppState::Playing {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("app did not reach AppState::Playing within 1000 updates");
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

fn assert_active_scene(
    app: &mut App,
    expected_track_id: &str,
    expected_atmosphere: AtmospherePreset,
) {
    assert_eq!(
        app.world().resource::<SimSessionResource>().0.track.id,
        expected_track_id
    );
    assert_eq!(
        app.world()
            .resource::<crate::atmosphere::ActiveAtmosphere>()
            .0,
        expected_atmosphere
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
    assert_active_scene(&mut app, "stuttgart_cup_ring", AtmospherePreset::NightRain);

    switch_track_and_run_until_playing(&mut app, TrackId::Zandvoort);
    assert_active_scene(&mut app, "zandvoort", AtmospherePreset::GoldenMorning);

    switch_track_and_run_until_playing(&mut app, TrackId::StuttgartCupRing);
    assert_active_scene(&mut app, "stuttgart_cup_ring", AtmospherePreset::NightRain);
}
