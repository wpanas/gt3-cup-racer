//! Holographic ghost-car entity spawning from `CarDesign` and `CarParams`.

use bevy::{
    camera::visibility::NoFrustumCulling,
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
};
use sim::CarParams;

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
        build_ghost_meshes_with_design(front_x, rear_x, design);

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
                        Mesh3d(meshes.add(body_mesh)),
                        MeshMaterial3d(ghost_mat.clone()),
                        Transform::default(),
                        NotShadowCaster,
                        NotShadowReceiver,
                    ));
                    if let Some(glass_mesh) = glass_mesh {
                        body.spawn((
                            Mesh3d(meshes.add(glass_mesh)),
                            MeshMaterial3d(ghost_mat),
                            Transform::default(),
                            NotShadowCaster,
                            NotShadowReceiver,
                        ));
                    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghost_car_spawns_with_body_glass_and_wing() {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<StandardMaterial>::default());
        world.insert_resource(Assets::<Image>::default());

        let mut sched = Schedule::default();
        sched.add_systems(
            |mut commands: Commands,
             mut meshes: ResMut<Assets<Mesh>>,
             mut materials: ResMut<Assets<StandardMaterial>>,
             mut images: ResMut<Assets<Image>>| {
                spawn_ghost_car_with_design(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    &CarParams::default(),
                    &CarDesign::default(),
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
}
