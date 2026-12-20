pub mod design;
pub mod geometry;
pub mod livery;
pub mod mesh_builder;
pub mod wheels;

use std::path::PathBuf;
use std::time::SystemTime;

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use sim::{CarParams, CarState, GhostSample};

use design::{CarDesign, DEFAULT_CAR_DESIGN_PATH, LightDesign, MaterialDesign};

#[derive(Component)]
pub struct PlayerCarRoot;

#[derive(Component)]
pub struct CarBodyTilt;

#[derive(Component)]
pub struct FrontWheelPivot {
    pub base_yaw: f32,
}

#[derive(Component, Default)]
pub struct WheelSpin {
    pub angle: f32,
}

#[derive(Component)]
pub struct BrakeLightMaterial {
    pub handle: Handle<StandardMaterial>,
    pub last_braking: bool,
    pub off_base: Color,
    pub off_emissive: LinearRgba,
    pub on_base: Color,
    pub on_emissive: LinearRgba,
    pub glow_intensity: f32,
    pub wheel_radius: f32,
    pub last_gear: u8,
    pub last_throttle: f32,
    pub flame_timer: f32,
}

/// Twin HDR emissive exhaust backfire flame cones.
#[derive(Component)]
pub struct ExhaustFlame;

/// Red point light behind the car that washes the road in red while braking.
#[derive(Component)]
pub struct BrakeGlowLight;

/// Soft additive ground glow behind each tail light so braking reads clearly from top-down views.
#[derive(Component)]
pub struct BrakeGlowDecal;

/// Forward-facing spotlight for each Le Mans-style headlight.
#[derive(Component)]
pub struct HeadlightSpotLight;

/// Soft additive ground-hugging light cone ahead of each headlight.
#[derive(Component)]
pub struct HeadlightBeamDecal;

/// Brake lamp lens look when the brakes are released (dark smoked red).
const BRAKE_LENS_OFF_BASE: Color = Color::srgb(0.16, 0.015, 0.015);
const BRAKE_LENS_OFF_EMISSIVE: LinearRgba = LinearRgba::rgb(0.05, 0.0, 0.0);
/// Brake lamp lens look when braking (bright glowing red LED).
const BRAKE_LENS_ON_BASE: Color = Color::srgb(1.0, 0.10, 0.08);
const BRAKE_LENS_ON_EMISSIVE: LinearRgba = LinearRgba::rgb(14.0, 0.55, 0.35);
/// Luminous power (lumens) of the red road glow while braking.
pub const BRAKE_GLOW_INTENSITY: f32 = 420_000.0;

fn srgb_from_array(rgb: [f32; 3]) -> Color {
    Color::srgb(rgb[0], rgb[1], rgb[2])
}

fn linear_from_array(rgb: [f32; 3]) -> LinearRgba {
    LinearRgba::rgb(rgb[0], rgb[1], rgb[2])
}

