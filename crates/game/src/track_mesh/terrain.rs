//! Continuous infield/outfield terrain and grass-shoulder mesh generators.

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sim::Track;

use super::ribbon::RibbonBuffers;
use crate::textures::{GrassTextureKind, TrackPbrTextures};

/// Selects the procedural grass texture variant for the given circuit.
pub(super) fn grass_texture_kind_for_track(track: &Track) -> GrassTextureKind {
    if track.id == sim::TrackId::StuttgartCupRing.id() {
        GrassTextureKind::ForestFloor
    } else {
        GrassTextureKind::MowedStadium
    }
}

#[inline]
pub(super) fn terrain_vertex_color(h: f32, normal: Vec3, min_e: f32, elev_span: f32) -> [f32; 4] {
    if elev_span < 0.5 {
        return [0.92, 0.96, 0.94, 1.0];
    }
    let h_norm = ((h - min_e) / elev_span).clamp(0.0, 1.0);
    let base_r = 0.54 + (1.26 - 0.54) * h_norm;
    let base_g = 0.64 + (1.32 - 0.64) * h_norm;
    let base_b = 0.72 + (1.08 - 0.72) * h_norm;

    // Soft organic terraced elevation bands + directional slope hillshading aligned with moonlight.
    let terrace = 1.0 + 0.09 * (h * std::f32::consts::TAU / 3.0).cos();
    let slope_lit = normal.x * 0.757 + normal.z * 0.653;
    let hillshade = (1.0 + slope_lit * 2.4).clamp(0.70, 1.32);
    let factor = terrace * hillshade;

    [
        (base_r * factor).clamp(0.32, 1.45),
        (base_g * factor).clamp(0.32, 1.45),
        (base_b * factor).clamp(0.32, 1.45),
        1.0,
    ]
}

/// Builds a sculpted terrain mesh covering the circuit and surrounding stadium hills,
/// with finite-difference normals, subtle elevation/slope vertex shading, and a deep
/// recess underneath the track corridor so coarse terrain triangles never poke through.
pub(super) fn build_terrain_mesh(track: &Track) -> Mesh {
    let grid_n = 160usize;
    let verts_per_row = grid_n + 1;
    let mut positions = Vec::with_capacity(verts_per_row * verts_per_row);
    let mut normals = Vec::with_capacity(verts_per_row * verts_per_row);
    let mut uvs = Vec::with_capacity(verts_per_row * verts_per_row);
    let mut colors = Vec::with_capacity(verts_per_row * verts_per_row);
    let mut indices = Vec::with_capacity(grid_n * grid_n * 6);

    let (min_e, max_e) = track.elevation_bounds();
    let elev_span = (max_e - min_e).max(1.0);
    let inv_tile = 1.0 / 26.0;
    let eps = 2.5f32;

    let axis_coord = |idx: usize| -> f32 {
        let u = (idx as f32 / grid_n as f32) * 2.0 - 1.0;
        let u2 = u * u;
        360.0 * u + 780.0 * u * u2 * u2
    };

    for gz in 0..=grid_n {
        let z = axis_coord(gz);
        for gx in 0..=grid_n {
            let x = axis_coord(gx);
            let p = Vec2::new(x, z);
            let h_raw = track.terrain_height_at(p);
            let hx0 = track.terrain_height_at(Vec2::new(x - eps, z));
            let hx1 = track.terrain_height_at(Vec2::new(x + eps, z));
            let hz0 = track.terrain_height_at(Vec2::new(x, z - eps));
            let hz1 = track.terrain_height_at(Vec2::new(x, z + eps));
            let n = Vec3::new(hx0 - hx1, 2.0 * eps, hz0 - hz1).normalize_or_zero();

            // Deeply recess vertices inside the track + barrier corridor so coarse terrain
            // triangles never poke through curved/banked gravel or wet asphalt.
            let proj = track.project_point(p);
            let margin = proj.lateral.abs() - proj.barrier_offset;
            let t = ((margin - 1.2) / (4.5 - 1.2)).clamp(0.0, 1.0);
            let smooth = t * t * (3.0 - 2.0 * t);
            let recess = -0.85 + (-0.055 - (-0.85)) * smooth;
            let h = h_raw + recess;

            positions.push([x, h, z]);
            normals.push([n.x, n.y, n.z]);
            uvs.push([x * inv_tile, z * inv_tile]);
            colors.push(terrain_vertex_color(h_raw, n, min_e, elev_span));
        }
    }

    for gz in 0..grid_n {
        for gx in 0..grid_n {
            let i00 = (gz * verts_per_row + gx) as u32;
            let i10 = i00 + 1;
            let i01 = i00 + verts_per_row as u32;
            let i11 = i01 + 1;
            indices.extend([i00, i01, i10, i10, i01, i11]);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices));
    let _ = mesh.generate_tangents();
    mesh
}

