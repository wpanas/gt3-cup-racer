#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    native::run()
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::error::Error;
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    use std::path::{Path, PathBuf};
    use std::sync::mpsc;
    use std::time::Duration;

    use bevy::{
        app::SubApps,
        asset::RenderAssetUsages,
        input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
        light::{CascadeShadowConfig, CascadeShadowConfigBuilder},
        prelude::*,
        render::{
            RenderPlugin,
            render_resource::{PollType, TextureFormat, TextureUsages},
            renderer::RenderDevice,
            view::screenshot::{Screenshot, ScreenshotCaptured},
        },
        time::TimeUpdateStrategy,
        window::ExitCondition,
        winit::WinitPlugin,
    };
    use game::{
        AutoChaseCamera, OffscreenRenderTarget, SimSessionResource, add_world_and_sync_systems,
        car_mesh::CarDesignHotReload, configure_scene_resources, png, setup_world,
    };
    use sim::{GameSession, Track};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum StudioAngle {
        Front34,
        Rear34,
        Side,
        Front,
        Rear,
        Top,
    }

    impl StudioAngle {
        const ALL: [Self; 6] = [
            Self::Front34,
            Self::Rear34,
            Self::Side,
            Self::Front,
            Self::Rear,
            Self::Top,
        ];

        fn parse(s: &str) -> Result<Self, String> {
            match s.to_ascii_lowercase().as_str() {
                "front34" | "front-34" | "1" => Ok(Self::Front34),
                "rear34" | "rear-34" | "2" => Ok(Self::Rear34),
                "side" | "3" => Ok(Self::Side),
                "front" | "4" => Ok(Self::Front),
                "rear" | "5" => Ok(Self::Rear),
                "top" | "6" => Ok(Self::Top),
                other => Err(format!(
                    "Unknown --angle '{other}'. Expected one of: front34, rear34, side, front, rear, top"
                )),
            }
        }

        fn cli_name(self) -> &'static str {
            match self {
                Self::Front34 => "front34",
                Self::Rear34 => "rear34",
                Self::Side => "side",
                Self::Front => "front",
                Self::Rear => "rear",
                Self::Top => "top",
            }
        }

        fn badge_label(self, braking: bool) -> &'static str {
            match self {
                Self::Front34 => "1 FRONT 3/4",
                Self::Rear34 => "2 REAR 3/4",
                Self::Side => "3 SIDE",
                Self::Front => "4 FRONT",
                Self::Rear => {
                    if braking {
                        "5 REAR [BRAKE]"
                    } else {
                        "5 REAR"
                    }
                }
                Self::Top => "6 TOP",
            }
        }

        fn hud_name(self) -> &'static str {
            match self {
                Self::Front34 => "1: Front 3/4",
                Self::Rear34 => "2: Rear 3/4",
                Self::Side => "3: Side",
                Self::Front => "4: Front",
                Self::Rear => "5: Rear",
                Self::Top => "6: Top",
            }
        }

        fn params(self) -> (f32, f32, f32, Vec3, bool) {
            // (yaw_rad, pitch_rad, distance_m, car_local_target, is_top)
            match self {
                Self::Front34 => (0.62, 0.24, 5.8, Vec3::new(0.05, 0.58, 0.0), false),
                Self::Rear34 => (PI - 0.62, 0.25, 6.0, Vec3::new(-0.05, 0.64, 0.0), false),
                Self::Side => (FRAC_PI_2, 0.06, 6.1, Vec3::new(0.0, 0.58, 0.0), false),
                Self::Front => (0.0, 0.13, 5.0, Vec3::new(0.0, 0.54, 0.0), false),
                Self::Rear => (PI, 0.15, 5.1, Vec3::new(0.0, 0.60, 0.0), false),
                Self::Top => (FRAC_PI_2, 1.565, 6.0, Vec3::new(0.05, 0.50, 0.0), true),
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum BrakeOverride {
        Auto,
        On,
        Off,
    }

    impl BrakeOverride {
        fn parse(s: &str) -> Result<Self, String> {
            match s.to_ascii_lowercase().as_str() {
                "auto" => Ok(Self::Auto),
                "on" => Ok(Self::On),
                "off" => Ok(Self::Off),
                other => Err(format!(
                    "Unknown --brakes '{other}'. Expected one of: auto, on, off"
                )),
            }
        }

        fn resolve(self, angle: StudioAngle) -> bool {
            match self {
                Self::Auto => angle == StudioAngle::Rear,
                Self::On => true,
                Self::Off => false,
            }
        }
    }

    #[derive(Debug, Clone)]
    struct CliConfig {
        snapshot: bool,
        spec: Option<PathBuf>,
        angle: Option<StudioAngle>,
        brakes: BrakeOverride,
        steer_deg: Option<f32>,
        width: Option<u32>,
        height: Option<u32>,
        out: Option<PathBuf>,
    }

    fn print_help() {
        println!(
            "Usage: car-studio [OPTIONS]

Interactive live-reloading car design studio & headless PNG contact-sheet renderer.

Options:
  --snapshot          Run headless PNG capture and exit (implied by --angle)
  --spec <path>       Load custom CarDesign JSON instead of assets/car_design.json
  --angle <name>      Single angle PNG: front34 | rear34 | side | front | rear | top
  --brakes <mode>     auto | on | off (default: auto; turns on for 'rear' angle)
  --steer <deg>       Front wheel steer angle in degrees (default: +14 on front34)
  --width <px>        Tile or image width (default: 640 sheet tile / 1280 single)
  --height <px>       Tile or image height (default: 360 sheet tile / 720 single)
  --out <path>        Output PNG path (default: proofs/car_sheet.png or proofs/car_<angle>.png)
  -h, --help          Show this help message"
        );
    }

    fn parse_args() -> Result<Option<CliConfig>, String> {
        let mut cfg = CliConfig {
            snapshot: false,
            spec: None,
            angle: None,
            brakes: BrakeOverride::Auto,
            steer_deg: None,
            width: None,
            height: None,
            out: None,
        };

        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "-h" | "--help" => {
                    print_help();
                    return Ok(None);
                }
                "--snapshot" => cfg.snapshot = true,
                "--spec" => {
                    let v = args.next().ok_or("Missing value for --spec")?;
                    cfg.spec = Some(PathBuf::from(v));
                }
                "--angle" => {
                    let v = args.next().ok_or("Missing value for --angle")?;
                    cfg.angle = Some(StudioAngle::parse(&v)?);
                    cfg.snapshot = true;
                }
                "--brakes" => {
                    let v = args.next().ok_or("Missing value for --brakes")?;
                    cfg.brakes = BrakeOverride::parse(&v)?;
                }
                "--steer" => {
                    let v = args.next().ok_or("Missing value for --steer")?;
                    let deg = v
                        .parse::<f32>()
                        .map_err(|_| format!("Invalid --steer '{v}'"))?
                        .clamp(-35.0, 35.0);
                    cfg.steer_deg = Some(deg);
                }
                "--width" => {
                    let v = args.next().ok_or("Missing value for --width")?;
                    let w = v
                        .parse::<u32>()
                        .map_err(|_| format!("Invalid --width '{v}'"))?;
                    cfg.width = Some(w);
                }
                "--height" => {
                    let v = args.next().ok_or("Missing value for --height")?;
                    let h = v
                        .parse::<u32>()
                        .map_err(|_| format!("Invalid --height '{v}'"))?;
                    cfg.height = Some(h);
                }
                "--out" => {
                    let v = args.next().ok_or("Missing value for --out")?;
                    cfg.out = Some(PathBuf::from(v));
                }
                other => return Err(format!("Unknown argument '{other}'")),
            }
        }
        Ok(Some(cfg))
    }

    #[derive(Resource)]
    struct StudioCameraState {
        angle: StudioAngle,
        yaw: f32,
        pitch: f32,
        distance: f32,
        local_target: Vec3,
        is_top: bool,
        auto_orbit: bool,
        brakes_on: bool,
        steer_mode: SteerPreview,
    }

    impl StudioCameraState {
        fn from_angle(angle: StudioAngle) -> Self {
            let (yaw, pitch, distance, local_target, is_top) = angle.params();
            Self {
                angle,
                yaw,
                pitch,
                distance,
                local_target,
                is_top,
                auto_orbit: false,
                brakes_on: false,
                steer_mode: SteerPreview::Off,
            }
        }

        fn apply_preset(&mut self, angle: StudioAngle) {
            let (yaw, pitch, distance, local_target, is_top) = angle.params();
            self.angle = angle;
            self.yaw = yaw;
            self.pitch = pitch;
            self.distance = distance;
            self.local_target = local_target;
            self.is_top = is_top;
        }

        fn compute_transform(&self, car_pos: Vec2, car_heading: f32) -> Transform {
            let car_rot = Quat::from_rotation_y(car_heading);
            let origin = Vec3::new(car_pos.x, 0.0, car_pos.y);
            let world_target = origin + car_rot * self.local_target;

            if self.is_top {
                let cam_pos = world_target + Vec3::new(0.0, self.distance, 0.0);
                let up = car_rot * Vec3::NEG_Z;
                return Transform::from_translation(cam_pos).looking_at(world_target, up);
            }

            let cp = self.pitch.cos();
            let local_dir = Vec3::new(self.yaw.cos() * cp, self.pitch.sin(), self.yaw.sin() * cp);
            let cam_pos = world_target + car_rot * (local_dir * self.distance);
            Transform::from_translation(cam_pos).looking_at(world_target, Vec3::Y)
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum SteerPreview {
        Off,
        Left,
        Right,
        Sweep,
    }

    impl SteerPreview {
        fn next(self) -> Self {
            match self {
                Self::Off => Self::Left,
                Self::Left => Self::Right,
                Self::Right => Self::Sweep,
                Self::Sweep => Self::Off,
            }
        }

        fn label(self) -> &'static str {
            match self {
                Self::Off => "Straight",
                Self::Left => "Left Lock",
                Self::Right => "Right Lock",
                Self::Sweep => "Sweep",
            }
        }
    }

    #[derive(Component)]
    struct StudioHudRoot;

    #[derive(Component)]
    struct StudioHeaderText;

    #[derive(Component)]
    struct StudioStatusText;

    #[derive(Component)]
    struct StudioStateText;

    fn configure_studio_scene_and_strip_game_hud(
        mut commands: Commands,
        gameplay_hud_roots: Query<Entity, (With<Node>, Without<ChildOf>, Without<StudioHudRoot>)>,
        mut cam_query: Query<&mut Projection, With<Camera3d>>,
        mut light_query: Query<&mut CascadeShadowConfig, With<DirectionalLight>>,
    ) {
        for e in gameplay_hud_roots.iter() {
            commands.entity(e).despawn();
        }
        for mut proj in cam_query.iter_mut() {
            *proj = Projection::Perspective(PerspectiveProjection {
                fov: 36.0_f32.to_radians(),
                near: 0.10,
                far: 900.0,
                ..default()
            });
        }
        for mut cascades in light_query.iter_mut() {
            *cascades = CascadeShadowConfigBuilder {
                num_cascades: 4,
                minimum_distance: 0.1,
                first_cascade_far_bound: 18.0,
                maximum_distance: 280.0,
                ..default()
            }
            .build();
        }
    }

    fn spawn_studio_hud(mut commands: Commands) {
        commands
            .spawn((
                StudioHudRoot,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(14.0),
                    top: Val::Px(14.0),
                    padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(4.0),
                    border_radius: BorderRadius::all(Val::Px(8.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.07, 0.10, 0.82)),
            ))
            .with_children(|panel| {
                panel.spawn((
                    StudioHeaderText,
                    Text::new("Car Design Studio"),
                    TextFont {
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.97, 1.0)),
                ));
                panel.spawn((
                    StudioStatusText,
                    Text::new("LIVE"),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.40, 0.92, 0.56)),
                ));
                panel.spawn((
                    StudioStateText,
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.78, 0.84, 0.92)),
                ));
                panel.spawn((
                    Text::new(
                        "Drag: Orbit | Scroll / +/-: Zoom | 1-6: Angles | Space: Turntable | B: Brakes | S: Steer | R: Reload",
                    ),
                    TextFont {
                        font_size: FontSize::Px(11.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.58, 0.65, 0.75)),
                ));
            });
    }

    #[expect(
        clippy::cognitive_complexity,
        reason = "tech-debt: pre-existing studio input handler; split in follow-up refactor"
    )]
    fn studio_controls_and_camera_system(
        time: Res<Time>,
        keys: Res<ButtonInput<KeyCode>>,
        mouse_buttons: Res<ButtonInput<MouseButton>>,
        mouse_motion: Res<AccumulatedMouseMotion>,
        mouse_scroll: Res<AccumulatedMouseScroll>,
        mut studio: ResMut<StudioCameraState>,
        mut hot_reload: ResMut<CarDesignHotReload>,
        mut session: ResMut<SimSessionResource>,
        mut cam_query: Query<&mut Transform, With<Camera3d>>,
    ) {
        if keys.just_pressed(KeyCode::Digit1) || keys.just_pressed(KeyCode::Numpad1) {
            studio.apply_preset(StudioAngle::Front34);
            studio.auto_orbit = false;
        } else if keys.just_pressed(KeyCode::Digit2) || keys.just_pressed(KeyCode::Numpad2) {
            studio.apply_preset(StudioAngle::Rear34);
            studio.auto_orbit = false;
        } else if keys.just_pressed(KeyCode::Digit3) || keys.just_pressed(KeyCode::Numpad3) {
            studio.apply_preset(StudioAngle::Side);
            studio.auto_orbit = false;
        } else if keys.just_pressed(KeyCode::Digit4) || keys.just_pressed(KeyCode::Numpad4) {
            studio.apply_preset(StudioAngle::Front);
            studio.auto_orbit = false;
        } else if keys.just_pressed(KeyCode::Digit5) || keys.just_pressed(KeyCode::Numpad5) {
            studio.apply_preset(StudioAngle::Rear);
            studio.auto_orbit = false;
        } else if keys.just_pressed(KeyCode::Digit6) || keys.just_pressed(KeyCode::Numpad6) {
            studio.apply_preset(StudioAngle::Top);
            studio.auto_orbit = false;
        }

        if keys.just_pressed(KeyCode::Space) {
            studio.auto_orbit = !studio.auto_orbit;
            if studio.auto_orbit && studio.is_top {
                studio.is_top = false;
                studio.pitch = 0.25;
            }
        }
        if keys.just_pressed(KeyCode::KeyB) {
            studio.brakes_on = !studio.brakes_on;
        }
        if keys.just_pressed(KeyCode::KeyS) {
            studio.steer_mode = studio.steer_mode.next();
        }
        if keys.just_pressed(KeyCode::KeyR) {
            let preset = studio.angle;
            studio.apply_preset(preset);
            hot_reload.request_reload();
        }

        if mouse_buttons.pressed(MouseButton::Left) && mouse_motion.delta != Vec2::ZERO {
            studio.auto_orbit = false;
            if studio.is_top {
                studio.is_top = false;
                studio.pitch = 1.25;
            }
            studio.yaw = (studio.yaw + mouse_motion.delta.x * 0.0075).rem_euclid(TAU);
            studio.pitch = (studio.pitch + mouse_motion.delta.y * 0.0065).clamp(0.03, 1.50);
        }

        let scroll_lines = match mouse_scroll.unit {
            MouseScrollUnit::Line => mouse_scroll.delta.y,
            MouseScrollUnit::Pixel => mouse_scroll.delta.y / 24.0,
        };
        if scroll_lines.abs() > 1e-4 {
            studio.distance = (studio.distance * (1.0 - scroll_lines * 0.09)).clamp(2.2, 16.0);
        }
        let dt = time.delta_secs();
        if keys.pressed(KeyCode::Equal) || keys.pressed(KeyCode::NumpadAdd) {
            studio.distance = (studio.distance * (1.0 - 1.2 * dt)).clamp(2.2, 16.0);
        }
        if keys.pressed(KeyCode::Minus) || keys.pressed(KeyCode::NumpadSubtract) {
            studio.distance = (studio.distance * (1.0 + 1.2 * dt)).clamp(2.2, 16.0);
        }

        if studio.auto_orbit {
            studio.yaw = (studio.yaw + 0.45 * dt).rem_euclid(TAU);
        }

        let max_steer = session.0.params.max_steer_angle;
        session.0.car.is_braking = studio.brakes_on;
        session.0.car.steer_angle = match studio.steer_mode {
            SteerPreview::Off => 0.0,
            SteerPreview::Left => max_steer * 0.78,
            SteerPreview::Right => -max_steer * 0.78,
            SteerPreview::Sweep => (time.elapsed_secs() * 2.2).sin() * max_steer * 0.78,
        };

        let tf = studio.compute_transform(session.0.car.pos, session.0.car.heading);
        for mut cam_tf in cam_query.iter_mut() {
            *cam_tf = tf;
        }
    }

    fn studio_hud_update_system(
        studio: Res<StudioCameraState>,
        hot_reload: Res<CarDesignHotReload>,
        mut texts: ParamSet<(
            Query<&mut Text, With<StudioHeaderText>>,
            Query<(&mut Text, &mut TextColor), With<StudioStatusText>>,
            Query<&mut Text, With<StudioStateText>>,
        )>,
    ) {
        for mut t in texts.p0().iter_mut() {
            t.0 = format!(
                "{}   |   #{}   |   {}",
                hot_reload.design.name,
                if hot_reload.design.livery.racing_number.is_empty() {
                    "--"
                } else {
                    &hot_reload.design.livery.racing_number
                },
                hot_reload.spec_label()
            );
        }
        for (mut t, mut c) in texts.p1().iter_mut() {
            if let Some(ref err) = hot_reload.last_error {
                t.0 = format!("JSON ERROR (keeping last valid car): {err}");
                c.0 = Color::srgb(1.0, 0.38, 0.36);
            } else if hot_reload.spec_path.is_some() {
                t.0 = format!(
                    "LIVE HOT-RELOAD ACTIVE  (reloads: {})",
                    hot_reload.reload_count
                );
                c.0 = Color::srgb(0.40, 0.92, 0.56);
            } else {
                t.0 = "EMBEDDED DEFAULT (no spec file found on disk)".to_string();
                c.0 = Color::srgb(0.95, 0.78, 0.35);
            }
        }
        for mut t in texts.p2().iter_mut() {
            t.0 = format!(
                "View: {}  (dist {:.1}m)   |   Brakes: {}   |   Steer: {}   |   Turntable: {}",
                studio.angle.hud_name(),
                studio.distance,
                if studio.brakes_on { "ON" } else { "OFF" },
                studio.steer_mode.label(),
                if studio.auto_orbit { "ON" } else { "OFF" },
            );
        }
    }

    fn build_studio_session() -> GameSession {
        let track = Track::stuttgart_cup_ring();
        let mut session = GameSession::new(track, None);
        let fwd = session.car.forward();
        session.car.pos += fwd * 3.8;
        session
    }

    fn run_interactive(cfg: CliConfig, hot_reload: CarDesignHotReload) {
        let session = build_studio_session();

        let mut app = App::new();
        configure_scene_resources(&mut app, session);
        app.insert_resource(hot_reload);
        app.insert_resource(AutoChaseCamera(false));
        app.insert_resource(StudioCameraState::from_angle(
            cfg.angle.unwrap_or(StudioAngle::Front34),
        ));
        app.add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "GT3 Cup Racer — Car Design Studio".to_string(),
                ..default()
            }),
            ..default()
        }));
        add_world_and_sync_systems(&mut app);
        app.add_systems(
            Startup,
            (
                configure_studio_scene_and_strip_game_hud.after(setup_world),
                spawn_studio_hud,
            ),
        );
        app.add_systems(
            Update,
            (
                studio_controls_and_camera_system.before(game::sync_player_car_system),
                studio_hud_update_system,
            ),
        );
        app.run();
    }

    struct HeadlessApp {
        sub_apps: SubApps,
    }

    impl HeadlessApp {
        fn new(
            width: u32,
            height: u32,
            session: GameSession,
            hot_reload: CarDesignHotReload,
        ) -> (Self, Handle<Image>) {
            let mut app = App::new();
            let window_plugin = WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            };
            let render_plugin = RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            };
            app.add_plugins(
                DefaultPlugins
                    .set(window_plugin)
                    .set(render_plugin)
                    .disable::<WinitPlugin>()
                    .disable::<bevy::audio::AudioPlugin>(),
            );
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
                1.0 / 60.0,
            )));

            configure_scene_resources(&mut app, session);
            app.insert_resource(hot_reload);
            app.insert_resource(AutoChaseCamera(false));

            let mut target_image =
                Image::new_target_texture(width, height, TextureFormat::Rgba8UnormSrgb, None);
            target_image.asset_usage = RenderAssetUsages::RENDER_WORLD;
            target_image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
            let target_handle = app
                .world_mut()
                .resource_mut::<Assets<Image>>()
                .add(target_image);
            app.insert_resource(OffscreenRenderTarget(target_handle.clone()));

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
            self.sub_apps.update();
            self.sub_apps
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
    }

    fn extract_rgba_bytes(image: &Image, width: u32, height: u32) -> Result<Vec<u8>, String> {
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

    fn capture_angle_rgba(
        headless: &mut HeadlessApp,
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

        // Render two frames so brake materials, PointLight, decals, and wheel pivots settle cleanly.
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
                    let res = extract_rgba_bytes(&trigger.image, width, height);
                    let _ = sender.send(res);
                }
            });

        headless.update_and_wait();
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

    fn draw_grid_separators(rgba: &mut [u8], out_w: u32, out_h: u32, tile_w: u32, tile_h: u32) {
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

    #[expect(
        clippy::too_many_lines,
        reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
    )]
    fn run_snapshot(cfg: CliConfig, hot_reload: CarDesignHotReload) -> Result<(), Box<dyn Error>> {
        let is_single = cfg.angle.is_some();
        let (tile_w, tile_h) = if is_single {
            let w = cfg.width.unwrap_or(1280).clamp(320, 1920) & !1;
            let h = cfg.height.unwrap_or(720).clamp(180, 1080) & !1;
            (w, h)
        } else {
            let w = cfg.width.unwrap_or(640).clamp(320, 1280) & !1;
            let h = cfg.height.unwrap_or(360).clamp(180, 720) & !1;
            (w, h)
        };

        let out_path = cfg.out.clone().unwrap_or_else(|| {
            if let Some(a) = cfg.angle {
                PathBuf::from(format!("proofs/car_{}.png", a.cli_name()))
            } else {
                PathBuf::from("proofs/car_sheet.png")
            }
        });

        let design_name = hot_reload.design.name.clone();
        let spec_label = hot_reload.spec_label();
        let session = build_studio_session();
        let (mut headless, target_handle) = HeadlessApp::new(tile_w, tile_h, session, hot_reload);

        // Warmup frames for shader pipelines, shadows, and clearcoat materials.
        headless.update_and_wait();
        headless.update_and_wait();

        let (out_w, out_h, out_rgba) = if let Some(angle) = cfg.angle {
            let braking = cfg.brakes.resolve(angle);
            let steer_deg = cfg.steer_deg.unwrap_or_else(|| {
                if angle == StudioAngle::Front34 {
                    14.0
                } else {
                    0.0
                }
            });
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
            let sheet_w = tile_w * 3;
            let sheet_h = tile_h * 2;
            let mut sheet = vec![20u8; (sheet_w as usize) * (sheet_h as usize) * 4];
            for (idx, &angle) in StudioAngle::ALL.iter().enumerate() {
                let braking = cfg.brakes.resolve(angle);
                let steer_deg = cfg.steer_deg.unwrap_or_else(|| {
                    if angle == StudioAngle::Front34 {
                        14.0
                    } else {
                        0.0
                    }
                });
                let mut tile = capture_angle_rgba(
                    &mut headless,
                    &target_handle,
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
            (sheet_w, sheet_h, sheet)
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
        let _ = Path::new("");
        Ok(())
    }

    pub fn run() -> Result<(), Box<dyn Error>> {
        let Some(cfg) = parse_args().map_err(|e| format!("Argument error: {e}"))? else {
            return Ok(());
        };
        let hot_reload = CarDesignHotReload::from_optional_path(cfg.spec.clone())
            .map_err(|e| format!("Spec load error: {e}"))?;

        if cfg.snapshot {
            run_snapshot(cfg, hot_reload)
        } else {
            run_interactive(cfg, hot_reload);
            Ok(())
        }
    }
}