/// Generates a soft radial-elliptical glow texture with zero alpha along its borders.
fn make_brake_glow_texture() -> Image {
    const SIZE: usize = 32;
    let mut data = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        let ny = y as f32 / (SIZE - 1) as f32 * 2.0 - 1.0;
        for x in 0..SIZE {
            // Bias the hotspot toward the +X edge (closer to the tail lamp) and fade out behind.
            let nx = x as f32 / (SIZE - 1) as f32 * 2.0 - 1.0;
            let dx = (nx - 0.35) / 1.35;
            let dist = (dx * dx + ny * ny).sqrt();
            // Smooth falloff that reaches 0 cleanly before the quad edge.
            let radial = (1.0 - dist).clamp(0.0, 1.0);
            let edge_fade = (1.0 - nx.abs()).min(1.0 - ny.abs()).clamp(0.0, 0.25) / 0.25;
            let alpha = (radial * radial * edge_fade).clamp(0.0, 1.0);
            let idx = (y * SIZE + x) * 4;
            data[idx] = 255;
            data[idx + 1] = 255;
            data[idx + 2] = 255;
            data[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }
    Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Generates a soft tapered forward-facing headlight beam texture with zero border alpha.
fn make_headlight_beam_texture() -> Image {
    const SIZE: usize = 64;
    let mut data = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        let ny = y as f32 / (SIZE - 1) as f32 * 2.0 - 1.0;
        for x in 0..SIZE {
            let nx = x as f32 / (SIZE - 1) as f32 * 2.0 - 1.0;
            // Beam originates near -X (bumper) and fans forward toward +X with a crisp xenon core + halo.
            let t = f32::midpoint(nx, 1.0).clamp(0.0, 1.0);
            let half_width = 0.12 + 0.68 * t;
            let lateral = (ny.abs() / half_width).clamp(0.0, 1.0);
            let core_lat = (ny.abs() / (0.08 + 0.34 * t)).clamp(0.0, 1.0);
            let core = (1.0 - core_lat * core_lat).powi(3) * 0.72;
            let halo = (1.0 - lateral * lateral).powi(2) * 0.42;
            let entry_fade = (t / 0.08).clamp(0.0, 1.0);
            let distance_falloff = (-t * 2.55).exp() * (1.0 - t).powf(1.3);
            let edge_fade = (1.0 - nx.abs()).min(1.0 - ny.abs()).clamp(0.0, 0.28) / 0.28;
            let alpha = (entry_fade * distance_falloff * (core + halo) * edge_fade).clamp(0.0, 1.0);
            let blue_tint = (1.0 - core).clamp(0.0, 1.0);
            let idx = (y * SIZE + x) * 4;
            data[idx] = (255.0 - blue_tint * 42.0).round() as u8;
            data[idx + 1] = (255.0 - blue_tint * 18.0).round() as u8;
            data[idx + 2] = 255;
            data[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }
    Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Applies the on/off brake lamp look to a brake light material with explicit colors.
pub fn apply_brake_lens_colors(
    mat: &mut StandardMaterial,
    braking: bool,
    off_base: Color,
    off_emissive: LinearRgba,
    on_base: Color,
    on_emissive: LinearRgba,
) {
    if braking {
        mat.base_color = on_base;
        mat.emissive = on_emissive;
    } else {
        mat.base_color = off_base;
        mat.emissive = off_emissive;
    }
}

/// Applies the default on/off brake lamp look to the shared brake light material.
pub fn apply_brake_lens(mat: &mut StandardMaterial, braking: bool) {
    apply_brake_lens_colors(
        mat,
        braking,
        BRAKE_LENS_OFF_BASE,
        BRAKE_LENS_OFF_EMISSIVE,
        BRAKE_LENS_ON_BASE,
        BRAKE_LENS_ON_EMISSIVE,
    );
}

#[derive(Component)]
pub struct GhostCarRoot;

#[derive(Component)]
pub struct GhostCarTilt;

/// Shiny metallic clearcoat paint material configured from `MaterialDesign`.
pub fn gt_metallic_paint_material_from_design(
    base_color: Color,
    mat: &MaterialDesign,
) -> StandardMaterial {
    StandardMaterial {
        base_color,
        metallic: mat.paint_metallic,
        perceptual_roughness: mat.paint_roughness,
        reflectance: mat.paint_reflectance,
        clearcoat: mat.clearcoat,
        clearcoat_perceptual_roughness: mat.clearcoat_roughness,
        ..default()
    }
}

/// Shiny metallic clearcoat paint material for the Porsche GT Cup car.
/// Ready to extend with a custom WESL (`MaterialExtension`) shader for metallic flake or liveries.
pub fn gt_metallic_paint_material(base_color: Color) -> StandardMaterial {
    gt_metallic_paint_material_from_design(base_color, &MaterialDesign::default())
}

/// Tracks the active `CarDesign` and optionally watches a JSON spec file on disk for live hot-reload.
#[derive(Resource)]
pub struct CarDesignHotReload {
    pub spec_path: Option<PathBuf>,
    pub design: CarDesign,
    pub last_modified: Option<SystemTime>,
    pub poll_accum: f32,
    pub reload_count: u32,
    pub last_error: Option<String>,
    pub last_reload_time_secs: Option<f32>,
    pub force_reload: bool,
}

impl CarDesignHotReload {
    /// Default watcher: watches `assets/car_design.json` on native if present, else uses embedded JSON.
    pub fn default_watch() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = PathBuf::from(DEFAULT_CAR_DESIGN_PATH);
            if path.exists() {
                let last_modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                match CarDesign::load_from_path(&path) {
                    Ok(design) => {
                        return Self {
                            spec_path: Some(path),
                            design,
                            last_modified,
                            poll_accum: 0.0,
                            reload_count: 0,
                            last_error: None,
                            last_reload_time_secs: None,
                            force_reload: false,
                        };
                    }
                    Err(err) => {
                        eprintln!("[car-design] Warning loading {}: {err}", path.display());
                        return Self {
                            spec_path: Some(path),
                            design: CarDesign::embedded(),
                            last_modified,
                            poll_accum: 0.0,
                            reload_count: 0,
                            last_error: Some(err),
                            last_reload_time_secs: None,
                            force_reload: false,
                        };
                    }
                }
            }
        }
        Self {
            spec_path: None,
            design: CarDesign::embedded(),
            last_modified: None,
            poll_accum: 0.0,
            reload_count: 0,
            last_error: None,
            last_reload_time_secs: None,
            force_reload: false,
        }
    }

    /// Loads a strict custom spec path (used by `car-studio --spec <path>`), or falls back to `default_watch()`.
    pub fn from_optional_path(spec_path: Option<PathBuf>) -> Result<Self, String> {
        let Some(path) = spec_path else {
            return Ok(Self::default_watch());
        };
        let last_modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let design = CarDesign::load_from_path(&path)?;
        Ok(Self {
            spec_path: Some(path),
            design,
            last_modified,
            poll_accum: 0.0,
            reload_count: 0,
            last_error: None,
            last_reload_time_secs: None,
            force_reload: false,
        })
    }

    pub fn request_reload(&mut self) {
        self.force_reload = true;
    }

    pub fn spec_label(&self) -> String {
        match &self.spec_path {
            Some(p) => p.display().to_string(),
            None => format!("{DEFAULT_CAR_DESIGN_PATH} (embedded)"),
        }
    }
}

pub fn spawn_player_car(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    params: &CarParams,
) {
    spawn_player_car_with_design(
        commands,
        meshes,
        materials,
        images,
        params,
        &CarDesign::embedded(),
    );
}

#[expect(
    clippy::too_many_lines,
    reason = "tech-debt: pre-existing oversized function; split in follow-up refactor"
)]
pub fn spawn_player_car_with_design(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    params: &CarParams,
    design: &CarDesign,
) {
    let mat_cfg = &design.materials;
    let light_cfg: &LightDesign = &design.lights;
    let wheel_cfg = &design.wheels;

    let livery_tex = images.add(livery::make_livery_texture_from_design(&design.livery));
    let mut body_livery_mat = gt_metallic_paint_material_from_design(Color::WHITE, mat_cfg);
    body_livery_mat.base_color_texture = Some(livery_tex);
    let body_livery_paint = materials.add(body_livery_mat);

    let body_paint = materials.add(gt_metallic_paint_material_from_design(
        srgb_from_array(design.livery.primary_color),
        mat_cfg,
    ));
    let white_paint = materials.add(gt_metallic_paint_material_from_design(
        srgb_from_array(mat_cfg.secondary_paint_color),
        mat_cfg,
    ));
    let carbon_mat = materials.add(StandardMaterial {
        base_color: srgb_from_array(mat_cfg.carbon_color),
        metallic: mat_cfg.carbon_metallic,
        perceptual_roughness: mat_cfg.carbon_roughness,
        ..default()
    });
    let glass_mat = materials.add(StandardMaterial {
        base_color: srgb_from_array(mat_cfg.glass_color),
        metallic: 0.25,
        perceptual_roughness: mat_cfg.glass_roughness,
        clearcoat: 1.0,
        clearcoat_perceptual_roughness: 0.02,
        ..default()
    });
    let tire_mat = materials.add(StandardMaterial {
        base_color: srgb_from_array(mat_cfg.tire_color),
        perceptual_roughness: mat_cfg.tire_roughness,
        ..default()
    });
    let rim_mat = materials.add(StandardMaterial {
        base_color: srgb_from_array(mat_cfg.rim_color),
        metallic: mat_cfg.rim_metallic,
        perceptual_roughness: mat_cfg.rim_roughness,
        ..default()
    });
    let center_lock_mat = materials.add(StandardMaterial {
        base_color: srgb_from_array(mat_cfg.center_lock_color),
        metallic: 0.92,
        perceptual_roughness: 0.18,
        ..default()
    });
    let rotor_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.62, 0.64, 0.68),
        metallic: 0.88,
        perceptual_roughness: 0.30,
        ..default()
    });
    let caliper_mat = materials.add(StandardMaterial {
        base_color: srgb_from_array(mat_cfg.caliper_color),
        metallic: 0.45,
        perceptual_roughness: 0.25,
        clearcoat: 0.8,
        ..default()
    });
    let exhaust_mat = materials.add(StandardMaterial {
        base_color: srgb_from_array(mat_cfg.exhaust_color),
        metallic: 0.92,
        perceptual_roughness: 0.20,
        ..default()
    });
    let headlight_mat = materials.add(StandardMaterial {
        base_color: srgb_from_array(light_cfg.headlight_color),
        emissive: linear_from_array(light_cfg.headlight_emissive),
        ..default()
    });

    let off_base = srgb_from_array(light_cfg.brake_off_color);
    let off_emissive = linear_from_array(light_cfg.brake_off_emissive);
    let on_base = srgb_from_array(light_cfg.brake_on_color);
    let on_emissive = linear_from_array(light_cfg.brake_on_emissive);

    let mut brake_lens = StandardMaterial {
        perceptual_roughness: 0.12,
        reflectance: 0.6,
        ..default()
    };
    apply_brake_lens_colors(
        &mut brake_lens,
        false,
        off_base,
        off_emissive,
        on_base,
        on_emissive,
    );
    let brake_light_mat = materials.add(brake_lens);
    let rear_panel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.02, 0.02, 0.025),
        metallic: 0.1,
        perceptual_roughness: 0.18,
        ..default()
    });

    let brake_glow_tex = images.add(make_brake_glow_texture());
    let brake_glow_decal_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(
            light_cfg.brake_on_color[0],
            light_cfg.brake_on_color[1],
            light_cfg.brake_on_color[2],
            0.90,
        ),
        base_color_texture: Some(brake_glow_tex),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        ..default()
    });
    let brake_glow_quad = meshes.add(Plane3d::default().mesh().size(2.8, 1.4));

    let headlight_beam_tex = images.add(make_headlight_beam_texture());
    let headlight_beam_decal_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(
            light_cfg.headlight_color[0] * 0.82,
            light_cfg.headlight_color[1] * 0.92,
            light_cfg.headlight_color[2],
            light_cfg.headlight_beam_decal_alpha * 0.72,
        ),
        base_color_texture: Some(headlight_beam_tex),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        ..default()
    });
    let headlight_beam_length = 24.0;
    let headlight_beam_quad =
        meshes.add(Plane3d::default().mesh().size(headlight_beam_length, 7.2));

    let front_x = params.wheelbase * params.rear_weight_bias;
    let rear_x = -params.wheelbase * (1.0 - params.rear_weight_bias);

    let front_tire_mesh = meshes.add(wheels::build_tire_mesh(
        wheel_cfg.radius,
        wheel_cfg.front_width,
    ));
    let rear_tire_mesh = meshes.add(wheels::build_tire_mesh(
        wheel_cfg.radius,
        wheel_cfg.rear_width,
    ));
    let front_rim_l = meshes.add(wheels::build_rim_mesh_from_design(
        wheel_cfg.front_width,
        false,
        wheel_cfg,
    ));
    let front_rim_r = meshes.add(wheels::build_rim_mesh_from_design(
        wheel_cfg.front_width,
        true,
        wheel_cfg,
    ));
    let rear_rim_l = meshes.add(wheels::build_rim_mesh_from_design(
        wheel_cfg.rear_width,
        false,
        wheel_cfg,
    ));
    let rear_rim_r = meshes.add(wheels::build_rim_mesh_from_design(
        wheel_cfg.rear_width,
        true,
        wheel_cfg,
    ));
    let front_lock_l = meshes.add(wheels::build_center_lock_mesh_from_design(
        wheel_cfg.front_width,
        false,
        wheel_cfg,
    ));
    let front_lock_r = meshes.add(wheels::build_center_lock_mesh_from_design(
        wheel_cfg.front_width,
        true,
        wheel_cfg,
    ));
    let rear_lock_l = meshes.add(wheels::build_center_lock_mesh_from_design(
        wheel_cfg.rear_width,
        false,
        wheel_cfg,
    ));
    let rear_lock_r = meshes.add(wheels::build_center_lock_mesh_from_design(
        wheel_cfg.rear_width,
        true,
        wheel_cfg,
    ));
    let rotor_l = meshes.add(wheels::build_brake_rotor_mesh_from_design(false, wheel_cfg));
    let rotor_r = meshes.add(wheels::build_brake_rotor_mesh_from_design(true, wheel_cfg));
    let caliper_l = meshes.add(wheels::build_brake_caliper_mesh_from_design(
        false, wheel_cfg,
    ));
    let caliper_r = meshes.add(wheels::build_brake_caliper_mesh_from_design(
        true, wheel_cfg,
    ));

    let decal_x = design.body.x_min - 1.02;
    let glow_light_x = design.body.x_min - 0.42;

    commands
        .spawn((
            PlayerCarRoot,
            BrakeLightMaterial {
                handle: brake_light_mat.clone(),
                last_braking: false,
                off_base,
                off_emissive,
                on_base,
                on_emissive,
                glow_intensity: light_cfg.brake_glow_intensity,
                wheel_radius: wheel_cfg.radius,
                last_gear: 1,
                last_throttle: 0.0,
                flame_timer: 0.0,
            },
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|root| {
            let wheel_specs = [
                (
                    true,
                    false,
                    front_x,
                    -wheel_cfg.front_half_track,
                    &front_tire_mesh,
                    &front_rim_l,
                    &front_lock_l,
                    &rotor_l,
                    &caliper_l,
                ),
                (
                    true,
                    true,
                    front_x,
                    wheel_cfg.front_half_track,
                    &front_tire_mesh,
                    &front_rim_r,
                    &front_lock_r,
                    &rotor_r,
                    &caliper_r,
                ),
                (
                    false,
                    false,
                    rear_x,
                    -wheel_cfg.rear_half_track,
                    &rear_tire_mesh,
                    &rear_rim_l,
                    &rear_lock_l,
                    &rotor_l,
                    &caliper_l,
                ),
                (
                    false,
                    true,
                    rear_x,
                    wheel_cfg.rear_half_track,
                    &rear_tire_mesh,
                    &rear_rim_r,
                    &rear_lock_r,
                    &rotor_r,
                    &caliper_r,
                ),
            ];

            for (is_front, _is_right, x, z, tire_m, rim_m, lock_m, rotor_m, caliper_m) in
                wheel_specs
            {
                let mut hub = root.spawn((
                    Transform::from_xyz(x, design.body.wheel_center_y, z),
                    Visibility::default(),
                ));
                if is_front {
                    hub.insert(FrontWheelPivot { base_yaw: 0.0 });
                }
                hub.with_children(|w| {
                    w.spawn((
                        Mesh3d(rotor_m.clone()),
                        MeshMaterial3d(rotor_mat.clone()),
                        Transform::default(),
                    ));
                    if wheel_cfg.calipers_enabled {
                        w.spawn((
                            Mesh3d(caliper_m.clone()),
                            MeshMaterial3d(caliper_mat.clone()),
                            Transform::default(),
                        ));
                    }
                    w.spawn((
                        WheelSpin::default(),
                        Transform::default(),
                        Visibility::default(),
                    ))
                    .with_children(|spin| {
                        spin.spawn((
                            Mesh3d(tire_m.clone()),
                            MeshMaterial3d(tire_mat.clone()),
                            Transform::default(),
                        ));
                        spin.spawn((
                            Mesh3d(rim_m.clone()),
                            MeshMaterial3d(rim_mat.clone()),
                            Transform::default(),
                        ));
                        spin.spawn((
                            Mesh3d(lock_m.clone()),
                            MeshMaterial3d(center_lock_mat.clone()),
                            Transform::default(),
                        ));
                    });
                });
            }

            // Ground-hugging tail-light glow cones (parented to root so nose-dive doesn't clip them).
            for z in [-0.66f32, 0.66f32] {
                root.spawn((
                    BrakeGlowDecal,
                    Mesh3d(brake_glow_quad.clone()),
                    MeshMaterial3d(brake_glow_decal_mat.clone()),
                    Transform::from_xyz(decal_x, 0.06, z).with_scale(Vec3::ZERO),
                    Visibility::Inherited,
                    NotShadowCaster,
                    NotShadowReceiver,
                    NoFrustumCulling,
                ));
            }

            // Ground-hugging forward headlight beam cones (parented to root so pitch doesn't clip them).
            if light_cfg.headlights_enabled && light_cfg.headlight_beam_decal_alpha > 0.0 {
                let beam_center_x = 1.92 + headlight_beam_length * 0.5 - 0.8;
                for side in [-1.0f32, 1.0f32] {
                    root.spawn((
                        HeadlightBeamDecal,
                        Mesh3d(headlight_beam_quad.clone()),
                        MeshMaterial3d(headlight_beam_decal_mat.clone()),
                        Transform::from_xyz(beam_center_x, 0.055, side * light_cfg.headlight_z)
                            .with_rotation(Quat::from_rotation_y(-side * 0.035)),
                        Visibility::Inherited,
                        NotShadowCaster,
                        NotShadowReceiver,
                        NoFrustumCulling,
                    ));
                }
            }

            // Suspension-tilting sculpted body hierarchy.
            root.spawn((CarBodyTilt, Transform::default(), Visibility::default()))
                .with_children(|body| {
                    body.spawn((
                        Mesh3d(meshes.add(geometry::build_body_shell_with_design(
                            front_x, rear_x, design,
                        ))),
                        MeshMaterial3d(body_livery_paint),
                        Transform::default(),
                    ));
                    body.spawn((
                        Mesh3d(
                            meshes.add(geometry::build_underbody_and_wheel_wells_with_design(
                                front_x, rear_x, design,
                            )),
                        ),
                        MeshMaterial3d(carbon_mat.clone()),
                        Transform::default(),
                    ));
                    if design.body.arch_lips_enabled {
                        body.spawn((
                            Mesh3d(meshes.add(geometry::build_fender_arch_lips_with_design(
                                front_x, rear_x, design,
                            ))),
                            MeshMaterial3d(carbon_mat.clone()),
                            Transform::default(),
                        ));
                    }
                    body.spawn((
                        Mesh3d(meshes.add(geometry::build_greenhouse_glass_with_design(design))),
                        MeshMaterial3d(glass_mat),
                        Transform::default(),
                    ));
                    body.spawn((
                        Mesh3d(meshes.add(geometry::build_roof_and_pillars_with_design(design))),
                        MeshMaterial3d(body_paint.clone()),
                        Transform::default(),
                    ));
                    if design.cabin.roof_stripe_enabled {
                        body.spawn((
                            Mesh3d(
                                meshes.add(geometry::build_roof_center_stripe_with_design(design)),
                            ),
                            MeshMaterial3d(white_paint.clone()),
                            Transform::default(),
                        ));
                    }
                    body.spawn((
                        Mesh3d(
                            meshes.add(geometry::build_window_trim_and_louvers_with_design(design)),
                        ),
                        MeshMaterial3d(rear_panel_mat.clone()),
                        Transform::default(),
                    ));

                    let a = &design.aero;
                    if a.splitter_enabled
                        || a.dive_planes_enabled
                        || a.side_skirts_enabled
                        || a.diffuser_enabled
                        || a.quarter_intakes_enabled
                        || a.mirrors_enabled
                    {
                        body.spawn((
                            Mesh3d(meshes.add(geometry::build_aero_carbon_kit_with_design(
                                front_x, rear_x, design,
                            ))),
                            MeshMaterial3d(carbon_mat.clone()),
                            Transform::default(),
                        ));
                    }
                    if a.mirrors_enabled {
                        body.spawn((
                            Mesh3d(
                                meshes.add(geometry::build_side_mirror_caps_with_design(design)),
                            ),
                            MeshMaterial3d(body_paint),
                            Transform::default(),
                        ));
                    }
                    if a.exhaust_tips_enabled {
                        body.spawn((
                            Mesh3d(meshes.add(geometry::build_exhaust_tips_with_design(design))),
                            MeshMaterial3d(exhaust_mat),
                            Transform::default(),
                        ));
                        let flame_mesh =
                            meshes.add(Cone::new(0.082, 0.52).mesh().resolution(8).build());
                        let flame_mat = materials.add(StandardMaterial {
                            base_color: Color::srgb(0.95, 0.88, 1.0),
                            emissive: LinearRgba::rgb(12.0, 14.5, 30.0),
                            unlit: true,
                            ..default()
                        });
                        for side in [-1.0f32, 1.0f32] {
                            body.spawn((
                                ExhaustFlame,
                                Mesh3d(flame_mesh.clone()),
                                MeshMaterial3d(flame_mat.clone()),
                                Transform::from_xyz(
                                    design.body.x_min - 0.16,
                                    0.22,
                                    side * a.exhaust_spacing,
                                )
                                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))
                                .with_scale(Vec3::ZERO),
                                NotShadowCaster,
                                NotShadowReceiver,
                            ));
                        }
                    }
                    if a.wing_enabled {
                        body.spawn((
                            Mesh3d(
                                meshes
                                    .add(geometry::build_swan_neck_wing_carbon_with_design(design)),
                            ),
                            MeshMaterial3d(carbon_mat),
                            Transform::default(),
                        ));
                        if a.wing_endplates_enabled {
                            body.spawn((
                                Mesh3d(
                                    meshes.add(geometry::build_wing_endplates_with_design(design)),
                                ),
                                MeshMaterial3d(white_paint),
                                Transform::default(),
                            ));
                        }
                    }
                    if light_cfg.headlights_enabled {
                        body.spawn((
                            Mesh3d(
                                meshes.add(geometry::build_headlight_housings_with_design(design)),
                            ),
                            MeshMaterial3d(rear_panel_mat.clone()),
                            Transform::default(),
                        ));
                        body.spawn((
                            Mesh3d(
                                meshes.add(geometry::build_headlight_lenses_with_design(design)),
                            ),
                            MeshMaterial3d(headlight_mat),
                            Transform::default(),
                        ));
                        for side in [-1.0f32, 1.0f32] {
                            let origin = Vec3::new(1.92, 0.56, side * light_cfg.headlight_z);
                            let target = Vec3::new(22.0, 0.0, side * light_cfg.headlight_z * 1.25);
                            body.spawn((
                                HeadlightSpotLight,
                                SpotLight {
                                    color: srgb_from_array(light_cfg.headlight_color),
                                    intensity: light_cfg.headlight_beam_intensity,
                                    range: light_cfg.headlight_beam_range,
                                    radius: 0.14,
                                    inner_angle: 0.20,
                                    outer_angle: 0.54,
                                    shadow_maps_enabled: false,
                                    ..default()
                                },
                                Transform::from_translation(origin).looking_at(target, Vec3::Y),
                            ));
                        }
                    }
                    body.spawn((
                        Mesh3d(meshes.add(geometry::build_rear_light_panel_with_design(design))),
                        MeshMaterial3d(rear_panel_mat),
                        Transform::default(),
                    ));
                    body.spawn((
                        Mesh3d(meshes.add(geometry::build_brake_lights_mesh_with_design(design))),
                        MeshMaterial3d(brake_light_mat),
                        Transform::default(),
                    ));
                    body.spawn((
                        BrakeGlowLight,
                        PointLight {
                            color: srgb_from_array(light_cfg.brake_on_color),
                            intensity: 0.0,
                            range: 9.0,
                            radius: 0.35,
                            ..default()
                        },
                        Transform::from_xyz(glow_light_x, 0.72, 0.0),
                    ));
                });
        });
}

