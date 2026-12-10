#!/usr/bin/env python3
"""
Generate lightweight (Lite) GLB variants in assets/models/lite/ for low-spec
hardware (e.g. MacBook 2017 Intel iGPU) while preserving 100% of original HD
GLBs, node names, parent-child hierarchy, pivots, animations, and material indices.
"""

import glob
import io
import json
import os
import struct
from pathlib import Path

import numpy as np
import open3d as o3d
from PIL import Image
from scipy.spatial import cKDTree

COMP_DTYPES = {
    5120: np.dtype("<i1"),
    5121: np.dtype("<u1"),
    5122: np.dtype("<i2"),
    5123: np.dtype("<u2"),
    5125: np.dtype("<u4"),
    5126: np.dtype("<f4"),
}
TYPE_COUNTS = {
    "SCALAR": 1,
    "VEC2": 2,
    "VEC3": 3,
    "VEC4": 4,
    "MAT2": 4,
    "MAT3": 9,
    "MAT4": 16,
}

ROOT_DIR = Path(__file__).resolve().parent.parent
MODELS_DIR = ROOT_DIR / "assets" / "models"
LITE_DIR = MODELS_DIR / "lite"


def parse_glb(path: Path):
    raw = path.read_bytes()
    magic, version, total_len = struct.unpack_from("<III", raw, 0)
    if magic != 0x46546C67 or version != 2:
        raise ValueError(f"{path} is not a valid glTF 2.0 binary (.glb)")
    offset = 12
    json_chunk = None
    bin_chunk = b""
    while offset < len(raw):
        chunk_len, chunk_type = struct.unpack_from("<II", raw, offset)
        offset += 8
        chunk_data = raw[offset : offset + chunk_len]
        offset += chunk_len
        if chunk_type == 0x4E4F534A:  # JSON
            json_chunk = json.loads(chunk_data.decode("utf-8"))
        elif chunk_type == 0x004E4942:  # BIN
            bin_chunk = chunk_data
    if json_chunk is None:
        raise ValueError(f"{path} missing JSON chunk")
    return json_chunk, bin_chunk


