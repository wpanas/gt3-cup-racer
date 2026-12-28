//! Headless `Bevy` app builder and offscreen GPU render-target capture helpers.

use std::time::Duration;

use bevy::{
    app::SubApps,
    asset::RenderAssetUsages,
    light::cluster::Clusters,
    prelude::*,
    render::{
        RenderPlugin,
        render_resource::{PollType, TextureFormat, TextureUsages},
        renderer::RenderDevice,
    },
    time::TimeUpdateStrategy,
    window::ExitCondition,
    winit::WinitPlugin,
};

use crate::OffscreenRenderTarget;

/// Returns the headless window plugin, synchronous render plugin, and fixed manual frame timing
/// configuration used by offscreen rendering binaries.
#[must_use]
pub fn headless_plugin_config(fps: f64) -> (WindowPlugin, RenderPlugin, TimeUpdateStrategy) {
    let window_plugin = WindowPlugin {
        primary_window: None,
        exit_condition: ExitCondition::DontExit,
        ..default()
    };
    let render_plugin = RenderPlugin {
        synchronous_pipeline_compilation: true,
        ..default()
    };
    let time_strategy = TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / fps));
    (window_plugin, render_plugin, time_strategy)
}

/// Controls whether headless cameras execute GPU render passes on the current frame.
///
/// When `enabled` is `false`, cameras are deactivated before `RenderApp` extraction so `Main`
/// simulation, visual effects, HUD state, and asset uploads still advance without running
/// expensive software/GPU rasterization passes.
#[derive(Resource, Debug, Clone, Copy)]
pub struct HeadlessRenderGate {
    pub enabled: bool,
}

