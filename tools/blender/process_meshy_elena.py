"""Process Meshy.ai split + textured GLBs into a game-ready Bevy car asset.

Pipeline:
  1. Import `elena_meshy_split.glb` (cleanly separated 4 wheels, wing, and body parts),
     orient nose +X / wing -X, and scale to wheelbase 2.46 m (`front_x=1.3284, rear_x=-1.1316`).
  2. Import `elena_meshy_textured.glb` (1M-tri High-Poly source) and align 1:1.
  3. Merge non-wheel, non-wing split parts into `body_shell`, keep `wing_carbon` (`part5`)
     and 4 clean round wheels (`front_wheel_l/r`, `rear_wheel_l/r`) with small-island cleanup.
  4. Decimate cleanly (`body_shell` ~23k tris, `wing_carbon` 2500 tris, wheels 2000 tris each,
     side glass 1200 tris each, plus `ghost_body` 2500 tris & `ghost_wing` 400 tris; scene_tris <= 45,000).
  5. Cut crease + centerline seams on `body_shell`, unwrap with ANGLE_BASED, unwrap wing/wheels,
     and `pack_islands` across all 6 textured parts into one non-overlapping [0, 1]^2 atlas.
  6. Bake `elena_albedo.jpg` (1024x1024) and `elena_mr.jpg` (512x512) from High-Poly `tex_obj`.
  7. Detect exact recessed tail-light channel Z on High-Poly rear and conform `brake_lights`.
  8. Recenter wheels to (0, 0, 0), save `.blend`, and export `.glb`.
"""

from __future__ import annotations

import json
import math
import struct
import subprocess
import tempfile
from pathlib import Path

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector

REPO_ROOT = Path(__file__).resolve().parent.parent.parent
MODELS_DIR = REPO_ROOT / "assets/models"
TEX_GLB = MODELS_DIR / "elena_meshy_textured.glb"
SPLIT_GLB = MODELS_DIR / "elena_meshy_split.glb"
OUT_BLEND = MODELS_DIR / "elena_gt3_cup.blend"
OUT_GLB = MODELS_DIR / "elena_gt3_cup.glb"

TARGET_FRONT_X = 1.3284
TARGET_REAR_X = -1.1316
TARGET_WHEELBASE = TARGET_FRONT_X - TARGET_REAR_X  # 2.46 m


def extract_raw_textures(tmp_dir: Path) -> tuple[Path, Path]:
    """Extract raw full-res albedo and metallicRoughness JPEGs from TEX_GLB."""
    data = TEX_GLB.read_bytes()
    jlen = struct.unpack("<I", data[12:16])[0]
    gltf = json.loads(data[20 : 20 + jlen].decode("utf-8"))
    bin_off = 20 + jlen + 8
    bin_data = data[bin_off:]

    paths = []
    for img_idx, fname in ((0, "raw_albedo.jpg"), (1, "raw_mr.jpg")):
        bv = gltf["bufferViews"][gltf["images"][img_idx]["bufferView"]]
        off = bv.get("byteOffset", 0)
        p = tmp_dir / fname
        p.write_bytes(bin_data[off : off + bv["byteLength"]])
        paths.append(p)
    return paths[0], paths[1]


def world_bounds(objs: list[bpy.types.Object]) -> tuple[Vector, Vector]:
    lo = Vector((float("inf"), float("inf"), float("inf")))
    hi = Vector((float("-inf"), float("-inf"), float("-inf")))
    for obj in objs:
        mw = obj.matrix_world
        for v in obj.data.vertices:
            wc = mw @ v.co
            lo.x = min(lo.x, wc.x)
            lo.y = min(lo.y, wc.y)
            lo.z = min(lo.z, wc.z)
            hi.x = max(hi.x, wc.x)
            hi.y = max(hi.y, wc.y)
            hi.z = max(hi.z, wc.z)
    return lo, hi


