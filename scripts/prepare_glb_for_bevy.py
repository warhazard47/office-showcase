"""
Script normalisasi & inspeksi GLB untuk Bevy 0.15:
1. Dekompresi EXT_meshopt_compression & KHR_mesh_quantization (via npx @gltf-transform/cli)
2. Konversi tekstur image/webp -> image/png agar Bevy glTF loader bisa membaca tanpa error
3. Cetak daftar node + bounding box agar koordinat port di manifest akurat.
"""
import io
import os
import shutil
import subprocess
import sys
from PIL import Image
from pygltflib import GLTF2

def prepare_glb(src: str, dst: str):
    os.makedirs(os.path.dirname(os.path.abspath(dst)), exist_ok=True)
    tmp = dst + ".tmp.glb"
    shutil.copyfile(src, tmp)

    g = GLTF2.load(tmp)
    reqs = g.extensionsRequired or []
    if "EXT_meshopt_compression" in reqs or "KHR_mesh_quantization" in reqs:
        subprocess.run(["npx", "--yes", "@gltf-transform/cli", "copy", tmp, tmp], check=True, shell=True)
        subprocess.run(["npx", "--yes", "@gltf-transform/cli", "dequantize", tmp, tmp], check=True, shell=True)
        g = GLTF2.load(tmp)

    blob = g.binary_blob()
    if blob and g.images:
        new_blob = bytearray(blob)
        converted = 0
        for img in g.images:
            if img.mimeType == "image/webp" and img.bufferView is not None:
                bv = g.bufferViews[img.bufferView]
                raw = bytes(blob[bv.byteOffset : bv.byteOffset + bv.byteLength])
                im = Image.open(io.BytesIO(raw))
                out = io.BytesIO()
                im.save(out, format="PNG")
                png_bytes = out.getvalue()
                while len(new_blob) % 4 != 0:
                    new_blob.append(0)
                bv.byteOffset = len(new_blob)
                bv.byteLength = len(png_bytes)
                new_blob.extend(png_bytes)
                img.mimeType = "image/png"
                converted += 1
        if converted > 0:
            g.buffers[0].byteLength = len(new_blob)
            g.set_binary_blob(bytes(new_blob))
    for tex in g.textures:
        if tex.source is None and tex.extensions and "EXT_texture_webp" in tex.extensions:
            tex.source = tex.extensions["EXT_texture_webp"].get("source")
            del tex.extensions["EXT_texture_webp"]
    if g.extensionsUsed:
        g.extensionsUsed = [e for e in g.extensionsUsed if e != "EXT_texture_webp"]
    if g.extensionsRequired:
        g.extensionsRequired = [e for e in g.extensionsRequired if e != "EXT_texture_webp"]

    g.save(dst)
    if os.path.exists(tmp):
        os.remove(tmp)

    print(f"Saved: {dst}")
    print(f"  extensionsRequired: {g.extensionsRequired}")
    print(f"  nodes ({len(g.nodes)}): {[n.name for n in g.nodes if n.name]}")

if __name__ == "__main__":
    if len(sys.argv) != 3:
        print("Usage: python prepare_glb_for_bevy.py <input.glb> <output.glb>")
        sys.exit(1)
    prepare_glb(sys.argv[1], sys.argv[2])
