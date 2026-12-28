//! Holographic ghost-car entity spawning from `CarDesign` and `CarParams`.

use bevy::{
    camera::visibility::NoFrustumCulling,
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
};
use sim::CarParams;

use super::super::assets::LoadedCarAssets;
use super::super::design::CarDesign;
use super::super::geo::build_ghost_meshes_with_design;
use super::components::{GhostCarRoot, GhostCarTilt};
use super::materials::make_brake_glow_texture;

pub fn spawn_ghost_car(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    params: &CarParams,
    loaded: &LoadedCarAssets<'_>,
) {
    spawn_ghost_car_with_design(
        commands,
        meshes,
        materials,
        images,
        params,
        &CarDesign::embedded(),
        loaded,
    );
}

pub fn spawn_ghost_car_with_design(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    _params: &CarParams,
    design: &CarDesign,
    loaded: &LoadedCarAssets<'_>,
) {
    let Ok((body_mesh, glass_mesh, wing_mesh)) =
        build_ghost_meshes_with_design(loaded.glb, meshes, design)
    else {
        error!("Failed to build ghost car meshes for {:?}", design.model);
        return;
    };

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

    commands
        .spawn((
            crate::TrackSceneEntity,
            crate::perf::PerfCategory::Car,
            GhostCarRoot,
            Transform::default(),
            Visibility::Hidden,
        ))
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
                        Mesh3d(body_mesh),
                        MeshMaterial3d(ghost_mat.clone()),
                        Transform::default(),
                        NotShadowCaster,
                        NotShadowReceiver,
                    ));
                    if let Some(glass_mesh) = glass_mesh {
                        body.spawn((
                            Mesh3d(glass_mesh),
                            MeshMaterial3d(ghost_mat),
                            Transform::default(),
                            NotShadowCaster,
                            NotShadowReceiver,
                        ));
                    }
                    if let Some(wing_mesh) = wing_mesh {
                        body.spawn((
                            Mesh3d(wing_mesh),
                            MeshMaterial3d(ghost_wing_mat),
                            Transform::default(),
                            NotShadowCaster,
                            NotShadowReceiver,
                        ));
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::super::super::assets::{CarGlbAsset, CarModelAssets};
    use super::super::super::design::CarModelId;
    use super::*;

    #[test]
    fn ghost_car_spawns_with_body_glass_and_wing() {
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mut glbs = Assets::<CarGlbAsset>::default();
        let mut images = Assets::<Image>::default();
        let mut car_assets = CarModelAssets::default();
        car_assets
            .ensure_loaded_sync(CarModelId::ElenaGt3Cup, &mut meshes, &mut glbs, &mut images)
            .expect("sync car assets");
        world.insert_resource(meshes);
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(images);
        world.insert_resource(glbs);
        world.insert_resource(car_assets);

        let mut sched = Schedule::default();
        sched.add_systems(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut materials: ResMut<Assets<StandardMaterial>>,
             mut images: ResMut<Assets<Image>>,
             glbs: Res<Assets<CarGlbAsset>>,
             car_assets: Res<CarModelAssets>| {
                let loaded = car_assets
                    .try_get(CarModelId::ElenaGt3Cup, &glbs, &images)
                    .expect("loaded");
                spawn_ghost_car_with_design(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &CarParams::default(),
                    &CarDesign::default(),
                    &loaded,
                );
            },
        );
        sched.run(&mut world);

        let mut tilt_children = world.query_filtered::<&Children, With<GhostCarTilt>>();
        let children = tilt_children
            .single(&world)
            .expect("single GhostCarTilt entity");
        assert!(
            children.len() >= 2,
            "expected at least body + wing on GhostCarTilt, got {}",
            children.len()
        );
    }

    #[test]
    fn spawn_ghost_car_logs_and_skips_when_glb_missing_required_meshes() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        let mut images = Assets::<Image>::default();
        let albedo = images.add(Image::default());
        let mr = images.add(Image::default());
        world.insert_resource(images);
        let mut glbs = Assets::<CarGlbAsset>::default();
        let empty_glb = glbs.add(CarGlbAsset {
            meshes: std::collections::HashMap::new(),
            anchors: std::collections::HashMap::new(),
        });
        world.insert_resource(glbs);

        let mut sched = Schedule::default();
        sched.add_systems(
            move |mut commands: Commands,
                  mut meshes: ResMut<Assets<Mesh>>,
                  mut materials: ResMut<Assets<StandardMaterial>>,
                  mut images: ResMut<Assets<Image>>,
                  glbs: Res<Assets<CarGlbAsset>>| {
                let loaded = LoadedCarAssets {
                    glb: glbs.get(&empty_glb).expect("empty glb"),
                    albedo: albedo.clone(),
                    mr: mr.clone(),
                };
                spawn_ghost_car(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &CarParams::default(),
                    &loaded,
                );
            },
        );
        sched.run(&mut world);
        assert_eq!(
            world
                .query_filtered::<Entity, With<GhostCarRoot>>()
                .iter(&world)
                .count(),
            0
        );
    }
}