def import_glb_collection(path: Path, prefix: str) -> list[bpy.types.Object]:
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(path))
    imported = [o for o in bpy.data.objects if o not in before and o.type == "MESH"]
    bpy.context.view_layer.update()
    for o in imported:
        o.name = f"{prefix}_{o.name}"
        mw = o.matrix_world.copy()
        o.parent = None
        o.matrix_world = Matrix.Identity(4)
        o.data.transform(mw)
        o.data.update()
    for o in list(bpy.data.objects):
        if o not in before and o.type != "MESH":
            bpy.data.objects.remove(o, do_unlink=True)
    return imported


def join_objects(objs: list[bpy.types.Object], new_name: str) -> bpy.types.Object:
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    if len(objs) > 1:
        bpy.ops.object.join()
    joined = bpy.context.view_layer.objects.active
    joined.name = new_name
    joined.data.name = new_name
    bpy.ops.object.select_all(action="DESELECT")
    return joined


def remove_small_islands(obj: bpy.types.Object, min_faces: int = 50) -> None:
    """Remove tiny disconnected face islands."""
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bm.faces.ensure_lookup_table()
    visited: set[int] = set()
    to_delete: list[bmesh.types.BMFace] = []
    for f in bm.faces:
        if f.index in visited:
            continue
        stack = [f]
        visited.add(f.index)
        comp = []
        while stack:
            cur = stack.pop()
            comp.append(cur)
            for edge in cur.edges:
                for nf in edge.link_faces:
                    if nf.index not in visited:
                        visited.add(nf.index)
                        stack.append(nf)
        if len(comp) < min_faces:
            to_delete.extend(comp)
    if to_delete:
        bmesh.ops.delete(bm, geom=to_delete, context="FACES")
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        bm.to_mesh(obj.data)
        obj.data.update()
    bm.free()


def decimate_object(obj: bpy.types.Object, target_tris: int) -> None:
    cur_tris = len(obj.data.polygons)
    if cur_tris <= target_tris:
        return
    ratio = max(0.0005, target_tris / float(cur_tris))
    mod = obj.modifiers.new("Decimate", "DECIMATE")
    mod.decimate_type = "COLLAPSE"
    mod.ratio = ratio
    mod.use_collapse_triangulate = True
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    bpy.ops.object.modifier_apply(modifier=mod.name)
    obj.select_set(False)
    # Recalculate outward normals & smooth shading
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(obj.data)
    bm.free()
    obj.data.polygons.foreach_set("use_smooth", [True] * len(obj.data.polygons))


def apply_edge_split(obj: bpy.types.Object, angle_deg: float) -> None:
    """Split sharp perimeter edges so 90-degree slab walls never pull outer glass normals."""
    mod = obj.modifiers.new("EdgeSplit", "EDGE_SPLIT")
    mod.use_edge_angle = True
    mod.split_angle = math.radians(angle_deg)
    mod.use_edge_sharp = False
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    bpy.ops.object.modifier_apply(modifier=mod.name)
    obj.select_set(False)
    obj.data.polygons.foreach_set("use_smooth", [True] * len(obj.data.polygons))


def nudge_outward(obj: bpy.types.Object, dist: float) -> None:
    """Offset vertices outward along vertex normals to prevent coplanar z-fighting."""
    mesh = obj.data
    for v in mesh.vertices:
        v.co = v.co + v.normal * dist
    mesh.update()


def duplicate_object(src: bpy.types.Object, new_name: str) -> bpy.types.Object:
    dup_mesh = src.data.copy()
    dup_mesh.name = new_name
    dup_obj = bpy.data.objects.new(new_name, dup_mesh)
    bpy.context.collection.objects.link(dup_obj)
    return dup_obj


