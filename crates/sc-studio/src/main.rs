use eframe::egui;
use sc_assets::ModuleRegistry;
use sc_schema::{
    default_catalog_2026_11, validate_manifest_str, Catalog, ModuleKind, ModuleManifest,
    PortGender, PortRole,
};
use sc_studio::{
    build_sandbox_world, compute_auto_fit, detect_blender_path, lint_project,
    perform_atomic_import, publish_project, test_blender_path, test_plug_in_sandbox,
    LintSeverity, ModelUnit, PreviewMesh, Scene, SceneObject, Selection, StudioConfig,
    StudioProject,
};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1360.0, 840.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Office 3D Showcase — Studio IDE",
        options,
        Box::new(|_cc| Ok(Box::new(StudioApp::new()))),
    )
}

#[derive(PartialEq, Eq)]
enum InspectorTab {
    Metadata,
    Ports,
    Parts,
    Behavior,
    Inspect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GizmoAxis {
    X,
    Y,
    Z,
    Center,
}

fn dist_to_segment(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> f32 {
    let ab = b - a;
    let ap = p - a;
    let len_sq = ab.length_sq();
    if len_sq < 1e-4 {
        return ap.length();
    }
    let t = (ap.x * ab.x + ap.y * ab.y) / len_sq;
    let proj = a + ab * t.clamp(0.0, 1.0);
    p.distance(proj)
}

fn connector_color(conn: &str) -> egui::Color32 {
    match conn {
        "ac_tactical" => egui::Color32::from_rgb(235, 185, 45),
        "ac_cf" => egui::Color32::from_rgb(235, 130, 50),
        "ac_cee" => egui::Color32::from_rgb(45, 120, 245),
        "ac_iec" => egui::Color32::from_rgb(175, 180, 190),
        "ac_iec_c8" => egui::Color32::from_rgb(205, 155, 220),
        "dc_barrel" => egui::Color32::from_rgb(245, 185, 40),
        "usb_a" => egui::Color32::from_rgb(55, 145, 255),
        "usb_c" => egui::Color32::from_rgb(45, 215, 195),
        "rj45" => egui::Color32::from_rgb(250, 210, 40),
        "hdmi" => egui::Color32::from_rgb(195, 95, 255),
        "displayport" => egui::Color32::from_rgb(130, 110, 255),
        "vga" => egui::Color32::from_rgb(65, 130, 225),
        "audio_35mm" => egui::Color32::from_rgb(110, 235, 110),
        "sd_card" => egui::Color32::from_rgb(230, 165, 70),
        _ => egui::Color32::from_rgb(30, 230, 90),
    }
}

fn short_connector_label(conn: &str) -> &'static str {
    match conn {
        "ac_tactical" => "AC Tact",
        "ac_cf" => "AC C/F",
        "ac_cee" => "CEE 16A",
        "ac_iec" => "IEC C13",
        "ac_iec_c8" => "Fig-8 C8",
        "dc_barrel" => "DC Power",
        "usb_c" => "USB-C PD",
        "usb_a" => "USB-A",
        "rj45" => "LAN",
        "hdmi" => "HDMI",
        "displayport" => "DP",
        "vga" => "VGA",
        "audio_35mm" => "Audio",
        "sd_card" => "SD Card",
        _ => "Port",
    }
}

fn role_label(role: PortRole) -> &'static str {
    match role {
        PortRole::Source => "Source (Power Out)",
        PortRole::Sink => "Sink (Power In)",
        PortRole::Host => "Host (USB)",
        PortRole::Device => "Device (USB)",
        PortRole::Peer => "Peer (LAN/Video)",
    }
}

fn gender_label(gender: PortGender) -> &'static str {
    match gender {
        PortGender::Socket => "Socket",
        PortGender::Plug => "Plug",
    }
}

fn default_role_for_connector(conn: &str) -> PortRole {
    match conn {
        "ac_tactical" | "ac_cf" | "ac_cee" | "ac_iec" | "ac_iec_c8" | "dc_barrel" => PortRole::Sink,
        "rj45" | "hdmi" | "displayport" | "vga" | "audio_35mm" | "sd_card" => PortRole::Peer,
        _ => PortRole::Device,
    }
}

fn default_port_id_for_connector(conn: &str) -> &'static str {
    match conn {
        "ac_tactical" => "ac_tactical_in",
        "ac_cf" => "ac_cf_in",
        "ac_cee" => "ac_cee_in",
        "ac_iec" => "ac_iec_in",
        "ac_iec_c8" => "ac_fig8_in",
        "dc_barrel" => "dc_in",
        "usb_c" => "usb_c",
        "usb_a" => "usb_a",
        "rj45" => "lan",
        "hdmi" => "hdmi",
        "displayport" => "dp",
        "vga" => "vga",
        "audio_35mm" => "audio",
        "sd_card" => "sd_card",
        _ => "port",
    }
}

fn unique_port_id(base: &str, existing: &[sc_schema::PortDef]) -> String {
    let clean = if base.trim().is_empty() { "port" } else { base.trim() };
    if !existing.iter().any(|p| p.id == clean) {
        return clean.to_string();
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{}_{}", clean, n);
        if !existing.iter().any(|p| p.id == candidate) {
            return candidate;
        }
        n += 1;
    }
}

struct StudioCable {
    id: String,
    connector: String,
    end_a: [f32; 3],
    end_b: [f32; 3],
}

fn resolve_assets_dir() -> Option<std::path::PathBuf> {
    let candidates = [
        std::path::PathBuf::from("assets"),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("assets")))
            .unwrap_or_default(),
        std::path::PathBuf::from("../../assets"),
        std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets")),
    ];
    candidates.into_iter().find(|c| !c.as_os_str().is_empty() && c.is_dir())
}

fn resolve_data_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    let candidates = [
        std::path::PathBuf::from("data"),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("data")))
            .unwrap_or_default(),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("../../data")))
            .unwrap_or_default(),
        std::path::PathBuf::from("../../data"),
        std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data")),
    ];
    for c in candidates {
        if !c.as_os_str().is_empty()
            && (c.join("modules").is_dir() || c.join("scenes").is_dir())
        {
            let canon = std::fs::canonicalize(&c).unwrap_or(c);
            if !dirs.contains(&canon) {
                dirs.push(canon);
            }
        }
    }
    dirs
}

fn resolve_primary_data_dir() -> std::path::PathBuf {
    resolve_data_dirs()
        .into_iter()
        .next()
        .unwrap_or_else(|| std::path::PathBuf::from("data"))
}

fn load_builtin_or_override_studio(
    id: &str,
    default_json: &str,
    catalog: &Catalog,
) -> (ModuleManifest, bool) {
    for data_dir in resolve_data_dirs() {
        let reg = ModuleRegistry::new(&data_dir, b"dev-platform-signing-secret-2026".to_vec());
        let mod_path = data_dir.join("modules").join(id);
        if mod_path.is_dir() {
            if let Ok(ver_entries) = std::fs::read_dir(&mod_path) {
                let mut versions: Vec<String> = ver_entries
                    .flatten()
                    .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect();
                versions.sort();
                if let Some(ver) = versions.pop() {
                    if let Ok(pkg) = reg.load(id, &ver) {
                        return (pkg.manifest, true);
                    }
                    let m_path = mod_path.join(&ver).join("manifest.json");
                    if let Ok(txt) = std::fs::read_to_string(&m_path) {
                        if let Ok(m) = validate_manifest_str(&txt, catalog) {
                            return (m, true);
                        }
                    }
                }
            }
        }
        let builtin_path = data_dir.join("modules").join("builtin").join(format!("{}.json", id));
        if let Ok(txt) = std::fs::read_to_string(&builtin_path) {
            if let Ok(m) = validate_manifest_str(&txt, catalog) {
                return (m, false);
            }
        }
    }
    (
        validate_manifest_str(default_json, catalog).expect("valid builtin manifest"),
        false,
    )
}

