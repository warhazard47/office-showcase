"""
Convert Battery_Box_Device.fbx to clean GLB (Battery_Box_Device.glb) preserving packed textures.
Run via Blender 5.2:
  blender.exe --background --python scripts/prepare_battery_box.py
"""
import os
import bpy

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
PROJECT_ROOT = os.path.dirname(SCRIPT_DIR)
ASSETS_MODELS = os.path.join(PROJECT_ROOT, "assets", "models")
FBX_PATH = os.path.join(ASSETS_MODELS, "Battery_Box_Device.fbx")
GLB_OUT = os.path.join(ASSETS_MODELS, "Battery_Box_Device.glb")


def build_battery_box_glb():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.fbx(filepath=FBX_PATH)

    # Ensure all packed images remain embedded cleanly in glTF export
    for img in bpy.data.images:
        if img.packed_file is None and os.path.exists(bpy.path.abspath(img.filepath)):
            img.pack()

    bpy.ops.export_scene.gltf(
        filepath=GLB_OUT,
        export_format="GLB",
        export_yup=True,
        export_apply=False,
        export_materials="EXPORT",
        export_image_format="AUTO",
    )
    print("Exported Battery_Box_Device.glb ->", GLB_OUT)


if __name__ == "__main__":
    build_battery_box_glb()
