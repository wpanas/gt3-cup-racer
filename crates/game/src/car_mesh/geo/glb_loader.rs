//! Minimal GLB 2.0 binary glTF mesh loader for car geometry assets.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use serde::Deserialize;

const GLB_MAGIC: u32 = 0x4654_6C67; // "glTF"
const GLB_VERSION: u32 = 2;
const CHUNK_JSON: u32 = 0x4E4F_534A; // "JSON"
const CHUNK_BIN: u32 = 0x004E_4942; // "BIN\0"

const COMP_U16: u32 = 5123;
const COMP_U32: u32 = 5125;
const COMP_F32: u32 = 5126;

#[derive(Default, Deserialize)]
#[serde(default)]
struct GltfRoot {
    meshes: Vec<GltfMesh>,
    nodes: Vec<GltfNode>,
    accessors: Vec<GltfAccessor>,
    #[serde(rename = "bufferViews")]
    buffer_views: Vec<GltfBufferView>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct GltfNode {
    name: Option<String>,
    mesh: Option<usize>,
    translation: Option<[f32; 3]>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct GltfMesh {
    name: Option<String>,
    primitives: Vec<GltfPrimitive>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct GltfPrimitive {
    attributes: HashMap<String, usize>,
    indices: Option<usize>,
    mode: Option<u32>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct GltfAccessor {
    #[serde(rename = "bufferView")]
    buffer_view: Option<usize>,
    #[serde(rename = "byteOffset")]
    byte_offset: usize,
    #[serde(rename = "componentType")]
    component_type: u32,
    count: usize,
    #[serde(rename = "type")]
    accessor_type: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct GltfBufferView {
    #[serde(rename = "byteOffset")]
    offset: usize,
    #[serde(rename = "byteLength")]
    length: usize,
    #[serde(rename = "byteStride")]
    stride: Option<usize>,
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| format!("unexpected EOF reading u32 at {offset}"))?;
    let arr: [u8; 4] = slice
        .try_into()
        .map_err(|_| format!("invalid u32 slice at {offset}"))?;
    Ok(u32::from_le_bytes(arr))
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Result<u16, String> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| format!("unexpected EOF reading u16 at {offset}"))?;
    let arr: [u8; 2] = slice
        .try_into()
        .map_err(|_| format!("invalid u16 slice at {offset}"))?;
    Ok(u16::from_le_bytes(arr))
}

fn read_f32_le(bytes: &[u8], offset: usize) -> Result<f32, String> {
    Ok(f32::from_bits(read_u32_le(bytes, offset)?))
}

fn parse_glb_chunks(bytes: &[u8]) -> Result<(&[u8], &[u8]), String> {
    if bytes.len() < 12 {
        return Err(format!("GLB header truncated ({} bytes)", bytes.len()));
    }
    let magic = read_u32_le(bytes, 0)?;
    if magic != GLB_MAGIC {
        return Err(format!("invalid GLB magic: 0x{magic:08X}"));
    }
    let version = read_u32_le(bytes, 4)?;
    if version != GLB_VERSION {
        return Err(format!("unsupported GLB version: {version}"));
    }
    let total_len = read_u32_le(bytes, 8)? as usize;
    if total_len > bytes.len() || total_len < 12 {
        return Err(format!(
            "invalid GLB length {total_len} for {} input bytes",
            bytes.len()
        ));
    }

    let mut offset = 12usize;
    let mut json_chunk: Option<&[u8]> = None;
    let mut bin_chunk: Option<&[u8]> = None;

    while offset < total_len {
        if offset + 8 > total_len {
            return Err(format!("truncated GLB chunk header at {offset}"));
        }
        let chunk_len = read_u32_le(bytes, offset)? as usize;
        let chunk_type = read_u32_le(bytes, offset + 4)?;
        let data_start = offset + 8;
        let data_end = data_start
            .checked_add(chunk_len)
            .ok_or_else(|| "GLB chunk length overflow".to_string())?;
        if data_end > total_len {
            return Err(format!(
                "GLB chunk extends past end of file ({data_end} > {total_len})"
            ));
        }
        let data = &bytes[data_start..data_end];
        if chunk_type == CHUNK_JSON && json_chunk.is_none() {
            json_chunk = Some(data);
        } else if chunk_type == CHUNK_BIN && bin_chunk.is_none() {
            bin_chunk = Some(data);
        }
        offset = data_end;
    }

    let json = json_chunk.ok_or_else(|| "missing GLB JSON chunk".to_string())?;
    let bin = bin_chunk.ok_or_else(|| "missing GLB BIN chunk".to_string())?;
    Ok((json, bin))
}

fn accessor_slice<'a>(
    root: &GltfRoot,
    bin: &'a [u8],
    acc_idx: usize,
    expected_comp: u32,
    expected_type: &str,
    elem_size: usize,
) -> Result<(&'a [u8], usize, usize), String> {
    let acc = root
        .accessors
        .get(acc_idx)
        .ok_or_else(|| format!("accessor {acc_idx} out of bounds"))?;
    if acc.component_type != expected_comp {
        return Err(format!(
            "accessor {acc_idx} componentType {} != expected {expected_comp}",
            acc.component_type
        ));
    }
    if acc.accessor_type != expected_type {
        return Err(format!(
            "accessor {acc_idx} type '{}' != expected '{expected_type}'",
            acc.accessor_type
        ));
    }
    let bv_idx = acc
        .buffer_view
        .ok_or_else(|| format!("accessor {acc_idx} missing bufferView"))?;
    let bv = root
        .buffer_views
        .get(bv_idx)
        .ok_or_else(|| format!("bufferView {bv_idx} out of bounds"))?;
    let bv_end = bv
        .offset
        .checked_add(bv.length)
        .ok_or_else(|| format!("bufferView {bv_idx} offset overflow"))?;
    if bv_end > bin.len() {
        return Err(format!(
            "bufferView {bv_idx} out of bounds ({bv_end} > {})",
            bin.len()
        ));
    }
    let stride = bv.stride.unwrap_or(elem_size);
    if stride < elem_size {
        return Err(format!(
            "bufferView {bv_idx} byteStride {stride} < element size {elem_size}"
        ));
    }
    if acc.count > 0 {
        let required = acc
            .byte_offset
            .checked_add((acc.count - 1) * stride + elem_size)
            .ok_or_else(|| format!("accessor {acc_idx} size overflow"))?;
        if required > bv.length {
            return Err(format!(
                "accessor {acc_idx} exceeds bufferView {bv_idx} ({required} > {})",
                bv.length
            ));
        }
    }
    let slice = &bin[bv.offset + acc.byte_offset..bv_end];
    Ok((slice, acc.count, stride))
}

fn read_vec3_attr(root: &GltfRoot, bin: &[u8], acc_idx: usize) -> Result<Vec<[f32; 3]>, String> {
    let (data, count, stride) = accessor_slice(root, bin, acc_idx, COMP_F32, "VEC3", 12)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = i * stride;
        out.push([
            read_f32_le(data, base)?,
            read_f32_le(data, base + 4)?,
            read_f32_le(data, base + 8)?,
        ]);
    }
    Ok(out)
}

fn read_vec2_attr(root: &GltfRoot, bin: &[u8], acc_idx: usize) -> Result<Vec<[f32; 2]>, String> {
    let (data, count, stride) = accessor_slice(root, bin, acc_idx, COMP_F32, "VEC2", 8)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = i * stride;
        out.push([read_f32_le(data, base)?, read_f32_le(data, base + 4)?]);
    }
    Ok(out)
}

