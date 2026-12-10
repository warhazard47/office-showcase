"""
Prepare clean single-rack GLB (rack_server_single.glb) and plug_hdmi.glb from rack_server_single.fbx.
Run via Blender 5.2:
  blender.exe --background --python scripts/prepare_rack_server.py
"""
import math
import os
import bpy
import bmesh
import mathutils

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
PROJECT_ROOT = os.path.dirname(SCRIPT_DIR)
ASSETS_MODELS = os.path.join(PROJECT_ROOT, "assets", "models")
FBX_PATH = os.path.join(ASSETS_MODELS, "rack_server_single.fbx")
GLB_OUT = os.path.join(ASSETS_MODELS, "rack_server_single.glb")
HDMI_GLB_OUT = os.path.join(ASSETS_MODELS, "plug_hdmi.glb")


def set_principled_alpha(mat, alpha: float, base_color=None, roughness=None, metallic=None):
    mat.use_nodes = True
    bsdf = next((n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None)
    if not bsdf:
        return
    if base_color is not None:
        # Disconnect any missing external image texture links on Base Color
        for lnk in list(mat.node_tree.links):
            if lnk.to_node == bsdf and lnk.to_socket.name == "Base Color":
                mat.node_tree.links.remove(lnk)
        bsdf.inputs["Base Color"].default_value = base_color
    if roughness is not None:
        bsdf.inputs["Roughness"].default_value = roughness
    if metallic is not None:
        bsdf.inputs["Metallic"].default_value = metallic
    if "Alpha" in bsdf.inputs:
        bsdf.inputs["Alpha"].default_value = alpha
    if hasattr(mat, "blend_method"):
        mat.blend_method = "BLEND" if alpha < 0.99 else "OPAQUE"


def build_rack_glb():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.fbx(filepath=FBX_PATH)

    # 1. Remove overlapping R2_*, R3_*, Rack_2 duplicates — keep only single rack R1_*
    to_remove = [
        obj for obj in list(bpy.data.objects)
        if obj.name.startswith(("R2_", "R3_", "Rack_"))
    ]
    for obj in to_remove:
        bpy.data.objects.remove(obj, do_unlink=True)

    # Remove unused MAT_LCD_R2_* / R3_* & missing external image blocks
    for img in list(bpy.data.images):
        bpy.data.images.remove(img)

    # 2. Remove solid rear plate from R1_Cabinet (box faces x=[-0.3,0.3], y=[0.44,0.45])
    cab = bpy.data.objects["R1_Cabinet"]
    bm = bmesh.new()
    bm.from_mesh(cab.data)
    bm.faces.ensure_lookup_table()
    rear_wall_faces = [
        f for f in bm.faces
        if all(v.co.y > 0.435 for v in f.verts)
        and (
            abs(f.normal.z) > 0.8
            or abs(f.normal.x) > 0.8
            or abs(f.normal.y) > 0.8
        )
        and any(0.085 < v.co.z < 1.205 for v in f.verts)
        and any(-0.285 < v.co.x < 0.285 for v in f.verts)
    ]
    # Remove any face whose vertices lie strictly on y in [0.439, 0.451] and belong to the inner solid wall slab
    slab_faces = [
        f for f in bm.faces
        if all(0.439 <= v.co.y <= 0.451 for v in f.verts)
        and (
            (abs(f.calc_center_median().x) < 0.28 and 0.085 < f.calc_center_median().z < 1.205)
            or abs(f.normal.z) > 0.9
            or (abs(f.normal.x) > 0.9 and f.calc_center_median().y > 0.44)
            or (f.normal.y < -0.9 and f.calc_center_median().y > 0.439)
        )
    ]
    if slab_faces:
        bmesh.ops.delete(bm, geom=slab_faces, context="FACES")
    bm.to_mesh(cab.data)
    bm.free()
    cab.data.update()

    # 3. Create hinged Rear Service Door (R1_RearDoor_Pivot at -0.290, +0.450, 0.0)
    rear_pivot = bpy.data.objects.new("R1_RearDoor_Pivot", None)
    rear_pivot.empty_display_type = "PLAIN_AXES"
    rear_pivot.location = (-0.290, 0.450, 0.0)
    bpy.context.scene.collection.objects.link(rear_pivot)
    bpy.context.view_layer.update()

    mat_frame = bpy.data.materials.get("MAT_Door_Frame") or bpy.data.materials.get("MAT_Rack_Frame")
    mat_hw = bpy.data.materials.get("MAT_Door_Hardware")
    mat_rear_mesh = bpy.data.materials.new("MAT_RearDoor_Mesh")
    set_principled_alpha(mat_rear_mesh, 0.35, (0.14, 0.16, 0.19, 1.0), roughness=0.45, metallic=0.6)

    def add_box(name, parent, world_min, world_max, mat):
        mesh = bpy.data.meshes.new(name + "_Mesh")
        obj = bpy.data.objects.new(name, mesh)
        bpy.context.scene.collection.objects.link(obj)
        obj.parent = parent
        p_inv = parent.matrix_world.inverted()
        cx = (world_min[0] + world_max[0]) * 0.5
        cy = (world_min[1] + world_max[1]) * 0.5
        cz = (world_min[2] + world_max[2]) * 0.5
        sx = world_max[0] - world_min[0]
        sy = world_max[1] - world_min[1]
        sz = world_max[2] - world_min[2]
        obj.location = p_inv @ mathutils.Vector((cx, cy, cz))
        b = bmesh.new()
        bmesh.ops.create_cube(b, size=1.0)
        for v in b.verts:
            v.co.x *= sx
            v.co.y *= sy
            v.co.z *= sz
        b.to_mesh(mesh)
        b.free()
        if mat:
            obj.data.materials.append(mat)
        return obj

    # Rear door frame pieces (leave open perimeter + semi-transparent dark mesh screen in center)
    add_box("R1_RearDoor_Top", rear_pivot, (-0.290, 0.435, 1.166), (0.290, 0.452, 1.206), mat_frame)
    add_box("R1_RearDoor_Bot", rear_pivot, (-0.290, 0.435, 0.085), (0.290, 0.452, 0.125), mat_frame)
    add_box("R1_RearDoor_Left", rear_pivot, (-0.290, 0.435, 0.125), (-0.250, 0.452, 1.166), mat_frame)
    add_box("R1_RearDoor_Right", rear_pivot, (0.250, 0.435, 0.125), (0.290, 0.452, 1.166), mat_frame)
    add_box("R1_RearDoor_MeshPanel", rear_pivot, (-0.250, 0.440, 0.125), (0.250, 0.446, 1.166), mat_rear_mesh)
    add_box("R1_RearDoor_Handle", rear_pivot, (0.258, 0.450, 0.480), (0.278, 0.472, 0.720), mat_hw)

    # 4. Make Front Door Glass crisp semi-transparent tempered glass
    glass_mat = bpy.data.materials.get("MAT_Door_Glass")
    if glass_mat:
        set_principled_alpha(glass_mat, 0.22, (0.72, 0.84, 0.94, 1.0), roughness=0.08, metallic=0.05)

    # 5. Internal Rack PDU (rear-right rail) & Rack LAN+USB Switch (rear-left rail) inside R1_Cabinet
    mat_pdu = bpy.data.materials.new("MAT_Rack_PDU")
    set_principled_alpha(mat_pdu, 1.0, (0.11, 0.12, 0.14, 1.0), roughness=0.55, metallic=0.3)
    mat_pdu_led = bpy.data.materials.new("MAT_Rack_PDU_LED")
    set_principled_alpha(mat_pdu_led, 1.0, (0.1, 0.95, 0.3, 1.0), roughness=0.3, metallic=0.0)
    bsdf_led = next((n for n in mat_pdu_led.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None)
    if bsdf_led and "Emission Color" in bsdf_led.inputs:
        bsdf_led.inputs["Emission Color"].default_value = (0.1, 0.95, 0.3, 1.0)
        bsdf_led.inputs["Emission Strength"].default_value = 3.0

    mat_sw = bpy.data.materials.new("MAT_Rack_Switch")
    set_principled_alpha(mat_sw, 1.0, (0.15, 0.18, 0.23, 1.0), roughness=0.45, metallic=0.5)

    # PDU vertical bar on rear-right inner frame (x=[0.225..0.285], y=[0.300..0.355], z=[0.095..1.13])
    add_box("R1_Internal_PDU", cab, (0.225, 0.305, 0.095), (0.285, 0.358, 1.135), mat_pdu)
    add_box("R1_Internal_PDU_LED", cab, (0.235, 0.358, 1.095), (0.255, 0.362, 1.115), mat_pdu_led)

    # Switch / USB hub vertical bar on rear-left inner frame (x=[-0.285..-0.225], y=[0.300..0.355], z=[0.095..1.13])
    add_box("R1_Internal_Switch", cab, (-0.285, 0.305, 0.095), (-0.225, 0.358, 1.135), mat_sw)
    add_box("R1_Internal_Switch_LED", cab, (-0.255, 0.358, 1.095), (-0.235, 0.362, 1.115), mat_pdu_led)

    # 6. Fix R1_D{1..5}_LCD_Screen UVs + distinct LCD / LED materials per unit
    for i in range(1, 6):
        lcd = bpy.data.objects[f"R1_D{i}_LCD_Screen"]
        lcd_mat = bpy.data.materials.new(f"MAT_LCD_R1_D{i}_Panel")
        set_principled_alpha(lcd_mat, 1.0, (0.02, 0.02, 0.03, 1.0), roughness=0.25, metallic=0.0)
        lcd.data.materials.clear()
        lcd.data.materials.append(lcd_mat)

        # Normalize planar UVs so glTF (u, v) = (left->right [0..1], top->bottom [0..1])
        mw = lcd.matrix_world
        pts = [mw @ v.co for v in lcd.data.vertices]
        min_x = min(p.x for p in pts)
        max_x = max(p.x for p in pts)
        min_z = min(p.z for p in pts)
        max_z = max(p.z for p in pts)
        dx = max(max_x - min_x, 1e-6)
        dz = max(max_z - min_z, 1e-6)
        uv_layer = lcd.data.uv_layers.active or lcd.data.uv_layers.new()
        for poly in lcd.data.polygons:
            for li in poly.loop_indices:
                vi = lcd.data.loops[li].vertex_index
                wp = mw @ lcd.data.vertices[vi].co
                u = (wp.x - min_x) / dx
                # In Blender UV, v=1 is top -> glTF v=0 is top!
                v = (wp.z - min_z) / dz
                uv_layer.data[li].uv = (u, v)

        # Unique front power LED & rear red rocker switch material per unit
        led_g = bpy.data.objects[f"R1_D{i}_LED_Green"]
        mg = bpy.data.materials.new(f"MAT_R1_D{i}_LED_Green")
        set_principled_alpha(mg, 1.0, (0.28, 0.28, 0.30, 1.0), roughness=0.35, metallic=0.1)
        led_g.data.materials.clear()
        led_g.data.materials.append(mg)

        led_r = bpy.data.objects[f"R1_D{i}_LED_Red"]
        mr = bpy.data.materials.new(f"MAT_R1_D{i}_RockerRed")
        set_principled_alpha(mr, 1.0, (0.75, 0.14, 0.12, 1.0), roughness=0.40, metallic=0.05)
        led_r.data.materials.clear()
        led_r.data.materials.append(mr)

    bpy.ops.export_scene.gltf(
        filepath=GLB_OUT,
        export_format="GLB",
        export_yup=True,
        export_apply=False,
        export_extras=True,
    )
    print("Exported rack_server_single.glb ->", GLB_OUT)


def build_plug_hdmi_glb():
    """Create standard male HDMI Type-A plug GLB with plug_tip and cable_end nodes."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    col = bpy.context.scene.collection

    mat_shell = bpy.data.materials.new("hdmi_metal")
    set_principled_alpha(mat_shell, 1.0, (0.75, 0.77, 0.80, 1.0), roughness=0.25, metallic=0.92)
    mat_body = bpy.data.materials.new("hdmi_hood")
    set_principled_alpha(mat_body, 1.0, (0.10, 0.11, 0.13, 1.0), roughness=0.55, metallic=0.05)
    mat_gold = bpy.data.materials.new("hdmi_gold")
    set_principled_alpha(mat_gold, 1.0, (0.90, 0.72, 0.22, 1.0), roughness=0.20, metallic=0.95)
    mat_cable = bpy.data.materials.new("cable_black")
    set_principled_alpha(mat_cable, 1.0, (0.13, 0.14, 0.17, 1.0), roughness=0.65, metallic=0.02)

    def make_box(name, center_xyz, size_xyz, mat):
        m = bpy.data.meshes.new(name)
        o = bpy.data.objects.new(name, m)
        col.objects.link(o)
        o.location = center_xyz
        bm = bmesh.new()
        bmesh.ops.create_cube(bm, size=1.0)
        for v in bm.verts:
            v.co.x *= size_xyz[0]
            v.co.y *= size_xyz[1]
            v.co.z *= size_xyz[2]
        bm.to_mesh(m)
        bm.free()
        o.data.materials.append(mat)
        return o

    # In Blender (-Y = -Z glTF tip, +Y = +Z glTF cable).Wait: export_yup=True maps Blender +Z->+Y, -Y->+Z!
    # So Blender -Y maps to glTF +Z (cable backward!), and Blender +Y maps to glTF -Z (plug tip into socket!).
    make_box("hdmi_tip_shell", (0.0, 0.0045, 0.0), (0.0138, 0.009, 0.0044), mat_shell)
    make_box("hdmi_tip_pins", (0.0, 0.0086, 0.0), (0.0110, 0.001, 0.0018), mat_gold)
    make_box("hdmi_hood", (0.0, -0.011, 0.0), (0.0195, 0.022, 0.0098), mat_body)
    make_box("hdmi_boot", (0.0, -0.027, 0.0), (0.011, 0.012, 0.0085), mat_body)

    # Short 8mm black cable stub cylinder along -Y (which exports to +Z glTF)
    bpy.ops.mesh.primitive_cylinder_add(vertices=16, radius=0.0035, depth=0.010, location=(0.0, -0.037, 0.0), rotation=(math.radians(90), 0.0, 0.0))
    stub = bpy.context.active_object
    stub.name = "hdmi_stub"
    stub.data.materials.append(mat_cable)

    tip = bpy.data.objects.new("plug_tip", None)
    tip.location = (0.0, 0.009, 0.0)
    col.objects.link(tip)

    ce = bpy.data.objects.new("cable_end", None)
    ce.location = (0.0, -0.041, 0.0)
    ce["cable_radius_m"] = 0.0035
    col.objects.link(ce)

    bpy.ops.export_scene.gltf(
        filepath=HDMI_GLB_OUT,
        export_format="GLB",
        export_yup=True,
        export_apply=True,
        export_extras=True,
    )
    print("Exported plug_hdmi.glb ->", HDMI_GLB_OUT)


if __name__ == "__main__":
    build_rack_glb()
    build_plug_hdmi_glb()
