"""Merge raycasted Blender LEDs and light anchors into assets/models/elena_gt3_cup.glb.

Keeps the existing UV-baked `body_shell`, `wing_carbon`, `greenhouse_glass`,
wheels, and ghost meshes intact, replaces procedural `headlight_lenses` and
`brake_lights` with the raycasted 3D LED meshes from `elena_gt3_cup_lights.glb`,
and preserves the `light_*` Empty anchors in the exported GLB scene graph.
"""

from __future__ import annotations

import math
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Vector

REPO_ROOT = Path(__file__).resolve().parent.parent.parent
MODELS_DIR = REPO_ROOT / "assets/models"
GAME_GLB = MODELS_DIR / "elena_gt3_cup.glb"
LIGHTS_GLB = MODELS_DIR / "elena_gt3_cup_lights.glb"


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


def import_glb(path: Path) -> list[bpy.types.Object]:
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(path))
    bpy.context.view_layer.update()
    return [o for o in bpy.data.objects if o not in before]


def bake_world_transform(obj: bpy.types.Object) -> None:
    mw = obj.matrix_world.copy()
    obj.parent = None
    obj.matrix_world = Matrix.Identity(4)
    if obj.type == "MESH":
        obj.data.transform(mw)
        obj.data.update()
    else:
        obj.location = mw.translation


def decimate_mesh(obj: bpy.types.Object, target_tris: int) -> None:
    cur_tris = sum(len(p.vertices) - 2 for p in obj.data.polygons)
    if cur_tris <= target_tris:
        return
    ratio = max(0.01, target_tris / float(cur_tris))
    mod = obj.modifiers.new("Decimate", "DECIMATE")
    mod.decimate_type = "COLLAPSE"
    mod.ratio = ratio
    mod.use_collapse_triangulate = True
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.modifier_apply(modifier=mod.name)
    obj.select_set(False)
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(obj.data)
    bm.free()
    obj.data.polygons.foreach_set("use_smooth", [True] * len(obj.data.polygons))


def nudge_outside_surface(
    led_obj: bpy.types.Object, ref_obj: bpy.types.Object, min_clearance: float = 0.004
) -> int:
    """Push any vertex that is inside or too close to `ref_obj` outward along its normal."""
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


def main() -> None:
    bpy.ops.wm.read_factory_settings(use_empty=True)

    # 1. Import existing game GLB and remove old procedural light meshes
    game_objs = import_glb(GAME_GLB)
    for obj in list(game_objs):
        if obj.type != "MESH":
            bpy.data.objects.remove(obj, do_unlink=True)
            continue
        bake_world_transform(obj)
        if obj.name.startswith(("headlight_lenses", "brake_lights")):
            bpy.data.objects.remove(obj, do_unlink=True)

    for mesh_db in list(bpy.data.meshes):
        if mesh_db.users == 0:
            bpy.data.meshes.remove(mesh_db)

    body_shell = bpy.data.objects["body_shell"]
    wing_carbon = bpy.data.objects["wing_carbon"]
    aligned_lo, aligned_hi = world_bounds([body_shell, wing_carbon])
    aligned_lo.z = 0.0  # Wheels sit on ground Z=0.0 in Blender Z-up
    a_size = aligned_hi - aligned_lo
    a_center = (aligned_lo + aligned_hi) * 0.5

    # 2. Import lights GLB
    lights_objs = import_glb(LIGHTS_GLB)
    for obj in lights_objs:
        bake_world_transform(obj)

    mesh_0 = next(o for o in lights_objs if o.name.startswith("Mesh_0"))
    # Rotate lights set 180 deg around Z if Mesh_0 nose is at -X
    rot_z = Matrix.Rotation(math.pi, 4, "Z")
    for obj in lights_objs:
        if obj.type == "MESH":
            obj.data.transform(rot_z)
            obj.data.update()
        else:
            obj.location = rot_z @ obj.location

    t_lo, t_hi = world_bounds([mesh_0])
    t_size = t_hi - t_lo
    t_scale = Vector((a_size.x / t_size.x, a_size.y / t_size.y, a_size.z / t_size.z))
    t_center = (t_lo + t_hi) * 0.5

    def align_vec(v: Vector) -> Vector:
        return Vector((
            (v.x - t_center.x) * t_scale.x + a_center.x,
            (v.y - t_center.y) * t_scale.y + a_center.y,
            (v.z - t_lo.z) * t_scale.z + aligned_lo.z,
        ))

    for obj in lights_objs:
        if obj is mesh_0:
            continue
        if obj.type == "MESH":
            for v in obj.data.vertices:
                v.co = align_vec(v.co)
            obj.data.update()
        else:
            obj.location = align_vec(obj.location)
            obj.rotation_euler = (0.0, 0.0, 0.0)
            obj.scale = (1.0, 1.0, 1.0)

    bpy.data.objects.remove(mesh_0, do_unlink=True)

    front_led = bpy.data.objects["mesh_front_led"]
    rear_led = bpy.data.objects["mesh_rear_led"]
    brake_led = bpy.data.objects["mesh_brake_led"]

    # 3. Decimate LED meshes cleanly to stay within scene triangle budget
    decimate_mesh(front_led, 240)
    decimate_mesh(rear_led, 240)
    decimate_mesh(brake_led, 72)

    # 4. Zero-clipping check against decimated body_shell / wing_carbon
    n1 = nudge_outside_surface(front_led, body_shell, min_clearance=0.004)
    n2 = nudge_outside_surface(rear_led, body_shell, min_clearance=0.004)
    n3 = nudge_outside_surface(brake_led, wing_carbon, min_clearance=0.004)
    print(f"Surface clearance nudges: front={n1}, rear={n2}, spoiler={n3}")

    # 5. Rename / join to match game contract (`headlight_lenses`, `brake_lights`)
    front_led.name = "headlight_lenses"
    front_led.data.name = "headlight_lenses"

    bpy.ops.object.select_all(action="DESELECT")
    rear_led.select_set(True)
    brake_led.select_set(True)
    bpy.context.view_layer.objects.active = rear_led
    bpy.ops.object.join()
    brake_lights = bpy.context.view_layer.objects.active
    brake_lights.name = "brake_lights"
    brake_lights.data.name = "brake_lights"
    bpy.ops.object.select_all(action="DESELECT")

    # 6. Print stats & glTF Y-up anchor coordinates
    for o in sorted(bpy.data.objects, key=lambda x: x.name):
        if o.type == "MESH":
            tris = sum(len(p.vertices) - 2 for p in o.data.polygons)
            print(f"Mesh {o.name:20s}: {tris:6d} tris")
        else:
            p = o.location
            print(f"Anchor {o.name:18s}: gltf=({p.x:.4f}, {p.z:.4f}, {-p.y:.4f})")

    bpy.ops.export_scene.gltf(
        filepath=str(GAME_GLB),
        export_format="GLB",
        export_yup=True,
        export_normals=True,
        export_texcoords=True,
        export_materials="NONE",
        export_apply=True,
    )
    print(f"Exported {GAME_GLB.name}: {GAME_GLB.stat().st_size / 1024:.1f} KB")


if __name__ == "__main__":
    main()