fn read_indices_attr(root: &GltfRoot, bin: &[u8], acc_idx: usize) -> Result<Vec<u32>, String> {
    let acc = root
        .accessors
        .get(acc_idx)
        .ok_or_else(|| format!("indices accessor {acc_idx} out of bounds"))?;
    match acc.component_type {
        COMP_U16 => {
            let (data, count, stride) = accessor_slice(root, bin, acc_idx, COMP_U16, "SCALAR", 2)?;
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                out.push(u32::from(read_u16_le(data, i * stride)?));
            }
            Ok(out)
        }
        COMP_U32 => {
            let (data, count, stride) = accessor_slice(root, bin, acc_idx, COMP_U32, "SCALAR", 4)?;
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                out.push(read_u32_le(data, i * stride)?);
            }
            Ok(out)
        }
        other => Err(format!("unsupported indices componentType {other}")),
    }
}

fn build_mesh_from_gltf(root: &GltfRoot, bin: &[u8], gltf_mesh: &GltfMesh) -> Result<Mesh, String> {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for prim in &gltf_mesh.primitives {
        if let Some(mode) = prim.mode
            && mode != 4
        {
            return Err(format!(
                "unsupported primitive mode {mode} (expected TRIANGLES=4)"
            ));
        }
        let pos_acc = *prim
            .attributes
            .get("POSITION")
            .ok_or_else(|| "primitive missing POSITION attribute".to_string())?;
        let prim_pos = read_vec3_attr(root, bin, pos_acc)?;
        let vert_count = prim_pos.len();

        let prim_norm = match prim.attributes.get("NORMAL") {
            Some(&acc_idx) => {
                let raw = read_vec3_attr(root, bin, acc_idx)?;
                if raw.len() != vert_count {
                    return Err("NORMAL count mismatch with POSITION".to_string());
                }
                raw.into_iter()
                    .map(|n| {
                        Vec3::from_array(n)
                            .try_normalize()
                            .unwrap_or(Vec3::Y)
                            .to_array()
                    })
                    .collect()
            }
            None => vec![[0.0, 1.0, 0.0]; vert_count],
        };

        let prim_uv = match prim.attributes.get("TEXCOORD_0") {
            Some(&acc_idx) => {
                let raw = read_vec2_attr(root, bin, acc_idx)?;
                if raw.len() != vert_count {
                    return Err("TEXCOORD_0 count mismatch with POSITION".to_string());
                }
                raw
            }
            None => vec![[0.0, 0.0]; vert_count],
        };

        let base = u32::try_from(positions.len())
            .map_err(|_| "merged mesh vertex count overflow".to_string())?;
        let prim_indices = match prim.indices {
            Some(acc_idx) => read_indices_attr(root, bin, acc_idx)?,
            None => (0..vert_count as u32).collect(),
        };
        for &idx in &prim_indices {
            if idx as usize >= vert_count {
                return Err(format!(
                    "primitive index {idx} >= vertex count {vert_count}"
                ));
            }
            indices.push(base + idx);
        }

        positions.extend(prim_pos);
        normals.extend(prim_norm);
        uvs.extend(prim_uv);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices));
    let _ = mesh.generate_tangents();
    Ok(mesh)
}