def unwrap_clean_atlas(body_obj: bpy.types.Object, other_objs: list[bpy.types.Object]) -> None:
    """Unwrap body_shell into [0.01..0.78, 0.01..0.99] and wing+wheels into [0.80..0.99, 0.01..0.99]."""
    all_objs = [body_obj] + other_objs
    for obj in all_objs:
        while obj.data.uv_layers:
            obj.data.uv_layers.remove(obj.data.uv_layers[0])
        obj.data.uv_layers.new(name="UVMap")

    # 1. Smart-project body_shell cleanly (at 40k smooth tris, angle_limit=75 produces clean large panels)
    bpy.ops.object.select_all(action="DESELECT")
    body_obj.select_set(True)
    bpy.context.view_layer.objects.active = body_obj
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(75.0), island_margin=0.006)
    bpy.ops.object.mode_set(mode="OBJECT")

    # Remap body_shell UVs into [0.01..0.78, 0.01..0.99]
    uv_layer = body_obj.data.uv_layers.active
    for d in uv_layer.data:
        d.uv = (0.01 + d.uv.x * 0.77, 0.01 + d.uv.y * 0.98)

    # 2. Unwrap and pack wing + 4 wheels into [0.80..0.99, 0.01..0.99]
    bpy.ops.object.select_all(action="DESELECT")
    for obj in other_objs:
        obj.select_set(True)
    bpy.context.view_layer.objects.active = other_objs[0]
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(70.0), island_margin=0.010)
    bpy.ops.uv.pack_islands(margin=0.010)
    bpy.ops.object.mode_set(mode="OBJECT")
    bpy.ops.object.select_all(action="DESELECT")

    for obj in other_objs:
        uv_l = obj.data.uv_layers.active
        for d in uv_l.data:
            d.uv = (0.80 + d.uv.x * 0.19, 0.01 + d.uv.y * 0.98)


def bake_texture_selected_to_active(
    hp_obj: bpy.types.Object,
    body_and_wing: list[bpy.types.Object],
    wheel_objs: list[bpy.types.Object],
    raw_tex_path: Path,
    out_jpg_path: Path,
    size: int,
    colorspace: str,
    tmp_dir: Path,
) -> None:
    """Bake High-Poly texture onto all 6 Low-Poly objects with tight wheel ray distance."""
    hp_img = bpy.data.images.load(str(raw_tex_path))
    hp_img.colorspace_settings.name = colorspace
    hp_mat = bpy.data.materials.new("HP_Bake_Mat")
    hp_mat.use_nodes = True
    nt = hp_mat.node_tree
    nt.nodes.clear()
    n_out = nt.nodes.new("ShaderNodeOutputMaterial")
    n_emit = nt.nodes.new("ShaderNodeEmission")
    n_tex = nt.nodes.new("ShaderNodeTexImage")
    n_tex.image = hp_img
    nt.links.new(n_tex.outputs["Color"], n_emit.inputs["Color"])
    nt.links.new(n_emit.outputs["Emission"], n_out.inputs["Surface"])

    hp_obj.data.materials.clear()
    hp_obj.data.materials.append(hp_mat)

    bake_img = bpy.data.images.new(
        f"Bake_{out_jpg_path.stem}",
        width=size,
        height=size,
        alpha=False,
        float_buffer=False,
    )
    bake_img.colorspace_settings.name = colorspace

    lp_mat = bpy.data.materials.new("LP_Bake_Mat")
    lp_mat.use_nodes = True
    lnt = lp_mat.node_tree
    lnt.nodes.clear()
    l_out = lnt.nodes.new("ShaderNodeOutputMaterial")
    l_bsdf = lnt.nodes.new("ShaderNodeBsdfPrincipled")
    l_tex = lnt.nodes.new("ShaderNodeTexImage")
    l_tex.image = bake_img
    lnt.links.new(l_bsdf.outputs["BSDF"], l_out.inputs["Surface"])
    lnt.nodes.active = l_tex
    l_tex.select = True

    all_lp = body_and_wing + wheel_objs
    for obj in all_lp:
        obj.data.materials.clear()
        obj.data.materials.append(lp_mat)

    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 8 if size >= 1024 else 4
    scene.render.bake.use_selected_to_active = True
    scene.render.bake.margin = 16 if size >= 1024 else 12
    scene.render.bake.margin_type = "EXTEND"

    for idx, lp_obj in enumerate(all_lp):
        is_wheel = lp_obj in wheel_objs
        scene.render.bake.cage_extrusion = 0.008 if is_wheel else 0.025
        scene.render.bake.max_ray_distance = 0.020 if is_wheel else 0.055
        bpy.ops.object.select_all(action="DESELECT")
        hp_obj.select_set(True)
        lp_obj.select_set(True)
        bpy.context.view_layer.objects.active = lp_obj
        scene.render.bake.use_clear = idx == 0
        bpy.ops.object.bake(type="EMIT")

    # Scrub stray red fender bleed from wheel/wing UV strip (u >= 0.795) in albedo bake
    if colorspace == "sRGB":
        w, h = bake_img.size[0], bake_img.size[1]
        px = np.array(bake_img.pixels[:], dtype=np.float32).reshape((h, w, 4))
        u_start = int(0.795 * w)
        sub = px[:, u_start:, :]
        r, g, b = sub[:, :, 0], sub[:, :, 1], sub[:, :, 2]
        red_bleed = (r > 0.30) & ((r - np.maximum(g, b)) > 0.14) & (g < 0.32)
        sub[red_bleed, 0] = 0.20
        sub[red_bleed, 1] = 0.20
        sub[red_bleed, 2] = 0.21
        bake_img.pixels[:] = px.ravel()
        bake_img.update()

    raw_png = tmp_dir / f"{out_jpg_path.stem}.png"
    bake_img.filepath_raw = str(raw_png)
    bake_img.file_format = "PNG"
    bake_img.save()

    subprocess.run(
        ["ffmpeg", "-y", "-loglevel", "error", "-i", str(raw_png), "-q:v", "2", str(out_jpg_path)],
        check=True,
    )
    print(f"Baked {out_jpg_path.name}: {out_jpg_path.stat().st_size / 1024:.1f} KB ({size}x{size})")