/// Builds a track-aligned grass shoulder ribbon along one side (`side = +1.0` left, `-1.0` right),
/// split at the banking crease (`half_width + curb_width`) so it conforms exactly to the track
/// corridor and meets the sculpted terrain seamlessly outside the barriers.
pub(super) fn build_grass_shoulder_mesh(track: &Track, side: f32) -> Mesh {
    let samples = &track.samples;
    let n = samples.len();
    let curb_w = track.curb_width;
    let (min_e, max_e) = track.elevation_bounds();
    let elev_span = (max_e - min_e).max(1.0);
    let inv_tile = 1.0 / 26.0;
    let y_offset = -0.045;

    let mut buf = RibbonBuffers::with_capacity(n * 8, n * 12);
    buf.colors.reserve(n * 8);

    for i in 0..n {
        let a = &samples[i];
        let b = &samples[(i + 1) % n];

        let (a_in, a_cr, a_out) = (
            side * (a.half_width - 0.15),
            side * (a.half_width + curb_w),
            side * (a.barrier_offset_for_side(side) + 3.8),
        );
        let (b_in, b_cr, b_out) = (
            side * (b.half_width - 0.15),
            side * (b.half_width + curb_w),
            side * (b.barrier_offset_for_side(side) + 3.8),
        );

        let strips = if side > 0.0 {
            [((a_in, a_cr), (b_in, b_cr)), ((a_cr, a_out), (b_cr, b_out))]
        } else {
            [((a_cr, a_in), (b_cr, b_in)), ((a_out, a_cr), (b_out, b_cr))]
        };

        for (lat_a, lat_b) in strips {
            let hn = buf.push_segment(a, b, lat_a, lat_b, curb_w, y_offset, inv_tile);
            for (h, n) in hn {
                buf.colors
                    .push(terrain_vertex_color(h, n, min_e, elev_span));
            }
        }
    }

    buf.into_mesh(true)
}

/// Spawns sculpted stadium grass terrain and track-aligned grass shoulders.
pub(super) fn spawn_terrain(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    pbr: &TrackPbrTextures,
    track: &Track,
) {
    let (base_color, perceptual_roughness, reflectance) = match grass_texture_kind_for_track(track)
    {
        GrassTextureKind::ForestFloor => (Color::srgb(0.62, 0.72, 0.68), 0.92, 0.08),
        GrassTextureKind::MowedStadium => (Color::srgb(0.68, 0.78, 0.70), 0.90, 0.10),
    };
    let grass_mat = materials.add(StandardMaterial {
        base_color,
        base_color_texture: Some(pbr.grass_albedo.clone()),
        normal_map_texture: Some(pbr.grass_normal.clone()),
        perceptual_roughness,
        reflectance,
        ..default()
    });
    commands.spawn((
        crate::TrackSceneEntity,
        Mesh3d(meshes.add(build_terrain_mesh(track))),
        MeshMaterial3d(grass_mat.clone()),
        NotShadowCaster,
    ));
    for side in [-1.0f32, 1.0f32] {
        commands.spawn((
            crate::TrackSceneEntity,
            Mesh3d(meshes.add(build_grass_shoulder_mesh(track, side))),
            MeshMaterial3d(grass_mat.clone()),
            NotShadowCaster,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_mesh::ribbon::tests::assert_valid_triangle_mesh;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn terrain_vertex_color_clamps_and_preserves_opaque_alpha() {
        let up = Vec3::Y;
        let low = terrain_vertex_color(-100.0, up, 0.0, 10.0);
        let high = terrain_vertex_color(100.0, up, 0.0, 10.0);
        assert_eq!(low[3], 1.0);
        assert_eq!(high[3], 1.0);
        assert!(high[0] > low[0] + 0.4 && high[1] > low[1] + 0.4);

        let lit_slope =
            terrain_vertex_color(5.0, Vec3::new(0.15, 0.98, 0.12).normalize(), 0.0, 10.0);
        let dark_slope =
            terrain_vertex_color(5.0, Vec3::new(-0.15, 0.98, -0.12).normalize(), 0.0, 10.0);
        assert!(lit_slope[0] > dark_slope[0] && lit_slope[1] > dark_slope[1]);

        let flat = terrain_vertex_color(0.0, up, 0.0, 0.0);
        assert_eq!(flat, [0.92, 0.96, 0.94, 1.0]);
    }

    #[test]
    fn terrain_mesh_dimensions_and_track_corridor_recess() {
        let track = Track::stuttgart_cup_ring();
        let mesh = build_terrain_mesh(&track);
        assert_valid_triangle_mesh(&mesh);
        assert_eq!(mesh.count_vertices(), 161 * 161);
        assert!(mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_some());

        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing positions");
        };
        let mut found_recessed = false;
        let mut found_outer = false;
        for p in pos {
            let wp = Vec2::new(p[0], p[2]);
            let proj = track.project_point(wp);
            let h_raw = track.terrain_height_at(wp);
            let diff = p[1] - h_raw;
            if proj.lateral.abs() < proj.barrier_offset {
                assert!((diff - (-0.85)).abs() < 1e-2, "corridor diff={diff}");
                found_recessed = true;
            } else if proj.lateral.abs() > proj.barrier_offset + 6.0 {
                assert!((diff - (-0.055)).abs() < 1e-2, "outer diff={diff}");
                found_outer = true;
            }
        }
        assert!(found_recessed && found_outer);
    }

    #[test]
    fn grass_texture_kind_uses_forest_floor_for_stuttgart_and_mowed_for_zandvoort() {
        assert_eq!(
            grass_texture_kind_for_track(&Track::stuttgart_cup_ring()),
            GrassTextureKind::ForestFloor
        );
        assert_eq!(
            grass_texture_kind_for_track(&Track::zandvoort()),
            GrassTextureKind::MowedStadium
        );
    }

    #[test]
    fn grass_shoulder_mesh_builds_both_sides_with_vertex_colors() {
        let track = Track::stuttgart_cup_ring();
        for side in [-1.0f32, 1.0f32] {
            let mesh = build_grass_shoulder_mesh(&track, side);
            assert_valid_triangle_mesh(&mesh);
            assert_eq!(mesh.count_vertices(), track.samples.len() * 8);
            assert!(mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_some());
        }
    }
}
