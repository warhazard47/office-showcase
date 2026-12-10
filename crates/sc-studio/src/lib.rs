use sc_assets::{
    import_asset_bytes, AssetBudget, AssetError, ImportReport, ModuleRegistry, PackageSummary,
};
use sc_core::{CoreWorld, PortAddr, PortState};
use sc_schema::manifest::GotoAction;
use sc_schema::{
    validate_manifest, ActionDef, BehaviorDef, CableEndDef, Catalog, InspectDef, ModuleKind,
    ModuleManifest, PortDef, PortGender, PortRole, SpecItem, StateDef, TransitionDef,
    SCHEMA_MODULE_V1,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LintSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintIssue {
    pub severity: LintSeverity,
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StudioProject {
    pub manifest: ModuleManifest,
    pub imported_glb: Option<Vec<u8>>,
    pub report: Option<ImportReport>,
    pub selected_node: Option<String>,
}

impl StudioProject {
    pub fn new_empty(catalog_version: &str) -> Self {
        let mut states = BTreeMap::new();
        states.insert(
            "off".to_string(),
            StateDef {
                on_enter: vec![],
                on: vec![TransitionDef {
                    event: "ui.click:power_btn".to_string(),
                    when: None,
                    actions: vec![ActionDef::Goto(GotoAction {
                        goto: "on".to_string(),
                    })],
                }],
            },
        );
        states.insert(
            "on".to_string(),
            StateDef {
                on_enter: vec![],
                on: vec![TransitionDef {
                    event: "ui.click:power_btn".to_string(),
                    when: None,
                    actions: vec![ActionDef::Goto(GotoAction {
                        goto: "off".to_string(),
                    })],
                }],
            },
        );

        Self {
            manifest: ModuleManifest {
                schema: SCHEMA_MODULE_V1.to_string(),
                catalog: catalog_version.to_string(),
                id: "new_device".to_string(),
                name: "New Modular Device".to_string(),
                version: "1.0.0".to_string(),
                kind: ModuleKind::Module,
                model: Some("model.glb".to_string()),
                unit: Some("m".to_string()),
                up: Some("Y".to_string()),
                scale: None,
                offset: None,
                ports: vec![],
                routes: vec![],
                ends: vec![],
                length: None,
                radius: None,
                surfaces: vec![],
                buttons: vec![],
                parts: vec![],
                behavior: Some(BehaviorDef {
                    vars: BTreeMap::new(),
                    initial: "off".to_string(),
                    states,
                }),
                inspect: Some(InspectDef {
                    title: "New Modular Device".to_string(),
                    specs: vec![SpecItem {
                        label: "Display".to_string(),
                        value: None, // null bila kosong (Aturan 1.5)
                    }],
                    parts: vec![],
                }),
            },
            imported_glb: None,
            report: None,
            selected_node: None,
        }
    }

    pub fn upload_asset(
        &mut self,
        filename: &str,
        bytes: &[u8],
        blender_bin: Option<&Path>,
    ) -> Result<&ImportReport, String> {
        let imported = import_asset_bytes(filename, bytes, blender_bin, &AssetBudget::default())
            .map_err(|e| e.to_string())?;
        self.selected_node = imported.report.node_names.first().cloned();
        self.imported_glb = Some(imported.glb_bytes);
        self.report = Some(imported.report);
        Ok(self.report.as_ref().unwrap())
    }

    pub fn add_port(
        &mut self,
        id: impl Into<String>,
        node: Option<String>,
        connector: impl Into<String>,
        gender: PortGender,
        role: PortRole,
        insert_depth: f32,
    ) {
        self.manifest.ports.push(PortDef {
            id: id.into(),
            node,
            position: Some([0.0, 0.04, 0.05]),
            normal: Some([0.0, 0.0, 1.0]),
            connector: connector.into(),
            gender,
            role,
            insert_depth: Some(insert_depth),
            snap_radius: Some(0.08),
            requires_state: None,
        });
    }
}

/// Lint menyeluruh sesuai Bagian 7.1 langkah 7:
/// skema, konektor di katalog, node hilang di GLB, state tidak terjangkau.
pub fn lint_project(project: &StudioProject, catalog: &Catalog) -> Vec<LintIssue> {
    let mut issues = Vec::new();

    if let Err(errs) = validate_manifest(&project.manifest, catalog) {
        for e in errs {
            issues.push(LintIssue {
                severity: LintSeverity::Error,
                path: e.path,
                message: e.message,
            });
        }
    }

    if project.imported_glb.is_none() && project.manifest.kind == ModuleKind::Module {
        issues.push(LintIssue {
            severity: LintSeverity::Error,
            path: "model".to_string(),
            message: "Belum ada file model GLB/OBJ/FBX yang diunggah".to_string(),
        });
    }

    if let Some(ref rep) = project.report {
        let node_set: HashSet<&str> = rep.node_names.iter().map(String::as_str).collect();
        for (i, p) in project.manifest.ports.iter().enumerate() {
            if let Some(ref n) = p.node {
                if !node_set.contains(n.as_str()) {
                    issues.push(LintIssue {
                        severity: LintSeverity::Error,
                        path: format!("ports[{}].node", i),
                        message: format!("Node '{}' tidak ditemukan di model GLB", n),
                    });
                }
            }
        }

        for (i, part) in project.manifest.parts.iter().enumerate() {
            match part {
                sc_schema::PartDef::Hinge { node, grab, .. } => {
                    if !node_set.contains(node.as_str()) {
                        issues.push(LintIssue {
                            severity: LintSeverity::Error,
                            path: format!("parts[{}].node", i),
                            message: format!("Node hinge '{}' tidak ditemukan di model GLB", node),
                        });
                    }
                    for (gi, g) in grab.iter().enumerate() {
                        if !node_set.contains(g.as_str()) {
                            issues.push(LintIssue {
                                severity: LintSeverity::Error,
                                path: format!("parts[{}].grab[{}]", i, gi),
                                message: format!("Node grab '{}' tidak ditemukan di model GLB", g),
                            });
                        }
                    }
                }
                sc_schema::PartDef::Press { node_prefix, .. } => {
                    if !rep.node_names.iter().any(|n| n.starts_with(node_prefix.as_str())) {
                        issues.push(LintIssue {
                            severity: LintSeverity::Error,
                            path: format!("parts[{}].node_prefix", i),
                            message: format!(
                                "Tidak ada node dengan awalan '{}' di model GLB",
                                node_prefix
                            ),
                        });
                    }
                }
            }
        }
    }

    // Cek unreachable state di behavior state machine
    if let Some(ref beh) = project.manifest.behavior {
        if beh.states.contains_key(&beh.initial) {
            let mut visited = HashSet::new();
            let mut q = VecDeque::new();
            visited.insert(beh.initial.clone());
            q.push_back(beh.initial.clone());

            while let Some(st) = q.pop_front() {
                if let Some(sdef) = beh.states.get(&st) {
                    for tr in &sdef.on {
                        for act in &tr.actions {
                            if let ActionDef::Goto(g) = act {
                                if beh.states.contains_key(&g.goto) && visited.insert(g.goto.clone())
                                {
                                    q.push_back(g.goto.clone());
                                }
                            }
                        }
                    }
                }
            }

            for state_name in beh.states.keys() {
                if !visited.contains(state_name) {
                    issues.push(LintIssue {
                        severity: LintSeverity::Warning,
                        path: format!("behavior.states.{}", state_name),
                        message: format!("State '{}' tidak terjangkau dari '{}'", state_name, beh.initial),
                    });
                }
            }
        }
    }

    issues
}

/// Bangun scene Sandbox (Bagian 7.1 langkah 8):
/// module user + colokan dinding + mini PC + kabel uji (usb_a, usb_c, rj45, ac_tactical).
pub fn build_sandbox_world(
    project: &StudioProject,
    catalog: &Catalog,
) -> Result<CoreWorld, String> {
    let issues = lint_project(project, catalog);
    if let Some(err) = issues.iter().find(|i| i.severity == LintSeverity::Error) {
        return Err(format!("Lint error [{}]: {}", err.path, err.message));
    }

    let mut world = CoreWorld::new(catalog.clone());

    let wall_m: ModuleManifest = serde_json::from_str(include_str!(
        "../../../examples/wall_outlet.manifest.json"
    ))
    .map_err(|e| e.to_string())?;
    let pc_m: ModuleManifest = serde_json::from_str(include_str!(
        "../../../examples/mini_pc.manifest.json"
    ))
    .map_err(|e| e.to_string())?;

    world.register_manifest(wall_m);
    world.register_manifest(pc_m);
    world.register_manifest(project.manifest.clone());

    // Daftarkan kabel uji untuk setiap konektor katalog
    for conn in &catalog.connectors {
        let mut cable_m = ModuleManifest {
            schema: SCHEMA_MODULE_V1.into(),
            catalog: catalog.version.clone(),
            id: format!("test_cable_{}", conn.id),
            name: format!("Kabel Uji {}", conn.label),
            version: "1.0.0".into(),
            kind: ModuleKind::Cable,
            model: None,
            unit: Some("m".into()),
            up: Some("Y".into()),
            scale: None,
            offset: None,
            ports: vec![],
            routes: vec![],
            ends: vec![
                CableEndDef {
                    id: Some("end_a".into()),
                    connector: conn.id.clone(),
                    gender: PortGender::Plug,
                    plug_model: None,
                    insert_depth: Some(0.02),
                },
                CableEndDef {
                    id: Some("end_b".into()),
                    connector: conn.id.clone(),
                    gender: PortGender::Plug,
                    plug_model: None,
                    insert_depth: Some(0.02),
                },
            ],
            length: Some(0.6),
            radius: Some(0.004),
            surfaces: vec![],
            buttons: vec![],
            parts: vec![],
            behavior: None,
            inspect: None,
        };
        cable_m.unit = Some("m".into());
        let cid = cable_m.id.clone();
        world.register_manifest(cable_m);
        world
            .spawn(format!("cable_{}", conn.id), &cid)
            .map_err(|e| e.to_string())?;
    }

    world.spawn("wall", "wall_outlet").map_err(|e| e.to_string())?;
    world.spawn("pc", "mini_pc").map_err(|e| e.to_string())?;
    world.set_state("pc", "on");
    world
        .spawn("subject", &project.manifest.id)
        .map_err(|e| e.to_string())?;

    Ok(world)
}

/// Uji colok kabel yang ada di Sandbox ke salah satu port module yang baru dibuat.
pub fn test_plug_in_sandbox(
    world: &mut CoreWorld,
    connector_id: &str,
    subject_port_id: &str,
) -> Result<PortState, String> {
    let cable_id = format!("cable_{}", connector_id);
    let end_a = PortAddr::new(&cable_id, "end_a");
    let end_b = PortAddr::new(&cable_id, "end_b");

    // Hubungkan ujung A ke partner uji (Mini PC / Power Source Hub) bila cocok
    match connector_id {
        "usb_a" => {
            world
                .connect(end_a, PortAddr::new("pc", "usb1"))
                .map_err(|e| e.to_string())?;
        }
        "usb_c" => {
            let subj_role = world
                .instances
                .get("subject")
                .and_then(|i| i.ports.get(subject_port_id))
                .map(|p| p.role);
            if subj_role == Some(PortRole::Sink) {
                world
                    .connect(end_a, PortAddr::new("wall", "usbc_pd_out"))
                    .map_err(|e| e.to_string())?;
            }
        }
        "rj45" => {
            world
                .connect(end_a, PortAddr::new("pc", "lan"))
                .map_err(|e| e.to_string())?;
        }
        "ac_tactical" => {
            world
                .connect(end_a, PortAddr::new("wall", "ac_out"))
                .map_err(|e| e.to_string())?;
        }
        "ac_iec" => {
            world
                .connect(end_a, PortAddr::new("wall", "iec_out"))
                .map_err(|e| e.to_string())?;
        }
        "ac_iec_c8" => {
            world
                .connect(end_a, PortAddr::new("wall", "c8_out"))
                .map_err(|e| e.to_string())?;
        }
        _ => {}
    }

    world
        .connect(end_b, PortAddr::new("subject", subject_port_id))
        .map_err(|e| e.to_string())?;

    Ok(world
        .port_state("subject", subject_port_id)
        .unwrap_or(PortState::Disconnected))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelUnit {
    Mm,
    Cm,
    M,
    Inch,
}

impl ModelUnit {
    pub fn guess_from_max_dim(max_dim: f32) -> Self {
        if max_dim > 50.0 {
            Self::Mm
        } else if max_dim > 3.0 {
            Self::Cm
        } else {
            Self::M
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::M => "m",
            Self::Inch => "inch",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AutoFitResult {
    pub scale: f32,
    pub offset: [f32; 3],
    pub size_m: [f32; 3],
    pub warning: Option<String>,
}

/// Hitung scale uniform agar sisi terpanjang = target_cm, dan pivot di tengah-bawah (center X/Z, min Y = 0).
pub fn compute_auto_fit(
    bbox_min: [f32; 3],
    bbox_max: [f32; 3],
    target_cm: f32,
) -> Result<AutoFitResult, String> {
    for i in 0..3 {
        if !bbox_min[i].is_finite() || !bbox_max[i].is_finite() {
            return Err("AABB mengandung NaN/Infinity, objek ditolak.".to_string());
        }
    }
    let dx = (bbox_max[0] - bbox_min[0]).abs();
    let dy = (bbox_max[1] - bbox_min[1]).abs();
    let dz = (bbox_max[2] - bbox_min[2]).abs();
    let max_d = dx.max(dy).max(dz);
    if max_d < 1e-6 {
        return Err("AABB objek nol (kosong), objek ditolak.".to_string());
    }
    let target_m = (target_cm.max(0.5)) / 100.0;
    let scale = target_m / max_d;
    let cx = (bbox_min[0] + bbox_max[0]) * 0.5;
    let cz = (bbox_min[2] + bbox_max[2]) * 0.5;
    let offset = [-cx * scale, -bbox_min[1] * scale, -cz * scale];
    let warning = if scale > 1000.0 || scale < 0.001 {
        Some(format!(
            "Peringatan: scale hasil ({:.5}x) di luar rentang normal (0.001x..1000x).",
            scale
        ))
    } else {
        None
    };
    Ok(AutoFitResult {
        scale,
        offset,
        size_m: [dx * scale, dy * scale, dz * scale],
        warning,
    })
}

/// Cari posisi [x, z] bebas overlap dengan jarak aman 5cm (0.05m) sepanjang +X, lalu baris baru +Z.
pub fn compute_auto_place(
    existing_xz_aabbs: &[([f32; 2], [f32; 2])],
    new_size_xz: [f32; 2],
) -> [f32; 2] {
    let gap = 0.05f32;
    let half_w = new_size_xz[0] * 0.5;
    let half_d = new_size_xz[1] * 0.5;
    let start_x = existing_xz_aabbs
        .iter()
        .map(|(_, mx)| mx[0])
        .fold(0.45f32, f32::max)
        + gap
        + half_w;

    let mut x = start_x;
    let mut z = 0.06f32;
    for _ in 0..24 {
        let nmin = [x - half_w, z - half_d];
        let nmax = [x + half_w, z + half_d];
        let overlaps = existing_xz_aabbs.iter().any(|(emin, emax)| {
            nmin[0] < emax[0] + gap
                && nmax[0] > emin[0] - gap
                && nmin[1] < emax[1] + gap
                && nmax[1] > emin[1] - gap
        });
        if !overlaps {
            return [x, z];
        }
        x += new_size_xz[0] + gap;
        if x > 1.35 {
            x = -0.55;
            z += new_size_xz[1] + gap;
        }
    }
    [x, z]
}

pub fn publish_project(
    project: &StudioProject,
    registry: &ModuleRegistry,
    catalog: &Catalog,
) -> Result<PackageSummary, String> {
    let glb_bytes = project
        .imported_glb
        .as_deref()
        .ok_or_else(|| "Model GLB belum tersedia untuk publish".to_string())?;
    let manifest_json =
        serde_json::to_string_pretty(&project.manifest).map_err(|e| e.to_string())?;
    registry
        .publish(&manifest_json, glb_bytes, catalog, &AssetBudget::default())
        .map_err(|e| e.to_string())
}

#[derive(Debug, Clone, PartialEq)]
pub struct PreviewTri {
    pub pts: [[f32; 3]; 3],
    pub normal: [f32; 3],
    pub node_name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PreviewMesh {
    pub tris: Vec<PreviewTri>,
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
}

impl PreviewMesh {
    pub fn from_box(center: [f32; 3], half: [f32; 3], node_name: &str) -> Self {
        let [cx, cy, cz] = center;
        let [hx, hy, hz] = half;
        let p = [
            [cx - hx, cy - hy, cz - hz],
            [cx + hx, cy - hy, cz - hz],
            [cx + hx, cy + hy, cz - hz],
            [cx - hx, cy + hy, cz - hz],
            [cx - hx, cy - hy, cz + hz],
            [cx + hx, cy - hy, cz + hz],
            [cx + hx, cy + hy, cz + hz],
            [cx - hx, cy + hy, cz + hz],
        ];
        let faces: [([usize; 3], [f32; 3]); 12] = [
            ([0, 2, 1], [0.0, 0.0, -1.0]), ([0, 3, 2], [0.0, 0.0, -1.0]),
            ([4, 5, 6], [0.0, 0.0, 1.0]),  ([4, 6, 7], [0.0, 0.0, 1.0]),
            ([0, 1, 5], [0.0, -1.0, 0.0]), ([0, 5, 4], [0.0, -1.0, 0.0]),
            ([3, 7, 6], [0.0, 1.0, 0.0]),  ([3, 6, 2], [0.0, 1.0, 0.0]),
            ([0, 4, 7], [-1.0, 0.0, 0.0]), ([0, 7, 3], [-1.0, 0.0, 0.0]),
            ([1, 2, 6], [1.0, 0.0, 0.0]),  ([1, 6, 5], [1.0, 0.0, 0.0]),
        ];
        let tris = faces
            .into_iter()
            .map(|([a, b, c], n)| PreviewTri {
                pts: [p[a], p[b], p[c]],
                normal: n,
                node_name: node_name.to_string(),
            })
            .collect();
        Self {
            tris,
            bbox_min: [cx - hx, cy - hy, cz - hz],
            bbox_max: [cx + hx, cy + hy, cz + hz],
        }
    }

    pub fn from_glb(bytes: &[u8]) -> Option<Self> {
        let (doc, buffers, _) = gltf::import_slice(bytes).ok()?;
        let mut tris = Vec::new();
        let mut bbox_min = [f32::INFINITY; 3];
        let mut bbox_max = [f32::NEG_INFINITY; 3];

        let identity = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];

        for scene in doc.scenes() {
            for node in scene.nodes() {
                collect_node_tris(&node, identity, &buffers, &mut tris, &mut bbox_min, &mut bbox_max);
            }
        }
        if tris.is_empty() {
            return None;
        }
        Some(Self {
            tris,
            bbox_min,
            bbox_max,
        })
    }

    pub fn center(&self) -> [f32; 3] {
        [
            (self.bbox_min[0] + self.bbox_max[0]) * 0.5,
            (self.bbox_min[1] + self.bbox_max[1]) * 0.5,
            (self.bbox_min[2] + self.bbox_max[2]) * 0.5,
        ]
    }

    pub fn radius(&self) -> f32 {
        let dx = self.bbox_max[0] - self.bbox_min[0];
        let dy = self.bbox_max[1] - self.bbox_min[1];
        let dz = self.bbox_max[2] - self.bbox_min[2];
        ((dx * dx + dy * dy + dz * dz).sqrt() * 0.5).max(0.01)
    }
}

pub fn mul_mat4(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0f32; 4]; 4];
    for c in 0..4 {
        for r in 0..4 {
            out[c][r] = a[0][r] * b[c][0]
                + a[1][r] * b[c][1]
                + a[2][r] * b[c][2]
                + a[3][r] * b[c][3];
        }
    }
    out
}

pub fn transform_point(m: &[[f32; 4]; 4], p: [f32; 3]) -> [f32; 3] {
    let w = m[0][3] * p[0] + m[1][3] * p[1] + m[2][3] * p[2] + m[3][3];
    let inv_w = if w.abs() > 1e-6 { 1.0 / w } else { 1.0 };
    [
        (m[0][0] * p[0] + m[1][0] * p[1] + m[2][0] * p[2] + m[3][0]) * inv_w,
        (m[0][1] * p[0] + m[1][1] * p[1] + m[2][1] * p[2] + m[3][1]) * inv_w,
        (m[0][2] * p[0] + m[1][2] * p[1] + m[2][2] * p[2] + m[3][2]) * inv_w,
    ]
}

pub fn tri_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let ux = b[0] - a[0];
    let uy = b[1] - a[1];
    let uz = b[2] - a[2];
    let vx = c[0] - a[0];
    let vy = c[1] - a[1];
    let vz = c[2] - a[2];
    let nx = uy * vz - uz * vy;
    let ny = uz * vx - ux * vz;
    let nz = ux * vy - uy * vx;
    let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
    [nx / len, ny / len, nz / len]
}

pub fn collect_node_tris(
    node: &gltf::Node,
    parent_mat: [[f32; 4]; 4],
    buffers: &[gltf::buffer::Data],
    out: &mut Vec<PreviewTri>,
    bbox_min: &mut [f32; 3],
    bbox_max: &mut [f32; 3],
) {
    let world_mat = mul_mat4(parent_mat, node.transform().matrix());
    let node_name = node
        .name()
        .map(str::to_string)
        .unwrap_or_else(|| format!("node_{}", node.index()));

    if let Some(mesh) = node.mesh() {
        for prim in mesh.primitives() {
            let reader = prim.reader(|buf| buffers.get(buf.index()).map(|b| b.0.as_slice()));
            let Some(pos_iter) = reader.read_positions() else {
                continue;
            };
            let positions: Vec<[f32; 3]> = pos_iter.map(|p| transform_point(&world_mat, p)).collect();
            if positions.len() < 3 {
                continue;
            }

            let indices: Vec<u32> = reader
                .read_indices()
                .map(|idx| idx.into_u32().collect())
                .unwrap_or_else(|| (0..positions.len() as u32).collect());

            for chunk in indices.chunks_exact(3) {
                let i0 = chunk[0] as usize;
                let i1 = chunk[1] as usize;
                let i2 = chunk[2] as usize;
                if i0 >= positions.len() || i1 >= positions.len() || i2 >= positions.len() {
                    continue;
                }
                let p0 = positions[i0];
                let p1 = positions[i1];
                let p2 = positions[i2];
                let nrm = tri_normal(p0, p1, p2);

                for p in [p0, p1, p2] {
                    for k in 0..3 {
                        bbox_min[k] = bbox_min[k].min(p[k]);
                        bbox_max[k] = bbox_max[k].max(p[k]);
                    }
                }

                out.push(PreviewTri {
                    pts: [p0, p1, p2],
                    normal: nrm,
                    node_name: node_name.clone(),
                });
            }
        }
    }

    for child in node.children() {
        collect_node_tris(&child, world_mat, buffers, out, bbox_min, bbox_max);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneObject {
    pub id: String,
    pub label: String,
    pub manifest: ModuleManifest,
    pub glb_bytes: Option<Vec<u8>>,
    pub mesh: Option<PreviewMesh>,
    pub world_pos: [f32; 3],
    pub scale: f32,
    pub is_builtin: bool,
    pub has_override: bool,
    pub visible: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    pub objects: Vec<SceneObject>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    pub object_id: Option<String>,
    pub port_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct StudioConfig {
    pub blender_path: Option<String>,
}

impl StudioConfig {
    pub fn load_from_dir(dir: &Path) -> Self {
        let cfg_path = dir.join("studio_config.json");
        if let Ok(bytes) = std::fs::read(&cfg_path) {
            if let Ok(cfg) = serde_json::from_slice::<StudioConfig>(&bytes) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save_to_dir(&self, dir: &Path) -> Result<(), String> {
        let _ = std::fs::create_dir_all(dir);
        let cfg_path = dir.join("studio_config.json");
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&cfg_path, bytes).map_err(|e| e.to_string())
    }
}

pub fn detect_blender_path(configured_path: Option<&str>) -> Option<PathBuf> {
    // 1. Explicitly configured path from config
    if let Some(p_str) = configured_path {
        let p = PathBuf::from(p_str.trim());
        if !p.as_os_str().is_empty() && p.is_file() {
            return Some(p);
        }
    }

    // 2. Environment variable BLENDER_PATH
    if let Ok(env_val) = std::env::var("BLENDER_PATH") {
        let p = PathBuf::from(env_val.trim());
        if !p.as_os_str().is_empty() && p.is_file() {
            return Some(p);
        }
    }

    // 3. System PATH
    if let Ok(path_var) = std::env::var("PATH") {
        for entry in std::env::split_paths(&path_var) {
            let exe = entry.join("blender.exe");
            if exe.is_file() {
                return Some(exe);
            }
            let bin = entry.join("blender");
            if bin.is_file() {
                return Some(bin);
            }
        }
    }

    // 4. Standard Windows install path: C:\Program Files\Blender Foundation\Blender *\blender.exe
    let prog_files_candidates = [
        r"C:\Program Files\Blender Foundation",
        r"C:\Program Files (x86)\Blender Foundation",
    ];
    for base in prog_files_candidates {
        let base_path = Path::new(base);
        if base_path.is_dir() {
            if let Ok(entries) = std::fs::read_dir(base_path) {
                let mut found_versions: Vec<PathBuf> = Vec::new();
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if name.starts_with("Blender") {
                            let exe = path.join("blender.exe");
                            if exe.is_file() {
                                found_versions.push(exe);
                            }
                        }
                    }
                }
                found_versions.sort();
                if let Some(newest) = found_versions.pop() {
                    return Some(newest);
                }
            }
        }
    }

    None
}

pub fn test_blender_path(path: &Path) -> Result<String, String> {
    if !path.exists() {
        return Err(format!("File executable Blender tidak ditemukan di: {}", path.display()));
    }
    let output = std::process::Command::new(path)
        .arg("--version")
        .output()
        .map_err(|e| format!("Gagal mengeksekusi Blender ({}): {}", path.display(), e))?;

    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let first_line = stdout.lines().next().unwrap_or("Blender OK").trim().to_string();
        Ok(first_line)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!("Blender keluar dengan status gagal: {}", stderr.trim()))
    }
}

#[derive(Debug, Clone)]
pub struct ImportSuccess {
    pub object_id: String,
    pub format: String,
    pub node_count: usize,
    pub triangle_count: usize,
    pub unit_guess: ModelUnit,
    pub warning: Option<String>,
}

/// Mengimpor file model 3D secara ATOMIK.
/// Jika terjadi kegagalan apapun (parse error, worker FBX tidak ada, AABB nol/NaN),
/// operasi DIBATALKAN seluruhnya dan `scene`, `selection`, serta `project` dijamin TIDAK BERUBAH.
/// Dilarang keras fallback ke mesh atau manifest objek lain.
pub fn perform_atomic_import(
    scene: &mut Scene,
    selection: &mut Selection,
    project: &mut StudioProject,
    catalog: &Catalog,
    path: &Path,
    file_bytes: &[u8],
    blender_path: Option<&Path>,
    target_cm: f32,
) -> Result<ImportSuccess, String> {
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("model");
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    // 1. Verifikasi khusus format FBX: cek ketersediaan Blender worker sebelum operasi apapun
    if ext == "fbx" {
        let worker_ok = match blender_path {
            Some(b) => b.is_file(),
            None => false,
        };
        if !worker_ok {
            return Err("Blender tidak ditemukan untuk konversi FBX. Silakan pasang Blender atau atur 'Path Blender' di Toolbar, atau ekspor model langsung ke format GLB.".to_string());
        }
    }

    // 2. Parse aset mentah (GLB / OBJ / FBX)
    let imported = match import_asset_bytes(filename, file_bytes, blender_path, &AssetBudget::default()) {
        Ok(imp) => imp,
        Err(AssetError::FbxWorkerUnavailable(_)) => {
            return Err("Blender tidak ditemukan untuk konversi FBX. Silakan pasang Blender atau atur 'Path Blender' di Toolbar, atau ekspor model langsung ke format GLB.".to_string());
        }
        Err(AssetError::FbxConversionFailed(msg)) => {
            return Err(format!("Konversi FBX gagal oleh Blender: {}. Disarankan mengekspor model langsung ke format GLB dari 3D editor Anda.", msg));
        }
        Err(e) => {
            return Err(format!("Gagal parse file 3D ({}): {}", filename, e));
        }
    };

    // 3. Bangun PreviewMesh untuk memastikan primitif 3D & AABB valid
    let new_mesh = PreviewMesh::from_glb(&imported.glb_bytes)
        .ok_or_else(|| "Mesh kosong atau gagal parse primitif 3D dari GLB.".to_string())?;

    // 4. Hitung auto fit & validasi AABB (tolak nol atau NaN)
    let fit = compute_auto_fit(new_mesh.bbox_min, new_mesh.bbox_max, target_cm)?;

    // 5. Hitung unit dan posisi auto-place tanpa overlap
    let max_raw = (new_mesh.bbox_max[0] - new_mesh.bbox_min[0])
        .abs()
        .max((new_mesh.bbox_max[1] - new_mesh.bbox_min[1]).abs())
        .max((new_mesh.bbox_max[2] - new_mesh.bbox_min[2]).abs());
    let unit_guess = ModelUnit::guess_from_max_dim(max_raw);

    let existing_aabbs: Vec<([f32; 2], [f32; 2])> = scene
        .objects
        .iter()
        .filter_map(|o| {
            let m = o.mesh.as_ref()?;
            let wmin = [
                o.world_pos[0] + m.bbox_min[0] * o.scale,
                o.world_pos[2] + m.bbox_min[2] * o.scale,
            ];
            let wmax = [
                o.world_pos[0] + m.bbox_max[0] * o.scale,
                o.world_pos[2] + m.bbox_max[2] * o.scale,
            ];
            Some((wmin, wmax))
        })
        .collect();

    let slot_xz = compute_auto_place(&existing_aabbs, [fit.size_m[0], fit.size_m[2]]);
    let world_pos = [
        slot_xz[0] + fit.offset[0],
        fit.offset[1],
        slot_xz[1] + fit.offset[2],
    ];

    // 6. Buat StudioProject draft baru TANPA menyentuh data objek lain
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("draft_obj")
        .replace(' ', "_")
        .to_lowercase();
    let draft_id = format!("{}_{}", stem, scene.objects.len() + 1);

    let mut new_project = StudioProject::new_empty(&catalog.version);
    new_project.manifest.id = draft_id.clone();
    new_project.manifest.name = format!("{} (Draft)", stem);
    new_project.manifest.scale = Some(fit.scale);
    new_project.manifest.offset = Some(world_pos);
    new_project.selected_node = imported.report.node_names.first().cloned();
    new_project.report = Some(imported.report.clone());
    new_project.imported_glb = Some(imported.glb_bytes.clone());

    // 7. Buat SceneObject baru dengan MESH BARU SAJA (Dilarang fallback ke objek lain!)
    let new_object = SceneObject {
        id: draft_id.clone(),
        label: format!("{} (Draft)", stem),
        manifest: new_project.manifest.clone(),
        glb_bytes: Some(imported.glb_bytes.clone()),
        mesh: Some(new_mesh),
        world_pos,
        scale: fit.scale,
        is_builtin: false,
        has_override: false,
        visible: true,
    };

    let rep_fmt = imported.report.format.clone();
    let rep_nodes = imported.report.node_count;
    let rep_tris = imported.report.triangle_count;

    // 8. SEMUA VALIDASI LULUS: Terapkan perubahan ke state secara ATOMIK
    scene.objects.push(new_object);
    selection.object_id = Some(draft_id.clone());
    *project = new_project;

    Ok(ImportSuccess {
        object_id: draft_id,
        format: rep_fmt,
        node_count: rep_nodes,
        triangle_count: rep_tris,
        unit_guess,
        warning: fit.warning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_fit_cube_and_mm_model() {
        let cube = compute_auto_fit([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], 28.0).unwrap();
        assert!((cube.scale - 0.28).abs() < 1e-5);
        assert!(cube.warning.is_none());

        let mm = compute_auto_fit([-150.0, 0.0, -75.0], [150.0, 40.0, 75.0], 30.0).unwrap();
        assert!((mm.size_m[0] - 0.30).abs() < 1e-4);
        assert!(mm.offset[1].abs() < 1e-5);
    }

    #[test]
    fn auto_fit_origin_offset_and_flat_model() {
        let off = compute_auto_fit([10.0, 5.0, -20.0], [12.0, 7.0, -18.0], 20.0).unwrap();
        // Center X/Z = 0, min Y = 0 after offset
        let min_y_world = off.offset[1] + 5.0 * off.scale;
        let center_x_world = off.offset[0] + 11.0 * off.scale;
        assert!(min_y_world.abs() < 1e-5);
        assert!(center_x_world.abs() < 1e-5);

        let flat = compute_auto_fit([0.0, 0.0, 0.0], [1.0, 0.001, 0.5], 28.0).unwrap();
        assert!((flat.size_m[0] - 0.28).abs() < 1e-5);
    }

    #[test]
    fn auto_fit_rejects_zero_and_nan_aabb() {
        assert!(compute_auto_fit([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 28.0).is_err());
        assert!(compute_auto_fit([f32::NAN, 0.0, 0.0], [1.0, 1.0, 1.0], 28.0).is_err());
    }

    #[test]
    fn auto_place_five_objects_no_overlap() {
        let mut placed: Vec<([f32; 2], [f32; 2])> = Vec::new();
        for _ in 0..5 {
            let sz = [0.28, 0.16];
            let pos = compute_auto_place(&placed, sz);
            let nmin = [pos[0] - sz[0] * 0.5, pos[1] - sz[1] * 0.5];
            let nmax = [pos[0] + sz[0] * 0.5, pos[1] + sz[1] * 0.5];
            for (emin, emax) in &placed {
                let overlap = nmin[0] < emax[0] && nmax[0] > emin[0] && nmin[1] < emax[1] && nmax[1] > emin[1];
                assert!(!overlap, "placed objects overlapped");
            }
            placed.push((nmin, nmax));
        }
    }

    #[test]
    fn import_corrupt_file_leaves_scene_selection_and_project_identical() {
        let catalog = sc_schema::default_catalog_2026_11();
        let mut project = StudioProject::new_empty(&catalog.version);
        project.manifest.id = "phonebank_commandr".to_string();
        project.manifest.name = "Pelican Phonebank".to_string();

        let mut scene = Scene {
            objects: vec![SceneObject {
                id: "phonebank_commandr".to_string(),
                label: "Pelican Phonebank (Bawaan)".to_string(),
                manifest: project.manifest.clone(),
                glb_bytes: None,
                mesh: None,
                world_pos: [0.0, 0.0, 0.0],
                scale: 1.0,
                is_builtin: true,
                has_override: false,
                visible: true,
            }],
        };
        let mut selection = Selection {
            object_id: Some("phonebank_commandr".to_string()),
            port_id: None,
        };

        let scene_snapshot = scene.clone();
        let selection_snapshot = selection.clone();
        let project_snapshot = project.clone();

        // 1. File GLB korup
        let corrupt_glb = b"NOT_A_VALID_GLB_DATA_12345";
        let res1 = perform_atomic_import(
            &mut scene,
            &mut selection,
            &mut project,
            &catalog,
            Path::new("broken.glb"),
            corrupt_glb,
            None,
            28.0,
        );
        assert!(res1.is_err(), "Impor GLB korup harus gagal");
        assert_eq!(scene, scene_snapshot, "Scene harus identik sebelum dan sesudah kegagalan");
        assert_eq!(selection, selection_snapshot, "Selection harus tidak berubah");
        assert_eq!(project, project_snapshot, "Project harus tidak berubah");

        // 2. File OBJ korup / parsing error
        let corrupt_obj = b"v invalid float here\nf 1 2 3\n";
        let res2 = perform_atomic_import(
            &mut scene,
            &mut selection,
            &mut project,
            &catalog,
            Path::new("broken.obj"),
            corrupt_obj,
            None,
            28.0,
        );
        assert!(res2.is_err(), "Impor OBJ korup harus gagal");
        assert_eq!(scene, scene_snapshot, "Scene harus identik sebelum dan sesudah kegagalan");
        assert_eq!(selection, selection_snapshot, "Selection harus tidak berubah");
        assert_eq!(project, project_snapshot, "Project harus tidak berubah");
    }

    #[test]
    fn import_fbx_without_worker_returns_error_and_leaves_scene_untouched() {
        let catalog = sc_schema::default_catalog_2026_11();
        let mut project = StudioProject::new_empty(&catalog.version);
        let mut scene = Scene {
            objects: vec![SceneObject {
                id: "initial_obj".to_string(),
                label: "Initial Object".to_string(),
                manifest: project.manifest.clone(),
                glb_bytes: None,
                mesh: None,
                world_pos: [0.0, 0.0, 0.0],
                scale: 1.0,
                is_builtin: true,
                has_override: false,
                visible: true,
            }],
        };
        let mut selection = Selection {
            object_id: Some("initial_obj".to_string()),
            port_id: None,
        };

        let scene_snapshot = scene.clone();
        let selection_snapshot = selection.clone();
        let project_snapshot = project.clone();

        let dummy_fbx = b"Kaydara FBX Binary  \0";
        // Tanpa worker (blender_path = None)
        let res = perform_atomic_import(
            &mut scene,
            &mut selection,
            &mut project,
            &catalog,
            Path::new("robot_arm.fbx"),
            dummy_fbx,
            None,
            28.0,
        );

        assert!(res.is_err());
        let err_msg = res.unwrap_err();
        assert!(
            err_msg.contains("Blender tidak ditemukan"),
            "Error harus menjelaskan Blender tidak ditemukan: {}",
            err_msg
        );
        assert!(
            err_msg.contains("GLB"),
            "Error harus menyarankan ekspor langsung ke GLB: {}",
            err_msg
        );

        // Pastikan scene, selection, dan project TIDAK BERUBAH SAMA SEKALI
        assert_eq!(scene, scene_snapshot);
        assert_eq!(selection, selection_snapshot);
        assert_eq!(project, project_snapshot);
    }

    #[test]
    fn import_zero_or_nan_aabb_is_rejected_and_leaves_scene_untouched() {
        let catalog = sc_schema::default_catalog_2026_11();
        let mut project = StudioProject::new_empty(&catalog.version);
        let mut scene = Scene::default();
        let mut selection = Selection::default();

        let scene_snapshot = scene.clone();
        let project_snapshot = project.clone();

        // OBJ dengan semua vertex di (0,0,0) -> AABB nol
        let zero_aabb_obj = b"o zero_mesh\nv 0 0 0\nv 0 0 0\nv 0 0 0\nf 1 2 3\n";
        let res = perform_atomic_import(
            &mut scene,
            &mut selection,
            &mut project,
            &catalog,
            Path::new("zero.obj"),
            zero_aabb_obj,
            None,
            28.0,
        );

        assert!(res.is_err());
        assert_eq!(scene, scene_snapshot);
        assert_eq!(project, project_snapshot);
    }

    #[test]
    fn successful_import_creates_object_with_own_mesh_without_fallback() {
        let catalog = sc_schema::default_catalog_2026_11();
        let mut project = StudioProject::new_empty(&catalog.version);
        project.manifest.id = "phonebank_commandr".to_string();

        let mut scene = Scene {
            objects: vec![SceneObject {
                id: "phonebank_commandr".to_string(),
                label: "Pelican Phonebank".to_string(),
                manifest: project.manifest.clone(),
                glb_bytes: None,
                mesh: None,
                world_pos: [0.0, 0.0, 0.0],
                scale: 1.0,
                is_builtin: true,
                has_override: false,
                visible: true,
            }],
        };
        let mut selection = Selection {
            object_id: Some("phonebank_commandr".to_string()),
            port_id: None,
        };

        let valid_obj = b"o sensor_box\n\
            v -0.05 0 -0.05\n\
            v  0.05 0 -0.05\n\
            v  0.05 0.06 0.05\n\
            v -0.05 0.06 0.05\n\
            f 1 2 3\n\
            f 1 3 4\n";

        let res = perform_atomic_import(
            &mut scene,
            &mut selection,
            &mut project,
            &catalog,
            Path::new("sensor_box.obj"),
            valid_obj,
            None,
            28.0,
        );

        assert!(res.is_ok());
        assert_eq!(scene.objects.len(), 2);
        let imported_obj = scene.objects.last().unwrap();
        assert_eq!(imported_obj.id, "sensor_box_2");
        assert_eq!(imported_obj.manifest.id, "sensor_box_2");
        // Mesh harus terisi dari hasil parse OBJ, BUKAN fallback ke None atau objek pelican
        assert!(imported_obj.mesh.is_some());
        assert_eq!(selection.object_id, Some("sensor_box_2".to_string()));
        assert_eq!(project.manifest.id, "sensor_box_2");
    }

    #[test]
    fn blender_config_save_load_and_test() {
        let tmp = std::env::temp_dir().join(format!("sc_cfg_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);

        let cfg = StudioConfig {
            blender_path: Some("C:\\Tools\\Blender\\blender.exe".to_string()),
        };
        cfg.save_to_dir(&tmp).unwrap();

        let loaded = StudioConfig::load_from_dir(&tmp);
        assert_eq!(loaded, cfg);

        // Uji path blender non-existent -> Err
        let test_res = test_blender_path(Path::new("C:\\does_not_exist_blender_xyz.exe"));
        assert!(test_res.is_err());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sandbox_supports_multiple_power_connectors() {
        let catalog = sc_schema::default_catalog_2026_11();
        let valid_obj = b"o power_box\nv 0 0 0\nv 0.1 0 0\nv 0.1 0.1 0.1\nf 1 2 3\n";
        let imported = sc_assets::import_asset_bytes(
            "power_box.obj",
            valid_obj,
            None,
            &sc_assets::AssetBudget::default(),
        )
        .expect("import valid obj");

        for conn in ["ac_tactical", "ac_iec", "ac_iec_c8"] {
            let mut proj = StudioProject::new_empty(&catalog.version);
            proj.manifest.id = format!("dev_{}", conn);
            proj.imported_glb = Some(imported.glb_bytes.clone());
            proj.report = Some(imported.report.clone());
            proj.add_port(
                "pwr_in".to_string(),
                None,
                conn.to_string(),
                PortGender::Socket,
                PortRole::Sink,
                0.02,
            );
            let mut world = build_sandbox_world(&proj, &catalog).expect("sandbox world");
            let state = test_plug_in_sandbox(&mut world, conn, "pwr_in").expect("plug power");
            assert_eq!(
                state,
                PortState::LinkUp,
                "konektor power '{}' harus LinkUp saat dicolok ke Power Source Hub",
                conn
            );
        }
    }

    #[test]
    fn lint_rejects_missing_part_nodes_and_prefix() {
        let catalog = sc_schema::default_catalog_2026_11();
        let valid_obj = b"o Hinge_Pivot\nv 0 0 0\nv 0.1 0 0\nv 0.1 0.1 0.1\nf 1 2 3\n";
        let imported = sc_assets::import_asset_bytes(
            "laptop.obj",
            valid_obj,
            None,
            &sc_assets::AssetBudget::default(),
        )
        .unwrap();

        let mut proj = StudioProject::new_empty(&catalog.version);
        proj.manifest.id = "laptop_lint".to_string();
        proj.imported_glb = Some(imported.glb_bytes);
        proj.report = Some(imported.report);
        proj.manifest.parts.push(sc_schema::PartDef::Hinge {
            id: "lid".into(),
            node: "Missing_Hinge".into(),
            axis: [1.0, 0.0, 0.0],
            min_deg: 0.0,
            max_deg: -110.0,
            start: 0.0,
            grab: vec!["Missing_Grab".into()],
        });
        proj.manifest.parts.push(sc_schema::PartDef::Press {
            id: "keys".into(),
            node_prefix: "MissingKey_".into(),
            axis: [0.0, -1.0, 0.0],
            travel_m: 0.0012,
        });

        let issues = lint_project(&proj, &catalog);
        assert!(issues.iter().any(|i| i.path == "parts[0].node"));
        assert!(issues.iter().any(|i| i.path == "parts[0].grab[0]"));
        assert!(issues.iter().any(|i| i.path == "parts[1].node_prefix"));
    }
}