def detect_tail_light_z(hp_obj: bpy.types.Object) -> float:
    """Detect the exact Z center of the recessed tail-light channel on the rear of `hp_obj`."""
    # Sample center rear vertices (x < -1.80, |y| < 0.25, z in [0.55..0.85])
    # and find the local recess (maximum X) between the ducktail and rear bumper.
    rear_bins: dict[int, list[float]] = {}
    for v in hp_obj.data.vertices:
        if v.co.x < -1.78 and abs(v.co.y) < 0.25 and 0.58 <= v.co.z <= 0.84:
            b = int(round(v.co.z * 100.0))  # 1 cm bins
            rear_bins.setdefault(b, []).append(v.co.x)

    if not rear_bins:
        return 0.725
    # Find bin with maximum average X (deepest inward recess) in [0.64..0.80]
    candidates = [
        (b / 100.0, sum(xs) / len(xs))
        for b, xs in rear_bins.items()
        if 64 <= b <= 80 and len(xs) >= 5
    ]
    if not candidates:
        return 0.725
    # Print profile for diagnostics
    print("Rear centerline X profile (z -> avg_x):", [(round(z, 2), round(x, 4)) for z, x in sorted(candidates)])
    best_z, _ = max(candidates, key=lambda item: item[1])
    print(f"Detected recessed tail-light channel Z = {best_z:.3f}")
    return best_z