fn load_existing_scene_objects(catalog: &Catalog) -> Vec<SceneObject> {
    let mut out = Vec::new();
    let assets = resolve_assets_dir();

    let pb_def_json = include_str!("../../../data/modules/builtin/phonebank_commandr.json");
    let wall_def_json = include_str!("../../../data/modules/builtin/wall_outlet.json");
    let modem_manifest_json = serde_json::json!({
        "schema": "sc.module/1",
        "catalog": "2026.11",
        "id": "office_modem",
        "name": "Office Fiber Modem",
        "version": "1.0.0",
        "kind": "utility",
        "unit": "m",
        "up": "Y",
        "scale": 1.0,
        "offset": [-0.68, 0.0, -0.20],
        "ports": [
            { "id": "lan1", "position": [-0.055, 0.015, 0.072], "normal": [0.0, 0.0, 1.0], "connector": "rj45", "gender": "socket", "role": "peer", "insert_depth": 0.015, "snap_radius": 0.09 },
            { "id": "lan2", "position": [0.0, 0.015, 0.072], "normal": [0.0, 0.0, 1.0], "connector": "rj45", "gender": "socket", "role": "peer", "insert_depth": 0.015, "snap_radius": 0.09 },
            { "id": "lan3", "position": [0.055, 0.015, 0.072], "normal": [0.0, 0.0, 1.0], "connector": "rj45", "gender": "socket", "role": "peer", "insert_depth": 0.015, "snap_radius": 0.09 }
        ]
    })
    .to_string();
    let laptop_manifest_json = serde_json::json!({
        "schema": "sc.module/1",
        "catalog": "2026.11",
        "id": "rog_strix_g16",
        "name": "Laptop ROG Strix G16",
        "version": "1.0.0",
        "kind": "module",
        "model": "models/rog_strix_g16.glb",
        "unit": "m",
        "up": "Y",
        "scale": 1.0,
        "offset": [0.0, 0.0, 0.34],
        "ports": [
            { "id": "dc_in", "position": [-0.178, 0.012, -0.065], "normal": [-1.0, 0.0, 0.0], "connector": "dc_barrel", "gender": "socket", "role": "sink" },
            { "id": "lan", "position": [-0.178, 0.012, -0.020], "normal": [-1.0, 0.0, 0.0], "connector": "rj45", "gender": "socket", "role": "peer" },
            { "id": "hdmi", "position": [-0.178, 0.012, 0.020], "normal": [-1.0, 0.0, 0.0], "connector": "hdmi", "gender": "socket", "role": "peer" },
            { "id": "usbc1", "position": [-0.178, 0.012, 0.060], "normal": [-1.0, 0.0, 0.0], "connector": "usb_c", "gender": "socket", "role": "host" },
            { "id": "audio", "position": [-0.178, 0.012, 0.098], "normal": [-1.0, 0.0, 0.0], "connector": "audio_35mm", "gender": "socket", "role": "peer" },
            { "id": "usb_a1", "position": [0.178, 0.012, 0.015], "normal": [1.0, 0.0, 0.0], "connector": "usb_a", "gender": "socket", "role": "host" },
            { "id": "usb_a2", "position": [0.178, 0.012, 0.060], "normal": [1.0, 0.0, 0.0], "connector": "usb_a", "gender": "socket", "role": "host" }
        ]
    })
    .to_string();

    // Baca posisi tersimpan dari data/scenes/default.json bila ada
    let mut saved_layout: std::collections::HashMap<String, ([f32; 3], f32, bool)> =
        std::collections::HashMap::new();
    for data_dir in resolve_data_dirs() {
        let p = data_dir.join("scenes").join("default.json");
        if let Ok(txt) = std::fs::read_to_string(&p) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt) {
                if let Some(arr) = val.get("objects").and_then(|o| o.as_array()) {
                    for item in arr {
                        if let (Some(id), Some(pos)) = (
                            item.get("id").and_then(|v| v.as_str()),
                            item.get("pos").and_then(|v| v.as_array()),
                        ) {
                            if pos.len() == 3 {
                                let p3 = [
                                    pos[0].as_f64().unwrap_or(0.0) as f32,
                                    pos[1].as_f64().unwrap_or(0.0) as f32,
                                    pos[2].as_f64().unwrap_or(0.0) as f32,
                                ];
                                let sc = item.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                                let vis = item.get("visible").and_then(|v| v.as_bool()).unwrap_or(true);
                                saved_layout.insert(id.to_string(), (p3, sc, vis));
                            }
                        }
                    }
                    break;
                }
            }
        }
    }

    let builtins: Vec<(&str, &str, String, Option<&str>, Option<PreviewMesh>)> = vec![
        (
            "phonebank_commandr",
            "Pelican Phonebank #1 (Bawaan)",
            pb_def_json.to_string(),
            Some("models/phonebank.glb"),
            None,
        ),
        (
            "phonebank_2",
            "Pelican Phonebank #2 (Bawaan)",
            pb_def_json.replacen("\"phonebank_commandr\"", "\"phonebank_2\"", 1),
            Some("models/phonebank.glb"),
            None,
        ),
        (
            "rog_strix_g16",
            "Laptop ROG Strix G16 (Bawaan)",
            laptop_manifest_json,
            Some("models/rog_strix_g16.glb"),
            None,
        ),
        (
            "office_modem",
            "Office Fiber Modem (Bawaan)",
            modem_manifest_json,
            None,
            Some(PreviewMesh::from_box([0.0, 0.021, 0.0], [0.11, 0.021, 0.07], "modem_body")),
        ),
        (
            "wall_outlet",
            "Desk Power & LAN Hub (Bawaan)",
            wall_def_json.to_string(),
            None,
            Some(PreviewMesh::from_box([0.0, 0.0, 0.0], [0.18, 0.055, 0.025], "power_hub")),
        ),
    ];

    for (id, base_label, def_json, model_rel, fallback_mesh) in builtins {
        let (mut manifest, has_override) = load_builtin_or_override_studio(id, &def_json, catalog);
        if id == "phonebank_2" && !has_override {
            manifest.offset = Some([0.34, 0.0, -0.08]);
        }
        let glb_bytes = model_rel
            .and_then(|rel| assets.as_ref().and_then(|a| std::fs::read(a.join(rel)).ok()));
        let mesh = glb_bytes
            .as_deref()
            .and_then(PreviewMesh::from_glb)
            .or(fallback_mesh);
        let (world_pos, scale, visible) = if let Some(&(sp, ss, sv)) = saved_layout.get(id) {
            (sp, ss, sv)
        } else {
            (manifest.offset.unwrap_or([0.0, 0.0, 0.0]), manifest.scale.unwrap_or(1.0), true)
        };
        let label = if has_override {
            format!("{} [Override]", base_label)
        } else {
            base_label.to_string()
        };
        out.push(SceneObject {
            id: id.to_string(),
            label,
            manifest,
            glb_bytes,
            mesh,
            world_pos,
            scale,
            is_builtin: true,
            has_override,
            visible,
        });
    }

    let mut seen_ids = std::collections::HashSet::new();
    for b in [
        "builtin",
        "phonebank_commandr",
        "phonebank_2",
        "rog_strix_g16",
        "office_modem",
        "mini_pc",
        "wall_outlet",
    ] {
        seen_ids.insert(b.to_string());
    }
    let mut slot = 0usize;
    for data_dir in resolve_data_dirs() {
        let reg = ModuleRegistry::new(&data_dir, b"dev-platform-signing-secret-2026".to_vec());
        let Ok(mod_entries) = std::fs::read_dir(data_dir.join("modules")) else {
            continue;
        };
        for mod_entry in mod_entries.flatten() {
            if !mod_entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let mod_id = mod_entry.file_name().to_string_lossy().to_string();
            if seen_ids.contains(&mod_id) {
                continue;
            }
            let Ok(ver_entries) = std::fs::read_dir(mod_entry.path()) else {
                continue;
            };
            let mut versions: Vec<String> = ver_entries
                .flatten()
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect();
            versions.sort();
            let Some(latest_ver) = versions.pop() else {
                continue;
            };
            let (manifest, model_glb, report) = if let Ok(pkg) = reg.load(&mod_id, &latest_ver) {
                (pkg.manifest, pkg.model_glb, pkg.report)
            } else {
                let vdir = mod_entry.path().join(&latest_ver);
                let Ok(m_txt) = std::fs::read_to_string(vdir.join("manifest.json")) else {
                    continue;
                };
                let Ok(m) = validate_manifest_str(&m_txt, catalog) else {
                    continue;
                };
                let Ok(glb) = std::fs::read(vdir.join("model.glb")) else {
                    continue;
                };
                let Ok(rep) = sc_assets::import_asset_bytes(
                    "model.glb",
                    &glb,
                    None,
                    &sc_assets::AssetBudget::default(),
                ) else {
                    continue;
                };
                (m, glb, rep.report)
            };
            let Some(mesh) = PreviewMesh::from_glb(&model_glb) else {
                continue;
            };
            seen_ids.insert(mod_id.clone());
            let bmin = report.bbox_min;
            let bmax = report.bbox_max;
            let max_dim = (bmax[0] - bmin[0])
                .abs()
                .max((bmax[1] - bmin[1]).abs())
                .max((bmax[2] - bmin[2]).abs())
                .max(0.01);
            let scale = manifest.scale.unwrap_or(0.28 / max_dim);
            let cx = (bmin[0] + bmax[0]) * 0.5;
            let cz = (bmin[2] + bmax[2]) * 0.5;
            let world_pos = if let Some(off) = manifest.offset {
                off
            } else {
                [
                    -0.55 - (slot as f32) * 0.35 - cx * scale,
                    -bmin[1] * scale,
                    0.15 - cz * scale,
                ]
            };
            out.push(SceneObject {
                id: mod_id.clone(),
                label: format!("{}@{} (Published)", mod_id, latest_ver),
                manifest,
                glb_bytes: Some(model_glb),
                mesh: Some(mesh),
                world_pos,
                scale,
                is_builtin: false,
                has_override: false,
                visible: true,
            });
            slot += 1;
        }
    }

    // Terapkan posisi, skala, dan visibilitas tersimpan dari scenes/default.json
    let mut layout_map: std::collections::HashMap<String, ([f32; 3], f32, bool)> =
        std::collections::HashMap::new();
    for data_dir in resolve_data_dirs().into_iter().rev() {
        if let Ok(txt) = std::fs::read_to_string(data_dir.join("scenes").join("default.json")) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                if let Some(arr) = v.get("objects").and_then(|a| a.as_array()) {
                    for item in arr {
                        let Some(id) = item.get("id").and_then(|s| s.as_str()) else {
                            continue;
                        };
                        let Some(pos_arr) = item.get("pos").and_then(|a| a.as_array()) else {
                            continue;
                        };
                        if pos_arr.len() != 3 {
                            continue;
                        }
                        let (Some(px), Some(py), Some(pz)) = (
                            pos_arr[0].as_f64(),
                            pos_arr[1].as_f64(),
                            pos_arr[2].as_f64(),
                        ) else {
                            continue;
                        };
                        let sc = item.get("scale").and_then(|s| s.as_f64()).unwrap_or(1.0) as f32;
                        let vis = item.get("visible").and_then(|b| b.as_bool()).unwrap_or(true);
                        layout_map.insert(
                            id.to_string(),
                            ([px as f32, py as f32, pz as f32], sc, vis),
                        );
                    }
                }
            }
        }
    }
    for obj in &mut out {
        if let Some((pos, sc, vis)) = layout_map.get(&obj.id) {
            obj.world_pos = *pos;
            obj.scale = *sc;
            obj.visible = *vis;
            obj.manifest.offset = Some(*pos);
            obj.manifest.scale = Some(*sc);
        }
    }
    out
}

struct StudioApp {
    catalog: Catalog,
    project: StudioProject,
    upload_path: String,
    tab: InspectorTab,
    new_port_id: String,
    new_port_conn_idx: usize,
    new_port_gender: PortGender,
    new_port_role: PortRole,
    console_log: Vec<String>,
    cam_yaw: f32,
    cam_pitch: f32,
    cam_zoom: f32,
    cam_pan: [f32; 3],
    preview_mesh: Option<PreviewMesh>,
    selected_port_idx: Option<usize>,
    dragging_port_idx: Option<usize>,
    show_placeholder: bool,
    scene: Scene,
    selection: Selection,
    studio_cables: Vec<StudioCable>,
    dragging_cable_end: Option<(usize, bool)>,
    editing_builtin_id: Option<String>,
    active_has_override: bool,
    undo_stack: Vec<ModuleManifest>,
    redo_stack: Vec<ModuleManifest>,
    unit_guess: ModelUnit,
    target_cm: f32,
    config: StudioConfig,
    blender_path_input: String,
    blender_status: Option<(bool, String)>,
    error_dialog: Option<String>,
    dragging_gizmo_axis: Option<GizmoAxis>,
    hovered_gizmo_axis: Option<GizmoAxis>,
    save_status: Option<(bool, String)>,
    parts_test_t: std::collections::HashMap<String, f32>,
    new_part_id: String,
    new_part_hinge: bool,
    new_part_axis: [f32; 3],
    new_part_prefix: String,
    new_part_min_deg: f32,
    new_part_max_deg: f32,
    new_part_start: f32,
    new_part_travel_m: f32,
    new_part_grab: String,
}