pub fn spawn_ghost_car(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    params: &CarParams,
) {
    spawn_ghost_car_with_design(
        commands,
        meshes,
        materials,
        images,
        params,
        &CarDesign::embedded(),
    );
}

pub fn spawn_ghost_car_with_design(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    params: &CarParams,
    design: &CarDesign,
) {
    let ghost_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.12, 0.88, 1.0, 0.36),
        emissive: LinearRgba::rgb(0.45, 3.6, 5.2),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.16,
        ..default()
    });
    let ghost_wing_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.18, 0.94, 1.0, 0.52),
        emissive: LinearRgba::rgb(0.65, 4.4, 6.2),
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let ghost_halo_tex = images.add(make_brake_glow_texture());
    let ghost_halo_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.14, 0.88, 1.0, 0.34),
        emissive: LinearRgba::rgb(0.28, 1.8, 2.8),
        base_color_texture: Some(ghost_halo_tex),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let ghost_halo_quad = meshes.add(Mesh::from(Rectangle::new(4.8, 2.7)));

    let front_x = params.wheelbase * params.rear_weight_bias;
    let rear_x = -params.wheelbase * (1.0 - params.rear_weight_bias);
    let (body_mesh, glass_mesh, wing_mesh) =
        geometry::build_ghost_meshes_with_design(front_x, rear_x, design);

    commands
        .spawn((GhostCarRoot, Transform::default(), Visibility::Hidden))
        .with_children(|root| {
            root.spawn((
                Mesh3d(ghost_halo_quad),
                MeshMaterial3d(ghost_halo_mat),
                Transform::from_xyz(0.0, 0.045, 0.0)
                    .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                NotShadowCaster,
                NotShadowReceiver,
                NoFrustumCulling,
            ));
            root.spawn((GhostCarTilt, Transform::default(), Visibility::default()))
                .with_children(|body| {
                    body.spawn((
                        Mesh3d(meshes.add(body_mesh)),
                        MeshMaterial3d(ghost_mat.clone()),
                        Transform::default(),
                        NotShadowCaster,
                        NotShadowReceiver,
                    ));
                    body.spawn((
                        Mesh3d(meshes.add(glass_mesh)),
                        MeshMaterial3d(ghost_mat),
                        Transform::default(),
                        NotShadowCaster,
                        NotShadowReceiver,
                    ));
                    if let Some(wing_mesh) = wing_mesh {
                        body.spawn((
                            Mesh3d(meshes.add(wing_mesh)),
                            MeshMaterial3d(ghost_wing_mat),
                            Transform::default(),
                            NotShadowCaster,
                            NotShadowReceiver,
                        ));
                    }
                });
        });
}