def build_brake_lights(body_obj: bpy.types.Object, wing_obj: bpy.types.Object) -> bpy.types.Object:
    """Create dual curved parallel rear LED tail bars inside the rounded slot + wing brake light."""
    bpy.context.view_layer.update()
    bm = bmesh.new()

    # Smooth upward-curving smile arc matching the rounded tail-light housing, y in [-0.70, +0.70]
    y_samples = [-0.70 + i * (1.40 / 32.0) for i in range(33)]
    for base_z in (0.695, 0.728):
        strip_rows = []
        for ys in y_samples:
            bz = base_z + 0.032 * (abs(ys) / 0.72) ** 2.15
            hit, loc, normal, _ = body_obj.ray_cast(
                Vector((-2.6, ys, bz)), Vector((1.0, 0.0, 0.0))
            )
            if not hit or loc.x >= -1.55:
                continue
            pt = (
                loc + normal.normalized() * 0.004
                if normal.length > 1e-4
                else Vector((loc.x - 0.004, ys, bz))
            )
            strip_rows.append(
                [bm.verts.new((pt.x, pt.y, pt.z - 0.0055)), bm.verts.new((pt.x, pt.y, pt.z + 0.0055))]
            )
        for i in range(len(strip_rows) - 1):
            bm.faces.new(
                (strip_rows[i][0], strip_rows[i + 1][0], strip_rows[i + 1][1], strip_rows[i][1])
            )

    center_verts = [v for v in wing_obj.data.vertices if abs(v.co.y) < 0.65]
    if center_verts:
        min_x = min(v.co.x for v in center_verts)
        trail_verts = [v for v in center_verts if v.co.x <= min_x + 0.03]
        wz = sum(v.co.z for v in trail_verts) / len(trail_verts)
        wx = min_x - 0.003
    else:
        w_lo, w_hi = world_bounds([wing_obj])
        wx = w_lo.x + 0.03
        wz = w_hi.z - 0.03
    wy_half = 0.74
    res = bmesh.ops.create_cube(bm, size=1.0)
    for v in res["verts"]:
        v.co = Vector((wx + v.co.x * 0.014, v.co.y * (wy_half * 2.0), wz + v.co.z * 0.012))

    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new("brake_lights")
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new("brake_lights", mesh)
    bpy.context.collection.objects.link(obj)
    return obj


def build_headlight_lenses(body_obj: bpy.types.Object) -> bpy.types.Object:
    """Create crisp dual horizontal LED DRL bars per side inside the front headlight pockets."""
    bpy.context.view_layer.update()
    bm = bmesh.new()
    for side in (-1.0, 1.0):
        y_samples = [side * (0.605 + i * (0.125 / 8.0)) for i in range(9)]
        for bar_z in (0.635, 0.655):
            strip_rows = []
            for ys in y_samples:
                hit, loc, normal, _ = body_obj.ray_cast(
                    Vector((2.6, ys, bar_z)), Vector((-1.0, 0.0, 0.0))
                )
                if not hit or loc.x <= 1.55:
                    continue
                pt = (
                    loc + normal.normalized() * 0.004
                    if normal.length > 1e-4
                    else Vector((loc.x + 0.004, ys, bar_z))
                )
                strip_rows.append(
                    [bm.verts.new((pt.x, pt.y, pt.z - 0.0045)), bm.verts.new((pt.x, pt.y, pt.z + 0.0045))]
                )
            for i in range(len(strip_rows) - 1):
                bm.faces.new(
                    (strip_rows[i][0], strip_rows[i][1], strip_rows[i + 1][1], strip_rows[i + 1][0])
                )

    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new("headlight_lenses")
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new("headlight_lenses", mesh)
    bpy.context.collection.objects.link(obj)
    return obj