impl Default for HeadlessRenderGate {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Default cluster far depth used when GPU light clustering has not yet completed a
/// prior rendered frame's readback (`last_frame_farthest_z` is `None`). Matches the
/// camera far clip plane so all `PointLight` and `SpotLight` sources illuminate the very
/// first rendered frame identically to multi-frame capture.
const HEADLESS_INITIAL_CLUSTER_FAR_Z: f32 = 900.0;

fn enable_headless_cameras_system(mut cameras: Query<(&mut Camera, Option<&mut Clusters>)>) {
    for (mut camera, clusters) in &mut cameras {
        if !camera.is_active {
            camera.is_active = true;
        }
        if let Some(mut clusters) = clusters
            && clusters.last_frame_farthest_z.is_none_or(|z| z <= 1.0)
        {
            clusters.last_frame_farthest_z = Some(HEADLESS_INITIAL_CLUSTER_FAR_Z);
        }
    }
}

fn apply_headless_camera_gate_system(
    gate: Res<HeadlessRenderGate>,
    mut cameras: Query<&mut Camera>,
) {
    if gate.enabled {
        return;
    }
    for mut camera in &mut cameras {
        if camera.is_active {
            camera.is_active = false;
        }
    }
}

/// Builds a headless Bevy [`App`] with no OS window, synchronous pipeline compilation,
/// audio/winit disabled, and a fixed manual frame duration matching `fps`.
pub fn create_headless_app(fps: f64) -> App {
    let mut app = App::new();
    let (window_plugin, render_plugin, time_strategy) = headless_plugin_config(fps);

    app.add_plugins(
        DefaultPlugins
            .set(crate::car_mesh::configured_asset_plugin())
            .set(window_plugin)
            .set(render_plugin)
            .disable::<WinitPlugin>()
            .disable::<bevy::audio::AudioPlugin>(),
    );
    app.insert_resource(time_strategy);
    app.init_resource::<HeadlessRenderGate>();
    // Keep cameras active through Update/PostUpdate so camera projection, frusta,
    // visibility, UI layout, and light clusters stay up to date every frame; only
    // deactivate in Last (right before RenderApp extraction) when GPU rendering is gated.
    app.add_systems(First, enable_headless_cameras_system);
    app.add_systems(Last, apply_headless_camera_gate_system);
    app
}

/// Enables or disables GPU camera rendering for subsequent headless frames.
pub fn set_render_enabled(sub_apps: &mut SubApps, enabled: bool) {
    sub_apps
        .main
        .world_mut()
        .resource_mut::<HeadlessRenderGate>()
        .enabled = enabled;
}

/// Creates an offscreen RGBA8 sRGB render target image usable for GPU screenshot readback.
#[must_use]
pub fn create_offscreen_target_image(width: u32, height: u32) -> Image {
    let mut target_image =
        Image::new_target_texture(width, height, TextureFormat::Rgba8UnormSrgb, None);
    target_image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    target_image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    target_image
}

/// Allocates and inserts an [`OffscreenRenderTarget`] resource into `app`, returning its handle.
pub fn attach_offscreen_target(app: &mut App, width: u32, height: u32) -> Handle<Image> {
    let target_image = create_offscreen_target_image(width, height);
    let target_handle = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(target_image);
    app.insert_resource(OffscreenRenderTarget(target_handle.clone()));
    target_handle
}

/// Steps all sub-apps by one frame and blocks until the GPU finishes queued work.
pub fn update_and_wait(sub_apps: &mut SubApps) {
    sub_apps.update();
    sub_apps
        .main
        .world()
        .resource::<RenderDevice>()
        .wgpu_device()
        .poll(PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .expect("wgpu device poll failed");
}

/// Extracts tightly packed RGBA8 bytes from a captured Bevy [`Image`].
///
/// # Errors
/// Returns an error string if the image cannot be converted to RGBA8 or its dimensions do not
/// match `width` x `height`.
pub fn extract_rgba_bytes(image: &Image, width: u32, height: u32) -> Result<Vec<u8>, String> {
    let expected_len = (width as usize) * (height as usize) * 4;
    if matches!(
        image.texture_descriptor.format,
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
    ) && let Some(ref data) = image.data
        && data.len() == expected_len
    {
        return Ok(data.clone());
    }

    let dyn_img = image
        .clone()
        .try_into_dynamic()
        .map_err(|e| format!("Failed to convert captured frame: {e:?}"))?;
    let rgba = dyn_img.to_rgba8();
    if rgba.width() != width || rgba.height() != height {
        return Err(format!(
            "Captured frame dimensions {}x{} do not match expected {}x{}",
            rgba.width(),
            rgba.height(),
            width,
            height
        ));
    }
    Ok(rgba.into_raw())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::render_resource::{Extent3d, TextureDimension};

    #[test]
    fn headless_plugin_config_disables_window_and_enables_sync_pipelines() {
        let (window_plugin, render_plugin, time_strategy) = headless_plugin_config(60.0);
        assert!(window_plugin.primary_window.is_none());
        assert!(matches!(
            window_plugin.exit_condition,
            ExitCondition::DontExit
        ));
        assert!(render_plugin.synchronous_pipeline_compilation);
        assert!(matches!(
            time_strategy,
            TimeUpdateStrategy::ManualDuration(d) if (d.as_secs_f64() - 1.0 / 60.0).abs() < 1e-9
        ));
    }

    #[test]
    fn offscreen_target_image_has_copy_src_and_render_world_usage() {
        let img = create_offscreen_target_image(320, 180);
        assert_eq!(img.texture_descriptor.size.width, 320);
        assert_eq!(img.texture_descriptor.size.height, 180);
        assert_eq!(img.texture_descriptor.format, TextureFormat::Rgba8UnormSrgb);
        assert_eq!(img.asset_usage, RenderAssetUsages::RENDER_WORLD);
        assert!(
            img.texture_descriptor
                .usage
                .contains(TextureUsages::COPY_SRC)
        );
    }

    #[test]
    fn extract_rgba_bytes_fast_path_returns_raw_rgba() {
        let raw: Vec<u8> = (0..(2 * 2 * 4)).map(|i| i as u8).collect();
        let img = Image::new(
            Extent3d {
                width: 2,
                height: 2,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            raw.clone(),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        let out = extract_rgba_bytes(&img, 2, 2).expect("fast path should succeed");
        assert_eq!(out, raw);
    }

    #[test]
    fn extract_rgba_bytes_rejects_dimension_mismatch() {
        let raw = vec![255u8; 2 * 2 * 4];
        let img = Image::new(
            Extent3d {
                width: 2,
                height: 2,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            raw,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        let err = extract_rgba_bytes(&img, 4, 4).expect_err("dimension mismatch should fail");
        assert!(err.contains("2x2"), "unexpected error: {err}");
        assert!(err.contains("4x4"), "unexpected error: {err}");
    }

    #[test]
    fn attach_offscreen_target_inserts_resource_and_asset() {
        let mut app = App::new();
        app.insert_resource(Assets::<Image>::default());
        let handle = attach_offscreen_target(&mut app, 640, 360);
        let res = app.world().resource::<OffscreenRenderTarget>();
        assert_eq!(res.0, handle);
        let assets = app.world().resource::<Assets<Image>>();
        let img = assets.get(&handle).expect("image asset should exist");
        assert_eq!(img.texture_descriptor.size.width, 640);
        assert_eq!(img.texture_descriptor.size.height, 360);
    }

    #[test]
    fn extract_rgba_bytes_rejects_unconvertible_image() {
        let img = Image::new(
            Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            vec![0u8; 4],
            TextureFormat::Depth32Float,
            RenderAssetUsages::default(),
        );
        let err = extract_rgba_bytes(&img, 1, 1).expect_err("depth format should fail");
        assert!(err.contains("Failed to convert captured frame"));
    }

    #[test]
    fn extract_rgba_bytes_converts_bgra_fallback() {
        let raw = vec![10u8, 20, 30, 255];
        let img = Image::new(
            Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            raw,
            TextureFormat::Bgra8UnormSrgb,
            RenderAssetUsages::default(),
        );
        let out = extract_rgba_bytes(&img, 1, 1).expect("bgra conversion should succeed");
        assert_eq!(out, vec![30, 20, 10, 255]);
    }

    #[test]
    fn headless_render_gate_toggles_camera_active_flag_and_seeds_cluster_far_z() {
        let mut world = World::new();
        world.init_resource::<HeadlessRenderGate>();
        let cam = world.spawn((Camera::default(), Clusters::default())).id();

        let mut gate_sched = Schedule::default();
        gate_sched.add_systems(apply_headless_camera_gate_system);
        let mut enable_sched = Schedule::default();
        enable_sched.add_systems(enable_headless_cameras_system);

        world.resource_mut::<HeadlessRenderGate>().enabled = false;
        gate_sched.run(&mut world);
        assert!(
            !world
                .entity(cam)
                .get::<Camera>()
                .expect("camera exists")
                .is_active
        );

        // Simulate Bevy's assign_objects_to_clusters resetting last_frame_farthest_z to 0.0
        // on a non-rendered frame.
        world
            .entity_mut(cam)
            .get_mut::<Clusters>()
            .expect("clusters exists")
            .last_frame_farthest_z = Some(0.0);

        enable_sched.run(&mut world);
        assert!(
            world
                .entity(cam)
                .get::<Camera>()
                .expect("camera exists")
                .is_active
        );
        assert_eq!(
            world
                .entity(cam)
                .get::<Clusters>()
                .expect("clusters exists")
                .last_frame_farthest_z,
            Some(HEADLESS_INITIAL_CLUSTER_FAR_Z)
        );

        // Valid cluster depths from previous GPU readbacks are preserved.
        world
            .entity_mut(cam)
            .get_mut::<Clusters>()
            .expect("clusters exists")
            .last_frame_farthest_z = Some(240.0);
        enable_sched.run(&mut world);
        assert_eq!(
            world
                .entity(cam)
                .get::<Clusters>()
                .expect("clusters exists")
                .last_frame_farthest_z,
            Some(240.0)
        );

        world.resource_mut::<HeadlessRenderGate>().enabled = true;
        gate_sched.run(&mut world);
        assert!(
            world
                .entity(cam)
                .get::<Camera>()
                .expect("camera exists")
                .is_active
        );
    }
}