/// Despawns existing player & ghost car hierarchies and respawns them with `design`.
pub fn respawn_cars_with_design(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    params: &CarParams,
    design: &CarDesign,
    existing_players: &[Entity],
    existing_ghosts: &[Entity],
) {
    for &entity in existing_players {
        commands.entity(entity).despawn();
    }
    for &entity in existing_ghosts {
        commands.entity(entity).despawn();
    }
    spawn_player_car_with_design(commands, meshes, materials, images, params, design);
    spawn_ghost_car_with_design(commands, meshes, materials, images, params, design);
}

/// Polls the watched `CarDesign` JSON file on native targets and hot-reloads the car meshes on save.
#[cfg(target_arch = "wasm32")]
pub fn poll_car_design_hot_reload_system() {}

/// Polls the watched `CarDesign` JSON file on native targets and hot-reloads the car meshes on save.
#[cfg(not(target_arch = "wasm32"))]
pub fn poll_car_design_hot_reload_system(
    time: Res<Time>,
    mut hot_reload: ResMut<CarDesignHotReload>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    session: Option<Res<crate::SimSessionResource>>,
    player_query: Query<Entity, With<PlayerCarRoot>>,
    ghost_query: Query<Entity, With<GhostCarRoot>>,
) {
    let Some(path) = hot_reload.spec_path.clone() else {
        return;
    };

    let forced = hot_reload.force_reload;
    if !forced {
        hot_reload.poll_accum += time.delta_secs();
        if hot_reload.poll_accum < 0.15 {
            return;
        }
        hot_reload.poll_accum = 0.0;
    }

    let current_mod = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    let changed = forced || (current_mod.is_some() && current_mod != hot_reload.last_modified);
    if !changed {
        return;
    }
    hot_reload.force_reload = false;
    hot_reload.last_modified = current_mod;

    match CarDesign::load_from_path(&path) {
        Ok(new_design) => {
            if !forced && new_design == hot_reload.design && hot_reload.last_error.is_none() {
                return;
            }
            hot_reload.design = new_design;
            hot_reload.last_error = None;
            hot_reload.reload_count = hot_reload.reload_count.saturating_add(1);
            hot_reload.last_reload_time_secs = Some(time.elapsed_secs());

            let params = session
                .as_ref()
                .map_or_else(CarParams::default, |s| s.0.params.clone());
            let existing_players: Vec<Entity> = player_query.iter().collect();
            let existing_ghosts: Vec<Entity> = ghost_query.iter().collect();
            respawn_cars_with_design(
                &mut commands,
                &mut meshes,
                &mut materials,
                &mut images,
                &params,
                &hot_reload.design,
                &existing_players,
                &existing_ghosts,
            );
        }
        Err(err) => {
            eprintln!("[car-design] Hot-reload error ({}): {err}", path.display());
            hot_reload.last_error = Some(err);
        }
    }
}