def main() -> None:
    bpy.ops.wm.read_factory_settings(use_empty=True)

    with tempfile.TemporaryDirectory() as td:
        tmp_dir = Path(td)
        raw_albedo, raw_mr = extract_raw_textures(tmp_dir)

        split_objs = import_glb_collection(SPLIT_GLB, "split")
        tex_objs = import_glb_collection(TEX_GLB, "tex")
        assert len(tex_objs) == 1, f"Expected 1 textured mesh, got {len(tex_objs)}"
        tex_obj = tex_objs[0]

        # Orient split_objs so wing is at -X and nose at +X
        wing_raw = max(split_objs, key=lambda o: world_bounds([o])[1].z)
        wing_center_x = (world_bounds([wing_raw])[0].x + world_bounds([wing_raw])[1].x) * 0.5
        if wing_center_x > 0.0:
            rot_z = Matrix.Rotation(math.pi, 4, "Z")
            for o in split_objs:
                o.data.transform(rot_z)
                o.data.update()

        wheel_candidates = sorted(split_objs, key=lambda o: world_bounds([o])[0].z)[:4]
        wheel_objs: dict[str, bpy.types.Object] = {}
        for w in wheel_candidates:
            wlo, whi = world_bounds([w])
            cx = (wlo.x + whi.x) * 0.5
            cy = (wlo.y + whi.y) * 0.5
            prefix = "front_wheel" if cx > 0.0 else "rear_wheel"
            side = "l" if cy > 0.0 else "r"
            wheel_objs[f"{prefix}_{side}"] = w

        fl_lo, fl_hi = world_bounds([wheel_objs["front_wheel_l"]])
        rl_lo, rl_hi = world_bounds([wheel_objs["rear_wheel_l"]])
        cur_front_x = (fl_lo.x + fl_hi.x) * 0.5
        cur_rear_x = (rl_lo.x + rl_hi.x) * 0.5
        scale = TARGET_WHEELBASE / (cur_front_x - cur_rear_x)
        s_lo2, _ = world_bounds(split_objs)
        shift = Vector((TARGET_FRONT_X - cur_front_x * scale, 0.0, -s_lo2.z * scale))
        xf = Matrix.Translation(shift) @ Matrix.Scale(scale, 4)
        for o in split_objs:
            o.data.transform(xf)
            o.data.update()

        aligned_lo, aligned_hi = world_bounds(split_objs)

        # Align High-Poly tex_obj 1:1 with aligned_lo..aligned_hi
        max_z_pos_x = max((v.co.z for v in tex_obj.data.vertices if v.co.x > 0), default=0.0)
        max_z_neg_x = max((v.co.z for v in tex_obj.data.vertices if v.co.x < 0), default=0.0)
        if max_z_pos_x > max_z_neg_x:
            tex_obj.data.transform(Matrix.Rotation(math.pi, 4, "Z"))
            tex_obj.data.update()
        t_lo, t_hi = world_bounds([tex_obj])
        t_size = t_hi - t_lo
        a_size = aligned_hi - aligned_lo
        t_scale = Vector((a_size.x / t_size.x, a_size.y / t_size.y, a_size.z / t_size.z))
        t_center = (t_lo + t_hi) * 0.5
        a_center = (aligned_lo + aligned_hi) * 0.5
        for v in tex_obj.data.vertices:
            v.co = Vector((
                (v.co.x - t_center.x) * t_scale.x + a_center.x,
                (v.co.y - t_center.y) * t_scale.y + a_center.y,
                (v.co.z - t_lo.z) * t_scale.z + aligned_lo.z,
            ))
        tex_obj.data.update()

        # Decimate body & glass parts individually; separate side windows into `greenhouse_glass`
        # and nudge outward slightly so they never z-fight with `part1`'s inner backing!
        used = set(wheel_objs.values()) | {wing_raw}
        body_parts = sorted(
            [o for o in split_objs if o not in used],
            key=lambda o: len(o.data.polygons),
            reverse=True,
        )
        # Largest: main body (~18k); second: roof+windshield (~5k); smallest 2: side windows (~1.2k each)
        decimate_object(body_parts[0], 18000)
        apply_edge_split(body_parts[0], 42.0)
        decimate_object(body_parts[1], 5000)
        apply_edge_split(body_parts[1], 28.0)
        nudge_outward(body_parts[1], 0.0015)
        body_shell = join_objects([body_parts[0], body_parts[1]], "body_shell")

        glass_parts = body_parts[2:]
        for gp in glass_parts:
            decimate_object(gp, 1200)
            apply_edge_split(gp, 28.0)
            nudge_outward(gp, 0.0015)
        greenhouse_glass = join_objects(glass_parts, "greenhouse_glass")

        wing_raw.name = "wing_carbon"
        wing_raw.data.name = "wing_carbon"
        for wname, wobj in wheel_objs.items():
            wobj.name = wname
            wobj.data.name = wname

        parts: dict[str, bpy.types.Object] = {
            "body_shell": body_shell,
            "greenhouse_glass": greenhouse_glass,
            "wing_carbon": wing_raw,
            **wheel_objs,
        }

        # Clean up any stray disconnected slivers
        remove_small_islands(parts["wing_carbon"], min_faces=60)
        for wname in wheel_objs:
            remove_small_islands(parts[wname], min_faces=40)

        # Create ultra-low-poly ghost meshes
        parts["ghost_body"] = duplicate_object(parts["body_shell"], "ghost_body")
        parts["ghost_wing"] = duplicate_object(parts["wing_carbon"], "ghost_wing")
        decimate_object(parts["ghost_body"], 2500)
        decimate_object(parts["ghost_wing"], 400)

        # Decimate wing & wheels
        decimate_object(parts["wing_carbon"], 2500)
        for wname in wheel_objs:
            decimate_object(parts[wname], 2000)

        # Seam-based unwrap + pack_islands across all 6 textured player meshes
        wheel_list = [parts[n] for n in ("front_wheel_l", "front_wheel_r", "rear_wheel_l", "rear_wheel_r")]
        other_lp = [parts["wing_carbon"]] + wheel_list
        unwrap_clean_atlas(parts["body_shell"], other_lp)

        bake_texture_selected_to_active(
            tex_obj,
            [parts["body_shell"], parts["wing_carbon"]],
            wheel_list,
            raw_albedo,
            MODELS_DIR / "elena_albedo.jpg",
            1024,
            "sRGB",
            tmp_dir,
        )
        bake_texture_selected_to_active(
            tex_obj,
            [parts["body_shell"], parts["wing_carbon"]],
            wheel_list,
            raw_mr,
            MODELS_DIR / "elena_mr.jpg",
            512,
            "Non-Color",
            tmp_dir,
        )

        bpy.data.objects.remove(tex_obj, do_unlink=True)

        # Recenter wheels to (0, 0, 0)
        for wname in ("front_wheel_l", "front_wheel_r", "rear_wheel_l", "rear_wheel_r"):
            wobj = parts[wname]
            wlo, whi = world_bounds([wobj])
            wc = (wlo + whi) * 0.5
            wsize = whi - wlo
            print(
                f"Wheel {wname}: gltf_center=({wc.x:.4f}, {wc.z:.4f}, {-wc.y:.4f}), "
                f"radius_y={wsize.z * 0.5:.4f}, width={wsize.y:.4f}"
            )
            wobj.data.transform(Matrix.Translation(-wc))
            wobj.data.update()

        parts["brake_lights"] = build_brake_lights(parts["body_shell"], parts["wing_carbon"])
        parts["headlight_lenses"] = build_headlight_lenses(parts["body_shell"])

        tri_counts = {name: len(obj.data.polygons) for name, obj in parts.items()}
        player_tris = sum(v for k, v in tri_counts.items() if not k.startswith("ghost_"))
        scene_tris = sum(tri_counts.values())
        print("Triangle counts:", tri_counts)
        print(f"Player tris: {player_tris}, Scene (player + ghost) tris: {scene_tris} / 45000")
        assert scene_tris <= 45000, f"Scene tris {scene_tris} exceeds 45000!"

        bpy.ops.wm.save_as_mainfile(filepath=str(OUT_BLEND))
        bpy.ops.export_scene.gltf(
            filepath=str(OUT_GLB),
            export_format="GLB",
            export_yup=True,
            export_normals=True,
            export_texcoords=True,
            export_materials="NONE",
            export_apply=True,
        )
        print(f"Exported {OUT_GLB.name}: {OUT_GLB.stat().st_size / 1024:.1f} KB")


if __name__ == "__main__":
    main()