impl StudioApp {
    fn new() -> Self {
        let catalog = default_catalog_2026_11();
        let project = StudioProject::new_empty(&catalog.version);
        let scene = Scene { objects: load_existing_scene_objects(&catalog) };
        let config = StudioConfig::load_from_dir(&resolve_primary_data_dir());
        let blender_path_input = config.blender_path.clone().unwrap_or_default();
        let mut app = Self {
            catalog,
            project,
            upload_path: "examples/cube.obj".to_string(),
            tab: InspectorTab::Metadata,
            new_port_id: "usb_in".to_string(),
            new_port_conn_idx: 1, // usb_a
            new_port_gender: PortGender::Socket,
            new_port_role: PortRole::Device,
            console_log: vec!["Studio siap. Pilih objek bawaan di Outliner atau unggah GLB/OBJ/FBX.".to_string()],
            cam_yaw: 0.6,
            cam_pitch: 0.35,
            cam_zoom: 1.0,
            cam_pan: [0.0, 0.0, 0.0],
            preview_mesh: None,
            selected_port_idx: None,
            dragging_port_idx: None,
            show_placeholder: true,
            scene,
            selection: Selection::default(),
            studio_cables: Vec::new(),
            dragging_cable_end: None,
            editing_builtin_id: None,
            active_has_override: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            unit_guess: ModelUnit::M,
            target_cm: 28.0,
            config,
            blender_path_input,
            blender_status: None,
            error_dialog: None,
            dragging_gizmo_axis: None,
            hovered_gizmo_axis: None,
            save_status: None,
            parts_test_t: std::collections::HashMap::new(),
            new_part_id: "lid".to_string(),
            new_part_hinge: true,
            new_part_axis: [1.0, 0.0, 0.0],
            new_part_prefix: "Key_".to_string(),
            new_part_min_deg: 0.0,
            new_part_max_deg: -110.0,
            new_part_start: 0.9,
            new_part_travel_m: 0.0012,
            new_part_grab: String::new(),
        };
        if !app.scene.objects.is_empty() {
            app.open_scene_object(0);
        }
        app
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.project.manifest.clone());
        if self.undo_stack.len() > 64 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.project.manifest.clone());
            self.project.manifest = prev;
            if let Some(ref sel_id) = self.selection.object_id {
                if let Some(obj) = self.scene.objects.iter_mut().find(|o| &o.id == sel_id) {
                    obj.manifest = self.project.manifest.clone();
                    if let Some(off) = self.project.manifest.offset {
                        obj.world_pos = off;
                    }
                }
            }
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.project.manifest.clone());
            self.project.manifest = next;
            if let Some(ref sel_id) = self.selection.object_id {
                if let Some(obj) = self.scene.objects.iter_mut().find(|o| &o.id == sel_id) {
                    obj.manifest = self.project.manifest.clone();
                    if let Some(off) = self.project.manifest.offset {
                        obj.world_pos = off;
                    }
                }
            }
        }
    }

    fn open_scene_object(&mut self, idx: usize) {
        let Some(obj) = self.scene.objects.get(idx) else {
            return;
        };
        self.project.manifest = obj.manifest.clone();
        self.project.imported_glb = obj.glb_bytes.clone();
        self.preview_mesh = obj.glb_bytes.as_deref().and_then(PreviewMesh::from_glb);
        if let Some(ref bytes) = obj.glb_bytes {
            if let Ok(imp) = sc_assets::import_asset_bytes(
                "model.glb",
                bytes,
                None,
                &sc_assets::AssetBudget::default(),
            ) {
                self.project.selected_node = imp.report.node_names.first().cloned();
                self.project.report = Some(imp.report);
            }
        } else {
            self.project.report = None;
            self.project.selected_node = None;
        }
        self.selection.object_id = Some(obj.id.clone());
        self.editing_builtin_id = if obj.is_builtin {
            Some(obj.id.clone())
        } else {
            None
        };
        self.active_has_override = obj.has_override;
        self.selected_port_idx = if self.project.manifest.ports.is_empty() {
            None
        } else {
            Some(0)
        };
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.tab = InspectorTab::Ports;
        self.console_log.push(format!("Membuka '{}' untuk diedit.", obj.label));
    }

    fn import_from_path(&mut self, path: &str) {
        let p = std::path::Path::new(path);
        let bytes = match std::fs::read(p) {
            Ok(b) => b,
            Err(e) => {
                let err_msg = format!("Gagal membaca file '{}': {}", path, e);
                self.console_log.push(err_msg.clone());
                self.error_dialog = Some(err_msg);
                return;
            }
        };

        let blender = detect_blender_path(self.config.blender_path.as_deref());
        match perform_atomic_import(
            &mut self.scene,
            &mut self.selection,
            &mut self.project,
            &self.catalog,
            p,
            &bytes,
            blender.as_deref(),
            self.target_cm,
        ) {
            Ok(success) => {
                self.editing_builtin_id = None;
                self.active_has_override = false;
                self.preview_mesh = self
                    .project
                    .imported_glb
                    .as_deref()
                    .and_then(PreviewMesh::from_glb);
                self.unit_guess = success.unit_guess;
                self.cam_zoom = 1.0;
                self.undo_stack.clear();
                self.redo_stack.clear();
                let msg = format!(
                    "Impor sukses (Draft): {} | nodes={} | tris={} | unit~{}",
                    success.format,
                    success.node_count,
                    success.triangle_count,
                    self.unit_guess.label()
                );
                self.console_log.push(msg);
                if let Some(w) = success.warning {
                    self.console_log.push(w);
                }
            }
            Err(err) => {
                self.console_log.push(format!("Error impor: {}", err));
                self.error_dialog = Some(err);
            }
        }
    }

    fn sync_active_project_to_scene(&mut self) {
        let Some(ref sel_id) = self.selection.object_id else {
            return;
        };
        if let Some(obj) = self.scene.objects.iter_mut().find(|o| &o.id == sel_id) {
            obj.manifest = self.project.manifest.clone();
            if let Some(off) = self.project.manifest.offset {
                obj.world_pos = off;
            }
            if let Some(sc) = self.project.manifest.scale {
                obj.scale = sc;
            }
        }
    }

    fn write_scene_layout_json(&self, data_dir: &std::path::Path) -> Result<std::path::PathBuf, String> {
        let entries: Vec<serde_json::Value> = self
            .scene
            .objects
            .iter()
            .map(|o| {
                serde_json::json!({
                    "id": o.id,
                    "pos": o.world_pos,
                    "scale": o.scale,
                    "visible": o.visible
                })
            })
            .collect();
        let payload = serde_json::to_string_pretty(&serde_json::json!({ "objects": entries }))
            .map_err(|e| e.to_string())?;
        let dir = data_dir.join("scenes");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let out_path = dir.join("default.json");
        std::fs::write(&out_path, &payload).map_err(|e| e.to_string())?;
        Ok(out_path)
    }

    fn save_active_object_package(&mut self) {
        self.sync_active_project_to_scene();
        let data_dir = resolve_primary_data_dir();
        let target_id = self.project.manifest.id.clone();

        if self.project.manifest.kind == ModuleKind::Utility && self.project.imported_glb.is_none() {
            let dir = data_dir
                .join("modules")
                .join(&self.project.manifest.id)
                .join(&self.project.manifest.version);
            if let Err(e) = std::fs::create_dir_all(&dir) {
                let msg = format!("Gagal membuat folder override: {}", e);
                self.console_log.push(msg.clone());
                self.save_status = Some((false, msg));
                return;
            }
            match serde_json::to_string_pretty(&self.project.manifest)
                .map_err(|e| e.to_string())
                .and_then(|json| std::fs::write(dir.join("manifest.json"), json).map_err(|e| e.to_string()))
            {
                Ok(_) => {
                    let _ = self.write_scene_layout_json(&data_dir);
                    self.active_has_override = true;
                    let prev_tab = std::mem::replace(&mut self.tab, InspectorTab::Ports);
                    self.scene.objects = load_existing_scene_objects(&self.catalog);
                    if let Some(idx) = self.scene.objects.iter().position(|o| o.id == target_id) {
                        self.open_scene_object(idx);
                    }
                    self.tab = prev_tab;
                    let msg = format!("Override tersimpan: {}@{}", target_id, self.project.manifest.version);
                    self.console_log.push(msg.clone());
                    self.save_status = Some((true, "Override & Layout tersimpan".into()));
                }
                Err(e) => {
                    let msg = format!("Gagal simpan override: {}", e);
                    self.console_log.push(msg.clone());
                    self.save_status = Some((false, msg));
                }
            }
        } else {
            let reg = ModuleRegistry::new(&data_dir, b"dev-platform-signing-secret-2026".to_vec());
            match publish_project(&self.project, &reg, &self.catalog) {
                Ok(sum) => {
                    let _ = self.write_scene_layout_json(&data_dir);
                    if self.editing_builtin_id.is_some() {
                        self.active_has_override = true;
                    }
                    let prev_tab = std::mem::replace(&mut self.tab, InspectorTab::Ports);
                    self.scene.objects = load_existing_scene_objects(&self.catalog);
                    if let Some(idx) = self.scene.objects.iter().position(|o| o.id == sum.id) {
                        self.open_scene_object(idx);
                    }
                    self.tab = prev_tab;
                    let msg = format!(
                        "Published: {}@{} (HMAC={})",
                        sum.id,
                        sum.version,
                        &sum.signature.hmac_sha256[..12]
                    );
                    self.console_log.push(msg);
                    self.save_status = Some((true, format!("Tersimpan: {}@{}", sum.id, sum.version)));
                }
                Err(e) => {
                    let msg = format!(
                        "Publish objek '{}' ({}) ditolak:\n{}",
                        self.project.manifest.id, self.project.manifest.name, e
                    );
                    self.console_log.push(msg.clone());
                    self.save_status = Some((false, format!("Publish '{}' ditolak: {}", self.project.manifest.id, e)));
                    self.error_dialog = Some(msg);
                }
            }
        }
    }

    fn save_layout_and_objects(&mut self) {
        self.sync_active_project_to_scene();
        let data_dir = resolve_primary_data_dir();
        let reg = ModuleRegistry::new(&data_dir, b"dev-platform-signing-secret-2026".to_vec());
        let active_sel = self.selection.object_id.clone();

        // Auto-publish draft baru / objek non-builtin yang baru ditambahkan agar posisi gizmo & mesh tersimpan permanen
        let mut published_names = Vec::new();
        for obj in &self.scene.objects {
            let is_draft = !obj.is_builtin && obj.label.contains("(Draft)");
            let is_active_custom = !obj.is_builtin && active_sel.as_deref() == Some(obj.id.as_str());
            if (is_draft || is_active_custom) && obj.glb_bytes.is_some() {
                let mut temp_proj = StudioProject::new_empty(&self.catalog.version);
                temp_proj.manifest = obj.manifest.clone();
                temp_proj.manifest.offset = Some(obj.world_pos);
                temp_proj.manifest.scale = Some(obj.scale);
                temp_proj.imported_glb = obj.glb_bytes.clone();
                match publish_project(&temp_proj, &reg, &self.catalog) {
                    Ok(sum) => published_names.push(sum.id),
                    Err(e) => self.console_log.push(format!("Gagal publish '{}': {}", obj.id, e)),
                }
            }
        }

        // Jika sedang mengedit builtin dan posisinya diubah, simpan override manifest juga agar sc-studio/sc-app sinkron
        let mut saved_builtin_override = false;
        if let Some(ref b_id) = self.editing_builtin_id {
            if let Some(obj) = self.scene.objects.iter().find(|o| &o.id == b_id) {
                if obj.manifest.kind == ModuleKind::Utility && obj.glb_bytes.is_none() {
                    let dir = data_dir
                        .join("modules")
                        .join(&obj.manifest.id)
                        .join(&obj.manifest.version);
                    if std::fs::create_dir_all(&dir).is_ok() {
                        if let Ok(json) = serde_json::to_string_pretty(&obj.manifest) {
                            if std::fs::write(dir.join("manifest.json"), json).is_ok() {
                                saved_builtin_override = true;
                            }
                        }
                    }
                } else if obj.glb_bytes.is_some() {
                    let mut temp_proj = StudioProject::new_empty(&self.catalog.version);
                    temp_proj.manifest = obj.manifest.clone();
                    temp_proj.imported_glb = obj.glb_bytes.clone();
                    if publish_project(&temp_proj, &reg, &self.catalog).is_ok() {
                        saved_builtin_override = true;
                    }
                }
            }
        }
        if saved_builtin_override {
            self.active_has_override = true;
        }

        match self.write_scene_layout_json(&data_dir) {
            Ok(out_path) => {
                if !published_names.is_empty() || saved_builtin_override {
                    let prev_tab = std::mem::replace(&mut self.tab, InspectorTab::Ports);
                    self.scene.objects = load_existing_scene_objects(&self.catalog);
                    if let Some(ref sel) = active_sel {
                        if let Some(idx) = self.scene.objects.iter().position(|o| &o.id == sel) {
                            self.open_scene_object(idx);
                        }
                    }
                    self.tab = prev_tab;
                }
                let summary = if published_names.is_empty() {
                    format!("Layout disimpan ke {}", out_path.display())
                } else {
                    format!(
                        "Layout + objek [{}] tersimpan ke {}",
                        published_names.join(", "),
                        out_path.display()
                    )
                };
                self.console_log.push(summary);
                self.save_status = Some((true, "Layout & Posisi Gizmo Tersimpan!".into()));
            }
            Err(e) => {
                let msg = format!("Gagal menyimpan layout: {}", e);
                self.console_log.push(msg.clone());
                self.save_status = Some((false, msg));
            }
        }
    }
}

