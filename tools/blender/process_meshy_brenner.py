"""Process Brenner GT3 Cup #73 split + textured + lights assets into a game-ready Bevy car.

Pipeline:
  1. Load split geometry from `assets/models/brenner_gt3_cup_split.blend` (4 wheels, rear wing,
     rear diffuser, and main body), orient nose +X / wing -X, and scale to wheelbase 2.46 m
     (`front_x=1.3284, rear_x=-1.1316`, ground Z=0.0).
  2. Load High-Poly `Mesh_0` and packed albedo/MR textures from
     `assets/models/brenner_gt3_cup_textured.blend`, orient and align 1:1.
  3. Decimate cleanly (`body_shell` ~23.5k tris, `wing_carbon` 2500 tris, wheels 2000 tris each,
     plus `ghost_body` 2500 tris & `ghost_wing` 400 tris; scene_tris <= 45,000).
  4. Unwrap into a non-overlapping [0, 1]^2 atlas and bake `brenner_albedo.jpg` (1024x1024)
     and `brenner_mr.jpg` (512x512) in Cycles from `Mesh_0`.
  5. Import raycast-conformed `mesh_front_led`, `mesh_rear_led`, and `mesh_brake_led` from
     `assets/models/brenner_gt3_cup_lights.glb`, align 1:1, nudge outside decimated surface,
     generate accurate `light_*` Empty anchors, and export `assets/models/brenner_gt3_cup.glb`.
"""

from __future__ import annotations

import math
import subprocess
import tempfile
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Vector

REPO_ROOT = Path(__file__).resolve().parent.parent.parent
MODELS_DIR = REPO_ROOT / "assets/models"
SPLIT_BLEND = MODELS_DIR / "brenner_gt3_cup_split.blend"
TEX_BLEND = MODELS_DIR / "brenner_gt3_cup_textured.blend"
LIGHTS_GLB = MODELS_DIR / "brenner_gt3_cup_lights.glb"
OUT_BLEND = MODELS_DIR / "brenner_gt3_cup.blend"
OUT_GLB = MODELS_DIR / "brenner_gt3_cup.glb"

TARGET_FRONT_X = 1.3284
TARGET_REAR_X = -1.1316
TARGET_WHEELBASE = TARGET_FRONT_X - TARGET_REAR_X  # 2.46 m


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


def bake_world_transform(obj: bpy.types.Object) -> None:
    mw = obj.matrix_world.copy()
    obj.parent = None
    obj.matrix_world = Matrix.Identity(4)
    if obj.type == "MESH":
        obj.data.transform(mw)
        obj.data.update()
    else:
        obj.location = mw.translation


def append_meshes_from_blend(path: Path, prefix: str) -> list[bpy.types.Object]:
    with bpy.data.libraries.load(str(path), link=False) as (data_from, data_to):
        data_to.objects = list(data_from.objects)
    imported: list[bpy.types.Object] = []
    for obj in data_to.objects:
        if obj is None:
            continue
        if obj.type == "MESH":
            bpy.context.collection.objects.link(obj)
            obj.name = f"{prefix}_{obj.name}"
            imported.append(obj)
        else:
            bpy.data.objects.remove(obj, do_unlink=True)
    bpy.context.view_layer.update()
    for obj in imported:
        bake_world_transform(obj)
    return imported


def import_glb(path: Path) -> list[bpy.types.Object]:
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(path))
    bpy.context.view_layer.update()
    return [o for o in bpy.data.objects if o not in before]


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
    cur_tris = sum(len(p.vertices) - 2 for p in obj.data.polygons)
    if cur_tris <= target_tris:
        return
    ratio = max(0.0005, target_tris / float(cur_tris))
    mod = obj.modifiers.new("Decimate", "DECIMATE")
    mod.decimate_type = "COLLAPSE"
    mod.ratio = ratio
    mod.use_collapse_triangulate = True
    bpy.ops.object.select_all(action="DESELECT")
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    bpy.ops.object.modifier_apply(modifier=mod.name)
    obj.select_set(False)
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(obj.data)
    bm.free()
    obj.data.polygons.foreach_set("use_smooth", [True] * len(obj.data.polygons))