/// Parses a GLB 2.0 byte buffer and returns a map of named Bevy `Mesh` assets.
///
/// # Errors
/// Returns an error if the GLB header, chunks, JSON schema, or buffer accessors are invalid.
pub fn load_glb_meshes(bytes: &[u8]) -> Result<HashMap<String, Mesh>, String> {
    let (json_bytes, bin_bytes) = parse_glb_chunks(bytes)?;
    let root: GltfRoot =
        serde_json::from_slice(json_bytes).map_err(|e| format!("invalid glTF JSON: {e}"))?;

    let mut out = HashMap::with_capacity(root.meshes.len());
    for (idx, gltf_mesh) in root.meshes.iter().enumerate() {
        let Some(name) = gltf_mesh.name.as_deref() else {
            continue;
        };
        let mesh = build_mesh_from_gltf(&root, bin_bytes, gltf_mesh)
            .map_err(|e| format!("mesh '{name}' (#{idx}): {e}"))?;
        out.insert(name.to_string(), mesh);
    }
    Ok(out)
}

/// Parses a GLB 2.0 byte buffer and returns named Empty/anchor node translations.
///
/// # Errors
/// Returns an error if the GLB header, chunks, or JSON schema are invalid.
pub fn load_glb_anchors(bytes: &[u8]) -> Result<HashMap<String, Vec3>, String> {
    let (json_bytes, _) = parse_glb_chunks(bytes)?;
    let root: GltfRoot =
        serde_json::from_slice(json_bytes).map_err(|e| format!("invalid glTF JSON: {e}"))?;
    Ok(root
        .nodes
        .into_iter()
        .filter(|n| n.mesh.is_none())
        .filter_map(|n| Some((n.name?, Vec3::from_array(n.translation.unwrap_or([0.0; 3])))))
        .collect())
}

