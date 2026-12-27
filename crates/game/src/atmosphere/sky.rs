//! Procedural sky dome, solar disc, and camera-following sync system.

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use super::{AtmosphereProfile, SkyProfile};

const SKY_DOME_RADIUS: f32 = 720.0;
const SUN_DISTANCE: f32 = 680.0;
const SKY_RINGS: usize = 32;
const SKY_SECTORS: usize = 48;

/// Marker component for the procedural sky dome centered on the active camera.
#[derive(Component)]
pub struct SkyDome;

fn sample_sky_color(sky: &SkyProfile, y: f32) -> [f32; 4] {
    let col = if y >= 0.0 {
        let mid_t = (y / 0.25).clamp(0.0, 1.0);
        let mid_blend = sky.horizon.lerp(sky.mid_sky, mid_t * (2.0 - mid_t));
        let zen_t = ((y - 0.12) / 0.88).clamp(0.0, 1.0);
        mid_blend.lerp(sky.zenith, zen_t.sqrt())
    } else {
        let gnd_t = (-y / 0.28).clamp(0.0, 1.0);
        sky.horizon.lerp(sky.ground, gnd_t)
    };
    [col.x, col.y, col.z, 1.0]
}

/// Builds an inverted sphere mesh with vertex colors interpolating `sky` gradient bands.
pub fn build_sky_dome_mesh(sky: &SkyProfile) -> Mesh {
    let verts_per_row = SKY_SECTORS + 1;
    let total_verts = (SKY_RINGS + 1) * verts_per_row;
    let mut positions = Vec::with_capacity(total_verts);
    let mut normals = Vec::with_capacity(total_verts);
    let mut colors = Vec::with_capacity(total_verts);
    let mut indices = Vec::with_capacity(SKY_RINGS * SKY_SECTORS * 6);

    for ring in 0..=SKY_RINGS {
        let v = ring as f32 / SKY_RINGS as f32;
        let theta = v * std::f32::consts::PI;
        let sin_theta = theta.sin();
        let cos_theta = theta.cos();
        for sector in 0..=SKY_SECTORS {
            let u = sector as f32 / SKY_SECTORS as f32;
            let phi = u * std::f32::consts::TAU;
            let dir = Vec3::new(sin_theta * phi.cos(), cos_theta, sin_theta * phi.sin());
            positions.push((dir * SKY_DOME_RADIUS).to_array());
            normals.push((-dir).to_array());
            colors.push(sample_sky_color(sky, dir.y));
        }
    }

    for ring in 0..SKY_RINGS {
        for sector in 0..SKY_SECTORS {
            let i00 = (ring * verts_per_row + sector) as u32;
            let i10 = i00 + 1;
            let i01 = i00 + verts_per_row as u32;
            let i11 = i01 + 1;
            indices.extend([i00, i10, i01, i10, i11, i01]);
        }
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

fn make_radial_sun_texture(size: usize, core_radius: f32, falloff_power: f32) -> Image {
    let mut data = vec![0u8; size * size * 4];
    for y in 0..size {
        let ny = y as f32 / (size - 1) as f32 * 2.0 - 1.0;
        for x in 0..size {
            let nx = x as f32 / (size - 1) as f32 * 2.0 - 1.0;
            let dist = (nx * nx + ny * ny).sqrt();
            let alpha = if dist <= core_radius {
                1.0
            } else {
                let t = ((dist - core_radius) / (1.0 - core_radius).max(1e-4)).clamp(0.0, 1.0);
                (1.0 - t).powf(falloff_power)
            };
            let idx = (y * size + x) * 4;
            data[idx] = 255;
            data[idx + 1] = 255;
            data[idx + 2] = 255;
            data[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }
    Image::new(
        Extent3d {
            width: size as u32,
            height: size as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Spawns the procedural sky dome and, when `profile.sky.sun_visible` is true,
/// attaches an emissive solar disc and soft radial halo as children.
pub fn spawn_sky_dome(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    profile: &AtmosphereProfile,
) -> Entity {
    let sky_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    });
    let sky_mesh = meshes.add(build_sky_dome_mesh(&profile.sky));

    let mut entity = commands.spawn((
        crate::TrackSceneEntity,
        crate::perf::PerfCategory::Atmosphere,
        SkyDome,
        Mesh3d(sky_mesh),
        MeshMaterial3d(sky_mat),
        Transform::default(),
        Visibility::default(),
        NotShadowCaster,
        NotShadowReceiver,
        NoFrustumCulling,
    ));

    if profile.sky.sun_visible {
        let sun_dir = profile.sky.sun_dir.normalize_or(Vec3::Y);
        let disc_size = profile.sky.sun_disc_size;
        let halo_size = disc_size * 4.5;

        let disc_tex = images.add(make_radial_sun_texture(64, 0.72, 2.2));
        let halo_tex = images.add(make_radial_sun_texture(64, 0.0, 2.6));

        let disc_mat = materials.add(StandardMaterial {
            base_color: Color::from(profile.sky.sun_disc_color),
            base_color_texture: Some(disc_tex),
            unlit: true,
            fog_enabled: false,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            ..default()
        });
        let halo_mat = materials.add(StandardMaterial {
            base_color: Color::from(profile.sky.sun_halo_color),
            base_color_texture: Some(halo_tex),
            unlit: true,
            fog_enabled: false,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            ..default()
        });

        let disc_mesh = meshes.add(Rectangle::new(disc_size, disc_size));
        let halo_mesh = meshes.add(Rectangle::new(halo_size, halo_size));

        entity.with_children(|parent| {
            parent.spawn((
                Mesh3d(halo_mesh),
                MeshMaterial3d(halo_mat),
                Transform::from_translation(sun_dir * SUN_DISTANCE).looking_at(Vec3::ZERO, Vec3::Y),
                NotShadowCaster,
                NotShadowReceiver,
                NoFrustumCulling,
            ));
            parent.spawn((
                Mesh3d(disc_mesh),
                MeshMaterial3d(disc_mat),
                Transform::from_translation(sun_dir * (SUN_DISTANCE - 4.0))
                    .looking_at(Vec3::ZERO, Vec3::Y),
                NotShadowCaster,
                NotShadowReceiver,
                NoFrustumCulling,
            ));
        });
    }

    entity.id()
}

/// Keeps the [`SkyDome`] centered on the active camera's horizontal position.
pub fn sync_sky_dome_system(
    cam_query: Query<&Transform, (With<Camera3d>, Without<SkyDome>)>,
    mut sky_query: Query<&mut Transform, With<SkyDome>>,
) {
    let Some(cam_tf) = cam_query.iter().next() else {
        return;
    };
    for mut sky_tf in &mut sky_query {
        sky_tf.translation.x = cam_tf.translation.x;
        sky_tf.translation.z = cam_tf.translation.z;
        sky_tf.translation.y = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use sim::AtmospherePreset;

    #[test]
    fn sky_dome_mesh_has_finite_inward_vertices_and_colors() {
        let profile = AtmosphereProfile::for_preset(AtmospherePreset::GoldenMorning);
        let mesh = build_sky_dome_mesh(&profile.sky);

        let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("sky dome missing Float32x3 positions");
        };
        assert_eq!(pos.len(), (SKY_RINGS + 1) * (SKY_SECTORS + 1));
        for p in pos {
            let v = Vec3::from_array(*p);
            assert!(v.is_finite());
            assert!((v.length() - SKY_DOME_RADIUS).abs() < 1e-2);
        }

        let Some(bevy::mesh::VertexAttributeValues::Float32x4(cols)) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("sky dome missing Float32x4 vertex colors");
        };
        assert_eq!(cols.len(), pos.len());
        for c in cols {
            assert!(c.iter().all(|v| v.is_finite()));
        }

        let Some(Indices::U32(idxs)) = mesh.indices() else {
            panic!("sky dome missing U32 indices");
        };
        assert_eq!(idxs.len(), SKY_RINGS * SKY_SECTORS * 6);
    }

    #[test]
    fn spawn_sky_dome_spawns_sun_children_only_when_visible() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<Image>::default());

        let night = AtmosphereProfile::for_preset(AtmospherePreset::NightRain);
        let night_dome = world
            .run_system_once(
                move |mut commands: Commands,
                      mut meshes: ResMut<Assets<Mesh>>,
                      mut materials: ResMut<Assets<StandardMaterial>>,
                      mut images: ResMut<Assets<Image>>| {
                    spawn_sky_dome(
                        &mut commands,
                        &mut meshes,
                        &mut materials,
                        &mut images,
                        &night,
                    )
                },
            )
            .expect("night sky dome should spawn");
        assert!(world.entity(night_dome).get::<Children>().is_none());

        let morning = AtmosphereProfile::for_preset(AtmospherePreset::GoldenMorning);
        let expected_dir = morning.sky.sun_dir.normalize();
        let morning_dome = world
            .run_system_once(
                move |mut commands: Commands,
                      mut meshes: ResMut<Assets<Mesh>>,
                      mut materials: ResMut<Assets<StandardMaterial>>,
                      mut images: ResMut<Assets<Image>>| {
                    spawn_sky_dome(
                        &mut commands,
                        &mut meshes,
                        &mut materials,
                        &mut images,
                        &morning,
                    )
                },
            )
            .expect("morning sky dome should spawn");

        let children = world
            .entity(morning_dome)
            .get::<Children>()
            .expect("morning sky dome should have sun children");
        assert_eq!(children.len(), 2);
        for child in children.iter() {
            let tf = world.entity(child).get::<Transform>().unwrap();
            assert!((tf.translation.normalize() - expected_dir).length() < 1e-4);
            assert!(tf.translation.length() > 670.0);
        }
    }

    #[test]
    fn sync_sky_dome_centers_on_camera_xz() {
        let mut world = World::new();
        world.spawn((Camera3d::default(), Transform::from_xyz(125.0, 18.0, -64.0)));
        let dome = world
            .spawn((SkyDome, Transform::from_xyz(0.0, 5.0, 0.0)))
            .id();

        let mut sched = Schedule::default();
        sched.add_systems(sync_sky_dome_system);
        sched.run(&mut world);

        let tf = world.entity(dome).get::<Transform>().unwrap();
        assert!((tf.translation.x - 125.0).abs() < 1e-4);
        assert!((tf.translation.z + 64.0).abs() < 1e-4);
        assert_eq!(tf.translation.y, 0.0);
    }
}