def apply_edge_split(obj: bpy.types.Object, angle_deg: float) -> None:
    mod = obj.modifiers.new("EdgeSplit", "EDGE_SPLIT")
    mod.use_edge_angle = True
    mod.split_angle = math.radians(angle_deg)
    mod.use_edge_sharp = False
    bpy.ops.object.select_all(action="DESELECT")
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    bpy.ops.object.modifier_apply(modifier=mod.name)
    obj.select_set(False)
    obj.data.polygons.foreach_set("use_smooth", [True] * len(obj.data.polygons))


def duplicate_object(src: bpy.types.Object, new_name: str) -> bpy.types.Object:
    dup_mesh = src.data.copy()
    dup_mesh.name = new_name
    dup_obj = bpy.data.objects.new(new_name, dup_mesh)
    bpy.context.collection.objects.link(dup_obj)
    return dup_obj


def unwrap_clean_atlas(body_obj: bpy.types.Object, other_objs: list[bpy.types.Object]) -> None:
    all_objs = [body_obj] + other_objs
    for obj in all_objs:
        while obj.data.uv_layers:
            obj.data.uv_layers.remove(obj.data.uv_layers[0])
        obj.data.uv_layers.new(name="UVMap")

    bpy.ops.object.select_all(action="DESELECT")
    body_obj.select_set(True)
    bpy.context.view_layer.objects.active = body_obj
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(75.0), island_margin=0.006)
    bpy.ops.object.mode_set(mode="OBJECT")

    uv_layer = body_obj.data.uv_layers.active
    for d in uv_layer.data:
        d.uv = (0.01 + d.uv.x * 0.77, 0.01 + d.uv.y * 0.98)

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


def find_hp_images(hp_obj: bpy.types.Object) -> tuple[bpy.types.Image, bpy.types.Image]:
    """Locate packed albedo (Base Color) and metallic/roughness images on `hp_obj`."""
    albedo_img = None
    mr_img = None
    for mat in hp_obj.data.materials:
        if not mat or not mat.use_nodes:
            continue
        nt = mat.node_tree
        for link in nt.links:
            if link.to_node.type == "BSDF_PRINCIPLED" and link.to_socket.name == "Base Color":
                if link.from_node.type == "TEX_IMAGE" and link.from_node.image:
                    albedo_img = link.from_node.image
            if link.to_node.type == "SEPARATE_COLOR" and link.from_node.type == "TEX_IMAGE":
                if link.from_node.image:
                    mr_img = link.from_node.image
    if albedo_img is None or mr_img is None:
        raise RuntimeError(f"Missing textures on {hp_obj.name}: albedo={albedo_img}, mr={mr_img}")
    return albedo_img, mr_img


def bake_texture_selected_to_active(
    hp_obj: bpy.types.Object,
    body_and_wing: list[bpy.types.Object],
    wheel_objs: list[bpy.types.Object],
    hp_img: bpy.types.Image,
    out_jpg_path: Path,
    size: int,
    colorspace: str,
    tmp_dir: Path,
) -> None:
    hp_img.colorspace_settings.name = colorspace
    hp_mat = bpy.data.materials.new(f"HP_Bake_{out_jpg_path.stem}")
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

    lp_mat = bpy.data.materials.new(f"LP_Bake_{out_jpg_path.stem}")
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

    raw_png = tmp_dir / f"{out_jpg_path.stem}.png"
    bake_img.filepath_raw = str(raw_png)
    bake_img.file_format = "PNG"
    bake_img.save()

    subprocess.run(
        ["ffmpeg", "-y", "-loglevel", "error", "-i", str(raw_png), "-q:v", "2", str(out_jpg_path)],
        check=True,
    )
    print(f"Baked {out_jpg_path.name}: {out_jpg_path.stat().st_size / 1024:.1f} KB ({size}x{size})")


