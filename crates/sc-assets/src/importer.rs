use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fmt;
use std::io::Cursor;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone)]
pub struct AssetBudget {
    pub max_upload_bytes: usize,
    pub max_triangles: usize,
    pub max_nodes: usize,
}

impl Default for AssetBudget {
    fn default() -> Self {
        Self {
            max_upload_bytes: 50 * 1024 * 1024, // 50 MB
            max_triangles: 500_000,
            max_nodes: 2_000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ImportReport {
    pub format: String,
    pub node_count: usize,
    pub triangle_count: usize,
    pub texture_count: usize,
    pub unit: String,
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
    pub node_names: Vec<String>,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ImportedAsset {
    pub glb_bytes: Vec<u8>,
    pub report: ImportReport,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetError {
    TooLarge { size: usize, max: usize },
    UnsupportedFormat(String),
    InvalidGlb(String),
    InvalidObj(String),
    FbxWorkerUnavailable(String),
    FbxConversionFailed(String),
    BudgetExceeded(String),
}

impl fmt::Display for AssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { size, max } => {
                write!(f, "Ukuran file {} bytes melebihi batas {} bytes", size, max)
            }
            Self::UnsupportedFormat(ext) => write!(f, "Format aset '{}' tidak didukung", ext),
            Self::InvalidGlb(msg) => write!(f, "GLB tidak valid: {}", msg),
            Self::InvalidObj(msg) => write!(f, "OBJ tidak valid: {}", msg),
            Self::FbxWorkerUnavailable(msg) => write!(f, "Worker FBX tidak tersedia: {}", msg),
            Self::FbxConversionFailed(msg) => write!(f, "Konversi FBX gagal: {}", msg),
            Self::BudgetExceeded(msg) => write!(f, "Anggaran aset terlampaui: {}", msg),
        }
    }
}

pub fn import_asset_bytes(
    filename: &str,
    bytes: &[u8],
    blender_bin: Option<&Path>,
    budget: &AssetBudget,
) -> Result<ImportedAsset, AssetError> {
    if bytes.len() > budget.max_upload_bytes {
        return Err(AssetError::TooLarge {
            size: bytes.len(),
            max: budget.max_upload_bytes,
        });
    }

    let ext = Path::new(filename)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ext.as_str() {
        "glb" | "gltf" => import_glb(bytes, &ext, budget),
        "obj" => import_obj(bytes, budget),
        "fbx" => import_fbx_bytes(bytes, blender_bin, budget),
        other => Err(AssetError::UnsupportedFormat(other.to_string())),
    }
}

pub fn import_glb(
    bytes: &[u8],
    format_label: &str,
    budget: &AssetBudget,
) -> Result<ImportedAsset, AssetError> {
    let gltf = gltf::Gltf::from_slice(bytes)
        .map_err(|e| AssetError::InvalidGlb(format!("Gagal parse glTF/GLB: {}", e)))?;

    let mut node_names = Vec::new();
    let mut node_count = 0usize;
    for node in gltf.nodes() {
        node_count += 1;
        if let Some(name) = node.name() {
            node_names.push(name.to_string());
        }
    }

    if node_count > budget.max_nodes {
        return Err(AssetError::BudgetExceeded(format!(
            "Jumlah node {} melebihi batas {}",
            node_count, budget.max_nodes
        )));
    }

    let mut triangle_count = 0usize;
    let mut issues = Vec::new();
    let mut bbox_min = [f32::INFINITY; 3];
    let mut bbox_max = [f32::NEG_INFINITY; 3];
    let mut has_bounds = false;

    for mesh in gltf.meshes() {
        for prim in mesh.primitives() {
            let Some(pos_acc) = prim.get(&gltf::Semantic::Positions) else {
                issues.push(format!(
                    "Mesh '{}' punya primitif tanpa POSITION",
                    mesh.name().unwrap_or("unnamed")
                ));
                continue;
            };
            if pos_acc.count() == 0 {
                issues.push(format!(
                    "Mesh '{}' punya primitif nol vertex",
                    mesh.name().unwrap_or("unnamed")
                ));
                continue;
            }

            if let (Some(min_v), Some(max_v)) = (pos_acc.min(), pos_acc.max()) {
                if let (Some(min_arr), Some(max_arr)) = (min_v.as_array(), max_v.as_array()) {
                    if min_arr.len() == 3 && max_arr.len() == 3 {
                        for i in 0..3 {
                            let lo = min_arr[i].as_f64().unwrap_or(0.0) as f32;
                            let hi = max_arr[i].as_f64().unwrap_or(0.0) as f32;
                            bbox_min[i] = bbox_min[i].min(lo);
                            bbox_max[i] = bbox_max[i].max(hi);
                        }
                        has_bounds = true;
                    }
                }
            }

            let idx_count = prim
                .indices()
                .map(|a| a.count())
                .unwrap_or_else(|| pos_acc.count());
            triangle_count += idx_count / 3;
        }
    }

    if triangle_count > budget.max_triangles {
        return Err(AssetError::BudgetExceeded(format!(
            "Jumlah segitiga {} melebihi batas {}",
            triangle_count, budget.max_triangles
        )));
    }

    if !has_bounds {
        bbox_min = [0.0, 0.0, 0.0];
        bbox_max = [0.0, 0.0, 0.0];
    }

    let texture_count = gltf.textures().count();

    Ok(ImportedAsset {
        glb_bytes: bytes.to_vec(),
        report: ImportReport {
            format: format_label.to_string(),
            node_count,
            triangle_count,
            texture_count,
            unit: "m".to_string(),
            bbox_min,
            bbox_max,
            node_names,
            issues,
        },
    })
}

pub fn import_obj(bytes: &[u8], budget: &AssetBudget) -> Result<ImportedAsset, AssetError> {
    let mut reader = Cursor::new(bytes);
    let opts = tobj::LoadOptions {
        single_index: true,
        triangulate: true,
        ..Default::default()
    };
    let (models, _) = tobj::load_obj_buf(&mut reader, &opts, |_| {
        Ok((Vec::new(), Default::default()))
    })
    .map_err(|e| AssetError::InvalidObj(format!("{}", e)))?;

    if models.is_empty() {
        return Err(AssetError::InvalidObj("OBJ tidak memiliki mesh".into()));
    }

    let mut bin_buf: Vec<u8> = Vec::new();
    let mut buffer_views = Vec::new();
    let mut accessors = Vec::new();
    let mut meshes = Vec::new();
    let mut nodes = Vec::new();
    let mut scene_nodes = Vec::new();

    for (idx, m) in models.iter().enumerate() {
        let mesh = &m.mesh;
        if mesh.positions.is_empty() || mesh.indices.is_empty() {
            continue;
        }

        // Pad to 4 bytes
        while bin_buf.len() % 4 != 0 {
            bin_buf.push(0);
        }

        let pos_offset = bin_buf.len();
        let mut min_p = [f32::INFINITY; 3];
        let mut max_p = [f32::NEG_INFINITY; 3];
        for chunk in mesh.positions.chunks_exact(3) {
            for k in 0..3 {
                min_p[k] = min_p[k].min(chunk[k]);
                max_p[k] = max_p[k].max(chunk[k]);
                bin_buf.extend_from_slice(&chunk[k].to_le_bytes());
            }
        }
        let pos_len = bin_buf.len() - pos_offset;
        let pos_bv_idx = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": pos_offset,
            "byteLength": pos_len,
            "target": 34962
        }));
        let pos_acc_idx = accessors.len();
        accessors.push(json!({
            "bufferView": pos_bv_idx,
            "componentType": 5126,
            "count": mesh.positions.len() / 3,
            "type": "VEC3",
            "min": min_p,
            "max": max_p
        }));