def write_glb(path: Path, gltf: dict, bin_bytes: bytes):
    path.parent.mkdir(parents=True, exist_ok=True)
    json_bytes = json.dumps(gltf, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    while len(json_bytes) % 4 != 0:
        json_bytes += b" "
    bin_padded = bytearray(bin_bytes)
    while len(bin_padded) % 4 != 0:
        bin_padded.append(0)
    total_len = 12 + 8 + len(json_bytes) + 8 + len(bin_padded)
    header = struct.pack("<III", 0x46546C67, 2, total_len)
    json_hdr = struct.pack("<II", len(json_bytes), 0x4E4F534A)
    bin_hdr = struct.pack("<II", len(bin_padded), 0x004E4942)
    path.write_bytes(header + json_hdr + json_bytes + bin_hdr + bytes(bin_padded))


def read_accessor(gltf: dict, bin_data: bytes, acc_idx: int) -> np.ndarray:
    acc = gltf["accessors"][acc_idx]
    count = acc["count"]
    ncomp = TYPE_COUNTS[acc["type"]]
    dtype = COMP_DTYPES[acc["componentType"]]
    elem_size = dtype.itemsize * ncomp

    if "bufferView" not in acc:
        shape = (count,) if ncomp == 1 else (count, ncomp)
        return np.zeros(shape, dtype=dtype)

    bv = gltf["bufferViews"][acc["bufferView"]]
    base_off = bv.get("byteOffset", 0) + acc.get("byteOffset", 0)
    stride = bv.get("byteStride") or elem_size

    if stride == elem_size:
        arr = np.frombuffer(bin_data, dtype=dtype, count=count * ncomp, offset=base_off).copy()
        return arr.reshape((count,) if ncomp == 1 else (count, ncomp))

    out = np.empty((count, ncomp), dtype=dtype)
    for i in range(count):
        off = base_off + i * stride
        out[i] = np.frombuffer(bin_data, dtype=dtype, count=ncomp, offset=off)
    return out.reshape(count) if ncomp == 1 else out


def count_gltf_triangles(gltf: dict) -> int:
    acc = gltf.get("accessors", [])
    meshes = gltf.get("meshes", [])
    nodes = gltf.get("nodes", [])
    mesh_refs = {}
    for n in nodes:
        if "mesh" in n:
            mesh_refs[n["mesh"]] = mesh_refs.get(n["mesh"], 0) + 1
    if not mesh_refs:
        mesh_refs = {i: 1 for i in range(len(meshes))}
    tris = 0
    for mi, mult in mesh_refs.items():
        for pr in meshes[mi].get("primitives", []):
            if "indices" in pr:
                tris += (acc[pr["indices"]]["count"] // 3) * mult
            else:
                pos_idx = pr.get("attributes", {}).get("POSITION")
                if pos_idx is not None:
                    tris += (acc[pos_idx]["count"] // 3) * mult
    return tris


def downscale_image_bytes(raw: bytes, mime: str, max_dim: int = 512, jpeg_q: int = 75):
    try:
        im = Image.open(io.BytesIO(raw))
        w, h = im.size
        if max(w, h) > max_dim:
            scale = max_dim / float(max(w, h))
            nw, nh = max(1, int(round(w * scale))), max(1, int(round(h * scale)))
            im = im.resize((nw, nh), Image.Resampling.LANCZOS)
        out = io.BytesIO()
        has_alpha = im.mode in ("RGBA", "LA") or (
            im.mode == "P" and "transparency" in im.info
        )
        if has_alpha:
            im.convert("RGBA").save(out, format="PNG", optimize=True)
            return out.getvalue(), "image/png"
        im.convert("RGB").save(out, format="JPEG", quality=jpeg_q, optimize=True)
        return out.getvalue(), "image/jpeg"
    except Exception:
        return raw, mime


def decimate_primitive(
    orig_verts: np.ndarray,
    orig_tris: np.ndarray,
    orig_uvs: np.ndarray | None,
    target_tris: int,
):
    mesh = o3d.geometry.TriangleMesh()
    mesh.vertices = o3d.utility.Vector3dVector(orig_verts.astype(np.float64))
    mesh.triangles = o3d.utility.Vector3iVector(orig_tris.astype(np.int32))
    # Weld split/flat-shaded vertices so edge-collapse quadric decimation preserves surface connectivity cleanly
    mesh.remove_duplicated_vertices()
    mesh.remove_degenerate_triangles()
    mesh.remove_duplicated_triangles()
    mesh.remove_non_manifold_edges()

    if len(mesh.triangles) > target_tris:
        simp = mesh.simplify_quadric_decimation(target_number_of_triangles=target_tris)
        simp.remove_degenerate_triangles()
        simp.remove_unreferenced_vertices()
    else:
        simp = mesh

    if len(simp.triangles) == 0 or len(simp.vertices) == 0:
        return None

    simp.compute_vertex_normals()
    new_verts = np.asarray(simp.vertices, dtype=np.float32)
    new_norms = np.asarray(simp.vertex_normals, dtype=np.float32)
    # Normalize fallback in case of degenerate normals
    n_len = np.linalg.norm(new_norms, axis=1, keepdims=True)
    n_len = np.where(n_len < 1e-8, 1.0, n_len)
    new_norms = (new_norms / n_len).astype(np.float32)

    new_tris = np.asarray(simp.triangles, dtype=np.uint32).reshape(-1)

    new_uvs = None
    if orig_uvs is not None and len(orig_uvs) == len(orig_verts):
        tree = cKDTree(orig_verts.astype(np.float64))
        _, nn_idx = tree.query(new_verts.astype(np.float64))
        new_uvs = orig_uvs[nn_idx].astype(np.float32)

    return new_verts, new_norms, new_uvs, new_tris


class BinPacker:
    def __init__(self):
        self.buf = bytearray()
        self.buffer_views = []
        self.accessors = []

    def add_bytes(self, data: bytes, target: int | None = None) -> int:
        while len(self.buf) % 4 != 0:
            self.buf.append(0)
        off = len(self.buf)
        self.buf.extend(data)
        bv = {
            "buffer": 0,
            "byteOffset": off,
            "byteLength": len(data),
        }
        if target is not None:
            bv["target"] = target
        idx = len(self.buffer_views)
        self.buffer_views.append(bv)
        return idx

    def add_accessor(
        self,
        arr: np.ndarray,
        comp_type: int,
        acc_type: str,
        target: int | None,
        with_minmax: bool = False,
        normalized: bool = False,
    ) -> int:
        raw = np.ascontiguousarray(arr).tobytes()
        bv_idx = self.add_bytes(raw, target=target)
        acc = {
            "bufferView": bv_idx,
            "byteOffset": 0,
            "componentType": comp_type,
            "count": int(arr.shape[0]),
            "type": acc_type,
        }
        if normalized:
            acc["normalized"] = True
        if with_minmax and len(arr) > 0:
            mn = arr.min(axis=0).tolist()
            mx = arr.max(axis=0).tolist()
            if not isinstance(mn, list):
                mn = [mn]
                mx = [mx]
            acc["min"] = [float(x) for x in mn]
            acc["max"] = [float(x) for x in mx]
        idx = len(self.accessors)
        self.accessors.append(acc)
        return idx


def convert_to_lite(
    src_path: Path,
    dst_path: Path,
    ratio: float,
    min_prim_tris: int,
    downscale_tex: bool,
):
    gltf, old_bin = parse_glb(src_path)
    orig_tris_total = count_gltf_triangles(gltf)

    packer = BinPacker()
    kept_acc_map: dict[int, int] = {}

    def copy_old_accessor(old_idx: int, target: int | None = None) -> int:
        if old_idx in kept_acc_map:
            return kept_acc_map[old_idx]
        old_acc = gltf["accessors"][old_idx]
        arr = read_accessor(gltf, old_bin, old_idx)
        new_acc = json.loads(json.dumps(old_acc))
        new_acc.pop("sparse", None)
        if "bufferView" in old_acc:
            old_bv = gltf["bufferViews"][old_acc["bufferView"]]
            bv_target = target if target is not None else old_bv.get("target")
            raw = np.ascontiguousarray(arr).tobytes()
            new_bv_idx = packer.add_bytes(raw, target=bv_target)
            new_acc["bufferView"] = new_bv_idx
            new_acc["byteOffset"] = 0
        if new_acc.get("type") == "VEC3" and len(arr) > 0 and "min" in old_acc:
            new_acc["min"] = [float(x) for x in arr.min(axis=0).tolist()]
            new_acc["max"] = [float(x) for x in arr.max(axis=0).tolist()]
        new_idx = len(packer.accessors)
        packer.accessors.append(new_acc)
        kept_acc_map[old_idx] = new_idx
        return new_idx

    # 1. Re-pack images referenced via bufferView
    for img in gltf.get("images", []):
        if "bufferView" in img:
            bv = gltf["bufferViews"][img["bufferView"]]
            off = bv.get("byteOffset", 0)
            blen = bv["byteLength"]
            raw_img = old_bin[off : off + blen]
            mime = img.get("mimeType", "image/png")
            if downscale_tex:
                raw_img, mime = downscale_image_bytes(raw_img, mime, max_dim=512, jpeg_q=75)
                img["mimeType"] = mime
            img["bufferView"] = packer.add_bytes(raw_img, target=None)

    # 2. Re-pack animation sampler accessors (and skin inverseBindMatrices if any)
    for anim in gltf.get("animations", []):
        for samp in anim.get("samplers", []):
            if "input" in samp:
                samp["input"] = copy_old_accessor(samp["input"], target=None)
            if "output" in samp:
                samp["output"] = copy_old_accessor(samp["output"], target=None)
    for skin in gltf.get("skins", []):
        if "inverseBindMatrices" in skin:
            skin["inverseBindMatrices"] = copy_old_accessor(skin["inverseBindMatrices"], target=None)

    # 3. Process mesh primitives
    for mesh in gltf.get("meshes", []):
        for pr in mesh.get("primitives", []):
            mode = pr.get("mode", 4)
            attrs = pr.get("attributes", {})
            pos_idx = attrs.get("POSITION")
            if pos_idx is None:
                continue

            if "indices" in pr:
                idx_arr = read_accessor(gltf, old_bin, pr["indices"]).astype(np.uint32).reshape(-1)
            else:
                v_cnt = gltf["accessors"][pos_idx]["count"]
                idx_arr = np.arange(v_cnt, dtype=np.uint32)

            num_tris = len(idx_arr) // 3
            if mode == 4 and num_tris > min_prim_tris:
                orig_verts = read_accessor(gltf, old_bin, pos_idx).astype(np.float32)
                orig_tris = idx_arr[: num_tris * 3].reshape(-1, 3)
                uv_idx = attrs.get("TEXCOORD_0")
                orig_uvs = (
                    read_accessor(gltf, old_bin, uv_idx).astype(np.float32)
                    if uv_idx is not None
                    else None
                )
                target_tris = max(min_prim_tris, int(round(num_tris * ratio)))
                res = decimate_primitive(orig_verts, orig_tris, orig_uvs, target_tris)
                if res is not None:
                    new_verts, new_norms, new_uvs, new_tris = res
                    new_attrs = {}
                    new_attrs["POSITION"] = packer.add_accessor(
                        new_verts, 5126, "VEC3", target=34962, with_minmax=True
                    )
                    new_attrs["NORMAL"] = packer.add_accessor(
                        new_norms, 5126, "VEC3", target=34962, with_minmax=False
                    )
                    if new_uvs is not None:
                        new_attrs["TEXCOORD_0"] = packer.add_accessor(
                            new_uvs, 5126, "VEC2", target=34962, with_minmax=False
                        )
                    pr["attributes"] = new_attrs
                    if len(new_verts) < 65535:
                        pr["indices"] = packer.add_accessor(
                            new_tris.astype(np.uint16), 5123, "SCALAR", target=34963
                        )
                    else:
                        pr["indices"] = packer.add_accessor(
                            new_tris.astype(np.uint32), 5125, "SCALAR", target=34963
                        )
                    continue

            # Keep non-decimated primitive verbatim (copy accessors cleanly)
            new_attrs = {}
            for k, old_a in attrs.items():
                new_attrs[k] = copy_old_accessor(old_a, target=34962)
            pr["attributes"] = new_attrs
            if "indices" in pr:
                pr["indices"] = copy_old_accessor(pr["indices"], target=34963)

    gltf["accessors"] = packer.accessors
    gltf["bufferViews"] = packer.buffer_views
    gltf["buffers"] = [{"byteLength": len(packer.buf)}]

    write_glb(dst_path, gltf, bytes(packer.buf))
    lite_tris_total = count_gltf_triangles(gltf)
    src_mb = src_path.stat().st_size / (1024 * 1024)
    dst_mb = dst_path.stat().st_size / (1024 * 1024)
    return orig_tris_total, lite_tris_total, src_mb, dst_mb


def main():
    LITE_DIR.mkdir(parents=True, exist_ok=True)
    jobs = [
        ("rack_server_single.glb", "rack_server_single.glb", 0.25, 150, False),
        ("phonebank_web.glb", "phonebank_lite.glb", 0.28, 150, True),
        ("Battery_Box_Device.glb", "Battery_Box_Device.glb", 0.35, 150, True),
        ("rog_strix_g16.glb", "rog_strix_g16.glb", 0.35, 150, False),
        ("mini_pc.glb", "mini_pc.glb", 0.35, 150, False),
    ]
    for p in sorted(glob.glob(str(MODELS_DIR / "plug_*.glb")) + glob.glob(str(MODELS_DIR / "socket_*.glb"))):
        name = os.path.basename(p)
        jobs.append((name, name, 0.30, 120, False))

    total_orig_tris = 0
    total_lite_tris = 0
    total_orig_mb = 0.0
    total_lite_mb = 0.0

    print(f"{'Model':38s} | {'HD Tris':>9s} -> {'Lite Tris':>9s} | {'HD MB':>6s} -> {'Lite MB':>7s}")
    print("-" * 82)
    for src_name, dst_name, ratio, min_tris, down_tex in jobs:
        src = MODELS_DIR / src_name
        dst = LITE_DIR / dst_name
        ot, lt, omb, lmb = convert_to_lite(src, dst, ratio, min_tris, down_tex)
        total_orig_tris += ot
        total_lite_tris += lt
        total_orig_mb += omb
        total_lite_mb += lmb
        print(f"{dst_name:38s} | {ot:9,d} -> {lt:9,d} | {omb:6.2f} -> {lmb:7.2f}")

    pct_tris = (1.0 - (total_lite_tris / max(1, total_orig_tris))) * 100.0
    print("-" * 82)
    print(
        f"{'TOTAL':38s} | {total_orig_tris:9,d} -> {total_lite_tris:9,d} | {total_orig_mb:6.2f} -> {total_lite_mb:7.2f} (-{pct_tris:.1f}% tris)"
    )


if __name__ == "__main__":
    main()