def nudge_outside_surface(
    led_obj: bpy.types.Object, ref_obj: bpy.types.Object, min_clearance: float = 0.004
) -> int:
    nudged = 0
    for v in led_obj.data.vertices:
        hit, loc, normal, _ = ref_obj.closest_point_on_mesh(v.co)
        if not hit or normal.length < 1e-5:
            continue
        n = normal.normalized()
        signed_dist = (v.co - loc).dot(n)
        if signed_dist < min_clearance:
            v.co = loc + n * (min_clearance + 0.001)
            nudged += 1
    if nudged:
        led_obj.data.update()
    return nudged


def centroid(verts: list[Vector]) -> Vector:
    acc = Vector((0.0, 0.0, 0.0))
    for v in verts:
        acc += v
    return acc / float(len(verts))


def create_empty_anchor(name: str, loc: Vector) -> bpy.types.Object:
    empty = bpy.data.objects.new(name, None)
    empty.empty_display_type = "PLAIN_AXES"
    empty.location = loc
    bpy.context.collection.objects.link(empty)
    return empty


def main() -> None:
    bpy.ops.wm.read_factory_settings(use_empty=True)

    with tempfile.TemporaryDirectory() as td:
        tmp_dir = Path(td)

        split_objs = append_meshes_from_blend(SPLIT_BLEND, "split")
        tex_objs = append_meshes_from_blend(TEX_BLEND, "tex")
        assert len(tex_objs) == 1, f"Expected 1 textured mesh, got {len(tex_objs)}"
        tex_obj = tex_objs[0]
        albedo_img, mr_img = find_hp_images(tex_obj)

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
        s_lo2, s_hi2 = world_bounds(split_objs)
        s_mid_y = (s_lo2.y + s_hi2.y) * 0.5
        shift = Vector((TARGET_FRONT_X - cur_front_x * scale, -s_mid_y * scale, -s_lo2.z * scale))
        xf = Matrix.Translation(shift) @ Matrix.Scale(scale, 4)
        for o in split_objs:
            o.data.transform(xf)
            o.data.update()

        aligned_lo, aligned_hi = world_bounds(split_objs)
        print(
            f"Aligned split bounds: lo=({aligned_lo.x:.4f}, {aligned_lo.y:.4f}, {aligned_lo.z:.4f}) "
            f"hi=({aligned_hi.x:.4f}, {aligned_hi.y:.4f}, {aligned_hi.z:.4f})"
        )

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

        def align_vec(v: Vector) -> Vector:
            return Vector((
                (v.x - t_center.x) * t_scale.x + a_center.x,
                (v.y - t_center.y) * t_scale.y + a_center.y,
                (v.z - t_lo.z) * t_scale.z + aligned_lo.z,
            ))

        for v in tex_obj.data.vertices:
            v.co = align_vec(v.co)
        tex_obj.data.update()

        # Decimate body parts individually and join into body_shell
        used = set(wheel_objs.values()) | {wing_raw}
        body_parts = sorted(
            [o for o in split_objs if o not in used],
            key=lambda o: len(o.data.polygons),
            reverse=True,
        )
        decimate_object(body_parts[0], 21000)
        apply_edge_split(body_parts[0], 42.0)
        for bp in body_parts[1:]:
            decimate_object(bp, 2500)
            apply_edge_split(bp, 42.0)
        body_shell = join_objects(body_parts, "body_shell")

        wing_raw.name = "wing_carbon"
        wing_raw.data.name = "wing_carbon"
        for wname, wobj in wheel_objs.items():
            wobj.name = wname
            wobj.data.name = wname

        parts: dict[str, bpy.types.Object] = {
            "body_shell": body_shell,
            "wing_carbon": wing_raw,
            **wheel_objs,
        }

        remove_small_islands(parts["wing_carbon"], min_faces=60)
        for wname in wheel_objs:
            remove_small_islands(parts[wname], min_faces=40)

        parts["ghost_body"] = duplicate_object(parts["body_shell"], "ghost_body")
        parts["ghost_wing"] = duplicate_object(parts["wing_carbon"], "ghost_wing")
        decimate_object(parts["ghost_body"], 2500)
        decimate_object(parts["ghost_wing"], 400)

        decimate_object(parts["wing_carbon"], 2500)
        for wname in wheel_objs:
            decimate_object(parts[wname], 2000)

        wheel_list = [parts[n] for n in ("front_wheel_l", "front_wheel_r", "rear_wheel_l", "rear_wheel_r")]
        other_lp = [parts["wing_carbon"]] + wheel_list
        unwrap_clean_atlas(parts["body_shell"], other_lp)

        bake_texture_selected_to_active(
            tex_obj,
            [parts["body_shell"], parts["wing_carbon"]],
            wheel_list,
            albedo_img,
            MODELS_DIR / "brenner_albedo.jpg",
            1024,
            "sRGB",
            tmp_dir,
        )
        bake_texture_selected_to_active(
            tex_obj,
            [parts["body_shell"], parts["wing_carbon"]],
            wheel_list,
            mr_img,
            MODELS_DIR / "brenner_mr.jpg",
            512,
            "Non-Color",
            tmp_dir,
        )

        bpy.data.objects.remove(tex_obj, do_unlink=True)

        # Recenter wheels to (0, 0, 0) and print layout coordinates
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

        # Import raycast-conformed LEDs from LIGHTS_GLB and align identically to tex_obj
        lights_objs = import_glb(LIGHTS_GLB)
        for obj in lights_objs:
            bake_world_transform(obj)

        rot_z = Matrix.Rotation(math.pi, 4, "Z")
        for obj in list(lights_objs):
            if obj.type != "MESH" or obj.name.startswith("Mesh_0"):
                bpy.data.objects.remove(obj, do_unlink=True)
                continue
            obj.data.transform(rot_z)
            for v in obj.data.vertices:
                v.co = align_vec(v.co)
            obj.data.update()

        front_led = bpy.data.objects["mesh_front_led"]
        rear_led = bpy.data.objects["mesh_rear_led"]
        brake_led = bpy.data.objects["mesh_brake_led"]

        decimate_object(front_led, 240)
        decimate_object(rear_led, 240)
        decimate_object(brake_led, 72)

        n1 = nudge_outside_surface(front_led, body_shell, min_clearance=0.004)
        n2 = nudge_outside_surface(rear_led, body_shell, min_clearance=0.004)
        n3 = nudge_outside_surface(brake_led, parts["wing_carbon"], min_clearance=0.004)
        print(f"Surface clearance nudges: front={n1}, rear={n2}, spoiler={n3}")

        # Compute exact Empty light anchors from the aligned LED meshes
        fl_verts = [v.co.copy() for v in front_led.data.vertices if v.co.y > 0.0]
        fr_verts = [v.co.copy() for v in front_led.data.vertices if v.co.y < 0.0]
        rl_verts = [v.co.copy() for v in rear_led.data.vertices if v.co.y > 0.0]
        rr_verts = [v.co.copy() for v in rear_led.data.vertices if v.co.y < 0.0]
        sp_verts = [v.co.copy() for v in brake_led.data.vertices]

        anchors = {
            "light_front_L": centroid(fl_verts),
            "light_front_R": centroid(fr_verts),
            "light_rear_L": centroid(rl_verts),
            "light_rear_R": centroid(rr_verts),
            "light_rear_spoiler": centroid(sp_verts),
        }
        for aname, aloc in anchors.items():
            create_empty_anchor(aname, aloc)
            print(f"Anchor {aname:18s}: gltf=({aloc.x:.4f}, {aloc.z:.4f}, {-aloc.y:.4f})")

        front_led.name = "headlight_lenses"
        front_led.data.name = "headlight_lenses"
        brake_lights = join_objects([rear_led, brake_led], "brake_lights")

        parts["headlight_lenses"] = front_led
        parts["brake_lights"] = brake_lights

        tri_counts = {
            name: sum(len(p.vertices) - 2 for p in obj.data.polygons)
            for name, obj in parts.items()
        }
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