impl eframe::App for StudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) {
            self.undo();
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Y)) {
            self.redo();
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
            self.save_layout_and_objects();
        }

        // Top Toolbar (2 baris rapi dengan horizontal_wrapped agar tidak ada tombol terpotong di kanan/kiri)
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Office 3D Showcase — Studio IDE");
                ui.separator();
                if ui.add_enabled(!self.undo_stack.is_empty(), egui::Button::new("Undo")).clicked() {
                    self.undo();
                }
                if ui.add_enabled(!self.redo_stack.is_empty(), egui::Button::new("Redo")).clicked() {
                    self.redo();
                }
                ui.separator();
                let save_btn = egui::Button::new(
                    egui::RichText::new("💾 Simpan Layout (Ctrl+S)").color(egui::Color32::WHITE),
                )
                .fill(egui::Color32::from_rgb(38, 108, 72));
                if ui
                    .add(save_btn)
                    .on_hover_text("Simpan semua posisi gizmo, skala, dan auto-publish objek draft baru ke data/scenes/default.json")
                    .clicked()
                {
                    self.save_layout_and_objects();
                }
                let pub_label = if self.editing_builtin_id.is_some() {
                    "💾 Simpan Override"
                } else {
                    "📦 Publish Paket"
                };
                let pub_btn = egui::Button::new(
                    egui::RichText::new(pub_label).color(egui::Color32::WHITE),
                )
                .fill(egui::Color32::from_rgb(42, 85, 138));
                if ui
                    .add(pub_btn)
                    .on_hover_text("Simpan & publish objek aktif (manifest, port, posisi gizmo, GLB) ke data/modules/")
                    .clicked()
                {
                    self.save_active_object_package();
                }
                if ui.button("Uji Sandbox").clicked() {
                    match build_sandbox_world(&self.project, &self.catalog) {
                        Ok(mut world) => {
                            if let Some(p) = self.project.manifest.ports.first().cloned() {
                                match test_plug_in_sandbox(&mut world, &p.connector, &p.id) {
                                    Ok(st) => self.console_log.push(format!(
                                        "Sandbox OK: kabel '{}' tercolok ke '{}' -> {:?}",
                                        p.connector, p.id, st
                                    )),
                                    Err(e) => self.console_log.push(format!("Sandbox gagal: {}", e)),
                                }
                            } else {
                                self.console_log.push("Sandbox siap (belum ada port untuk diuji).".into());
                            }
                        }
                        Err(e) => self.console_log.push(e),
                    }
                }
                if let Some(ref b_id) = self.editing_builtin_id.clone() {
                    if self.active_has_override && ui.button("Reset to Default").clicked() {
                        for d in resolve_data_dirs() {
                            let target = d.join("modules").join(b_id);
                            if target.is_dir() {
                                let _ = std::fs::remove_dir_all(&target);
                            }
                        }
                        self.scene.objects = load_existing_scene_objects(&self.catalog);
                        if let Some(idx) = self.scene.objects.iter().position(|o| &o.id == b_id) {
                            self.open_scene_object(idx);
                        }
                        let msg = format!("Reset '{}' ke default bawaan.", b_id);
                        self.console_log.push(msg.clone());
                        self.save_status = Some((true, msg));
                    }
                }
                if let Some((ok, ref text)) = self.save_status {
                    let color = if ok {
                        egui::Color32::from_rgb(100, 230, 120)
                    } else {
                        egui::Color32::from_rgb(255, 110, 110)
                    };
                    ui.colored_label(color, format!("{} {}", if ok { "✔" } else { "✖" }, text));
                }
            });

            ui.horizontal_wrapped(|ui| {
                ui.label("Model Path:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.upload_path)
                        .desired_width(210.0),
                );
                if ui.button("Load").clicked() {
                    let path = self.upload_path.clone();
                    self.import_from_path(&path);
                }
                if ui.button("Upload Asset").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("Pilih Model 3D (GLB / OBJ / FBX)")
                        .add_filter("3D Models", &["glb", "gltf", "obj", "fbx"])
                        .pick_file()
                    {
                        let path_str = path.display().to_string();
                        self.upload_path = path_str.clone();
                        self.import_from_path(&path_str);
                    }
                }
                ui.separator();
                ui.label("Path Blender:");
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.blender_path_input)
                        .desired_width(135.0)
                        .hint_text("Auto / C:\\...\\blender.exe"),
                );
                if edit.lost_focus() {
                    let trimmed = self.blender_path_input.trim();
                    self.config.blender_path = if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    };
                    let _ = self.config.save_to_dir(&resolve_primary_data_dir());
                }
                if ui.button("Browse...").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("Pilih Executable Blender (blender.exe)")
                        .add_filter("Executable", &["exe", "bin", "*"])
                        .pick_file()
                    {
                        let p_str = path.display().to_string();
                        self.blender_path_input = p_str.clone();
                        self.config.blender_path = Some(p_str);
                        let _ = self.config.save_to_dir(&resolve_primary_data_dir());
                    }
                }
                if ui.button("Uji Blender").clicked() {
                    let p = if self.blender_path_input.trim().is_empty() {
                        detect_blender_path(None)
                    } else {
                        Some(std::path::PathBuf::from(self.blender_path_input.trim()))
                    };
                    match p {
                        Some(ref found) => match test_blender_path(found) {
                            Ok(v) => {
                                let msg = format!("Uji Blender Sukses: {} ({})", v, found.display());
                                self.console_log.push(msg.clone());
                                self.blender_status = Some((true, msg));
                            }
                            Err(e) => {
                                let msg = format!("Uji Blender Gagal: {}", e);
                                self.console_log.push(msg.clone());
                                self.blender_status = Some((false, msg));
                                self.error_dialog = Some(format!(
                                    "Uji Blender Gagal pada '{}':\n{}\n\nJika ingin mengimpor file FBX, pastikan executable Blender valid atau ekspor model ke format GLB.",
                                    found.display(), e
                                ));
                            }
                        },
                        None => {
                            let msg = "Blender tidak terdeteksi di sistem (BLENDER_PATH, PATH, atau C:\\Program Files\\Blender Foundation\\Blender *\\blender.exe).".to_string();
                            self.console_log.push(msg.clone());
                            self.blender_status = Some((false, msg.clone()));
                            self.error_dialog = Some(format!(
                                "{}\n\nSilakan tentukan path blender.exe secara manual di 'Path Blender', atau ekspor model Anda ke format GLB (.glb) sebelum diimpor.",
                                msg
                            ));
                        }
                    }
                }
                if let Some((ok, ref text)) = self.blender_status {
                    let color = if ok {
                        egui::Color32::from_rgb(100, 220, 100)
                    } else {
                        egui::Color32::from_rgb(255, 100, 100)
                    };
                    ui.colored_label(color, if ok { "✔ Blender Siap" } else { "✖ Blender Error" })
                        .on_hover_text(text);
                }
            });
        });

        // Left Panel: Outliner
        egui::SidePanel::left("outliner").default_width(240.0).show(ctx, |ui| {
            ui.heading("Outliner");
            ui.separator();
            ui.strong(format!("Objek di Scene ({}):", self.scene.objects.len()));
            let mut open_idx: Option<usize> = None;
            for (i, obj) in self.scene.objects.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut obj.visible, "");
                    let active = self.project.manifest.id == obj.id
                        && (self.editing_builtin_id.is_some() || !obj.is_builtin);
                    if ui.selectable_label(active, &obj.label).clicked() {
                        open_idx = Some(i);
                    }
                });
            }
            if let Some(idx) = open_idx {
                self.open_scene_object(idx);
            }
            ui.separator();
            ui.strong("Model Aktif (Sedang Diedit):");
            if let Some(ref rep) = self.project.report {
                ui.label(format!("Tris: {} | Nodes: {}", rep.triangle_count, rep.node_count));
                for node in &rep.node_names {
                    let selected = self.project.selected_node.as_deref() == Some(node.as_str());
                    if ui.selectable_label(selected, node).clicked() {
                        self.project.selected_node = Some(node.clone());
                    }
                }
            } else if self.editing_builtin_id.is_some() {
                ui.label(format!("Utility: {}", self.project.manifest.id));
            } else {
                ui.label("Belum ada model diunggah.");
            }
        });

        // Right Panel: Inspector
        egui::SidePanel::right("inspector").default_width(340.0).show(ctx, |ui| {
            ui.heading("Inspector");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, InspectorTab::Metadata, "Info");
                ui.selectable_value(&mut self.tab, InspectorTab::Ports, "Ports");
                ui.selectable_value(&mut self.tab, InspectorTab::Parts, "Parts");
                ui.selectable_value(&mut self.tab, InspectorTab::Behavior, "Graph");
                ui.selectable_value(&mut self.tab, InspectorTab::Inspect, "Specs");
            });
            ui.separator();

            match self.tab {
                InspectorTab::Metadata => {
                    let prev_id = self.project.manifest.id.clone();
                    ui.label("Module ID:");
                    if ui.text_edit_singleline(&mut self.project.manifest.id).changed() {
                        let new_id = self.project.manifest.id.clone();
                        if self.selection.object_id.as_deref() == Some(prev_id.as_str()) {
                            if let Some(obj) = self.scene.objects.iter_mut().find(|o| o.id == prev_id) {
                                obj.id = new_id.clone();
                                obj.manifest.id = new_id.clone();
                            }
                            self.selection.object_id = Some(new_id);
                        }
                    }
                    ui.label("Nama:");
                    ui.text_edit_singleline(&mut self.project.manifest.name);
                    ui.label("Versi:");
                    ui.text_edit_singleline(&mut self.project.manifest.version);
                    ui.separator();
                    ui.strong("Transform & Skala Objek (Meter)");
                    let mut xform_changed = false;
                    let scale = self.project.manifest.scale.get_or_insert(1.0);
                    let speed_s = (*scale * 0.02).max(0.0005);
                    ui.horizontal(|ui| {
                        ui.label("Scale:");
                        xform_changed |= ui
                            .add(
                                egui::DragValue::new(scale)
                                    .speed(speed_s)
                                    .range(0.0001..=100.0)
                                    .max_decimals(4),
                            )
                            .changed();
                        if ui.small_button("1.0").clicked() {
                            *scale = 1.0;
                            xform_changed = true;
                        }
                        if ui.small_button("x0.1").clicked() {
                            *scale = (*scale * 0.1).max(0.0001);
                            xform_changed = true;
                        }
                        if ui.small_button("x0.01").clicked() {
                            *scale = (*scale * 0.01).max(0.0001);
                            xform_changed = true;
                        }
                    });
                    let offset = self.project.manifest.offset.get_or_insert([0.0, 0.0, 0.0]);
                    ui.horizontal(|ui| {
                        ui.label("Offset:");
                        xform_changed |= ui.add(egui::DragValue::new(&mut offset[0]).speed(0.01).prefix("X:")).changed();
                        xform_changed |= ui.add(egui::DragValue::new(&mut offset[1]).speed(0.01).prefix("Y:")).changed();
                        xform_changed |= ui.add(egui::DragValue::new(&mut offset[2]).speed(0.01).prefix("Z:")).changed();
                    });
                    if let Some(ref pm) = self.preview_mesh {
                        let s = *scale;
                        let dx = (pm.bbox_max[0] - pm.bbox_min[0]).abs() * s;
                        let dy = (pm.bbox_max[1] - pm.bbox_min[1]).abs() * s;
                        let dz = (pm.bbox_max[2] - pm.bbox_min[2]).abs() * s;
                        let bottom_y = offset[1] + pm.bbox_min[1] * s;
                        ui.horizontal(|ui| {
                            ui.label("Unit:");
                            for u in [ModelUnit::Mm, ModelUnit::Cm, ModelUnit::M, ModelUnit::Inch] {
                                ui.selectable_value(&mut self.unit_guess, u, u.label());
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Target (cm):");
                            ui.add(egui::DragValue::new(&mut self.target_cm).speed(0.5).range(1.0..=300.0));
                            for (lbl, v) in [("18", 18.0), ("28", 28.0), ("31", 31.0), ("38", 38.0)] {
                                if ui.small_button(lbl).clicked() {
                                    self.target_cm = v;
                                    if let Ok(fit) = compute_auto_fit(pm.bbox_min, pm.bbox_max, v) {
                                        *scale = fit.scale;
                                        offset[1] = fit.offset[1];
                                        xform_changed = true;
                                    }
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Auto-Fit").clicked() {
                                if let Ok(fit) = compute_auto_fit(pm.bbox_min, pm.bbox_max, self.target_cm) {
                                    *scale = fit.scale;
                                    offset[0] = fit.offset[0];
                                    offset[1] = fit.offset[1];
                                    offset[2] = fit.offset[2];
                                    xform_changed = true;
                                }
                            }
                            if ui.button("Tempel Lantai (Y=0)").clicked() {
                                offset[1] = -pm.bbox_min[1] * (*scale);
                                xform_changed = true;
                            }
                        });
                        let mut w_cm = dx * 100.0;
                        let mut h_cm = dy * 100.0;
                        let mut d_cm = dz * 100.0;
                        ui.horizontal(|ui| {
                            ui.label("Ukuran (cm):");
                            if ui.add(egui::DragValue::new(&mut w_cm).speed(0.2).range(0.5..=500.0).prefix("W:")).changed() {
                                let raw_w = (pm.bbox_max[0] - pm.bbox_min[0]).abs().max(1e-5);
                                *scale = (w_cm / 100.0) / raw_w;
                                xform_changed = true;
                            }
                            if ui.add(egui::DragValue::new(&mut d_cm).speed(0.2).range(0.5..=500.0).prefix("D:")).changed() {
                                let raw_d = (pm.bbox_max[2] - pm.bbox_min[2]).abs().max(1e-5);
                                *scale = (d_cm / 100.0) / raw_d;
                                xform_changed = true;
                            }
                            if ui.add(egui::DragValue::new(&mut h_cm).speed(0.2).range(0.5..=500.0).prefix("H:")).changed() {
                                let raw_h = (pm.bbox_max[1] - pm.bbox_min[1]).abs().max(1e-5);
                                *scale = (h_cm / 100.0) / raw_h;
                                xform_changed = true;
                            }
                        });
                        let status_y = if bottom_y.abs() < 0.005 {
                            "Pas di meja (Y≈0)".to_string()
                        } else if bottom_y > 0.0 {
                            format!("Melayang +{:.3}m", bottom_y)
                        } else {
                            format!("Tenggelam {:.3}m", bottom_y)
                        };
                        ui.label(format!("Posisi Bawah: {}", status_y));
                    }
                    if xform_changed {
                        self.sync_active_project_to_scene();
                    }
                }
                InspectorTab::Ports => {
                    ui.label("Tambah Port Baru:");
                    ui.horizontal(|ui| {
                        ui.label("ID:");
                        ui.text_edit_singleline(&mut self.new_port_id);
                    });
                    let prev_conn_idx = self.new_port_conn_idx;
                    let conn_label = self.catalog.connectors[self.new_port_conn_idx].label.clone();
                    egui::ComboBox::from_label("Konektor (Katalog)")
                        .selected_text(&conn_label)
                        .show_ui(ui, |ui| {
                            for (i, c) in self.catalog.connectors.iter().enumerate() {
                                ui.selectable_value(&mut self.new_port_conn_idx, i, &c.label);
                            }
                        });
                    if self.new_port_conn_idx != prev_conn_idx {
                        let cid = self.catalog.connectors[self.new_port_conn_idx].id.as_str();
                        self.new_port_role = default_role_for_connector(cid);
                        self.new_port_id = unique_port_id(
                            default_port_id_for_connector(cid),
                            &self.project.manifest.ports,
                        );
                    }
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("new_port_role")
                            .selected_text(role_label(self.new_port_role))
                            .show_ui(ui, |ui| {
                                for r in [
                                    PortRole::Sink,
                                    PortRole::Source,
                                    PortRole::Device,
                                    PortRole::Host,
                                    PortRole::Peer,
                                ] {
                                    ui.selectable_value(&mut self.new_port_role, r, role_label(r));
                                }
                            });
                        egui::ComboBox::from_id_salt("new_port_gender")
                            .selected_text(gender_label(self.new_port_gender))
                            .show_ui(ui, |ui| {
                                for g in [PortGender::Socket, PortGender::Plug] {
                                    ui.selectable_value(&mut self.new_port_gender, g, gender_label(g));
                                }
                            });
                    });
                    if ui.button("Tambah Port ke Node Terpilih").clicked() {
                        self.push_undo();
                        let node = self.project.selected_node.clone();
                        let conn_id = self.catalog.connectors[self.new_port_conn_idx].id.clone();
                        let pid = unique_port_id(&self.new_port_id, &self.project.manifest.ports);
                        self.project.add_port(
                            pid,
                            node,
                            conn_id.clone(),
                            self.new_port_gender,
                            self.new_port_role,
                            0.02,
                        );
                        if let Some(last) = self.project.manifest.ports.last_mut() {
                            if let Some(ref mesh) = self.preview_mesh {
                                last.position = Some(mesh.center());
                            }
                            self.selected_port_idx = Some(self.project.manifest.ports.len() - 1);
                        }
                        self.new_port_id = unique_port_id(
                            default_port_id_for_connector(&conn_id),
                            &self.project.manifest.ports,
                        );
                    }
                    ui.separator();
                    ui.label(format!("Daftar Ports ({}):", self.project.manifest.ports.len()));
                    let mut remove_idx: Option<usize> = None;
                    for (idx, p) in self.project.manifest.ports.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let is_sel = self.selected_port_idx == Some(idx);
                            if ui
                                .selectable_label(
                                    is_sel,
                                    format!("• {} [{}]", p.id, p.connector),
                                )
                                .clicked()
                            {
                                self.selected_port_idx = Some(idx);
                            }
                            if ui.small_button("Hapus").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                    }
                    if let Some(idx) = remove_idx {
                        self.push_undo();
                        self.project.manifest.ports.remove(idx);
                        self.selected_port_idx = None;
                        self.dragging_port_idx = None;
                    }

                    let mut mirror_axis: Option<usize> = None;
                    if let Some(idx) = self.selected_port_idx {
                        let mut undo_snap: Option<ModuleManifest> = None;
                        let pre = self.project.manifest.clone();
                        if let Some(port) = self.project.manifest.ports.get_mut(idx) {
                            ui.separator();
                            ui.strong(format!("Edit Port: {}", port.id));
                            ui.horizontal(|ui| {
                                ui.label("ID:");
                                ui.text_edit_singleline(&mut port.id);
                            });
                            let cur_conn_label = self
                                .catalog
                                .find_connector(&port.connector)
                                .map(|c| c.label.clone())
                                .unwrap_or_else(|| port.connector.clone());
                            let prev_edit_conn = port.connector.clone();
                            egui::ComboBox::from_label("Tipe")
                                .selected_text(&cur_conn_label)
                                .show_ui(ui, |ui| {
                                    for c in &self.catalog.connectors {
                                        ui.selectable_value(&mut port.connector, c.id.clone(), &c.label);
                                    }
                                });
                            if port.connector != prev_edit_conn {
                                port.role = default_role_for_connector(&port.connector);
                            }
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("edit_port_role")
                                    .selected_text(role_label(port.role))
                                    .show_ui(ui, |ui| {
                                        for r in [
                                            PortRole::Sink,
                                            PortRole::Source,
                                            PortRole::Device,
                                            PortRole::Host,
                                            PortRole::Peer,
                                        ] {
                                            ui.selectable_value(&mut port.role, r, role_label(r));
                                        }
                                    });
                                egui::ComboBox::from_id_salt("edit_port_gender")
                                    .selected_text(gender_label(port.gender))
                                    .show_ui(ui, |ui| {
                                        for g in [PortGender::Socket, PortGender::Plug] {
                                            ui.selectable_value(&mut port.gender, g, gender_label(g));
                                        }
                                    });
                            });
                            let speed = self
                                .preview_mesh
                                .as_ref()
                                .map(|m| m.radius() * 0.01)
                                .unwrap_or(0.005);
                            let pos = port.position.get_or_insert([0.0, 0.0, 0.0]);
                            ui.horizontal(|ui| {
                                ui.label("Pos:");
                                ui.add(egui::DragValue::new(&mut pos[0]).speed(speed).prefix("X:"));
                                ui.add(egui::DragValue::new(&mut pos[1]).speed(speed).prefix("Y:"));
                                ui.add(egui::DragValue::new(&mut pos[2]).speed(speed).prefix("Z:"));
                            });
                            let nrm = port.normal.get_or_insert([0.0, 0.0, 1.0]);
                            ui.horizontal(|ui| {
                                ui.label("Arah:");
                                ui.add(egui::DragValue::new(&mut nrm[0]).speed(0.05).range(-1.0..=1.0).prefix("X:"));
                                ui.add(egui::DragValue::new(&mut nrm[1]).speed(0.05).range(-1.0..=1.0).prefix("Y:"));
                                ui.add(egui::DragValue::new(&mut nrm[2]).speed(0.05).range(-1.0..=1.0).prefix("Z:"));
                            });
                            ui.horizontal(|ui| {
                                for (lbl, v) in [
                                    ("+X", [1.0, 0.0, 0.0]),
                                    ("-X", [-1.0, 0.0, 0.0]),
                                    ("+Y", [0.0, 1.0, 0.0]),
                                    ("-Y", [0.0, -1.0, 0.0]),
                                    ("+Z", [0.0, 0.0, 1.0]),
                                    ("-Z", [0.0, 0.0, -1.0]),
                                ] {
                                    if ui.small_button(lbl).clicked() {
                                        *nrm = v;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                if ui.small_button("Mirror X").clicked() {
                                    mirror_axis = Some(0);
                                }
                                if ui.small_button("Mirror Z").clicked() {
                                    mirror_axis = Some(2);
                                }
                            });
                            if *port != pre.ports[idx] {
                                undo_snap = Some(pre);
                            }
                        }
                        if let Some(pre) = undo_snap {
                            self.undo_stack.push(pre);
                            self.redo_stack.clear();
                        }
                    }
                    if let Some(axis) = mirror_axis {
                        if let Some(idx) = self.selected_port_idx {
                            if let Some(src) = self.project.manifest.ports.get(idx).cloned() {
                                self.push_undo();
                                let mut cloned = src;
                                cloned.id = format!("{}_mirror", cloned.id);
                                if let Some(ref mut p) = cloned.position {
                                    p[axis] = -p[axis];
                                }
                                if let Some(ref mut n) = cloned.normal {
                                    n[axis] = -n[axis];
                                }
                                self.project.manifest.ports.push(cloned);
                                self.selected_port_idx = Some(self.project.manifest.ports.len() - 1);
                            }
                        }
                    }
                    ui.separator();
                    ui.strong(format!("Kabel Tambahan ({}):", self.studio_cables.len()));
                    ui.horizontal_wrapped(|ui| {
                        for (lbl, conn) in [
                            ("+ USB-A", "usb_a"),
                            ("+ USB-C PD", "usb_c"),
                            ("+ LAN", "rj45"),
                            ("+ AC Tact", "ac_tactical"),
                            ("+ AC IEC", "ac_iec"),
                            ("+ AC Fig-8", "ac_iec_c8"),
                            ("+ HDMI", "hdmi"),
                            ("+ DP", "displayport"),
                            ("+ VGA", "vga"),
                            ("+ Audio", "audio_35mm"),
                        ] {
                            if ui.small_button(lbl).clicked() {
                                let n = self.studio_cables.len() + 1;
                                let x_off = -0.35 + ((n % 5) as f32) * 0.12;
                                self.studio_cables.push(StudioCable {
                                    id: format!("kabel_{}_{}", conn, n),
                                    connector: conn.to_string(),
                                    end_a: [x_off, 0.025, 0.25],
                                    end_b: [x_off + 0.08, 0.025, 0.36],
                                });
                            }
                        }
                    });
                    let mut rem_cable: Option<usize> = None;
                    for (ci, cab) in self.studio_cables.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("• {} [{}]", cab.id, cab.connector));
                            if ui.small_button("Hapus").clicked() {
                                rem_cable = Some(ci);
                            }
                        });
                    }
                    if let Some(ci) = rem_cable {
                        self.studio_cables.remove(ci);
                        self.dragging_cable_end = None;
                    }
                }
                InspectorTab::Parts => {
                    ui.strong("Preset Konfigurasi Laptop (1-Klik)");
                    ui.horizontal_wrapped(|ui| {
                        let apply_laptop_preset = |app: &mut StudioApp, max_deg: f32, start: f32| {
                            app.push_undo();
                            let nodes = app
                                .project
                                .report
                                .as_ref()
                                .map(|r| r.node_names.clone())
                                .unwrap_or_default();
                            let hinge_node = nodes
                                .iter()
                                .find(|n| {
                                    let l = n.to_lowercase();
                                    l.contains("hinge") || l.contains("pivot")
                                })
                                .or_else(|| {
                                    nodes.iter().find(|n| {
                                        let l = n.to_lowercase();
                                        l.contains("lid") || l.contains("screen")
                                    })
                                })
                                .cloned()
                                .or_else(|| app.project.selected_node.clone())
                                .or_else(|| nodes.first().cloned())
                                .unwrap_or_default();
                            let grab: Vec<String> = nodes
                                .iter()
                                .filter(|n| {
                                    let l = n.to_lowercase();
                                    *n != &hinge_node
                                        && (l.starts_with("lid_")
                                            || l.contains("screen")
                                            || l.contains("bezel")
                                            || l.contains("notch"))
                                })
                                .cloned()
                                .collect();
                            app.project.manifest.parts.retain(|p| p.id() != "lid");
                            app.project.manifest.parts.push(sc_schema::PartDef::Hinge {
                                id: "lid".to_string(),
                                node: hinge_node.clone(),
                                axis: [1.0, 0.0, 0.0],
                                min_deg: 0.0,
                                max_deg,
                                start,
                                grab,
                            });
                            app.parts_test_t.insert("lid".to_string(), start);

                            if let Some(key_ex) = nodes.iter().find(|n| n.starts_with("Key_") || n.starts_with("key_")) {
                                let prefix = if key_ex.starts_with("Key_") { "Key_" } else { "key_" };
                                app.project.manifest.parts.retain(|p| p.id() != "keys");
                                app.project.manifest.parts.push(sc_schema::PartDef::Press {
                                    id: "keys".to_string(),
                                    node_prefix: prefix.to_string(),
                                    axis: [0.0, -1.0, 0.0],
                                    travel_m: 0.0012,
                                });
                            }
                            app.sync_active_project_to_scene();
                            app.console_log.push(format!(
                                "Preset Laptop diterapkan: engsel='{}' (0°..{}°)",
                                hinge_node, max_deg
                            ));
                        };

                        if ui.button("💻 Laptop Standard (-110°)").clicked() {
                            apply_laptop_preset(self, -110.0, 0.9);
                        }
                        if ui.button("📖 Layar 180° (-180°)").clicked() {
                            apply_laptop_preset(self, -180.0, 0.85);
                        }
                        if ui.button("🔄 2-in-1 Flip (-360°)").clicked() {
                            apply_laptop_preset(self, -360.0, 0.75);
                        }
                        if ui.button("⌨ Tambah Keys (Key_*)").clicked() {
                            self.push_undo();
                            let prefix = self
                                .project
                                .report
                                .as_ref()
                                .and_then(|r| {
                                    r.node_names
                                        .iter()
                                        .find(|n| n.to_lowercase().starts_with("key_"))
                                        .map(|n| n[..4].to_string())
                                })
                                .unwrap_or_else(|| "Key_".to_string());
                            self.project.manifest.parts.retain(|p| p.id() != "keys");
                            self.project.manifest.parts.push(sc_schema::PartDef::Press {
                                id: "keys".to_string(),
                                node_prefix: prefix,
                                axis: [0.0, -1.0, 0.0],
                                travel_m: 0.0012,
                            });
                            self.sync_active_project_to_scene();
                        }
                    });
                    ui.separator();
                    ui.strong("Kustom / Manual (Engsel & Tombol)");
                    ui.horizontal(|ui| {
                        ui.label("ID:");
                        ui.text_edit_singleline(&mut self.new_part_id);
                    });
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.new_part_hinge, true, "Hinge (Engsel)");
                        ui.selectable_value(&mut self.new_part_hinge, false, "Press (Tombol)");
                    });
                    ui.horizontal(|ui| {
                        ui.label("Axis:");
                        for (lbl, v) in [
                            ("+X", [1.0, 0.0, 0.0]),
                            ("-X", [-1.0, 0.0, 0.0]),
                            ("+Y", [0.0, 1.0, 0.0]),
                            ("-Y", [0.0, -1.0, 0.0]),
                            ("+Z", [0.0, 0.0, 1.0]),
                            ("-Z", [0.0, 0.0, -1.0]),
                        ] {
                            if ui.small_button(lbl).clicked() {
                                self.new_part_axis = v;
                            }
                        }
                    });
                    if self.new_part_hinge {
                        ui.label(format!(
                            "Node Terpilih: {}",
                            self.project.selected_node.as_deref().unwrap_or("(pilih di Outliner)")
                        ));
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut self.new_part_min_deg).speed(1.0).prefix("Min°:"));
                            ui.add(egui::DragValue::new(&mut self.new_part_max_deg).speed(1.0).prefix("Max°:"));
                            ui.add(egui::DragValue::new(&mut self.new_part_start).speed(0.05).range(0.0..=1.0).prefix("Start:"));
                        });
                        ui.horizontal(|ui| {
                            ui.label("Grab (koma):");
                            ui.text_edit_singleline(&mut self.new_part_grab);
                        });
                    } else {
                        ui.horizontal(|ui| {
                            ui.label("Prefix:");
                            ui.text_edit_singleline(&mut self.new_part_prefix);
                            ui.add(egui::DragValue::new(&mut self.new_part_travel_m).speed(0.0002).range(0.0001..=0.05).prefix("Travel(m):"));
                        });
                    }
                    if ui.button("Tambah Part").clicked() {
                        self.push_undo();
                        let pid = self.new_part_id.trim().to_string();
                        if self.new_part_hinge {
                            let node = self.project.selected_node.clone().unwrap_or_default();
                            let grab: Vec<String> = self
                                .new_part_grab
                                .split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                            self.project.manifest.parts.push(sc_schema::PartDef::Hinge {
                                id: pid,
                                node,
                                axis: self.new_part_axis,
                                min_deg: self.new_part_min_deg,
                                max_deg: self.new_part_max_deg,
                                start: self.new_part_start,
                                grab,
                            });
                        } else {
                            self.project.manifest.parts.push(sc_schema::PartDef::Press {
                                id: pid,
                                node_prefix: self.new_part_prefix.trim().to_string(),
                                axis: self.new_part_axis,
                                travel_m: self.new_part_travel_m,
                            });
                        }
                        self.sync_active_project_to_scene();
                    }
                    ui.separator();
                    ui.label(format!("Daftar Parts ({}):", self.project.manifest.parts.len()));
                    let mut rem_part: Option<usize> = None;
                    for (idx, part) in self.project.manifest.parts.iter().enumerate() {
                        ui.horizontal(|ui| {
                            match part {
                                sc_schema::PartDef::Hinge { id, node, min_deg, max_deg, start, .. } => {
                                    let entry = self.parts_test_t.entry(id.clone()).or_insert(*start);
                                    ui.label(format!("• {} [Hinge: {}]", id, node));
                                    ui.add(egui::Slider::new(entry, 0.0..=1.0).text("t"));
                                    let deg = min_deg + (max_deg - min_deg) * (*entry);
                                    ui.label(format!("{:.0}°", deg));
                                }
                                sc_schema::PartDef::Press { id, node_prefix, .. } => {
                                    let entry = self.parts_test_t.entry(id.clone()).or_insert(0.0);
                                    ui.label(format!("• {} [Press: {}*]", id, node_prefix));
                                    let btn = ui.button("Tekan");
                                    *entry = if btn.is_pointer_button_down_on() { 1.0 } else { 0.0 };
                                }
                            }
                            if ui.small_button("Hapus").clicked() {
                                rem_part = Some(idx);
                            }
                        });
                    }
                    if let Some(idx) = rem_part {
                        self.push_undo();
                        self.project.manifest.parts.remove(idx);
                        self.sync_active_project_to_scene();
                    }
                }
                InspectorTab::Behavior => {
                    if let Some(ref beh) = self.project.manifest.behavior {
                        ui.label(format!("Initial state: {}", beh.initial));
                        for (sname, sdef) in &beh.states {
                            ui.collapsing(format!("State: {}", sname), |ui| {
                                for tr in &sdef.on {
                                    ui.label(format!("on '{}' when {:?}", tr.event, tr.when));
                                }
                            });
                        }
                    }
                }
                InspectorTab::Inspect => {
                    if let Some(ref mut insp) = self.project.manifest.inspect {
                        ui.label("Judul Inspect:");
                        ui.text_edit_singleline(&mut insp.title);
                        for sp in &insp.specs {
                            ui.label(format!(
                                "{}: {}",
                                sp.label,
                                sp.value.as_deref().unwrap_or("—")
                            ));
                        }
                    }
                }
            }
        });

        // Bottom Panel: Console / Lint
        egui::TopBottomPanel::bottom("console").default_height(150.0).show(ctx, |ui| {
            let issues = lint_project(&self.project, &self.catalog);
            ui.horizontal(|ui| {
                ui.heading("Console / Lint");
                ui.label(format!("({} issue)", issues.len()));
            });
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for iss in &issues {
                    let prefix = match iss.severity {
                        LintSeverity::Error => "[ERR]",
                        LintSeverity::Warning => "[WARN]",
                    };
                    ui.label(format!("{} [{}] {}", prefix, iss.path, iss.message));
                }
                for line in self.console_log.iter().rev().take(8) {
                    ui.label(line);
                }
            });
        });

        // Modal Error Dialog
        if let Some(ref err_msg) = self.error_dialog.clone() {
            egui::Window::new("⚠️ Gagal Mengimpor Model 3D")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_max_width(520.0);
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 90, 90),
                        egui::RichText::new("OPERASI DIBATALKAN").strong().size(15.0),
                    );
                    ui.label(
                        egui::RichText::new("Scene, Seleksi, dan Proyek aktif tetap utuh tanpa perubahan.")
                            .italics(),
                    );
                    ui.separator();
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(err_msg).size(13.0));
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if ui.button(egui::RichText::new("        OK        ").strong()).clicked() {
                            self.error_dialog = None;
                        }
                    });
                });
        }

        // Center Panel: 3D Gizmo Preview
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(ref err_msg) = self.error_dialog {
                ui.horizontal(|ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 80, 80),
                        format!("⛔ Gagal Impor: {}", err_msg.lines().next().unwrap_or(err_msg)),
                    );
                });
                ui.separator();
            }
            ui.horizontal(|ui| {
                ui.heading("Viewport 3D Gizmo Preview");
                ui.checkbox(&mut self.show_placeholder, "Grid Meja");
                if ui.small_button("Reset Cam").clicked()
                    || (!ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Home)))
                {
                    self.cam_pan = [0.0, 0.0, 0.0];
                    self.cam_yaw = 0.6;
                    self.cam_pitch = 0.35;
                    self.cam_zoom = 1.0;
                }
                ui.label("(Kiri: Orbit/Port | Kanan/Tengah/Shift+Kiri/WASD: Geser | Scroll: Zoom)");
            });
            let (rect, resp) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
            if resp.hovered() {
                let scroll = ui.input(|i| i.raw_scroll_delta.y);
                if scroll.abs() > 0.0 {
                    self.cam_zoom = (self.cam_zoom * (1.0 + scroll * 0.0015)).clamp(0.05, 8.0);
                }
            }
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(18, 22, 28));

            let obj_scale = self.project.manifest.scale.unwrap_or(1.0);
            let obj_offset = std::cell::Cell::new(self.project.manifest.offset.unwrap_or([0.0, 0.0, 0.0]));
            let to_world = |p: [f32; 3]| -> [f32; 3] {
                let off = obj_offset.get();
                [
                    off[0] + p[0] * obj_scale,
                    off[1] + p[1] * obj_scale,
                    off[2] + p[2] * obj_scale,
                ]
            };

            let center = rect.center();
            let (base_center, model_radius) = if self.show_placeholder {
                ([-0.12, 0.10, 0.08], 0.65)
            } else if let Some(ref mesh) = self.preview_mesh {
                (to_world(mesh.center()), (mesh.radius() * obj_scale).max(0.05))
            } else if let Some(ref rep) = self.project.report {
                let c = to_world([
                    (rep.bbox_min[0] + rep.bbox_max[0]) * 0.5,
                    (rep.bbox_min[1] + rep.bbox_max[1]) * 0.5,
                    (rep.bbox_min[2] + rep.bbox_max[2]) * 0.5,
                ]);
                let r = (((rep.bbox_max[0] - rep.bbox_min[0]).powi(2)
                    + (rep.bbox_max[1] - rep.bbox_min[1]).powi(2)
                    + (rep.bbox_max[2] - rep.bbox_min[2]).powi(2))
                .sqrt()
                .mul_add(0.5, 0.0)
                    * obj_scale)
                    .max(0.05);
                (c, r)
            } else {
                ([0.0, 0.0, 0.0], 0.5)
            };
            let model_center = [
                base_center[0] + self.cam_pan[0],
                base_center[1] + self.cam_pan[1],
                base_center[2] + self.cam_pan[2],
            ];

            let fit_scale = (rect.width().min(rect.height()) * 0.38 / model_radius) * self.cam_zoom;
            let cy = self.cam_yaw.cos();
            let sy = self.cam_yaw.sin();
            let cp = self.cam_pitch.cos();
            let sp = self.cam_pitch.sin();

            let rotate_vec = |v: [f32; 3]| -> [f32; 3] {
                let rx = v[0] * cy - v[2] * sy;
                let rz0 = v[0] * sy + v[2] * cy;
                let ry = v[1] * cp - rz0 * sp;
                let rz = v[1] * sp + rz0 * cp;
                [rx, ry, rz]
            };

            let inv_rotate_vec = |r: [f32; 3]| -> [f32; 3] {
                // Inverse of pitch then yaw
                let vy = r[1] * cp + r[2] * sp;
                let vz0 = -r[1] * sp + r[2] * cp;
                let vx = r[0] * cy + vz0 * sy;
                let vz = -r[0] * sy + vz0 * cy;
                [vx, vy, vz]
            };

            let project_pt = |p: [f32; 3]| -> (egui::Pos2, f32) {
                let rel = [
                    p[0] - model_center[0],
                    p[1] - model_center[1],
                    p[2] - model_center[2],
                ];
                let r = rotate_vec(rel);
                (
                    egui::pos2(center.x + r[0] * fit_scale, center.y - r[1] * fit_scale),
                    r[2],
                )
            };

            let local_obj_center = if let Some(ref pmesh) = self.preview_mesh {
                pmesh.center()
            } else if let Some(ref rep) = self.project.report {
                [
                    (rep.bbox_min[0] + rep.bbox_max[0]) * 0.5,
                    (rep.bbox_min[1] + rep.bbox_max[1]) * 0.5,
                    (rep.bbox_min[2] + rep.bbox_max[2]) * 0.5,
                ]
            } else {
                [0.0, 0.0, 0.0]
            };

            let norm_or_zero = |v: egui::Vec2| {
                let l = v.length();
                if l > 1e-3 {
                    v / l
                } else {
                    egui::Vec2::ZERO
                }
            };

            let gizmo_axis_len = 80.0 / fit_scale.max(1e-4);
            let calc_gizmo_screen = |off: [f32; 3]| -> ([f32; 3], egui::Pos2, egui::Pos2, egui::Pos2, egui::Pos2) {
                let c3d = [
                    off[0] + local_obj_center[0] * obj_scale,
                    off[1] + local_obj_center[1] * obj_scale,
                    off[2] + local_obj_center[2] * obj_scale,
                ];
                let (pt_c, _) = project_pt(c3d);
                let (pt_x, _) = project_pt([c3d[0] + gizmo_axis_len, c3d[1], c3d[2]]);
                let (pt_y, _) = project_pt([c3d[0], c3d[1] + gizmo_axis_len, c3d[2]]);
                let (pt_z, _) = project_pt([c3d[0], c3d[1], c3d[2] + gizmo_axis_len]);
                (c3d, pt_c, pt_x, pt_y, pt_z)
            };

            let (_, pt_c, pt_x, pt_y, pt_z) = calc_gizmo_screen(obj_offset.get());

            // Hover hit-test untuk 3D Translation Gizmo objek aktif
            let mut hovered_gizmo = None;
            if self.selection.object_id.is_some() {
                if let Some(pointer) = resp.hover_pos() {
                    let d_c = pointer.distance(pt_c);
                    let tip_ext_x = pt_x + norm_or_zero(pt_x - pt_c) * 14.0;
                    let tip_ext_y = pt_y + norm_or_zero(pt_y - pt_c) * 14.0;
                    let tip_ext_z = pt_z + norm_or_zero(pt_z - pt_c) * 14.0;
                    let d_x = dist_to_segment(pointer, pt_c, tip_ext_x);
                    let d_y = dist_to_segment(pointer, pt_c, tip_ext_y);
                    let d_z = dist_to_segment(pointer, pt_c, tip_ext_z);

                    if d_c <= 12.0 {
                        hovered_gizmo = Some(GizmoAxis::Center);
                    } else {
                        let mut best = 12.0f32;
                        if d_x < best {
                            best = d_x;
                            hovered_gizmo = Some(GizmoAxis::X);
                        }
                        if d_y < best {
                            best = d_y;
                            hovered_gizmo = Some(GizmoAxis::Y);
                        }
                        if d_z < best {
                            hovered_gizmo = Some(GizmoAxis::Z);
                        }
                    }
                }
            }
            self.hovered_gizmo_axis = hovered_gizmo;

            if self.hovered_gizmo_axis.is_some() || self.dragging_gizmo_axis.is_some() {
                ctx.set_cursor_icon(if self.dragging_gizmo_axis.is_some() {
                    egui::CursorIcon::Grabbing
                } else {
                    egui::CursorIcon::Grab
                });
            }

            if resp.drag_started() || resp.clicked() {
                if let Some(pointer) = resp.interact_pointer_pos() {
                    let mut hit_idx: Option<usize> = None;
                    let mut best_dist = 16.0f32;
                    for (i, p) in self.project.manifest.ports.iter().enumerate() {
                        let pos = to_world(p.position.unwrap_or([0.0, 0.0, 0.0]));
                        let (pt, _) = project_pt(pos);
                        let d = pt.distance(pointer);
                        if d < best_dist {
                            best_dist = d;
                            hit_idx = Some(i);
                        }
                    }
                    if let Some(i) = hit_idx {
                        self.selected_port_idx = Some(i);
                        if resp.drag_started() {
                            self.push_undo();
                            self.dragging_port_idx = Some(i);
                        }
                    } else if resp.drag_started() && self.hovered_gizmo_axis.is_some() {
                        self.push_undo();
                        self.dragging_gizmo_axis = self.hovered_gizmo_axis;
                    } else if resp.clicked() {
                        let mut hit_obj: Option<(usize, f32)> = None;
                        for (oi, obj) in self.scene.objects.iter().enumerate() {
                            if !obj.visible {
                                continue;
                            }
                            let Some(ref omesh) = obj.mesh else {
                                continue;
                            };
                            let c = [
                                obj.world_pos[0] + omesh.center()[0] * obj.scale,
                                obj.world_pos[1] + omesh.center()[1] * obj.scale,
                                obj.world_pos[2] + omesh.center()[2] * obj.scale,
                            ];
                            let (c2, z) = project_pt(c);
                            let rad_px = (omesh.radius() * obj.scale * fit_scale).max(20.0);
                            if c2.distance(pointer) <= rad_px && hit_obj.is_none_or(|(_, bz)| z > bz) {
                                hit_obj = Some((oi, z));
                            }
                        }
                        if let Some((oi, _)) = hit_obj {
                            self.open_scene_object(oi);
                        }
                    } else if resp.drag_started() {
                        let mut hit_cab: Option<(usize, bool)> = None;
                        let mut best_c = 16.0f32;
                        for (ci, cab) in self.studio_cables.iter().enumerate() {
                            for (is_a, pt3) in [(true, cab.end_a), (false, cab.end_b)] {
                                let (pt2, _) = project_pt(pt3);
                                let d = pt2.distance(pointer);
                                if d < best_c {
                                    best_c = d;
                                    hit_cab = Some((ci, is_a));
                                }
                            }
                        }
                        self.dragging_cable_end = hit_cab;
                    }
                }
            }

            if resp.dragged() {
                let delta = resp.drag_delta();
                if let Some(axis) = self.dragging_gizmo_axis {
                    let mut cur_off = obj_offset.get();
                    match axis {
                        GizmoAxis::X => {
                            let dir = pt_x - pt_c;
                            let len_sq = dir.length_sq();
                            if len_sq > 4.0 {
                                let dm = (delta.dot(dir) / len_sq) * gizmo_axis_len;
                                cur_off[0] += dm;
                            }
                        }
                        GizmoAxis::Y => {
                            let dir = pt_y - pt_c;
                            let len_sq = dir.length_sq();
                            if len_sq > 4.0 {
                                let dm = (delta.dot(dir) / len_sq) * gizmo_axis_len;
                                cur_off[1] += dm;
                            }
                        }
                        GizmoAxis::Z => {
                            let dir = pt_z - pt_c;
                            let len_sq = dir.length_sq();
                            if len_sq > 4.0 {
                                let dm = (delta.dot(dir) / len_sq) * gizmo_axis_len;
                                cur_off[2] += dm;
                            }
                        }
                        GizmoAxis::Center => {
                            let world_delta = inv_rotate_vec([
                                delta.x / fit_scale.max(1e-4),
                                -delta.y / fit_scale.max(1e-4),
                                0.0,
                            ]);
                            cur_off[0] += world_delta[0];
                            cur_off[1] += world_delta[1];
                            cur_off[2] += world_delta[2];
                        }
                    }
                    obj_offset.set(cur_off);
                    self.project.manifest.offset = Some(cur_off);
                    if let Some(ref sel_id) = self.selection.object_id {
                        if let Some(obj) = self.scene.objects.iter_mut().find(|o| &o.id == sel_id) {
                            obj.world_pos = cur_off;
                            obj.manifest.offset = Some(cur_off);
                        }
                    }
                } else if let Some(i) = self.dragging_port_idx {
                    // Raycast snap ke permukaan mesh aktif bila pointer di atas mesh
                    let mut snapped: Option<([f32; 3], [f32; 3])> = None;
                    if let (Some(pointer), Some(ref pmesh)) = (resp.interact_pointer_pos(), &self.preview_mesh) {
                        let rx = (pointer.x - center.x) / fit_scale.max(1e-4);
                        let ry = -(pointer.y - center.y) / fit_scale.max(1e-4);
                        let mut best_z = f32::NEG_INFINITY;
                        for tri in &pmesh.tris {
                            let w0 = to_world(tri.pts[0]);
                            let w1 = to_world(tri.pts[1]);
                            let w2 = to_world(tri.pts[2]);
                            let r0 = rotate_vec([w0[0] - model_center[0], w0[1] - model_center[1], w0[2] - model_center[2]]);
                            let r1 = rotate_vec([w1[0] - model_center[0], w1[1] - model_center[1], w1[2] - model_center[2]]);
                            let r2 = rotate_vec([w2[0] - model_center[0], w2[1] - model_center[1], w2[2] - model_center[2]]);
                            let denom = (r1[1] - r2[1]) * (r0[0] - r2[0]) + (r2[0] - r1[0]) * (r0[1] - r2[1]);
                            if denom.abs() < 1e-8 {
                                continue;
                            }
                            let a = ((r1[1] - r2[1]) * (rx - r2[0]) + (r2[0] - r1[0]) * (ry - r2[1])) / denom;
                            let b = ((r2[1] - r0[1]) * (rx - r2[0]) + (r0[0] - r2[0]) * (ry - r2[1])) / denom;
                            let c = 1.0 - a - b;
                            if a >= 0.0 && b >= 0.0 && c >= 0.0 {
                                let rz = a * r0[2] + b * r1[2] + c * r2[2];
                                if rz > best_z {
                                    best_z = rz;
                                    let lp = [
                                        a * tri.pts[0][0] + b * tri.pts[1][0] + c * tri.pts[2][0],
                                        a * tri.pts[0][1] + b * tri.pts[1][1] + c * tri.pts[2][1],
                                        a * tri.pts[0][2] + b * tri.pts[1][2] + c * tri.pts[2][2],
                                    ];
                                    snapped = Some((lp, tri.normal));
                                }
                            }
                        }
                    }
                    if let Some(port) = self.project.manifest.ports.get_mut(i) {
                        if let Some((hit_local, hit_nrm)) = snapped {
                            port.position = Some(hit_local);
                            port.normal = Some(hit_nrm);
                        } else {
                            let world_delta = inv_rotate_vec([
                                delta.x / fit_scale.max(1e-4),
                                -delta.y / fit_scale.max(1e-4),
                                0.0,
                            ]);
                            let pos = port.position.get_or_insert([0.0, 0.0, 0.0]);
                            let s_inv = 1.0 / obj_scale.max(1e-4);
                            pos[0] += world_delta[0] * s_inv;
                            pos[1] += world_delta[1] * s_inv;
                            pos[2] += world_delta[2] * s_inv;
                        }
                    }
                } else if let Some((ci, is_a)) = self.dragging_cable_end {
                    if let Some(cab) = self.studio_cables.get_mut(ci) {
                        let world_delta = inv_rotate_vec([
                            delta.x / fit_scale.max(1e-4),
                            -delta.y / fit_scale.max(1e-4),
                            0.0,
                        ]);
                        let end = if is_a { &mut cab.end_a } else { &mut cab.end_b };
                        end[0] += world_delta[0];
                        end[1] = (end[1] + world_delta[1]).max(0.015);
                        end[2] += world_delta[2];
                    }
                } else {
                    let pan_btn = resp.dragged_by(egui::PointerButton::Secondary)
                        || resp.dragged_by(egui::PointerButton::Middle)
                        || ctx.input(|i| i.modifiers.shift);
                    if pan_btn {
                        let world_delta = inv_rotate_vec([
                            -delta.x / fit_scale.max(1e-4),
                            delta.y / fit_scale.max(1e-4),
                            0.0,
                        ]);
                        self.cam_pan[0] += world_delta[0];
                        self.cam_pan[1] += world_delta[1];
                        self.cam_pan[2] += world_delta[2];
                    } else {
                        self.cam_yaw += delta.x * 0.01;
                        self.cam_pitch = (self.cam_pitch + delta.y * 0.01).clamp(-1.45, 1.45);
                    }
                }
            }

            if !ctx.wants_keyboard_input() {
                let kb_step = (model_radius / self.cam_zoom) * 0.03;
                let fwd_x = -self.cam_yaw.sin();
                let fwd_z = -self.cam_yaw.cos();
                let right_x = self.cam_yaw.cos();
                let right_z = -self.cam_yaw.sin();
                ctx.input(|i| {
                    if i.key_down(egui::Key::W) {
                        self.cam_pan[0] += fwd_x * kb_step;
                        self.cam_pan[2] += fwd_z * kb_step;
                    }
                    if i.key_down(egui::Key::S) {
                        self.cam_pan[0] -= fwd_x * kb_step;
                        self.cam_pan[2] -= fwd_z * kb_step;
                    }
                    if i.key_down(egui::Key::D) {
                        self.cam_pan[0] += right_x * kb_step;
                        self.cam_pan[2] += right_z * kb_step;
                    }
                    if i.key_down(egui::Key::A) {
                        self.cam_pan[0] -= right_x * kb_step;
                        self.cam_pan[2] -= right_z * kb_step;
                    }
                    if i.key_down(egui::Key::E) {
                        self.cam_pan[1] += kb_step;
                    }
                    if i.key_down(egui::Key::Q) {
                        self.cam_pan[1] -= kb_step;
                    }
                });
            }

            if resp.drag_stopped() {
                self.dragging_gizmo_axis = None;
                self.dragging_port_idx = None;
                self.dragging_cable_end = None;
            }

            // Placeholder Meja (Y=0) & Referensi Skala Nyata (Pelican Case + Mini PC)
            if self.show_placeholder {
                let grid_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(70, 80, 95, 90));
                for i in 0..=10 {
                    let x = -0.9 + (i as f32) * 0.15;
                    let (a, _) = project_pt([x, 0.0, -0.35]);
                    let (b, _) = project_pt([x, 0.0, 0.55]);
                    painter.line_segment([a, b], grid_stroke);
                }
                for j in 0..=6 {
                    let z = -0.35 + (j as f32) * 0.15;
                    let (a, _) = project_pt([-0.9, 0.0, z]);
                    let (b, _) = project_pt([0.6, 0.0, z]);
                    painter.line_segment([a, b], grid_stroke);
                }
            }

            // Render gabungan 3D mesh: objek scene yang sudah ada + model aktif yang sedang diedit
            {
                let mut draw_list: Vec<(f32, [egui::Pos2; 3], egui::Color32)> = Vec::new();

                for obj in &self.scene.objects {
                    if !obj.visible || (self.project.manifest.id == obj.id && (self.editing_builtin_id.is_some() || !obj.is_builtin)) {
                        continue;
                    }
                    if obj.mesh.is_none() && obj.id == "wall_outlet" {
                        let wp = obj.world_pos;
                        let (pa, _) = project_pt([wp[0] - 0.18, wp[1] - 0.055, wp[2] - 0.025]);
                        let (pb, _) = project_pt([wp[0] + 0.18, wp[1] + 0.055, wp[2] + 0.025]);
                        let r = egui::Rect::from_two_pos(pa, pb);
                        painter.rect_filled(r, 2.0, egui::Color32::from_rgb(75, 78, 86));
                        painter.rect_stroke(r, 2.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(130, 135, 145)));
                        continue;
                    }
                    let Some(ref omesh) = obj.mesh else {
                        continue;
                    };
                    let wp = obj.world_pos;
                    let ws = obj.scale;
                    for tri in &omesh.tris {
                        let rn = rotate_vec(tri.normal);
                        if rn[2] < -0.05 {
                            continue;
                        }
                        let xform = |p: [f32; 3]| [
                            wp[0] + p[0] * ws,
                            wp[1] + p[1] * ws,
                            wp[2] + p[2] * ws,
                        ];
                        let (p0, z0) = project_pt(xform(tri.pts[0]));
                        let (p1, z1) = project_pt(xform(tri.pts[1]));
                        let (p2, z2) = project_pt(xform(tri.pts[2]));
                        let depth = (z0 + z1 + z2) / 3.0;
                        let light = (rn[0] * 0.35 + rn[1] * 0.55 + rn[2] * 0.75).clamp(0.18, 1.0);
                        let color = egui::Color32::from_rgb(
                            (125.0 * light) as u8,
                            (130.0 * light) as u8,
                            (138.0 * light) as u8,
                        );
                        draw_list.push((depth, [p0, p1, p2], color));
                    }
                }

                if let Some(ref pmesh) = self.preview_mesh {
                    let selected_node = self.project.selected_node.as_deref();
                    for tri in &pmesh.tris {
                        let rn = rotate_vec(tri.normal);
                        if rn[2] < -0.05 {
                            continue;
                        }
                        let (p0, z0) = project_pt(to_world(tri.pts[0]));
                        let (p1, z1) = project_pt(to_world(tri.pts[1]));
                        let (p2, z2) = project_pt(to_world(tri.pts[2]));
                        let depth = (z0 + z1 + z2) / 3.0;
                        let light = (rn[0] * 0.35 + rn[1] * 0.55 + rn[2] * 0.75).clamp(0.18, 1.0);
                        let is_sel = selected_node == Some(tri.node_name.as_str());
                        let color = if is_sel {
                            egui::Color32::from_rgb(
                                (70.0 * light) as u8,
                                (200.0 * light) as u8,
                                (255.0 * light) as u8,
                            )
                        } else {
                            egui::Color32::from_rgb(
                                (175.0 * light) as u8,
                                (188.0 * light) as u8,
                                (205.0 * light) as u8,
                            )
                        };
                        draw_list.push((depth, [p0, p1, p2], color));
                    }
                }

                if !draw_list.is_empty() {
                    // Frustum Culling + Painter's Algorithm (back-to-front)
                    let min_x = rect.min.x;
                    let min_y = rect.min.y;
                    let max_x = rect.max.x;
                    let max_y = rect.max.y;
                    draw_list.retain(|(_, pts, _)| {
                        let tmin_x = pts[0].x.min(pts[1].x).min(pts[2].x);
                        let tmax_x = pts[0].x.max(pts[1].x).max(pts[2].x);
                        let tmin_y = pts[0].y.min(pts[1].y).min(pts[2].y);
                        let tmax_y = pts[0].y.max(pts[1].y).max(pts[2].y);
                        tmax_x >= min_x && tmin_x <= max_x && tmax_y >= min_y && tmin_y <= max_y
                    });
                    draw_list.sort_by(|a, b| a.0.total_cmp(&b.0));
                    let mut egui_mesh = egui::Mesh::default();
                    for (_, pts, color) in draw_list {
                        let base = egui_mesh.vertices.len() as u32;
                        egui_mesh.colored_vertex(pts[0], color);
                        egui_mesh.colored_vertex(pts[1], color);
                        egui_mesh.colored_vertex(pts[2], color);
                        egui_mesh.add_triangle(base, base + 1, base + 2);
                    }
                    painter.add(egui::Shape::mesh(egui_mesh));
                }
            }

            // Kabel tambahan di IDE (catenary + plug endpoints)
            for cab in &self.studio_cables {
                let col = connector_color(&cab.connector);
                let steps = 12usize;
                let mut prev: Option<egui::Pos2> = None;
                for s in 0..=steps {
                    let t = (s as f32) / (steps as f32);
                    let sag = (t * std::f32::consts::PI).sin() * 0.03;
                    let p3 = [
                        cab.end_a[0] + (cab.end_b[0] - cab.end_a[0]) * t,
                        (cab.end_a[1] + (cab.end_b[1] - cab.end_a[1]) * t - sag).max(0.005),
                        cab.end_a[2] + (cab.end_b[2] - cab.end_a[2]) * t,
                    ];
                    let (p2, _) = project_pt(p3);
                    if let Some(p_prev) = prev {
                        painter.line_segment([p_prev, p2], egui::Stroke::new(2.5, col));
                    }
                    prev = Some(p2);
                }
                for pt3 in [cab.end_a, cab.end_b] {
                    let (pt2, _) = project_pt(pt3);
                    painter.circle_filled(pt2, 5.5, col);
                    painter.circle_stroke(pt2, 5.5, egui::Stroke::new(1.2, egui::Color32::WHITE));
                }
            }

            if let Some(ref pmesh) = self.preview_mesh {

                // 3D Bounding box wireframe
                let bmin = to_world(pmesh.bbox_min);
                let bmax = to_world(pmesh.bbox_max);
                let corners = [
                    [bmin[0], bmin[1], bmin[2]],
                    [bmax[0], bmin[1], bmin[2]],
                    [bmax[0], bmax[1], bmin[2]],
                    [bmin[0], bmax[1], bmin[2]],
                    [bmin[0], bmin[1], bmax[2]],
                    [bmax[0], bmin[1], bmax[2]],
                    [bmax[0], bmax[1], bmax[2]],
                    [bmin[0], bmax[1], bmax[2]],
                ];
                let edges = [
                    (0, 1), (1, 2), (2, 3), (3, 0),
                    (4, 5), (5, 6), (6, 7), (7, 4),
                    (0, 4), (1, 5), (2, 6), (3, 7),
                ];
                let bb_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(92, 200, 255, 110));
                for (a, b) in edges {
                    let (pa, _) = project_pt(corners[a]);
                    let (pb, _) = project_pt(corners[b]);
                    painter.line_segment([pa, pb], bb_stroke);
                }
            }

            // Port gizmos objek scene (berwarna per tipe + indikator label untuk wall_outlet)
            if self.show_placeholder {
                for obj in &self.scene.objects {
                    if !obj.visible || (self.project.manifest.id == obj.id && (self.editing_builtin_id.is_some() || !obj.is_builtin)) {
                        continue;
                    }
                    let is_wall = obj.id == "wall_outlet";
                    for p in &obj.manifest.ports {
                        let lp = p.position.unwrap_or([0.0, 0.0, 0.0]);
                        let wp = [
                            obj.world_pos[0] + lp[0] * obj.scale,
                            obj.world_pos[1] + lp[1] * obj.scale,
                            obj.world_pos[2] + lp[2] * obj.scale,
                        ];
                        let (pt, _) = project_pt(wp);
                        let col = connector_color(&p.connector);
                        painter.circle_filled(pt, if is_wall { 5.5 } else { 4.5 }, col);
                        if is_wall {
                            painter.circle_stroke(pt, 5.5, egui::Stroke::new(1.0, egui::Color32::WHITE));
                            let lbl = short_connector_label(&p.connector);
                            let below = lp[1] < 0.0;
                            let lbl_pos = pt + egui::vec2(0.0, if below { 12.0 } else { -12.0 });
                            painter.text(
                                lbl_pos,
                                if below { egui::Align2::CENTER_TOP } else { egui::Align2::CENTER_BOTTOM },
                                lbl,
                                egui::FontId::monospace(10.0),
                                col,
                            );
                        } else if resp.hover_pos().is_some_and(|hp| hp.distance(pt) < 16.0) {
                            painter.text(
                                pt + egui::vec2(6.0, -10.0),
                                egui::Align2::LEFT_BOTTOM,
                                format!("{} ({})", p.id, p.connector),
                                egui::FontId::monospace(11.0),
                                egui::Color32::WHITE,
                            );
                        }
                    }
                }
            }

            // Port gizmos model aktif (berwarna per tipe)
            let gizmo_len = (model_radius * 0.25).max(0.05);
            for (i, p) in self.project.manifest.ports.iter().enumerate() {
                let pos = to_world(p.position.unwrap_or([0.0, 0.0, 0.0]));
                let nrm = p.normal.unwrap_or([0.0, 0.0, 1.0]);
                let (pt, _) = project_pt(pos);
                let tip = [
                    pos[0] + nrm[0] * gizmo_len,
                    pos[1] + nrm[1] * gizmo_len,
                    pos[2] + nrm[2] * gizmo_len,
                ];
                let (pt_tip, _) = project_pt(tip);
                let is_sel = self.selected_port_idx == Some(i);
                if is_sel {
                    painter.circle_stroke(pt, 10.0, egui::Stroke::new(2.0, egui::Color32::from_rgb(255, 165, 40)));
                }
                painter.circle_filled(pt, 6.0, connector_color(&p.connector));
                painter.arrow(pt, pt_tip - pt, egui::Stroke::new(2.0, egui::Color32::YELLOW));
                let hovered_pt = resp.hover_pos().is_some_and(|hp| hp.distance(pt) < 18.0);
                if is_sel || hovered_pt {
                    painter.text(
                        pt + egui::vec2(8.0, -14.0),
                        egui::Align2::LEFT_BOTTOM,
                        format!("{} ({})", p.id, p.connector),
                        egui::FontId::monospace(12.0),
                        egui::Color32::WHITE,
                    );
                }
            }

            // Indikator Visual Parts (Engsel) di Viewport IDE
            for part in &self.project.manifest.parts {
                if let sc_schema::PartDef::Hinge {
                    id,
                    node,
                    axis,
                    min_deg,
                    max_deg,
                    start,
                    ..
                } = part
                {
                    let piv_local = self
                        .preview_mesh
                        .as_ref()
                        .and_then(|pm| {
                            let mut sum = [0.0f32; 3];
                            let mut cnt = 0usize;
                            for tri in &pm.tris {
                                if &tri.node_name == node {
                                    for pt in &tri.pts {
                                        sum[0] += pt[0];
                                        sum[1] += pt[1];
                                        sum[2] += pt[2];
                                        cnt += 1;
                                    }
                                }
                            }
                            if cnt > 0 {
                                Some([sum[0] / cnt as f32, sum[1] / cnt as f32, sum[2] / cnt as f32])
                            } else {
                                Some(pm.center())
                            }
                        })
                        .unwrap_or([0.0, 0.0, 0.0]);
                    let piv_w = to_world(piv_local);
                    let ax_len = (model_radius * 0.35).max(0.08);
                    let alen = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt().max(1e-4);
                    let nax = [axis[0] / alen, axis[1] / alen, axis[2] / alen];
                    let (p_a, _) = project_pt([
                        piv_w[0] - nax[0] * ax_len,
                        piv_w[1] - nax[1] * ax_len,
                        piv_w[2] - nax[2] * ax_len,
                    ]);
                    let (p_b, _) = project_pt([
                        piv_w[0] + nax[0] * ax_len,
                        piv_w[1] + nax[1] * ax_len,
                        piv_w[2] + nax[2] * ax_len,
                    ]);
                    let (p_c, _) = project_pt(piv_w);
                    let col = egui::Color32::from_rgb(235, 110, 255);
                    painter.line_segment([p_a, p_b], egui::Stroke::new(2.5, col));
                    painter.circle_filled(p_c, 5.0, col);
                    let cur_t = *self.parts_test_t.get(id).unwrap_or(start);
                    let deg = min_deg + (max_deg - min_deg) * cur_t;
                    painter.text(
                        p_c + egui::vec2(8.0, -10.0),
                        egui::Align2::LEFT_BOTTOM,
                        format!("Engsel: {} ({:.0}°)", id, deg),
                        egui::FontId::monospace(11.0),
                        col,
                    );
                }
            }

            // 3D Translation Gizmo untuk objek yang dipilih (termasuk objek baru ditambahkan)
            if self.selection.object_id.is_some() {
                let cur_off = obj_offset.get();
                let (_, d_pt_c, d_pt_x, d_pt_y, d_pt_z) = calc_gizmo_screen(cur_off);
                let active_axis = self.dragging_gizmo_axis.or(self.hovered_gizmo_axis);

                let draw_axis = |tip: egui::Pos2, color: egui::Color32, is_active: bool, label: &str| {
                    let stroke_w = if is_active { 4.0 } else { 2.5 };
                    let col = if is_active {
                        egui::Color32::from_rgb(255, 255, 255)
                    } else {
                        color
                    };
                    painter.line_segment([d_pt_c, tip], egui::Stroke::new(stroke_w, col));
                    let dir = tip - d_pt_c;
                    if dir.length() > 6.0 {
                        let unit = norm_or_zero(dir);
                        let perp = egui::vec2(-unit.y, unit.x);
                        let arrow_size = if is_active { 12.0 } else { 9.0 };
                        let p_tip = tip;
                        let p_left = tip - unit * arrow_size + perp * (arrow_size * 0.45);
                        let p_right = tip - unit * arrow_size - perp * (arrow_size * 0.45);
                        painter.add(egui::Shape::convex_polygon(
                            vec![p_tip, p_left, p_right],
                            col,
                            egui::Stroke::NONE,
                        ));
                    }
                    let text_col = if is_active { egui::Color32::WHITE } else { color };
                    painter.text(
                        tip + norm_or_zero(tip - d_pt_c) * 14.0,
                        egui::Align2::CENTER_CENTER,
                        label,
                        egui::FontId::monospace(if is_active { 13.0 } else { 11.0 }),
                        text_col,
                    );
                };

                // X: Merah (Samping Kiri / Kanan)
                let is_x = matches!(active_axis, Some(GizmoAxis::X));
                draw_axis(d_pt_x, egui::Color32::from_rgb(245, 70, 70), is_x, "X");

                // Y: Hijau (Atas / Bawah)
                let is_y = matches!(active_axis, Some(GizmoAxis::Y));
                draw_axis(d_pt_y, egui::Color32::from_rgb(60, 220, 80), is_y, "Y");

                // Z: Biru (Depan / Belakang)
                let is_z = matches!(active_axis, Some(GizmoAxis::Z));
                draw_axis(d_pt_z, egui::Color32::from_rgb(60, 150, 255), is_z, "Z");

                // Center handle: Bebas bidang kamera
                let is_c = matches!(active_axis, Some(GizmoAxis::Center));
                let center_color = if is_c {
                    egui::Color32::from_rgb(255, 230, 80)
                } else {
                    egui::Color32::from_rgba_unmultiplied(220, 220, 220, 200)
                };
                painter.circle_filled(d_pt_c, if is_c { 7.0 } else { 5.0 }, center_color);
                painter.circle_stroke(
                    d_pt_c,
                    if is_c { 9.0 } else { 6.5 },
                    egui::Stroke::new(1.5, egui::Color32::from_black_alpha(180)),
                );

                // Tooltip / badge koordinat saat gizmo sedang digeser
                if let Some(axis) = self.dragging_gizmo_axis {
                    let axis_name = match axis {
                        GizmoAxis::X => "X (Kiri/Kanan)",
                        GizmoAxis::Y => "Y (Atas/Bawah)",
                        GizmoAxis::Z => "Z (Depan/Belakang)",
                        GizmoAxis::Center => "Bebas (Plane)",
                    };
                    let info_text = format!(
                        "{} | X:{:+.3} Y:{:+.3} Z:{:+.3} m",
                        axis_name, cur_off[0], cur_off[1], cur_off[2]
                    );
                    let badge_pos = d_pt_c + egui::vec2(16.0, -26.0);
                    painter.rect_filled(
                        egui::Rect::from_min_size(badge_pos - egui::vec2(4.0, 2.0), egui::vec2(230.0, 22.0)),
                        4.0,
                        egui::Color32::from_black_alpha(225),
                    );
                    painter.text(
                        badge_pos + egui::vec2(6.0, 3.0),
                        egui::Align2::LEFT_TOP,
                        info_text,
                        egui::FontId::monospace(11.0),
                        egui::Color32::from_rgb(255, 215, 0),
                    );
                }
            }
        });
    }
}