pub fn sync_player_car(
    car: &CarState,
    dt: f32,
    mut queries: ParamSet<(
        Query<(&mut Transform, &mut BrakeLightMaterial), With<PlayerCarRoot>>,
        Query<&mut Transform, With<CarBodyTilt>>,
        Query<(&mut Transform, &FrontWheelPivot)>,
        Query<(&mut Transform, &mut WheelSpin)>,
        Query<&mut PointLight, With<BrakeGlowLight>>,
        Query<&mut Transform, With<BrakeGlowDecal>>,
        Query<&mut Transform, With<ExhaustFlame>>,
    )>,
    materials: &mut Assets<StandardMaterial>,
) {
    let mut braking_changed = false;
    let mut glow_intensity = BRAKE_GLOW_INTENSITY;
    let mut wheel_radius = wheels::WHEEL_RADIUS;
    let mut flame_pulse = 0.0f32;
    for (mut transform, mut brake_mat) in queries.p0().iter_mut() {
        transform.translation = Vec3::new(car.pos.x, car.elevation, car.pos.y);
        transform.rotation = Quat::from_rotation_y(car.heading)
            * Quat::from_rotation_z(car.road_pitch)
            * Quat::from_rotation_x(car.road_roll);
        glow_intensity = brake_mat.glow_intensity;
        wheel_radius = brake_mat.wheel_radius;

        let downshift = car.gear < brake_mat.last_gear && car.speed_kmh > 30.0;
        let lift_pop = brake_mat.last_throttle > 0.65 && car.throttle < 0.1 && car.rpm > 4800.0;
        if downshift || lift_pop {
            brake_mat.flame_timer = 0.12;
        } else {
            brake_mat.flame_timer = (brake_mat.flame_timer - dt).max(0.0);
        }
        brake_mat.last_gear = car.gear;
        brake_mat.last_throttle = car.throttle;
        flame_pulse = (brake_mat.flame_timer / 0.12).clamp(0.0, 1.0);

        if car.is_braking != brake_mat.last_braking {
            brake_mat.last_braking = car.is_braking;
            braking_changed = true;
            let off_base = brake_mat.off_base;
            let off_emissive = brake_mat.off_emissive;
            let on_base = brake_mat.on_base;
            let on_emissive = brake_mat.on_emissive;
            if let Some(mut mat) = materials.get_mut(&brake_mat.handle) {
                apply_brake_lens_colors(
                    &mut mat,
                    car.is_braking,
                    off_base,
                    off_emissive,
                    on_base,
                    on_emissive,
                );
            }
        }
    }

    if braking_changed {
        for mut light in queries.p4().iter_mut() {
            light.intensity = if car.is_braking { glow_intensity } else { 0.0 };
        }
        let decal_scale = if car.is_braking {
            Vec3::ONE
        } else {
            Vec3::ZERO
        };
        for mut tf in queries.p5().iter_mut() {
            tf.scale = decal_scale;
        }
    }

    let flame_scale = if flame_pulse > 0.01 {
        Vec3::new(
            0.75 + 0.45 * flame_pulse,
            0.7 + 0.75 * flame_pulse,
            0.75 + 0.45 * flame_pulse,
        )
    } else {
        Vec3::ZERO
    };
    for mut flame_tf in queries.p6().iter_mut() {
        flame_tf.scale = flame_scale;
    }

    for mut tilt in queries.p1().iter_mut() {
        tilt.rotation = Quat::from_rotation_z(car.pitch) * Quat::from_rotation_x(car.roll);
    }

    for (mut wheel_tf, pivot) in queries.p2().iter_mut() {
        wheel_tf.rotation = Quat::from_rotation_y(pivot.base_yaw + car.steer_angle);
    }

    let forward_speed = car.vel.dot(car.forward());
    let delta_spin = -(forward_speed / wheel_radius.max(0.10)) * dt;
    for (mut spin_tf, mut spin) in queries.p3().iter_mut() {
        spin.angle = (spin.angle + delta_spin).rem_euclid(std::f32::consts::TAU);
        spin_tf.rotation = Quat::from_rotation_z(spin.angle);
    }
}

