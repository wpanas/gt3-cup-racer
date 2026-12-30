//! Headless offscreen multi-angle PNG contact-sheet and single-shot renderer for `car_studio`.

use std::error::Error;
use std::path::PathBuf;
use std::sync::mpsc;

use bevy::{
    app::SubApps,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use game::{
    AutoChaseCamera, SimSessionResource, add_world_and_sync_systems, car_mesh::CarDesignHotReload,
    configure_scene_resources, headless, png, setup_world,
};
use sim::GameSession;

use crate::{
    build_studio_session,
    camera::StudioCameraState,
    cli::{CliConfig, StudioAngle},
    configure_studio_scene_and_strip_game_hud,
};

struct HeadlessStudioApp {
    sub_apps: SubApps,
}

impl HeadlessStudioApp {
    fn new(
        width: u32,
        height: u32,
        session: GameSession,
        hot_reload: CarDesignHotReload,
    ) -> (Self, Handle<Image>) {
        let mut app = headless::create_headless_app(60.0);
        configure_scene_resources(&mut app, session);
        app.insert_resource(hot_reload);
        app.insert_resource(AutoChaseCamera(false));

        let target_handle = headless::attach_offscreen_target(&mut app, width, height);

        add_world_and_sync_systems(&mut app);
        app.add_systems(
            Startup,
            configure_studio_scene_and_strip_game_hud.after(setup_world),
        );

        app.finish();
        app.cleanup();

        let sub_apps = std::mem::take(app.sub_apps_mut());
        (Self { sub_apps }, target_handle)
    }

    fn update_and_wait(&mut self) {
        headless::update_and_wait(&mut self.sub_apps);
    }

    fn set_render_enabled(&mut self, enabled: bool) {
        headless::set_render_enabled(&mut self.sub_apps, enabled);
    }
}

fn capture_angle_rgba(
    headless: &mut HeadlessStudioApp,
    target_handle: &Handle<Image>,
    width: u32,
    height: u32,
    angle: StudioAngle,
    braking: bool,
    steer_rad: f32,
) -> Result<Vec<u8>, String> {
    let (car_pos, car_heading) = {
        let world = headless.sub_apps.main.world_mut();
        let mut session = world.resource_mut::<SimSessionResource>();
        session.0.car.is_braking = braking;
        session.0.car.steer_angle = steer_rad;
        (session.0.car.pos, session.0.car.heading)
    };

    let cam_tf = StudioCameraState::from_angle(angle).compute_transform(car_pos, car_heading);
    {
        let world = headless.sub_apps.main.world_mut();
        let mut q = world.query_filtered::<&mut Transform, With<Camera3d>>();
        for mut tf in q.iter_mut(world) {
            *tf = cam_tf;
        }
    }

    // Step two non-rendered frames so brake materials, PointLight, decals, and wheel pivots settle.
    headless.set_render_enabled(false);
    headless.update_and_wait();
    headless.update_and_wait();

    let (tx, rx) = mpsc::channel::<Result<Vec<u8>, String>>();
    let mut tx_opt = Some(tx);
    headless
        .sub_apps
        .main
        .world_mut()
        .spawn(Screenshot::image(target_handle.clone()))
        .observe(move |trigger: On<ScreenshotCaptured>| {
            if let Some(sender) = tx_opt.take() {
                let res = headless::extract_rgba_bytes(&trigger.image, width, height);
                let _ = sender.send(res);
            }
        });

    headless.set_render_enabled(true);
    headless.update_and_wait();
    headless.set_render_enabled(false);
    for _ in 0..16 {
        if let Ok(res) = rx.try_recv() {
            return res;
        }
        headless.update_and_wait();
    }
    Err(format!(
        "Timed out waiting for screenshot for angle {}",
        angle.cli_name()
    ))
}

pub(crate) fn draw_grid_separators(
    rgba: &mut [u8],
    out_w: u32,
    out_h: u32,
    tile_w: u32,
    tile_h: u32,
) {
    let sep = [20u8, 24, 32, 255];
    for col_x in [tile_w, tile_w * 2] {
        for x in col_x.saturating_sub(1)..=(col_x).min(out_w - 1) {
            for y in 0..out_h {
                let idx = ((y * out_w + x) as usize) * 4;
                rgba[idx..idx + 4].copy_from_slice(&sep);
            }
        }
    }
    for y in tile_h.saturating_sub(1)..=(tile_h).min(out_h - 1) {
        for x in 0..out_w {
            let idx = ((y * out_w + x) as usize) * 4;
            rgba[idx..idx + 4].copy_from_slice(&sep);
        }
    }
}

fn resolve_dimensions(cfg: &CliConfig) -> (u32, u32) {
    if cfg.angle.is_some() {
        let w = cfg.width.unwrap_or(1280).clamp(320, 1920) & !1;
        let h = cfg.height.unwrap_or(720).clamp(180, 1080) & !1;
        (w, h)
    } else {
        let w = cfg.width.unwrap_or(640).clamp(320, 1280) & !1;
        let h = cfg.height.unwrap_or(360).clamp(180, 720) & !1;
        (w, h)
    }
}

fn resolve_output_path(cfg: &CliConfig) -> PathBuf {
    cfg.out.clone().unwrap_or_else(|| {
        if let Some(a) = cfg.angle {
            PathBuf::from(format!("proofs/car_{}.png", a.cli_name()))
        } else {
            PathBuf::from("proofs/car_sheet.png")
        }
    })
}

fn resolve_steer_deg(cfg: &CliConfig, angle: StudioAngle) -> f32 {
    cfg.steer_deg.unwrap_or({
        if matches!(angle, StudioAngle::Front34) {
            14.0
        } else {
            0.0
        }
    })
}

fn render_contact_sheet(
    headless: &mut HeadlessStudioApp,
    target_handle: &Handle<Image>,
    cfg: &CliConfig,
    tile_w: u32,
    tile_h: u32,
) -> Result<(u32, u32, Vec<u8>), String> {
    let sheet_w = tile_w * 3;
    let sheet_h = tile_h * 2;
    let mut sheet = vec![20u8; (sheet_w as usize) * (sheet_h as usize) * 4];
    for (idx, &angle) in StudioAngle::ALL.iter().enumerate() {
        let braking = cfg.brakes.resolve(angle);
        let steer_deg = resolve_steer_deg(cfg, angle);
        let mut tile = capture_angle_rgba(
            headless,
            target_handle,
            tile_w,
            tile_h,
            angle,
            braking,
            steer_deg.to_radians(),
        )?;
        let badge_scale = if tile_w >= 600 { 2 } else { 1 };
        png::draw_label_badge(
            &mut tile,
            tile_w,
            tile_h,
            10,
            10,
            badge_scale,
            angle.badge_label(braking),
        );
        let col = (idx as u32) % 3;
        let row = (idx as u32) / 3;
        png::blit_rgba(
            &mut sheet,
            sheet_w,
            sheet_h,
            &tile,
            tile_w,
            tile_h,
            col * tile_w,
            row * tile_h,
        );
    }
    draw_grid_separators(&mut sheet, sheet_w, sheet_h, tile_w, tile_h);
    Ok((sheet_w, sheet_h, sheet))
}

pub(crate) fn run_snapshot(
    cfg: CliConfig,
    hot_reload: CarDesignHotReload,
) -> Result<(), Box<dyn Error>> {
    let (tile_w, tile_h) = resolve_dimensions(&cfg);
    let out_path = resolve_output_path(&cfg);

    let design_name = hot_reload.design.name.clone();
    let spec_label = hot_reload.spec_label();
    let session = build_studio_session(cfg.track_id);
    let (mut headless, target_handle) = HeadlessStudioApp::new(tile_w, tile_h, session, hot_reload);

    // Step warmup frames without GPU rasterization so world setup and materials initialize cleanly.
    headless.set_render_enabled(false);
    headless.update_and_wait();
    headless.update_and_wait();

    let (out_w, out_h, out_rgba) = if let Some(angle) = cfg.angle {
        let braking = cfg.brakes.resolve(angle);
        let steer_deg = resolve_steer_deg(&cfg, angle);
        let tile = capture_angle_rgba(
            &mut headless,
            &target_handle,
            tile_w,
            tile_h,
            angle,
            braking,
            steer_deg.to_radians(),
        )?;
        (tile_w, tile_h, tile)
    } else {
        render_contact_sheet(&mut headless, &target_handle, &cfg, tile_w, tile_h)?
    };

    png::save_rgba_png(&out_path, out_w, out_h, &out_rgba)?;
    let bytes = std::fs::metadata(&out_path).map_or(0, |m| m.len());
    println!(
        "Car snapshot saved: {} | {}x{} | {:.1} KB | {} ({})",
        out_path.display(),
        out_w,
        out_h,
        bytes as f64 / 1024.0,
        design_name,
        spec_label
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::BrakeOverride;

    fn base_cfg() -> CliConfig {
        CliConfig {
            snapshot: true,
            track_id: sim::TrackId::StuttgartCupRing,
            car_model: None,
            spec: None,
            angle: None,
            brakes: BrakeOverride::Auto,
            steer_deg: None,
            width: None,
            height: None,
            out: None,
        }
    }

    #[test]
    fn resolve_dimensions_defaults_and_even_clamping() {
        assert_eq!(resolve_dimensions(&base_cfg()), (640, 360));

        let mut single = base_cfg();
        single.angle = Some(StudioAngle::Front);
        assert_eq!(resolve_dimensions(&single), (1280, 720));

        single.width = Some(501);
        single.height = Some(100);
        assert_eq!(resolve_dimensions(&single), (500, 180));
    }

    #[test]
    fn resolve_output_path_and_steer_defaults() {
        let sheet = base_cfg();
        assert_eq!(
            resolve_output_path(&sheet),
            PathBuf::from("proofs/car_sheet.png")
        );
        assert_eq!(resolve_steer_deg(&sheet, StudioAngle::Front34), 14.0);
        assert_eq!(resolve_steer_deg(&sheet, StudioAngle::Rear), 0.0);

        let mut single = base_cfg();
        single.angle = Some(StudioAngle::Rear);
        single.steer_deg = Some(-12.5);
        assert_eq!(
            resolve_output_path(&single),
            PathBuf::from("proofs/car_rear.png")
        );
        assert_eq!(resolve_steer_deg(&single, StudioAngle::Front34), -12.5);
    }

    #[test]
    fn draw_grid_separators_paints_column_and_row_borders() {
        let (tile_w, tile_h) = (4, 3);
        let (out_w, out_h) = (tile_w * 3, tile_h * 2);
        let mut rgba = vec![0u8; (out_w * out_h * 4) as usize];
        draw_grid_separators(&mut rgba, out_w, out_h, tile_w, tile_h);

        let sep = [20u8, 24, 32, 255];
        let col_idx = (tile_w as usize) * 4;
        assert_eq!(&rgba[col_idx..col_idx + 4], &sep);
        let row_idx = ((tile_h * out_w) as usize) * 4;
        assert_eq!(&rgba[row_idx..row_idx + 4], &sep);
        assert_eq!(&rgba[0..4], &[0, 0, 0, 0]);
    }
}