        // Indices
        let idx_offset = bin_buf.len();
        for &i in &mesh.indices {
            bin_buf.extend_from_slice(&i.to_le_bytes());
        }
        let idx_len = bin_buf.len() - idx_offset;
        let idx_bv_idx = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": idx_offset,
            "byteLength": idx_len,
            "target": 34963
        }));
        let idx_acc_idx = accessors.len();
        accessors.push(json!({
            "bufferView": idx_bv_idx,
            "componentType": 5125,
            "count": mesh.indices.len(),
            "type": "SCALAR"
        }));

        let mesh_idx = meshes.len();
        let node_name = if m.name.trim().is_empty() {
            format!("obj_mesh_{}", idx)
        } else {
            m.name.clone()
        };
        meshes.push(json!({
            "name": node_name,
            "primitives": [{
                "attributes": { "POSITION": pos_acc_idx },
                "indices": idx_acc_idx
            }]
        }));
        let node_idx = nodes.len();
        nodes.push(json!({
            "name": node_name,
            "mesh": mesh_idx
        }));
        scene_nodes.push(node_idx);
    }

    if meshes.is_empty() {
        return Err(AssetError::InvalidObj("Semua mesh di OBJ kosong".into()));
    }

    while bin_buf.len() % 4 != 0 {
        bin_buf.push(0);
    }

    let gltf_json = json!({
        "asset": { "version": "2.0", "generator": "sc-assets-obj" },
        "scene": 0,
        "scenes": [{ "nodes": scene_nodes }],
        "nodes": nodes,
        "meshes": meshes,
        "accessors": accessors,
        "bufferViews": buffer_views,
        "buffers": [{ "byteLength": bin_buf.len() }]
    });

    let mut json_bytes = serde_json::to_vec(&gltf_json)
        .map_err(|e| AssetError::InvalidObj(e.to_string()))?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin_buf.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    // JSON chunk
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    glb.extend_from_slice(&json_bytes);
    // BIN chunk
    glb.extend_from_slice(&(bin_buf.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E4942u32.to_le_bytes());
    glb.extend_from_slice(&bin_buf);

    import_glb(&glb, "obj->glb", budget)
}