/// Merges multiple borrowed Bevy `Mesh` references into a single `TriangleList` `Mesh`.
#[must_use]
pub fn merge_bevy_meshes(meshes: &[&Mesh]) -> Mesh {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for mesh in meshes {
        let Some(VertexAttributeValues::Float32x3(pos_attr)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let norm_attr = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(n)) => Some(n.as_slice()),
            _ => None,
        };
        let uv_attr = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(u)) => Some(u.as_slice()),
            _ => None,
        };

        let base = positions.len() as u32;
        for (idx, &pos) in pos_attr.iter().enumerate() {
            positions.push(pos);
            normals.push(
                norm_attr
                    .and_then(|arr| arr.get(idx))
                    .copied()
                    .unwrap_or([0.0, 1.0, 0.0]),
            );
            uvs.push(
                uv_attr
                    .and_then(|arr| arr.get(idx))
                    .copied()
                    .unwrap_or([0.0, 0.0]),
            );
        }

        match mesh.indices() {
            Some(Indices::U16(idxs)) => {
                indices.extend(idxs.iter().map(|&i| base + u32::from(i)));
            }
            Some(Indices::U32(idxs)) => {
                indices.extend(idxs.iter().map(|&i| base + i));
            }
            None => {
                indices.extend((0..pos_attr.len() as u32).map(|i| base + i));
            }
        }
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::tests::assert_valid_mesh;
    use super::*;

    pub(crate) fn pack_glb(json_str: &str, bin_raw: &[u8]) -> Vec<u8> {
        let mut json_bytes = json_str.as_bytes().to_vec();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        let mut bin_bytes = bin_raw.to_vec();
        while !bin_bytes.len().is_multiple_of(4) {
            bin_bytes.push(0);
        }
        let total_len = 12 + 8 + json_bytes.len() + 8 + bin_bytes.len();
        let mut out = Vec::with_capacity(total_len);
        out.extend_from_slice(&GLB_MAGIC.to_le_bytes());
        out.extend_from_slice(&GLB_VERSION.to_le_bytes());
        out.extend_from_slice(&(total_len as u32).to_le_bytes());
        out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&CHUNK_JSON.to_le_bytes());
        out.extend_from_slice(&json_bytes);
        out.extend_from_slice(&(bin_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&CHUNK_BIN.to_le_bytes());
        out.extend_from_slice(&bin_bytes);
        out
    }

    fn append_f32s(buf: &mut Vec<u8>, vals: &[f32]) -> (usize, usize) {
        let offset = buf.len();
        for &v in vals {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        (offset, buf.len() - offset)
    }

    #[test]
    fn loads_u16_u32_missing_uv_and_multi_primitive_meshes() {
        let mut bin = Vec::new();
        let (p_off, p_len) = append_f32s(&mut bin, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        let (n_off, n_len) = append_f32s(&mut bin, &[0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0]);
        let (uv_off, uv_len) = append_f32s(&mut bin, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);

        let i16_off = bin.len();
        for idx in [0u16, 1, 2] {
            bin.extend_from_slice(&idx.to_le_bytes());
        }
        let i16_len = bin.len() - i16_off;
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let i32_off = bin.len();
        for idx in [0u32, 1, 2] {
            bin.extend_from_slice(&idx.to_le_bytes());
        }
        let i32_len = bin.len() - i32_off;

        let json = format!(
            r#"{{"bufferViews":[{{"byteOffset":{p_off},"byteLength":{p_len}}},{{"byteOffset":{n_off},"byteLength":{n_len}}},{{"byteOffset":{uv_off},"byteLength":{uv_len}}},{{"byteOffset":{i16_off},"byteLength":{i16_len}}},{{"byteOffset":{i32_off},"byteLength":{i32_len}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},{{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}},{{"bufferView":2,"componentType":5126,"count":3,"type":"VEC2"}},{{"bufferView":3,"componentType":5123,"count":3,"type":"SCALAR"}},{{"bufferView":4,"componentType":5125,"count":3,"type":"SCALAR"}}],"meshes":[{{"name":"tri_u16","primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2}},"indices":3}}]}},{{"name":"tri_u32_no_uv","primitives":[{{"attributes":{{"POSITION":0}},"indices":4}}]}},{{"name":"multi_prim","primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}},"indices":3}},{{"attributes":{{"POSITION":0}},"indices":4}}]}}]}}"#
        );

        let glb = pack_glb(&json, &bin);
        let meshes = load_glb_meshes(&glb).expect("valid GLB");
        assert_eq!(meshes.len(), 3);
        assert_valid_mesh(&meshes["tri_u16"], "tri_u16");
        assert_valid_mesh(&meshes["tri_u32_no_uv"], "tri_u32_no_uv");
        assert_valid_mesh(&meshes["multi_prim"], "multi_prim");

        let merged = merge_bevy_meshes(&[&meshes["tri_u16"], &meshes["tri_u32_no_uv"]]);
        assert_valid_mesh(&merged, "merged");
        assert_eq!(merged.count_vertices(), 6);
    }

    #[test]
    fn rejects_invalid_glb_inputs() {
        assert!(load_glb_meshes(&[0u8; 8]).is_err());

        let mut bad_magic = pack_glb("{}", &[]);
        bad_magic[0] = b'X';
        assert!(load_glb_meshes(&bad_magic).is_err());

        let mut bad_ver = pack_glb("{}", &[]);
        bad_ver[4..8].copy_from_slice(&1u32.to_le_bytes());
        assert!(load_glb_meshes(&bad_ver).is_err());

        let no_bin_json = br#"{"meshes":[]}"#;
        let mut no_bin = Vec::new();
        let total = 12 + 8 + no_bin_json.len();
        no_bin.extend_from_slice(&GLB_MAGIC.to_le_bytes());
        no_bin.extend_from_slice(&GLB_VERSION.to_le_bytes());
        no_bin.extend_from_slice(&(total as u32).to_le_bytes());
        no_bin.extend_from_slice(&(no_bin_json.len() as u32).to_le_bytes());
        no_bin.extend_from_slice(&CHUNK_JSON.to_le_bytes());
        no_bin.extend_from_slice(no_bin_json);
        assert!(load_glb_meshes(&no_bin).is_err());

        let oob_glb = pack_glb(
            r#"{"bufferViews":[{"byteOffset":0,"byteLength":64}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}],"meshes":[{"name":"oob","primitives":[{"attributes":{"POSITION":0}}]}]}"#,
            &[0u8; 4],
        );
        assert!(load_glb_meshes(&oob_glb).is_err());

        let bad_mode = pack_glb(
            r#"{"bufferViews":[{"byteOffset":0,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}],"meshes":[{"name":"lines","primitives":[{"mode":1,"attributes":{"POSITION":0}}]}]}"#,
            &[0u8; 36],
        );
        assert!(load_glb_meshes(&bad_mode).is_err());

        let no_pos = pack_glb(
            r#"{"meshes":[{"name":"empty","primitives":[{"attributes":{}}]}]}"#,
            &[],
        );
        assert!(load_glb_meshes(&no_pos).is_err());

        let anchor_glb = pack_glb(
            r#"{"nodes":[{"name":"light_front_L","translation":[1.76,0.69,-0.68]},{"name":"mesh_node","mesh":0,"translation":[1.0,2.0,3.0]}]}"#,
            &[],
        );
        let anchors = load_glb_anchors(&anchor_glb).expect("anchors");
        assert_eq!(anchors.len(), 1);
        assert_eq!(anchors["light_front_L"], Vec3::new(1.76, 0.69, -0.68));

        let norm_mismatch = pack_glb(
            r#"{"bufferViews":[{"byteOffset":0,"byteLength":36},{"byteOffset":0,"byteLength":24}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"},{"bufferView":1,"componentType":5126,"count":2,"type":"VEC3"}],"meshes":[{"name":"mm","primitives":[{"attributes":{"POSITION":0,"NORMAL":1}}]}]}"#,
            &[0u8; 36],
        );
        assert!(load_glb_meshes(&norm_mismatch).is_err());
    }
}