pub fn sync_ghost_car(
    ghost_pose: Option<GhostSample>,
    mut queries: ParamSet<(
        Query<(&mut Transform, &mut Visibility), With<GhostCarRoot>>,
        Query<&mut Transform, With<GhostCarTilt>>,
    )>,
) {
    for (mut transform, mut vis) in queries.p0().iter_mut() {
        if let Some(sample) = ghost_pose {
            *vis = Visibility::Inherited;
            transform.translation = Vec3::new(sample.x, sample.y, sample.z);
            transform.rotation = Quat::from_rotation_y(sample.heading)
                * Quat::from_rotation_z(sample.road_pitch)
                * Quat::from_rotation_x(sample.road_roll);
        } else {
            *vis = Visibility::Hidden;
        }
    }
    if let Some(sample) = ghost_pose {
        for mut tilt in queries.p1().iter_mut() {
            tilt.rotation =
                Quat::from_rotation_z(sample.pitch) * Quat::from_rotation_x(sample.roll);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::{Indices, VertexAttributeValues};

    fn assert_valid_mesh(mesh: &Mesh, label: &str) {
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("{label}: missing positions");
        };
        let Some(VertexAttributeValues::Float32x3(norm)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("{label}: missing normals");
        };
        let Some(Indices::U32(idx)) = mesh.indices() else {
            panic!("{label}: missing U32 indices");
        };
        assert!(!pos.is_empty(), "{label}: empty positions");
        assert!(!idx.is_empty(), "{label}: empty indices");
        assert_eq!(pos.len(), norm.len(), "{label}: pos/norm len mismatch");
        assert_eq!(idx.len() % 3, 0, "{label}: indices not multiple of 3");

        for &i in idx {
            assert!((i as usize) < pos.len(), "{label}: index {i} out of bounds");
        }
        for (vi, (p, n)) in pos.iter().zip(norm.iter()).enumerate() {
            assert!(
                p.iter().all(|v| v.is_finite()),
                "{label}: non-finite position at {vi}"
            );
            assert!(
                n.iter().all(|v| v.is_finite()),
                "{label}: non-finite normal at {vi}"
            );
            let nlen = Vec3::from_array(*n).length();
            assert!(
                (nlen - 1.0).abs() < 1e-3,
                "{label}: normal at {vi} not unit length ({nlen})"
            );
        }
    }

    fn assert_outward_normals(mesh: &Mesh, label: &str, side_threshold: f32) {
        let VertexAttributeValues::Float32x3(pos) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            unreachable!();
        };
        let VertexAttributeValues::Float32x3(norm) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap()
        else {
            unreachable!();
        };

        let max_y = pos.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
        let mut top_sum = 0.0f32;
        let mut top_cnt = 0usize;
        let mut right_sum = 0.0f32;
        let mut right_cnt = 0usize;
        let mut left_sum = 0.0f32;
        let mut left_cnt = 0usize;

        for (p, n) in pos.iter().zip(norm.iter()) {
            if p[1] > max_y - 0.12 {
                top_sum += n[1];
                top_cnt += 1;
            }
            if p[2] > side_threshold {
                right_sum += n[2];
                right_cnt += 1;
            }
            if p[2] < -side_threshold {
                left_sum += n[2];
                left_cnt += 1;
            }
        }

        assert!(
            top_cnt > 0 && top_sum / top_cnt as f32 > 0.45,
            "{label}: top normals not +Y"
        );
        assert!(
            right_cnt > 0 && right_sum / right_cnt as f32 > 0.40,
            "{label}: right flank normals not +Z"
        );
        assert!(
            left_cnt > 0 && (left_sum / left_cnt as f32) < -0.40,
            "{label}: left flank normals not -Z"
        );
    }

    #[test]
    fn embedded_car_design_json_matches_rust_default() {
        let parsed = CarDesign::from_json_str(design::EMBEDDED_CAR_DESIGN_JSON)
            .expect("embedded assets/car_design.json must parse");
        assert_eq!(parsed, CarDesign::default());
    }

    #[test]
    fn partial_json_override_merges_with_defaults_and_sanitizes() {
        let partial = r#"{
            "livery": { "racing_number": "7aB", "primary_color": [0.1, 0.5, 2.0] },
            "aero": { "wing_enabled": false, "wing_half_span": 99.0 },
            "wheels": { "radius": -5.0, "spoke_pairs": 1 }
        }"#;
        let parsed = CarDesign::from_json_str(partial).expect("partial json should parse");
        assert_eq!(parsed.livery.racing_number, "7");
        assert_eq!(parsed.livery.primary_color, [0.1, 0.5, 1.0]);
        assert!(!parsed.aero.wing_enabled);
        assert!(parsed.aero.wing_half_span <= 1.30);
        assert!(parsed.wheels.radius >= 0.24);
        assert!(parsed.wheels.spoke_pairs >= 3);
        assert_eq!(parsed.body, CarDesign::default().body);

        let params = CarParams::default();
        let front_x = params.wheelbase * params.rear_weight_bias;
        let rear_x = -params.wheelbase * (1.0 - params.rear_weight_bias);
        let body = geometry::build_body_shell_with_design(front_x, rear_x, &parsed);
        assert_valid_mesh(&body, "sanitized_body_shell");
        assert_outward_normals(&body, "sanitized_body_shell", 0.85);
    }

    #[test]
    fn procedural_car_meshes_are_valid_and_outward_wound() {
        let params = CarParams::default();
        let front_x = params.wheelbase * params.rear_weight_bias;
        let rear_x = -params.wheelbase * (1.0 - params.rear_weight_bias);

        let body = geometry::build_body_shell(front_x, rear_x);
        assert_valid_mesh(&body, "body_shell");
        assert_outward_normals(&body, "body_shell", 0.85);

        let glass = geometry::build_greenhouse_glass();
        assert_valid_mesh(&glass, "greenhouse_glass");
        assert_outward_normals(&glass, "greenhouse_glass", 0.65);

        let meshes_to_check = [
            (
                "underbody",
                geometry::build_underbody_and_wheel_wells(front_x, rear_x),
            ),
            (
                "arch_lips",
                geometry::build_fender_arch_lips(front_x, rear_x),
            ),
            ("roof_pillars", geometry::build_roof_and_pillars()),
            ("roof_stripe", geometry::build_roof_center_stripe()),
            ("window_trim", geometry::build_window_trim_and_louvers()),
            ("aero_kit", geometry::build_aero_carbon_kit(front_x, rear_x)),
            ("mirrors", geometry::build_side_mirror_caps()),
            ("exhausts", geometry::build_exhaust_tips()),
            ("wing_carbon", geometry::build_swan_neck_wing_carbon()),
            ("wing_endplates", geometry::build_wing_endplates()),
            ("headlight_housings", geometry::build_headlight_housings()),
            ("headlight_lenses", geometry::build_headlight_lenses()),
            ("rear_panel", geometry::build_rear_light_panel()),
            ("brake_lights", geometry::build_brake_lights_mesh()),
            (
                "tire",
                wheels::build_tire_mesh(wheels::WHEEL_RADIUS, wheels::FRONT_TIRE_WIDTH),
            ),
            (
                "rim_l",
                wheels::build_rim_mesh(wheels::FRONT_TIRE_WIDTH, false),
            ),
            (
                "rim_r",
                wheels::build_rim_mesh(wheels::REAR_TIRE_WIDTH, true),
            ),
            (
                "center_lock",
                wheels::build_center_lock_mesh(wheels::FRONT_TIRE_WIDTH, true),
            ),
            ("rotor_r", wheels::build_brake_rotor_mesh(true)),
            ("caliper_l", wheels::build_brake_caliper_mesh(false)),
        ];

        for (name, m) in &meshes_to_check {
            assert_valid_mesh(m, name);
        }
    }

    #[test]
    fn livery_texture_has_center_stripe_and_upright_roundels() {
        let img = livery::make_gt_cup_livery_texture();
        let size = livery::LIVERY_SIZE;
        let data = img.data.as_ref().expect("livery image data");
        assert_eq!(data.len(), size * size * 4);

        let rgb_at = |u: f32, v: f32| -> [u8; 3] {
            let x = ((u * size as f32) as usize).min(size - 1);
            let y = ((v * size as f32) as usize).min(size - 1);
            let i = (y * size + x) * 4;
            [data[i], data[i + 1], data[i + 2]]
        };

        let stripe = rgb_at(0.50, 0.50);
        assert!(stripe[0] > 230 && stripe[1] > 230 && stripe[2] > 230);

        let red = rgb_at(0.22, 0.62);
        assert!(red[0] > 180 && red[1] < 50 && red[2] < 50);

        for &is_right in &[false, true] {
            let vc = if is_right { 0.835 } else { 0.165 };
            let mid = rgb_at(0.515, vc);
            assert!(mid[0] > 220 && mid[1] > 220 && mid[2] > 220);

            let u_one = if is_right {
                0.515 + 0.28 * 0.062
            } else {
                0.515 - 0.28 * 0.062
            };
            let one_ink = rgb_at(u_one, vc);
            assert!(
                one_ink[0] < 40 && one_ink[1] < 40 && one_ink[2] < 40,
                "expected dark '1' ink on is_right={is_right}, got {one_ink:?}"
            );
        }
    }

    #[test]
    fn sdf_livery_renders_all_digits_0_through_9() {
        let size = livery::LIVERY_SIZE;
        for number in ["0", "23", "45", "67", "89", "911"] {
            let liv = design::LiveryDesign {
                racing_number: number.to_string(),
                ..Default::default()
            };
            let img = livery::make_livery_texture_from_design(&liv);
            let data = img.data.as_ref().expect("livery image data");

            // Count dark ink pixels inside the right door roundel region.
            let u0 = ((0.515 - 0.06) * size as f32) as usize;
            let u1 = ((0.515 + 0.06) * size as f32) as usize;
            let v0 = ((0.835 - 0.10) * size as f32) as usize;
            let v1 = ((0.835 + 0.10) * size as f32) as usize;
            let mut dark_pixels = 0usize;
            for py in v0..v1 {
                for px in u0..u1 {
                    let i = (py * size + px) * 4;
                    if data[i] < 45 && data[i + 1] < 45 && data[i + 2] < 45 {
                        dark_pixels += 1;
                    }
                }
            }
            assert!(
                dark_pixels > 250,
                "expected visible SDF digit ink for racing_number='{number}', found {dark_pixels} px"
            );
        }
    }

    #[test]
    fn hot_reload_respawns_player_car_cleanly() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<Image>::default());

        let mut spawn_schedule = Schedule::default();
        spawn_schedule.add_systems(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut materials: ResMut<Assets<StandardMaterial>>,
             mut images: ResMut<Assets<Image>>| {
                let d = CarDesign::default();
                let p = CarParams::default();
                spawn_player_car_with_design(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &p,
                    &d,
                );
                spawn_ghost_car_with_design(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &p,
                    &d,
                );
            },
        );
        spawn_schedule.run(&mut world);

        assert_eq!(
            world
                .query_filtered::<Entity, With<PlayerCarRoot>>()
                .iter(&world)
                .count(),
            1
        );
        assert_eq!(
            world
                .query_filtered::<Entity, With<GhostCarRoot>>()
                .iter(&world)
                .count(),
            1
        );

        let mut respawn_schedule = Schedule::default();
        respawn_schedule.add_systems(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut materials: ResMut<Assets<StandardMaterial>>,
             mut images: ResMut<Assets<Image>>,
             players: Query<Entity, With<PlayerCarRoot>>,
             ghosts: Query<Entity, With<GhostCarRoot>>| {
                let mut updated = CarDesign::default();
                updated.aero.wing_enabled = false;
                let p_ids: Vec<Entity> = players.iter().collect();
                let g_ids: Vec<Entity> = ghosts.iter().collect();
                respawn_cars_with_design(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &CarParams::default(),
                    &updated,
                    &p_ids,
                    &g_ids,
                );
            },
        );
        respawn_schedule.run(&mut world);

        assert_eq!(
            world
                .query_filtered::<Entity, With<PlayerCarRoot>>()
                .iter(&world)
                .count(),
            1
        );
        assert_eq!(
            world
                .query_filtered::<Entity, With<GhostCarRoot>>()
                .iter(&world)
                .count(),
            1
        );
    }

    #[test]
    fn brake_lens_switches_emissive_and_base_color_sharply() {
        let mut mat = StandardMaterial::default();
        apply_brake_lens(&mut mat, false);
        let off_emissive_red = mat.emissive.red;
        let off_base_red = mat.base_color.to_srgba().red;

        apply_brake_lens(&mut mat, true);
        let on_emissive_red = mat.emissive.red;
        let on_base_red = mat.base_color.to_srgba().red;

        assert!(on_emissive_red > off_emissive_red * 10.0);
        assert!(on_base_red > off_base_red * 2.0);
    }

    #[test]
    fn brake_glow_texture_has_hotspot_and_zero_border_alpha() {
        let img = make_brake_glow_texture();
        let size = 32usize;
        let data = img.data.as_ref().expect("procedural image data");
        assert_eq!(data.len(), size * size * 4);

        let alpha_at = |x: usize, y: usize| data[(y * size + x) * 4 + 3];

        for i in 0..size {
            assert_eq!(alpha_at(i, 0), 0);
            assert_eq!(alpha_at(i, size - 1), 0);
            assert_eq!(alpha_at(0, i), 0);
            assert_eq!(alpha_at(size - 1, i), 0);
        }

        let hotspot = alpha_at(21, 16);
        assert!(
            hotspot > 200,
            "expected bright hotspot alpha, got {hotspot}"
        );
    }

    #[test]
    fn brake_glow_decals_stay_visible_and_toggle_via_scale() {
        #[derive(Resource)]
        struct TestCar(CarState);

        fn sync_test_system(
            car: Res<TestCar>,
            queries: ParamSet<(
                Query<(&mut Transform, &mut BrakeLightMaterial), With<PlayerCarRoot>>,
                Query<&mut Transform, With<CarBodyTilt>>,
                Query<(&mut Transform, &FrontWheelPivot)>,
                Query<(&mut Transform, &mut WheelSpin)>,
                Query<&mut PointLight, With<BrakeGlowLight>>,
                Query<&mut Transform, With<BrakeGlowDecal>>,
                Query<&mut Transform, With<ExhaustFlame>>,
            )>,
            mut materials: ResMut<Assets<StandardMaterial>>,
        ) {
            sync_player_car(&car.0, 1.0 / 60.0, queries, &mut materials);
        }

        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<Image>::default());

        let mut spawn_schedule = Schedule::default();
        spawn_schedule.add_systems(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut materials: ResMut<Assets<StandardMaterial>>,
             mut images: ResMut<Assets<Image>>| {
                spawn_player_car(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &CarParams::default(),
                );
            },
        );
        spawn_schedule.run(&mut world);

        let mut decals = world.query_filtered::<(&Transform, &Visibility, Option<&NoFrustumCulling>), With<BrakeGlowDecal>>();
        let initial: Vec<_> = decals.iter(&world).collect();
        assert_eq!(initial.len(), 2, "expected 2 BrakeGlowDecal entities");
        for (tf, vis, no_cull) in initial {
            assert_eq!(tf.scale, Vec3::ZERO);
            assert_eq!(*vis, Visibility::Inherited);
            assert!(no_cull.is_some(), "expected NoFrustumCulling on decal");
        }

        let mut car = CarState::at_start(&sim::Track::stuttgart_cup_ring());
        car.is_braking = true;
        world.insert_resource(TestCar(car));

        let mut sync_schedule = Schedule::default();
        sync_schedule.add_systems(sync_test_system);
        sync_schedule.run(&mut world);

        let mut decals = world.query_filtered::<(&Transform, &Visibility), With<BrakeGlowDecal>>();
        for (tf, vis) in decals.iter(&world) {
            assert_eq!(tf.scale, Vec3::ONE);
            assert_eq!(*vis, Visibility::Inherited);
        }

        world.resource_mut::<TestCar>().0.is_braking = false;
        sync_schedule.run(&mut world);

        let mut decals = world.query_filtered::<(&Transform, &Visibility), With<BrakeGlowDecal>>();
        for (tf, vis) in decals.iter(&world) {
            assert_eq!(tf.scale, Vec3::ZERO);
            assert_eq!(*vis, Visibility::Inherited);
        }
    }

    #[test]
    fn headlight_beam_texture_has_zero_border_alpha_and_forward_cone() {
        let img = make_headlight_beam_texture();
        let size = 64usize;
        let data = img.data.as_ref().expect("procedural image data");
        assert_eq!(data.len(), size * size * 4);

        let alpha_at = |x: usize, y: usize| data[(y * size + x) * 4 + 3];

        for i in 0..size {
            assert_eq!(alpha_at(i, 0), 0);
            assert_eq!(alpha_at(i, size - 1), 0);
            assert_eq!(alpha_at(0, i), 0);
            assert_eq!(alpha_at(size - 1, i), 0);
        }

        let near_core = alpha_at(10, size / 2);
        let far_edge = alpha_at(10, 8);
        assert!(
            near_core > 140,
            "expected bright headlight core alpha near bumper, got {near_core}"
        );
        assert!(
            near_core > far_edge,
            "expected beam center ({near_core}) brighter than lateral edge ({far_edge})"
        );
    }

    #[test]
    fn headlight_spotlights_and_beam_decals_spawn_when_enabled() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<Image>::default());

        let mut spawn_schedule = Schedule::default();
        spawn_schedule.add_systems(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut materials: ResMut<Assets<StandardMaterial>>,
             mut images: ResMut<Assets<Image>>| {
                spawn_player_car(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &CarParams::default(),
                );
            },
        );
        spawn_schedule.run(&mut world);

        let mut spots = world.query_filtered::<&SpotLight, With<HeadlightSpotLight>>();
        let spot_list: Vec<_> = spots.iter(&world).collect();
        assert_eq!(spot_list.len(), 2, "expected 2 HeadlightSpotLight entities");
        for spot in spot_list {
            assert!(spot.intensity > 0.0);
            assert!(spot.range >= 30.0);
        }

        let mut beams = world
            .query_filtered::<(&Transform, Option<&NoFrustumCulling>), With<HeadlightBeamDecal>>();
        let beam_list: Vec<_> = beams.iter(&world).collect();
        assert_eq!(beam_list.len(), 2, "expected 2 HeadlightBeamDecal entities");
        for (tf, no_cull) in beam_list {
            assert!(
                tf.translation.x > 2.0,
                "beam decal should project ahead of car"
            );
            assert!(no_cull.is_some(), "expected NoFrustumCulling on beam decal");
        }
    }
}