fn import_fbx_bytes(
    bytes: &[u8],
    blender_bin: Option<&Path>,
    budget: &AssetBudget,
) -> Result<ImportedAsset, AssetError> {
    let Some(blender) = blender_bin else {
        return Err(AssetError::FbxWorkerUnavailable(
            "Path Blender headless belum dikonfigurasi".into(),
        ));
    };
    if !blender.exists() {
        return Err(AssetError::FbxWorkerUnavailable(format!(
            "Blender binary '{}' tidak ditemukan",
            blender.display()
        )));
    }

    let tmp_dir = std::env::temp_dir().join(format!("sc_fbx_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp_dir);
    let in_fbx = tmp_dir.join("input.fbx");
    let out_glb = tmp_dir.join("output.glb");
    std::fs::write(&in_fbx, bytes)
        .map_err(|e| AssetError::FbxConversionFailed(e.to_string()))?;

    let py_script = format!(
        "import bpy; bpy.ops.wm.read_factory_settings(use_empty=True); \
         bpy.ops.import_scene.fbx(filepath=r'{}'); \
         bpy.ops.export_scene.gltf(filepath=r'{}', export_format='GLB', export_yup=True)",
        in_fbx.display(),
        out_glb.display()
    );

    let out = Command::new(blender)
        .args(["-b", "--python-expr", &py_script])
        .output()
        .map_err(|e| AssetError::FbxConversionFailed(e.to_string()))?;

    if !out.status.success() || !out_glb.exists() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let _ = std::fs::remove_dir_all(&tmp_dir);
        return Err(AssetError::FbxConversionFailed(stderr.into_owned()));
    }

    let glb_bytes =
        std::fs::read(&out_glb).map_err(|e| AssetError::FbxConversionFailed(e.to_string()))?;
    let _ = std::fs::remove_dir_all(&tmp_dir);
    import_glb(&glb_bytes, "fbx->glb", budget)
}
