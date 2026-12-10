mod battery_box;
mod connector_registry;
mod dev_edit;
mod hud_ui;
mod laptop_state;
mod office_env;
mod parts;
mod rack_server;
mod screen_ui;

use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::input::mouse::{MouseMotion, MouseScrollUnit, MouseWheel};
use bevy::pbr::DirectionalLightShadowMap;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use office_env::OcclusionTarget;
use sc_assets::ModuleRegistry;
use sc_core::{obstacle_detour_length, CableObstacle, CoreWorld, PortAddr, PortState, VerletCable};
use sc_schema::{default_catalog_2026_11, validate_manifest_str, ModuleKind};
use screen_ui::ScreenSurfaceRenderer;
use std::collections::HashMap;

#[derive(Resource)]
pub(crate) struct WorldRes(pub CoreWorld);

#[derive(Resource)]
struct PhysicsRes {
    cables: HashMap<String, VerletCable>,
    acc: f32,
}

#[derive(Component)]
pub(crate) struct SocketVisual {
    pub addr: PortAddr,
    connector: String,
    pub anchor_pos: Vec3,
    pub anchor_normal: Vec3,
    snap_radius: f32,
}

#[derive(Component)]
pub(crate) struct SocketLedVisual {
    pub instance_id: String,
    pub port_id: String,
}

#[derive(Component)]
pub(crate) struct StatusPanelNode;

#[derive(Component)]
struct PlugVisual {
    addr: PortAddr,
    connector: String,
    free_pos: Vec3,
    insert_progress: f32, // 0.0 = dicabut, 1.0 = terpasang penuh
    cable_end_entity: Option<Entity>,
    cable_radius: f32,
}

#[derive(Resource, Default)]
struct CableMaterialMap {
    mats: HashMap<String, (Handle<StandardMaterial>, Color)>,
}

#[derive(Component)]
struct DynamicCable {
    cable_id: String,
    mesh_handle: Handle<Mesh>,
    radius: f32,
}

#[derive(Component)]
struct PhonebankScreenMat {
    instance_id: String,
    mat: Handle<StandardMaterial>,
    image_handle: Handle<Image>,
    size: Vec2,
    active_button: Option<(String, f32)>,
    last_key: (i64, i64, i64, bool, bool, Option<String>),
}

#[derive(Resource)]
struct ScreenUiRes {
    renderer: ScreenSurfaceRenderer,
}

#[derive(Resource, Default)]
pub(crate) struct InspectModeRes {
    pub active: bool,
    pub saved_cam: Option<(Vec3, f32, f32, f32)>,
}

#[derive(Component)]
pub(crate) struct SceneFocusTarget {
    pub center: Vec3,
    pub radius: f32,
}

#[derive(Resource, Default)]
struct DoubleClickRes {
    last_click_secs: f64,
    last_pos: Vec2,
}

#[derive(Component)]
pub(crate) struct ModuleVisualRoot {
    pub instance_id: String,
    pub manifest_id: String,
}

#[derive(Resource)]
pub(crate) struct HotReloadWatcher {
    timer: f32,
    pub last_stamp: u64,
}

impl Default for HotReloadWatcher {
    fn default() -> Self {
        Self {
            timer: 0.0,
            last_stamp: compute_modules_stamp(),
        }
    }
}

#[derive(Component)]
struct PhonebankLedMat {
    instance_id: String,
    mat: Handle<StandardMaterial>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ConsoleState {
    pub console_on: bool,
    pub woken: bool,
    pub wake_timer: Option<f32>,
    pub phones_on: bool,
    pub power_off_timer: Option<f32>,
    pub display_off: bool,
    pub connected: i64,
}

#[derive(Resource, Default)]
pub(crate) struct ConsoleStates {
    pub units: HashMap<String, ConsoleState>,
}

#[derive(Resource)]
pub(crate) struct PhoneAudioHandles {
    pub boot_wav: Handle<AudioSource>,
    pub shutdown_wav: Handle<AudioSource>,
}

#[derive(bevy::ecs::system::SystemParam)]
struct ConsoleAudioCtx<'w, 's> {
    commands: Commands<'w, 's>,
    states: ResMut<'w, ConsoleStates>,
    audio: Res<'w, PhoneAudioHandles>,
    dev_edit: Res<'w, dev_edit::DevEditState>,
    ui_state: Res<'w, hud_ui::UiState>,
    parts: Res<'w, parts::PartsState>,
    laptop: ResMut<'w, laptop_state::LaptopState>,
    q_laptop_btn: Query<'w, 's, &'static GlobalTransform, With<laptop_state::LaptopPowerBtn>>,
}

pub(crate) fn apply_console_touch_action(
    commands: &mut Commands,
    st: &mut ConsoleState,
    world: &mut CoreWorld,
    boot_wav: &Handle<AudioSource>,
    instance_id: &str,
    btn_id: &str,
) {
    match btn_id {
        "wake" => {
            if !st.woken && st.wake_timer.is_none() {
                st.wake_timer = Some(2.0);
            }
        }
        "power_on" => {
            if st.woken && !st.phones_on && st.power_off_timer.is_none() {
                st.phones_on = true;
                commands.spawn((
                    AudioPlayer::new(boot_wav.clone()),
                    PlaybackSettings::DESPAWN,
                ));
            }
        }
        "connect" => {
            if st.phones_on {
                st.connected = (st.connected + 1).min(99);
            }
        }
        "disconnect" => {
            st.connected = 0;
        }
        "power_off" => {
            if (st.phones_on || st.woken) && st.power_off_timer.is_none() {
                st.power_off_timer = Some(2.0);
            }
        }
        "display_off" => {
            st.display_off = true;
        }
        _ => {}
    }
    let ev_name = format!("ui.click:{}", btn_id);
    world.dispatch_ui_event(instance_id, &ev_name);
}

fn build_chime_wav(notes_hz: &[f32], seg_ms: u32) -> Vec<u8> {
    let sample_rate: u32 = 44100;
    let seg_samples = (sample_rate * seg_ms) / 1000;
    let total_samples = seg_samples * notes_hz.len() as u32;
    let data_bytes = total_samples * 2;
    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());

    for &freq in notes_hz {
        for i in 0..seg_samples {
            let t = i as f32 / sample_rate as f32;
            let prog = i as f32 / seg_samples as f32;
            let env = (prog * 12.0).min(1.0) * (1.0 - prog).powf(0.6);
            let s = (2.0 * std::f32::consts::PI * freq * t).sin() * 0.25
                + (2.0 * std::f32::consts::PI * freq * 2.0 * t).sin() * 0.08;
            let pcm = (s * env * i16::MAX as f32).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
            buf.extend_from_slice(&pcm.to_le_bytes());
        }
    }
    buf
}

#[derive(Component)]
struct PhonebankPowerBtn {
    instance_id: String,
}

#[derive(Resource, Default)]
struct CableSpawnCounter(usize);

#[derive(Component)]
struct SpawnCableBtn {
    connector: String,
}

#[derive(Resource)]
pub(crate) struct UiVisibilityState {
    pub show_labels: bool,
}

impl Default for UiVisibilityState {
    fn default() -> Self {
        Self {
            show_labels: true,
        }
    }
}

impl UiVisibilityState {
    pub fn labels_visible(&self) -> bool {
        self.show_labels
    }
}

#[derive(Resource)]
pub(crate) struct GraphicsQuality {
    pub low_power: bool,
    pub applied: Option<bool>,
}

impl Default for GraphicsQuality {
    fn default() -> Self {
        Self {
            low_power: cfg!(target_arch = "wasm32"),
            applied: None,
        }
    }
}

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AppVersionMode {
    pub is_lite: bool,
}

impl AppVersionMode {
    pub fn detect() -> Self {
        #[cfg(target_arch = "wasm32")]
        {
            #[wasm_bindgen::prelude::wasm_bindgen]
            extern "C" {
                #[wasm_bindgen(js_name = isLiteMode)]
                fn js_is_lite_mode() -> bool;
            }
            Self {
                is_lite: js_is_lite_mode(),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Self {
                is_lite: std::env::args().any(|a| a == "--lite"),
            }
        }
    }
}

fn glb_for_mode(path: &str, is_lite: bool) -> String {
    if !is_lite {
        return path.to_string();
    }
    if path == "models/phonebank_web.glb#Scene0" || path == "models/phonebank.glb#Scene0" {
        return "models/lite/phonebank_lite.glb#Scene0".to_string();
    }
    if let Some(rest) = path.strip_prefix("models/") {
        format!("models/lite/{}", rest)
    } else {
        path.to_string()
    }
}

#[derive(Resource, Default)]
pub(crate) struct FpsOverlayState {
    pub visible: bool,
}

#[derive(Component)]
struct WallPortIndicator {
    addr: PortAddr,
    label: String,
    connector: String,
    row_below: bool,
}

fn cable_style_for_connector(
    connector: &str,
    meshes: &mut Assets<Mesh>,
) -> (Color, Color, Handle<Mesh>, f32) {
    match connector {
        "ac_tactical" => (
            Color::srgb(0.30, 0.35, 0.23),
            Color::srgb(0.08, 0.09, 0.10),
            meshes.add(Cylinder::new(0.0075, 0.018)),
            0.0030_f32,
        ),
        "ac_iec" => (
            Color::srgb(0.68, 0.70, 0.75),
            Color::srgb(0.10, 0.10, 0.12),
            meshes.add(Cuboid::new(0.016, 0.012, 0.020)),
            0.0032_f32,
        ),
        "ac_iec_c8" => (
            Color::srgb(0.75, 0.58, 0.85),
            Color::srgb(0.11, 0.10, 0.13),
            meshes.add(Cuboid::new(0.012, 0.008, 0.016)),
            0.0022_f32,
        ),
        "vga" => (
            Color::srgb(0.25, 0.50, 0.88),
            Color::srgb(0.10, 0.12, 0.16),
            meshes.add(Cuboid::new(0.016, 0.008, 0.012)),
            0.0022_f32,
        ),
        "hdmi" => (
            Color::srgb(0.75, 0.35, 0.95),
            Color::srgb(0.12, 0.10, 0.18),
            meshes.add(Cuboid::new(0.014, 0.006, 0.012)),
            0.0020_f32,
        ),
        "displayport" => (
            Color::srgb(0.50, 0.42, 0.98),
            Color::srgb(0.10, 0.10, 0.18),
            meshes.add(Cuboid::new(0.015, 0.007, 0.012)),
            0.0020_f32,
        ),
        "audio_35mm" => (
            Color::srgb(0.40, 0.90, 0.40),
            Color::srgb(0.10, 0.14, 0.10),
            meshes.add(Cylinder::new(0.0025, 0.014)),
            0.0012_f32,
        ),
        "rj45" => (
            Color::srgb(0.85, 0.70, 0.15),
            Color::srgb(0.75, 0.60, 0.12),
            meshes.add(Cuboid::new(0.0095, 0.014, 0.0085)),
            0.0018_f32,
        ),
        "usb_c" => (
            Color::srgb(0.15, 0.75, 0.70),
            Color::srgb(0.14, 0.18, 0.22),
            meshes.add(Cuboid::new(0.0075, 0.012, 0.0045)),
            0.0015_f32,
        ),
        _ => (
            Color::srgb(0.15, 0.45, 0.90),
            Color::srgb(0.12, 0.14, 0.18),
            meshes.add(Cuboid::new(0.0085, 0.014, 0.005)),
            0.0016_f32,
        ),
    }
}

fn short_connector_label(conn: &str) -> &'static str {
    match conn {
        "ac_tactical" => "AC Tact",
        "ac_iec" => "IEC C13",
        "ac_iec_c8" => "Fig-8 C8",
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

#[derive(Resource)]
pub(crate) struct DragState {
    pub active_plug: Option<Entity>,
    pub hovered_socket: Option<(Entity, PortAddr, bool)>,
    pub plane_origin: Vec3,
    pub plane_normal: Vec3,
}

#[derive(Resource)]
pub(crate) struct OrbitCam {
    pub target: Vec3,
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    cur_target: Vec3,
    cur_distance: f32,
    cur_yaw: f32,
    cur_pitch: f32,
}

impl Default for OrbitCam {
    fn default() -> Self {
        let target = Vec3::new(0.36, -0.06, 0.02);
        let distance = 2.12;
        let yaw = 0.16;
        let pitch = 0.36;
        Self {
            target,
            distance,
            yaw,
            pitch,
            cur_target: target,
            cur_distance: distance,
            cur_yaw: yaw,
            cur_pitch: pitch,
        }
    }
}

const SEG_POINTS: usize = 36;
const SEGMENTS: usize = SEG_POINTS - 1;

fn cable_stub_len(cable_id: &str) -> f32 {
    if cable_id.contains("lan") {
        0.025
    } else {
        0.045
    }
}

#[cfg(target_arch = "wasm32")]
fn resolve_assets_dir() -> String {
    "assets".to_string()
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_assets_dir() -> String {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("assets");
            if candidate.exists() {
                return candidate.to_string_lossy().into_owned();
            }
        }
    }
    let cwd_candidate = std::path::Path::new("assets");
    if cwd_candidate.exists() {
        if let Ok(abs) = std::fs::canonicalize(cwd_candidate) {
            return abs.to_string_lossy().into_owned();
        }
    }
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").to_string()
}

#[derive(Resource, Default)]
struct ScreenshotArg {
    path: Option<String>,
    frames: u32,
}

fn screenshot_arg_system(
    mut commands: Commands,
    mut arg: ResMut<ScreenshotArg>,
    mut exit: EventWriter<AppExit>,
) {
    let Some(path) = arg.path.clone() else {
        return;
    };
    arg.frames += 1;
    if arg.frames == 90 {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    } else if arg.frames >= 110 {
        exit.send(AppExit::Success);
    }
}

fn main() {
    let mut ss_path = None;
    let mut cam_override: Option<[f32; 6]> = None;
    let args: Vec<String> = std::env::args().collect();
    for i in 0..args.len() {
        if args[i] == "--screenshot" && i + 1 < args.len() {
            ss_path = Some(args[i + 1].clone());
        } else if args[i] == "--cam" && i + 1 < args.len() {
            let parts: Vec<f32> = args[i + 1]
                .split(',')
                .filter_map(|s| s.trim().parse::<f32>().ok())
                .collect();
            if parts.len() == 6 {
                cam_override = Some([parts[0], parts[1], parts[2], parts[3], parts[4], parts[5]]);
            }
        }
    }

    let mut orbit_cam = OrbitCam::default();
    if let Some([tx, ty, tz, dist, yaw, pitch]) = cam_override {
        let target = Vec3::new(tx, ty, tz);
        orbit_cam.target = target;
        orbit_cam.cur_target = target;
        orbit_cam.distance = dist;
        orbit_cam.cur_distance = dist;
        orbit_cam.yaw = yaw;
        orbit_cam.cur_yaw = yaw;
        orbit_cam.pitch = pitch;
        orbit_cam.cur_pitch = pitch;
    }

    let version_mode = AppVersionMode::detect();

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                file_path: resolve_assets_dir(),
                meta_check: bevy::asset::AssetMetaCheck::Never,
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Office 3D Showcase — Phonebank COMMANDR".into(),
                    resolution: if cfg!(target_arch = "wasm32") {
                        bevy::window::WindowResolution::new(1280.0_f32, 800.0_f32)
                            .with_scale_factor_override(if version_mode.is_lite { 0.75 } else { 1.0 })
                    } else {
                        (1280.0_f32, 800.0_f32).into()
                    },
                    fit_canvas_to_parent: true,
                    ..default()
                }),
                ..default()
            }),
    )
    .insert_resource(ClearColor(Color::srgb(0.84, 0.89, 0.94)))
    .insert_resource(DirectionalLightShadowMap {
        size: if cfg!(target_arch = "wasm32") { 512 } else { 1024 },
    })
    .insert_resource(orbit_cam)
    .insert_resource(InspectModeRes::default())
    .insert_resource(DoubleClickRes::default())
    .insert_resource(HotReloadWatcher::default())
    .insert_resource(CableSpawnCounter::default())
    .insert_resource(CableMaterialMap::default())
    .insert_resource(FpsOverlayState::default())
    .insert_resource(UiVisibilityState::default())
    .insert_resource(GraphicsQuality::default())
    .insert_resource(version_mode);

    if version_mode.is_lite {
        app.insert_resource(bevy::winit::WinitSettings {
            focused_mode: bevy::winit::UpdateMode::reactive_low_power(
                std::time::Duration::from_millis(100),
            ),
            unfocused_mode: bevy::winit::UpdateMode::reactive_low_power(
                std::time::Duration::from_millis(250),
            ),
        });
    }
    app.init_resource::<hud_ui::UiState>()
    .insert_resource(dev_edit::DevEditState::default())
    .insert_resource(laptop_state::LaptopState::default())
    .insert_resource(rack_server::RackServerState::default())
    .insert_resource(ScreenshotArg {
        path: ss_path,
        frames: 0,
    })
    .insert_resource(DragState {
        active_plug: None,
        hovered_socket: None,
        plane_origin: Vec3::ZERO,
        plane_normal: Vec3::Z,
    })
    .add_plugins((
        parts::PartsPlugin,
        FrameTimeDiagnosticsPlugin,
        bevy_egui::EguiPlugin,
    ))
    .add_systems(Startup, setup_scene)
    .add_systems(
        Update,
        (
            (
                hide_embedded_glb_cables_system,
                laptop_state::bind_rog_strix_screen_system,
                rack_server::bind_rack_glb_nodes_system,
                battery_box::bind_battery_box_led_system,
                bind_rog_strix_ports_system,
                occlusion_culling_system,
                hot_reload_modules_system,
            )
                .chain(),
            hud_ui::hud_ui,
            apply_graphics_quality_system,
            apply_lite_unlit_materials_system,
            orbit_camera_system,
            (
                dev_edit::dev_edit_trigger_and_modal_system,
                dev_edit::dev_edit_ui_system,
                dev_edit::dev_edit_interaction_and_gizmo_system,
                drag_plug_system,
                rack_server::rack_interaction_system,
                keyboard_controls_system,
            )
                .chain(),
            (
                step_core_and_physics_system,
                step_console_timers_system,
                laptop_state::step_laptop_state_system,
                rack_server::step_and_apply_rack_system,
                rack_server::sync_rack_sockets_system,
            )
                .chain(),
            resolve_plug_cable_ends_system,
            update_plug_positions_system,
            update_cable_mesh_system,
            update_cable_selection_color_system,
            (
                update_phonebank_visuals_system,
                laptop_state::update_laptop_visuals_system,
                rack_server::update_rack_visuals_system,
                battery_box::update_battery_box_led_system,
            )
                .chain(),
            draw_socket_highlights_system,
            update_wall_port_indicators_system,
            screenshot_arg_system,
        )
            .chain(),
    );

    app.run();
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn compute_modules_stamp() -> u64 {
    0
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn compute_modules_stamp() -> u64 {
    let mut acc = 0u64;
    for data_dir in resolve_data_dirs() {
        let mod_dir = data_dir.join("modules");
        if let Ok(entries) = std::fs::read_dir(mod_dir) {
            for e in entries.flatten() {
                if let Ok(sub) = std::fs::read_dir(e.path()) {
                    for s in sub.flatten() {
                        if let Ok(files) = std::fs::read_dir(s.path()) {
                            for f in files.flatten() {
                                if let Ok(meta) = f.metadata() {
                                    if let Ok(m) = meta.modified() {
                                        if let Ok(d) = m.duration_since(std::time::UNIX_EPOCH) {
                                            acc = acc.wrapping_add(d.as_secs() ^ (d.subsec_nanos() as u64));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Ok(meta) = std::fs::metadata(data_dir.join("scenes").join("default.json")) {
            if let Ok(m) = meta.modified() {
                if let Ok(d) = m.duration_since(std::time::UNIX_EPOCH) {
                    acc = acc.wrapping_add(d.as_secs() ^ (d.subsec_nanos() as u64));
                }
            }
        }
    }
    acc
}

fn port_visual_color(connector: &str) -> Color {
    connector_registry::lookup_connector(connector).indicator_bevy_color()
}

#[cfg(target_arch = "wasm32")]
fn load_builtin_or_override(
    id: &str,
    default_json: &str,
    catalog: &sc_schema::Catalog,
) -> sc_schema::ModuleManifest {
    let embedded_override: Option<&str> = match id {
        "phonebank_commandr" => Some(include_str!(
            "../../../data/modules/phonebank_commandr/1.0.0/manifest.json"
        )),
        "phonebank_2" => Some(include_str!(
            "../../../data/modules/phonebank_2/1.0.0/manifest.json"
        )),
        "wall_outlet" => Some(include_str!(
            "../../../data/modules/wall_outlet/1.0.0/manifest.json"
        )),
        "mini_pc" => Some(include_str!("../../../data/modules/builtin/mini_pc.json")),
        _ => None,
    };
    if let Some(txt) = embedded_override {
        if let Ok(m) = validate_manifest_str(txt, catalog) {
            return m;
        }
    }
    validate_manifest_str(default_json, catalog).expect("valid builtin manifest")
}

#[cfg(not(target_arch = "wasm32"))]
fn load_builtin_or_override(
    id: &str,
    default_json: &str,
    catalog: &sc_schema::Catalog,
) -> sc_schema::ModuleManifest {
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
                        return pkg.manifest;
                    }
                    let m_path = mod_path.join(&ver).join("manifest.json");
                    if let Ok(txt) = std::fs::read_to_string(&m_path) {
                        if let Ok(m) = validate_manifest_str(&txt, catalog) {
                            return m;
                        }
                    }
                }
            }
        }
        let builtin_path = data_dir.join("modules").join("builtin").join(format!("{}.json", id));
        if let Ok(txt) = std::fs::read_to_string(&builtin_path) {
            if let Ok(m) = validate_manifest_str(&txt, catalog) {
                return m;
            }
        }
    }
    validate_manifest_str(default_json, catalog).expect("valid builtin manifest")
}

fn spawn_socket_from_registry(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    addr: PortAddr,
    connector: &str,
    world_pos: Vec3,
    world_nrm: Vec3,
    snap_radius: f32,
    use_model: bool,
    is_lite: bool,
) -> Entity {
    let spec = connector_registry::lookup_connector(connector);
    let rot = Quat::from_rotation_arc(Vec3::Z, world_nrm.normalize_or(Vec3::Z));
    let tr = Transform::from_translation(world_pos)
        .with_rotation(rot)
        .with_scale(Vec3::splat(spec.socket_scale));

    if use_model {
        if !is_lite {
            if let Some(glb_path) = spec.socket_glb {
                return commands
                    .spawn((
                        SceneRoot(asset_server.load(glb_for_mode(glb_path, is_lite))),
                        tr,
                        SocketVisual {
                            addr,
                            connector: connector.to_string(),
                            anchor_pos: world_pos,
                            anchor_normal: world_nrm,
                            snap_radius,
                        },
                    ))
                    .id();
            }
        }
        let mat = materials.add(StandardMaterial {
            base_color: spec.indicator_bevy_color(),
            metallic: 0.65,
            perceptual_roughness: 0.38,
            unlit: is_lite,
            ..default()
        });
        commands
            .spawn((
                Mesh3d(meshes.add(Cuboid::new(0.022, 0.022, 0.004))),
                MeshMaterial3d(mat),
                tr,
                SocketVisual {
                    addr,
                    connector: connector.to_string(),
                    anchor_pos: world_pos,
                    anchor_normal: world_nrm,
                    snap_radius,
                },
            ))
            .id()
    } else {
        commands
            .spawn((
                Transform::from_translation(world_pos).with_rotation(rot),
                SocketVisual {
                    addr,
                    connector: connector.to_string(),
                    anchor_pos: world_pos,
                    anchor_normal: world_nrm,
                    snap_radius,
                },
            ))
            .id()
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_rack_manifest_sockets(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    inst_id: &str,
    manifest: &sc_schema::ModuleManifest,
    anchor_world_pos: Vec3,
    scale: f32,
    tray_index: Option<usize>,
    use_model: bool,
    is_lite: bool,
) {
    for port in &manifest.ports {
        let p_local = Vec3::from_array(port.position.unwrap_or([0.0, 0.0, 0.0]));
        let p_nrm = Vec3::from_array(port.normal.unwrap_or([0.0, 0.0, -1.0])).normalize_or(Vec3::NEG_Z);
        let wpos = anchor_world_pos + p_local * scale;
        let snap = port.snap_radius.unwrap_or(0.065);
        let ent = spawn_socket_from_registry(
            commands,
            asset_server,
            meshes,
            materials,
            PortAddr::new(inst_id, &port.id),
            &port.connector,
            wpos,
            p_nrm,
            snap,
            use_model,
            is_lite,
        );
        commands.entity(ent).insert(rack_server::RackAttachedSocket {
            tray_index,
            local_pos: p_local,
            local_normal: p_nrm,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_manifest_sockets(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    inst_id: &str,
    manifest: &sc_schema::ModuleManifest,
    base_pos: Vec3,
    scale: f32,
    is_lite: bool,
) {
    for port in &manifest.ports {
        let p_local = port.position.unwrap_or([0.0, 0.0, 0.0]);
        let p_nrm = port.normal.unwrap_or([0.0, 0.0, 1.0]);
        let world_pos = base_pos + Vec3::from_array(p_local) * scale;
        let world_nrm = Vec3::from_array(p_nrm).normalize_or(Vec3::Z);
        let spec = connector_registry::lookup_connector(&port.connector);
        let col = spec.indicator_bevy_color();
        let addr = PortAddr::new(inst_id, &port.id);
        let snap = port.snap_radius.unwrap_or(if inst_id == "laptop" { 0.08 } else { 0.09 });

        spawn_socket_from_registry(
            commands,
            asset_server,
            meshes,
            materials,
            addr,
            &port.connector,
            world_pos,
            world_nrm,
            snap,
            inst_id != "laptop",
            is_lite,
        );

        if inst_id == "wall"
            && matches!(
                port.id.as_str(),
                "ac_out" | "ac_out2" | "lan_hub1" | "lan_hub2"
            )
        {
            // Indikator LED daya di atas soket wall_outlet (tanpa panel teks melayang)
            let led_mat = materials.add(StandardMaterial {
                base_color: col,
                emissive: LinearRgba::from(col) * 2.5,
                ..default()
            });
            commands.spawn((
                Mesh3d(meshes.add(Sphere::new(0.0032))),
                MeshMaterial3d(led_mat),
                Transform::from_translation(world_pos + Vec3::new(0.0, 0.015, 0.004)),
                SocketLedVisual {
                    instance_id: inst_id.to_string(),
                    port_id: port.id.clone(),
                },
            ));
        }
    }
}

pub(crate) fn resolve_data_dirs() -> Vec<std::path::PathBuf> {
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

#[cfg(target_arch = "wasm32")]
fn load_layout_overrides() -> HashMap<String, ([f32; 3], f32)> {
    let txt = include_str!("../../../data/scenes/default.json");
    serde_json::from_str::<serde_json::Value>(txt)
        .ok()
        .and_then(|v| v.get("objects").and_then(|a| a.as_array()).cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_str()?.to_string();
            let pos_arr = item.get("pos")?.as_array()?;
            if pos_arr.len() != 3 {
                return None;
            }
            let pos = [
                pos_arr[0].as_f64()? as f32,
                pos_arr[1].as_f64()? as f32,
                pos_arr[2].as_f64()? as f32,
            ];
            let scale = item.get("scale")?.as_f64()? as f32;
            Some((id, (pos, scale)))
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn load_layout_overrides() -> HashMap<String, ([f32; 3], f32)> {
    resolve_data_dirs()
        .into_iter()
        .rev()
        .filter_map(|d| std::fs::read_to_string(d.join("scenes").join("default.json")).ok())
        .filter_map(|txt| serde_json::from_str::<serde_json::Value>(&txt).ok())
        .flat_map(|v| {
            v.get("objects")
                .and_then(|a| a.as_array())
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|item| {
            let id = item.get("id")?.as_str()?.to_string();
            let pos_arr = item.get("pos")?.as_array()?;
            if pos_arr.len() != 3 {
                return None;
            }
            let pos = [
                pos_arr[0].as_f64()? as f32,
                pos_arr[1].as_f64()? as f32,
                pos_arr[2].as_f64()? as f32,
            ];
            let scale = item.get("scale")?.as_f64()? as f32;
            Some((id, (pos, scale)))
        })
        .collect()
}

#[cfg(target_arch = "wasm32")]
fn load_published_modules(
    _core: &mut CoreWorld,
    _commands: &mut Commands,
    _asset_server: &AssetServer,
    _meshes: &mut ResMut<Assets<Mesh>>,
    _materials: &mut ResMut<Assets<StandardMaterial>>,
    _parts_state: &mut parts::PartsState,
    _is_lite: bool,
) {
    // Dynamic filesystem module scanning is native-only.
}

#[cfg(not(target_arch = "wasm32"))]
fn load_published_modules(
    core: &mut CoreWorld,
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    parts_state: &mut parts::PartsState,
    is_lite: bool,
) {
    let assets_dir = std::path::PathBuf::from(resolve_assets_dir());
    let pub_dir = assets_dir.join("models").join("published");
    let _ = std::fs::create_dir_all(&pub_dir);

    let mut loaded_ids = std::collections::HashSet::new();
    for built_in in [
        "wall_outlet",
        "phonebank_commandr",
        "phonebank_2",
        "rog_strix_g16",
        "office_modem",
        "mini_pc",
        "cable_ac_tactical",
        "cable_usb_a",
        "cable_rj45",
    ] {
        loaded_ids.insert(built_in.to_string());
    }

    let layout_overrides = load_layout_overrides();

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
            if mod_id == "builtin" || loaded_ids.contains(&mod_id) {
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
            let Ok(pkg) = reg.load(&mod_id, &latest_ver) else {
                continue;
            };

            let glb_filename = format!("{}_{}.glb", mod_id, latest_ver);
            let glb_dest = pub_dir.join(&glb_filename);
            if std::fs::write(&glb_dest, &pkg.model_glb).is_err() {
                continue;
            }

            let inst_id = format!("pub_{}", mod_id);
            let manifest_id = pkg.manifest.id.clone();
            let ports = pkg.manifest.ports.clone();
            let manifest_scale = pkg.manifest.scale;
            let manifest_offset = pkg.manifest.offset;
            let manifest_parts = pkg.manifest.parts.clone();
            core.register_manifest(pkg.manifest);
            if core.spawn(&inst_id, &manifest_id).is_err() {
                continue;
            }
            if !manifest_parts.is_empty() {
                parts_state.sync_module_parts(&inst_id, &manifest_parts);
            }
            loaded_ids.insert(mod_id.clone());

            let bmin = pkg.report.bbox_min;
            let bmax = pkg.report.bbox_max;
            let dx = (bmax[0] - bmin[0]).abs();
            let dy = (bmax[1] - bmin[1]).abs();
            let dz = (bmax[2] - bmin[2]).abs();
            let max_dim = dx.max(dy).max(dz).max(0.01);
            let (base_pos, scale) = if let Some((lpos, lscale)) = layout_overrides.get(&mod_id) {
                (Vec3::from_array(*lpos), *lscale)
            } else {
                let s = manifest_scale.unwrap_or(0.28 / max_dim);
                let cx = (bmin[0] + bmax[0]) * 0.5;
                let cz = (bmin[2] + bmax[2]) * 0.5;
                let bp = if let Some(off) = manifest_offset {
                    Vec3::from_array(off)
                } else {
                    Vec3::new(-0.55 - (slot as f32) * 0.35, -bmin[1] * s, 0.15)
                        - Vec3::new(cx * s, 0.0, cz * s)
                };
                (bp, s)
            };

            let asset_rel = format!("models/published/{}#Scene0", glb_filename);
            commands.spawn((
                SceneRoot(asset_server.load(asset_rel)),
                Transform::from_translation(base_pos).with_scale(Vec3::splat(scale)),
                ModuleVisualRoot {
                    instance_id: inst_id.clone(),
                    manifest_id: manifest_id.clone(),
                },
                SceneFocusTarget {
                    center: base_pos
                        + Vec3::new(
                            (bmin[0] + bmax[0]) * 0.5 * scale,
                            (bmin[1] + bmax[1]) * 0.5 * scale,
                            (bmin[2] + bmax[2]) * 0.5 * scale,
                        ),
                    radius: (max_dim * scale * 0.65).max(0.12),
                },
            ));

            for port in ports {
                let p_local = port.position.unwrap_or([0.0, 0.0, 0.0]);
                let p_nrm = port.normal.unwrap_or([0.0, 0.0, 1.0]);
                let world_pos = base_pos + Vec3::from_array(p_local) * scale;
                let world_nrm = Vec3::from_array(p_nrm).normalize_or(Vec3::Z);
                let snap = port.snap_radius.unwrap_or(0.08);
                spawn_socket_from_registry(
                    commands,
                    asset_server,
                    meshes,
                    materials,
                    PortAddr::new(&inst_id, &port.id),
                    &port.connector,
                    world_pos,
                    world_nrm,
                    snap,
                    true,
                    is_lite,
                );
            }
            slot += 1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_instance_sockets(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    world: &mut CoreWorld,
    q_sockets: &mut Query<(Entity, &mut SocketVisual, &mut Transform), Without<ModuleVisualRoot>>,
    inst_id: &str,
    ports: &[sc_schema::PortDef],
    base_pos: Vec3,
    scale: f32,
    is_lite: bool,
) {
    if let Some(inst) = world.instances.get_mut(inst_id) {
        for port in ports {
            if let Some(ip) = inst.ports.get_mut(&port.id) {
                ip.connector = port.connector.clone();
                ip.role = port.role;
                ip.gender = port.gender;
            } else {
                inst.ports.insert(
                    port.id.clone(),
                    sc_core::RuntimePort {
                        id: port.id.clone(),
                        connector: port.connector.clone(),
                        gender: port.gender,
                        role: port.role,
                        requires_state: port.requires_state.clone(),
                        state: PortState::Disconnected,
                    },
                );
            }
        }
    }
    for port in ports {
        let world_pos =
            base_pos + Vec3::from_array(port.position.unwrap_or([0.0, 0.0, 0.0])) * scale;
        let world_nrm =
            Vec3::from_array(port.normal.unwrap_or([0.0, 0.0, 1.0])).normalize_or(Vec3::Z);
        let snap = port.snap_radius.unwrap_or(if inst_id == "laptop" { 0.08 } else { 0.09 });
        let spec = connector_registry::lookup_connector(&port.connector);

        let mut found = false;
        let mut respawn = false;
        for (ent, mut sock, mut strans) in q_sockets.iter_mut() {
            if sock.addr.instance_id == inst_id && sock.addr.port_id == port.id {
                found = true;
                if sock.connector != port.connector {
                    commands.entity(ent).despawn_recursive();
                    respawn = true;
                } else {
                    sock.anchor_pos = world_pos;
                    sock.anchor_normal = world_nrm;
                    sock.snap_radius = snap;
                    strans.translation = world_pos;
                    strans.rotation = Quat::from_rotation_arc(Vec3::Z, world_nrm);
                    strans.scale = Vec3::splat(if inst_id == "laptop" { 1.0 } else { spec.socket_scale });
                }
                break;
            }
        }
        if !found || respawn {
            spawn_socket_from_registry(
                commands,
                asset_server,
                meshes,
                materials,
                PortAddr::new(inst_id, &port.id),
                &port.connector,
                world_pos,
                world_nrm,
                snap,
                inst_id != "laptop",
                is_lite,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_cable_visuals(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    cable_mats: &mut CableMaterialMap,
    phys_map: &mut HashMap<String, VerletCable>,
    cid: &str,
    conn_a: &str,
    conn_b: &str,
    init_a: [f32; 3],
    free_b_pos: Vec3,
    len: f32,
    end_b_plugged: bool,
    is_lite: bool,
) {
    spawn_cable_visuals_via(
        commands,
        asset_server,
        meshes,
        materials,
        cable_mats,
        phys_map,
        cid,
        conn_a,
        conn_b,
        init_a,
        free_b_pos,
        len,
        end_b_plugged,
        &[],
        is_lite,
    );
}

#[allow(clippy::too_many_arguments)]
fn spawn_cable_visuals_via(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    cable_mats: &mut CableMaterialMap,
    phys_map: &mut HashMap<String, VerletCable>,
    cid: &str,
    conn_a: &str,
    conn_b: &str,
    init_a: [f32; 3],
    free_b_pos: Vec3,
    len: f32,
    end_b_plugged: bool,
    waypoints: &[[f32; 3]],
    is_lite: bool,
) {
    let spec = connector_registry::lookup_connector(conn_b);
    let cord_col = spec.cable_bevy_color();
    let cord_radius = spec.cable_radius_m;

    let c_mat = materials.add(StandardMaterial {
        base_color: cord_col,
        perceptual_roughness: 0.72,
        ..default()
    });
    cable_mats.mats.insert(cid.to_string(), (c_mat.clone(), cord_col));

    spawn_plug_from_registry(
        commands,
        asset_server,
        meshes,
        materials,
        PortAddr::new(cid, "end_a"),
        conn_a,
        Vec3::from_array(init_a),
        1.0,
        is_lite,
    );
    spawn_plug_from_registry(
        commands,
        asset_server,
        meshes,
        materials,
        PortAddr::new(cid, "end_b"),
        conn_b,
        free_b_pos,
        if end_b_plugged { 1.0 } else { 0.0 },
        is_lite,
    );

    let cable_mesh = meshes.add(empty_dynamic_cable_mesh());
    commands.spawn((
        Mesh3d(cable_mesh.clone()),
        MeshMaterial3d(c_mat),
        Transform::IDENTITY,
        DynamicCable {
            cable_id: cid.to_string(),
            mesh_handle: cable_mesh,
            radius: cord_radius,
        },
    ));

    let end_b = [free_b_pos.x, free_b_pos.y.max(min_drag_y_at(free_b_pos)), free_b_pos.z];
    let mut vc = if waypoints.len() >= 2 {
        VerletCable::new_via(waypoints, SEG_POINTS, len, cord_radius)
    } else {
        VerletCable::new(init_a, end_b, SEG_POINTS, len, cord_radius)
    };
    if cid == "c_lan" && waypoints.is_empty() {
        for idx in 0..SEG_POINTS {
            let t = idx as f32 / (SEG_POINTS - 1) as f32;
            let arc_x = init_a[0]
                + (free_b_pos.x - init_a[0]) * t
                + (t * std::f32::consts::PI).sin() * 0.22;
            let arc_z = init_a[2] + (free_b_pos.z - init_a[2]) * t;
            vc.points[idx] = [arc_x, 0.02, arc_z];
            vc.prev_points[idx] = vc.points[idx];
        }
    }
    phys_map.insert(cid.to_string(), vc);
}

#[allow(clippy::too_many_arguments)]
fn provision_hub_and_modem_cables(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    world: &mut CoreWorld,
    cable_mats: &mut CableMaterialMap,
    phys_map: &mut HashMap<String, VerletCable>,
    inst_id: &str,
    ports: &[sc_schema::PortDef],
    base_pos: Vec3,
    scale: f32,
    is_lite: bool,
) {
    let mut stagger_idx = 0usize;
    for port in ports {
        if inst_id == "wall" && port.id == "ac_rack" {
            // Power utama Rack dipindah ke pedestal distribusi terpisah (`rack_wall_box`) agar sumber listrik terlihat jelas
            continue;
        }
        let sock_addr = PortAddr::new(inst_id, &port.id);
        let already_connected = world.connections.iter().any(|c| c.socket == sock_addr);
        if already_connected {
            continue;
        }
        let cid = format!("auto_{}_{}", inst_id, port.id);
        if world.instances.contains_key(&cid) {
            continue;
        }
        let (conn_a, conn_b) = if inst_id == "wall" && port.connector == "ac_cf" {
            // Adapter DC gaya wall-wart colokan Asia 2-pin -> DC barrel tip kuning
            ("ac_cf", "dc_barrel")
        } else {
            (port.connector.as_str(), port.connector.as_str())
        };
        let mut cable_m: sc_schema::ModuleManifest = serde_json::from_str(include_str!(
            "../../../examples/cable_ac_tactical.manifest.json"
        ))
        .expect("cable template");
        cable_m.id = cid.clone();
        cable_m.name = if conn_a != conn_b {
            format!("AC Adapter ({} -> {})", conn_a, conn_b)
        } else {
            format!("Cable {} ({})", port.id, port.connector)
        };
        if let Some(ea) = cable_m.ends.get_mut(0) {
            ea.connector = conn_a.to_string();
        }
        if let Some(eb) = cable_m.ends.get_mut(1) {
            eb.connector = conn_b.to_string();
        }
        world.register_manifest(cable_m);
        if world.spawn(&cid, &cid).is_err() {
            continue;
        }
        if world.connect(PortAddr::new(&cid, "end_a"), sock_addr).is_err() {
            continue;
        }

        let p_local = port.position.unwrap_or([0.0, 0.0, 0.0]);
        let p_nrm = port.normal.unwrap_or([0.0, 0.0, 1.0]);
        let world_pos = base_pos + Vec3::from_array(p_local) * scale;
        let world_nrm = Vec3::from_array(p_nrm).normalize_or(Vec3::Z);
        let flat_nrm = Vec3::new(world_nrm.x, 0.0, world_nrm.z).normalize_or(Vec3::Z);
        let side = Vec3::new(-flat_nrm.z, 0.0, flat_nrm.x);
        let side_off = ((stagger_idx % 3) as f32 - 1.0) * 0.035;
        stagger_idx += 1;
        let init_a = if conn_a == "ac_cf" {
            [world_pos.x, (world_pos.y - 0.045).max(0.015), world_pos.z + 0.020]
        } else {
            (world_pos + flat_nrm * 0.025).to_array()
        };
        let free_b = Vec3::new(
            (world_pos.x + flat_nrm.x * 0.21 + side.x * side_off).clamp(-0.92, 0.92),
            0.015,
            (world_pos.z + flat_nrm.z * 0.21 + side.z * side_off).clamp(-0.52, 0.56),
        );
        spawn_cable_visuals(
            commands,
            asset_server,
            meshes,
            materials,
            cable_mats,
            phys_map,
            &cid,
            conn_a,
            conn_b,
            init_a,
            free_b,
            0.34,
            false,
            is_lite,
        );
    }
}

/// Pantau perubahan folder data/modules/ untuk hot-reload manifest & posisi/tipe port tanpa restart.
fn hot_reload_modules_system(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    time: Res<Time>,
    version: Res<AppVersionMode>,
    mut watcher: ResMut<HotReloadWatcher>,
    mut world_res: ResMut<WorldRes>,
    mut cable_mats: ResMut<CableMaterialMap>,
    mut phys: ResMut<PhysicsRes>,
    mut q_roots: Query<(&ModuleVisualRoot, &mut Transform), Without<SocketVisual>>,
    mut q_sockets: Query<(Entity, &mut SocketVisual, &mut Transform), Without<ModuleVisualRoot>>,
) {
    watcher.timer += time.delta_secs();
    if watcher.timer < 2.0 {
        return;
    }
    watcher.timer = 0.0;
    let stamp = compute_modules_stamp();
    if stamp == watcher.last_stamp {
        return;
    }
    watcher.last_stamp = stamp;

    let catalog = default_catalog_2026_11();
    let builtins = [
        (
            "pb",
            "phonebank_commandr",
            include_str!("../../../data/modules/builtin/phonebank_commandr.json"),
        ),
        (
            "wall",
            "wall_outlet",
            include_str!("../../../data/modules/builtin/wall_outlet.json"),
        ),
    ];

    let layout_overrides = load_layout_overrides();

    // Sinkronkan posisi objek non-builtin yang juga ada di default.json (pb2, modem, laptop)
    for (inst_id, key) in [
        ("pb2", "phonebank_2"),
        ("modem", "office_modem"),
        ("laptop", "rog_strix_g16"),
    ] {
        if let Some((lpos, lscale)) = layout_overrides.get(key) {
            let base_pos = Vec3::from_array(*lpos);
            for (root, mut tr) in q_roots.iter_mut() {
                if root.instance_id == inst_id {
                    tr.translation = base_pos;
                    tr.scale = Vec3::splat(*lscale);
                }
            }
        }
    }

    for (inst_id, man_id, def_json) in builtins {
        let m = load_builtin_or_override(man_id, def_json, &catalog);
        let (base_pos, scale) = if let Some((lpos, lscale)) = layout_overrides.get(man_id) {
            (Vec3::from_array(*lpos), *lscale)
        } else {
            (
                Vec3::from_array(m.offset.unwrap_or([0.0, 0.0, 0.0])),
                m.scale.unwrap_or(1.0),
            )
        };
        for (root, mut tr) in q_roots.iter_mut() {
            if root.instance_id == inst_id {
                tr.translation = base_pos;
                tr.scale = Vec3::splat(scale);
            }
        }
        sync_instance_sockets(
            &mut commands,
            &asset_server,
            &mut meshes,
            &mut materials,
            &mut world_res.0,
            &mut q_sockets,
            inst_id,
            &m.ports,
            base_pos,
            scale,
            version.is_lite,
        );
        if inst_id == "wall" {
            let ports_clone = m.ports.clone();
            let world_ref = &mut world_res.0;
            let mats_ref = &mut cable_mats;
            let phys_ref = &mut phys.cables;
            provision_hub_and_modem_cables(
                &mut commands,
                &asset_server,
                &mut meshes,
                &mut materials,
                world_ref,
                mats_ref,
                phys_ref,
                "wall",
                &ports_clone,
                base_pos,
                scale,
                version.is_lite,
            );
        }
        world_res.0.register_manifest(m);
    }

    // Reload published custom modules (scale/offset/ports)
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
            if matches!(
                mod_id.as_str(),
                "builtin"
                    | "phonebank_commandr"
                    | "phonebank_2"
                    | "rog_strix_g16"
                    | "office_modem"
                    | "mini_pc"
                    | "wall_outlet"
            ) {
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
            let Some(ver) = versions.pop() else {
                continue;
            };
            let Ok(pkg) = reg.load(&mod_id, &ver) else {
                continue;
            };
            let inst_id = format!("pub_{}", mod_id);
            let bmin = pkg.report.bbox_min;
            let bmax = pkg.report.bbox_max;
            let max_dim = (bmax[0] - bmin[0])
                .abs()
                .max((bmax[1] - bmin[1]).abs())
                .max((bmax[2] - bmin[2]).abs())
                .max(0.01);
            let (base_pos, scale) = if let Some((lpos, lscale)) = layout_overrides.get(&mod_id) {
                (Vec3::from_array(*lpos), *lscale)
            } else {
                let s = pkg.manifest.scale.unwrap_or(0.28 / max_dim);
                let cx = (bmin[0] + bmax[0]) * 0.5;
                let cz = (bmin[2] + bmax[2]) * 0.5;
                let bp = if let Some(off) = pkg.manifest.offset {
                    Vec3::from_array(off)
                } else {
                    Vec3::new(-0.55 - (slot as f32) * 0.35, -bmin[1] * s, 0.15)
                        - Vec3::new(cx * s, 0.0, cz * s)
                };
                (bp, s)
            };
            for (root, mut tr) in q_roots.iter_mut() {
                if root.instance_id == inst_id {
                    tr.translation = base_pos;
                    tr.scale = Vec3::splat(scale);
                }
            }
            sync_instance_sockets(
                &mut commands,
                &asset_server,
                &mut meshes,
                &mut materials,
                &mut world_res.0,
                &mut q_sockets,
                &inst_id,
                &pkg.manifest.ports,
                base_pos,
                scale,
                version.is_lite,
            );
            world_res.0.register_manifest(pkg.manifest);
            slot += 1;
        }
    }
}

/// Sinkronkan anchor SocketVisual laptop ke node port_* bawaan rog_strix_g16.glb.
fn bind_rog_strix_ports_system(
    q_names: Query<(&Name, &GlobalTransform)>,
    mut q_sockets: Query<(&mut SocketVisual, &mut Transform)>,
    mut bound: Local<bool>,
) {
    if *bound {
        return;
    }
    let mapping = [
        ("port_DC_In_1", "dc_in"),
        ("port_RJ45_LAN_1", "lan"),
        ("port_HDMI_1", "hdmi"),
        ("port_USB_C_1", "usbc1"),
        ("port_USB_C_2", "usbc2"),
        ("port_USB_A_1", "usba1"),
        ("port_USB_A_2", "usba2"),
        ("port_Audio35_1", "audio"),
    ];
    let mut found_any = 0usize;
    for (name, gt) in q_names.iter() {
        for &(node_name, port_id) in &mapping {
            if name.as_str() == node_name {
                let (_, rot, pos) = gt.to_scale_rotation_translation();
                let nrm = (rot * Vec3::Z).normalize_or(Vec3::Z);
                for (mut sock, mut tr) in q_sockets.iter_mut() {
                    if sock.addr.instance_id == "laptop" && sock.addr.port_id == port_id {
                        sock.anchor_pos = pos;
                        sock.anchor_normal = nrm;
                        tr.translation = pos;
                        tr.rotation = Quat::from_rotation_arc(Vec3::Z, nrm);
                        found_any += 1;
                    }
                }
            }
        }
    }
    if found_any == mapping.len() {
        *bound = true;
    }
}

/// Sembunyikan kabel & soket kotak warna statis bawaan di dalam phonebank.glb
/// agar digantikan oleh kabel Verlet interaktif & model port 3D HD.
fn hide_embedded_glb_cables_system(
    q_names: Query<(Entity, &Name, Option<&Children>)>,
    q_children: Query<&Children>,
    mut q_vis: Query<&mut Visibility>,
    mut last_name_count: Local<usize>,
) {
    let name_count = q_names.iter().len();
    if name_count == *last_name_count {
        return;
    }
    *last_name_count = name_count;

    fn hide_recursive(
        ent: Entity,
        q_children: &Query<&Children>,
        q_vis: &mut Query<&mut Visibility>,
    ) {
        if let Ok(mut vis) = q_vis.get_mut(ent) {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
        }
        if let Ok(ch) = q_children.get(ent) {
            for &c in ch.iter() {
                hide_recursive(c, q_children, q_vis);
            }
        }
    }

    for (ent, name, children) in q_names.iter() {
        let s = name.as_str();
        if s.starts_with("cable_usb3")
            || s.starts_with("cable_lan")
            || s.starts_with("cable_usbc")
            || s.starts_with("port_lan")
            || s.starts_with("port_usb3")
            || s.starts_with("port_usbc")
        {
            if let Ok(mut vis) = q_vis.get_mut(ent) {
                if *vis != Visibility::Hidden {
                    *vis = Visibility::Hidden;
                }
            }
            if let Some(ch) = children {
                for &c in ch.iter() {
                    hide_recursive(c, &q_children, &mut q_vis);
                }
            }
        }
    }
}

/// Occlusion & Frustum culling berbasis bounding sphere (zero-allocation, hanya dihitung ulang saat kamera bergerak).
fn occlusion_culling_system(
    q_cam: Query<(&GlobalTransform, &Projection), With<Camera3d>>,
    mut q_focus: Query<(&SceneFocusTarget, &mut Visibility), Without<OcclusionTarget>>,
    mut q_env: Query<(&OcclusionTarget, &mut Visibility), Without<SceneFocusTarget>>,
    mut occluders: Local<Vec<(Vec3, f32, f32)>>,
    mut last_cam: Local<Option<(Vec3, Vec3)>>,
) {
    let Ok((cam_tr, proj)) = q_cam.get_single() else {
        return;
    };
    let cam_pos = cam_tr.translation();
    let cam_fwd = cam_tr.forward().as_vec3();

    if let Some((lp, lf)) = *last_cam {
        if lp.distance_squared(cam_pos) < 1e-6 && lf.dot(cam_fwd) > 0.99999 {
            return;
        }
    }
    *last_cam = Some((cam_pos, cam_fwd));

    let half_fov = match proj {
        Projection::Perspective(p) => (p.fov * 0.5).max(0.45) * 1.45,
        _ => 1.25,
    };

    occluders.clear();
    for (ft, _) in q_focus.iter() {
        let to_obj = ft.center - cam_pos;
        let dist = to_obj.length();
        if dist > 0.05 && to_obj.dot(cam_fwd) > 0.0 {
            let ang_r = (ft.radius / dist).atan();
            occluders.push((to_obj / dist, dist, ang_r));
        }
    }

    let check_vis = |center: Vec3, radius: f32, allow_occlusion: bool, occluders: &[(Vec3, f32, f32)]| -> Visibility {
        let to_obj = center - cam_pos;
        let dist = to_obj.length();
        if dist <= radius + 0.08 {
            return Visibility::Inherited;
        }
        let dir = to_obj / dist;
        let ang_r = (radius / dist).atan();
        let view_angle = dir.dot(cam_fwd).clamp(-1.0, 1.0).acos();
        if view_angle - ang_r > half_fov {
            return Visibility::Hidden;
        }
        if allow_occlusion {
            let occluded = occluders.iter().any(|(odir, odist, oang)| {
                *odist + radius < dist
                    && *oang > ang_r * 1.15
                    && dir.dot(*odir).clamp(-1.0, 1.0).acos() + ang_r < *oang * 0.85
            });
            if occluded {
                return Visibility::Hidden;
            }
        }
        Visibility::Inherited
    };

    for (ft, mut vis) in q_focus.iter_mut() {
        let next = check_vis(ft.center, ft.radius, true, &occluders);
        if *vis != next {
            *vis = next;
        }
    }
    for (ot, mut vis) in q_env.iter_mut() {
        let next = check_vis(ot.center, ot.radius, ot.is_occluder, &occluders);
        if *vis != next {
            *vis = next;
        }
    }
}

fn build_modem_manifest() -> sc_schema::ModuleManifest {
    let port = |id: &str, pos: [f32; 3]| sc_schema::PortDef {
        id: id.into(),
        node: None,
        position: Some(pos),
        normal: Some([0.0, 0.0, 1.0]),
        connector: "rj45".into(),
        gender: sc_schema::PortGender::Socket,
        role: sc_schema::PortRole::Peer,
        insert_depth: Some(0.015),
        snap_radius: Some(0.09),
        requires_state: None,
    };
    sc_schema::ModuleManifest {
        schema: sc_schema::SCHEMA_MODULE_V1.into(),
        catalog: "2026.11".into(),
        id: "office_modem".into(),
        name: "Office Fiber Modem".into(),
        version: "1.0.0".into(),
        kind: ModuleKind::Utility,
        model: None,
        unit: Some("m".into()),
        up: Some("Y".into()),
        scale: Some(1.0),
        offset: Some([-0.68, 0.0, -0.20]),
        ports: vec![
            port("lan1", [-0.055, 0.015, 0.072]),
            port("lan2", [0.000, 0.015, 0.072]),
            port("lan3", [0.055, 0.015, 0.072]),
        ],
        routes: vec![],
        ends: vec![],
        length: None,
        radius: None,
        surfaces: vec![],
        buttons: vec![],
        parts: vec![],
        behavior: None,
        inspect: None,
    }
}

fn build_rog_strix_g16_manifest() -> sc_schema::ModuleManifest {
    let port = |id: &str, pos: [f32; 3], nrm: [f32; 3], conn: &str, role: sc_schema::PortRole| sc_schema::PortDef {
        id: id.into(),
        node: None,
        position: Some(pos),
        normal: Some(nrm),
        connector: conn.into(),
        gender: sc_schema::PortGender::Socket,
        role,
        insert_depth: Some(0.015),
        snap_radius: Some(0.08),
        requires_state: None,
    };
    sc_schema::ModuleManifest {
        schema: sc_schema::SCHEMA_MODULE_V1.into(),
        catalog: "2026.11".into(),
        id: "rog_strix_g16".into(),
        name: "ASUS ROG Strix G16".into(),
        version: "1.0.0".into(),
        kind: ModuleKind::Module,
        model: None,
        unit: Some("m".into()),
        up: Some("Y".into()),
        scale: Some(1.0),
        offset: Some([0.0, 0.0, 0.34]),
        ports: vec![
            port("dc_in", [-0.178, 0.012, -0.065], [-1.0, 0.0, 0.0], "dc_barrel", sc_schema::PortRole::Sink),
            port("lan", [-0.178, 0.012, -0.020], [-1.0, 0.0, 0.0], "rj45", sc_schema::PortRole::Peer),
            port("hdmi", [-0.178, 0.012, 0.020], [-1.0, 0.0, 0.0], "hdmi", sc_schema::PortRole::Peer),
            port("usbc1", [-0.178, 0.012, 0.060], [-1.0, 0.0, 0.0], "usb_c", sc_schema::PortRole::Host),
            port("audio", [-0.178, 0.012, 0.098], [-1.0, 0.0, 0.0], "audio_35mm", sc_schema::PortRole::Peer),
            port("usb_a1", [0.178, 0.012, 0.015], [1.0, 0.0, 0.0], "usb_a", sc_schema::PortRole::Host),
            port("usb_a2", [0.178, 0.012, 0.060], [1.0, 0.0, 0.0], "usb_a", sc_schema::PortRole::Host),
        ],
        routes: vec![],
        ends: vec![],
        length: None,
        radius: None,
        surfaces: vec![],
        buttons: vec![],
        parts: vec![],
        behavior: None,
        inspect: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_phonebank_unit(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    images: &mut ResMut<Assets<Image>>,
    ui_renderer: &ScreenSurfaceRenderer,
    inst_id: &str,
    manifest: &sc_schema::ModuleManifest,
    pos: Vec3,
    scale: f32,
    initially_on: bool,
    is_lite: bool,
) {
    let init_rgba = ui_renderer.render_rgba(20, 28.4, 24.0, initially_on, initially_on, None);
    let screen_image = Image::new(
        Extent3d {
            width: ui_renderer.layout.texture.width,
            height: ui_renderer.layout.texture.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        init_rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    let screen_tex = images.add(screen_image);
    let screen_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(screen_tex.clone()),
        emissive_texture: Some(screen_tex.clone()),
        emissive: if initially_on {
            LinearRgba::rgb(0.9, 0.95, 1.0)
        } else {
            LinearRgba::BLACK
        },
        ..default()
    });
    let screen_size = Vec2::new(0.088, 0.118);
    let led_mat = materials.add(StandardMaterial {
        base_color: if initially_on {
            Color::srgb(0.1, 1.0, 0.25)
        } else {
            Color::srgb(0.33, 0.33, 0.33)
        },
        emissive: if initially_on {
            LinearRgba::rgb(0.1, 1.0, 0.25) * 4.0
        } else {
            LinearRgba::BLACK
        },
        ..default()
    });

    // Spawn Phonebank root beserta layar interaktif & tombol power sebagai child agar ikut bergerak saat digeser
    let pb_glb_raw = if cfg!(target_arch = "wasm32") {
        "models/phonebank_web.glb#Scene0"
    } else {
        "models/phonebank.glb#Scene0"
    };
    let pb_glb = glb_for_mode(pb_glb_raw, is_lite);
    commands
        .spawn((
            SceneRoot(asset_server.load(pb_glb)),
            Transform::from_translation(pos).with_scale(Vec3::splat(scale)),
            ModuleVisualRoot {
                instance_id: inst_id.into(),
                manifest_id: "phonebank_commandr".into(),
            },
            SceneFocusTarget {
                center: pos + Vec3::new(0.0, 0.10, 0.0),
                radius: 0.28,
            },
        ))
        .with_children(|parent| {
            parent.spawn((
                Mesh3d(meshes.add(Plane3d::default().mesh().size(screen_size.x, screen_size.y))),
                MeshMaterial3d(screen_mat.clone()),
                Transform::from_xyz(0.0, 0.053, -0.017),
                PhonebankScreenMat {
                    instance_id: inst_id.into(),
                    mat: screen_mat,
                    image_handle: screen_tex,
                    size: screen_size,
                    active_button: None,
                    last_key: (-1, -1, -1, initially_on, initially_on, None),
                },
            ));
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.004, 0.003))),
                MeshMaterial3d(led_mat.clone()),
                Transform::from_xyz(0.160, 0.064, 0.120)
                    .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                PhonebankLedMat {
                    instance_id: inst_id.into(),
                    mat: led_mat,
                },
                PhonebankPowerBtn {
                    instance_id: inst_id.into(),
                },
            ));
        });

    spawn_manifest_sockets(
        commands,
        asset_server,
        meshes,
        materials,
        inst_id,
        manifest,
        pos,
        scale,
        is_lite,
    );
}

fn setup_scene(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut audio_sources: ResMut<Assets<AudioSource>>,
    version: Res<AppVersionMode>,
) {
    // 1. Inisialisasi CoreWorld dari manifest
    let catalog = default_catalog_2026_11();
    let mut core = CoreWorld::new(catalog.clone());

    let mut pb_m = load_builtin_or_override(
        "phonebank_commandr",
        include_str!("../../../data/modules/builtin/phonebank_commandr.json"),
        &catalog,
    );
    if pb_m.parts.is_empty() {
        pb_m.parts.push(sc_schema::PartDef::Hinge {
            id: "lid".into(),
            node: "pelican_case_lid".into(),
            axis: [1.0, 0.0, 0.0],
            min_deg: 92.0,
            max_deg: 0.0,
            start: 1.0,
            grab: vec![],
        });
    }
    let mut wall_m = load_builtin_or_override(
        "wall_outlet",
        include_str!("../../../data/modules/builtin/wall_outlet.json"),
        &catalog,
    );
    if !wall_m.ports.iter().any(|p| p.id == "ac_rack") {
        wall_m.ports.push(sc_schema::PortDef {
            id: "ac_rack".into(),
            node: None,
            position: Some([0.145, 0.012, -0.026]),
            normal: Some([0.0, 0.0, -1.0]),
            connector: "ac_cee".into(),
            gender: sc_schema::PortGender::Socket,
            role: sc_schema::PortRole::Source,
            insert_depth: Some(0.02),
            snap_radius: Some(0.10),
            requires_state: None,
        });
    }
    if !wall_m.ports.iter().any(|p| p.id == "lan_rack") {
        wall_m.ports.push(sc_schema::PortDef {
            id: "lan_rack".into(),
            node: None,
            position: Some([0.105, 0.008, -0.026]),
            normal: Some([0.0, 0.0, -1.0]),
            connector: "rj45".into(),
            gender: sc_schema::PortGender::Socket,
            role: sc_schema::PortRole::Peer,
            insert_depth: Some(0.015),
            snap_radius: Some(0.10),
            requires_state: None,
        });
    }
    let pb_manifest_ref = pb_m.clone();
    let wall_manifest_ref = wall_m.clone();
    let cable_ac_m = validate_manifest_str(
        include_str!("../../../examples/cable_ac_tactical.manifest.json"),
        &catalog,
    )
    .unwrap();

    let mut cable_lan_m = cable_ac_m.clone();
    cable_lan_m.id = "cable_rj45".into();
    cable_lan_m.name = "Ethernet LAN Cable".into();
    for e in &mut cable_lan_m.ends {
        e.connector = "rj45".into();
    }

    let modem_m = build_modem_manifest();
    let laptop_m = build_rog_strix_g16_manifest();
    let modem_manifest_ref = modem_m.clone();
    let laptop_manifest_ref = laptop_m.clone();

    core.register_manifest(pb_m);
    core.register_manifest(wall_m);
    core.register_manifest(modem_m);
    core.register_manifest(laptop_m);
    core.register_manifest(cable_ac_m);
    core.register_manifest(cable_lan_m);

    core.spawn("wall", "wall_outlet").unwrap();
    core.spawn("modem", "office_modem").unwrap();
    core.spawn("pb", "phonebank_commandr").unwrap();
    core.spawn("pb2", "phonebank_commandr").unwrap();
    core.spawn("laptop", "rog_strix_g16").unwrap();
    core.spawn("c_ac", "cable_ac_tactical").unwrap();
    core.spawn("c_ac2", "cable_ac_tactical").unwrap();
    core.spawn("c_lan", "cable_rj45").unwrap();
    core.spawn("c_lan2", "cable_rj45").unwrap();

    // Koneksi awal: 1 AC + 1 LAN ke Phonebank #1; 1 AC + 1 LAN cadangan terhubung di Hub/Modem siap dicolok ke Phonebank #2
    core.connect(
        PortAddr::new("c_ac", "end_a"),
        PortAddr::new("wall", "ac_out"),
    )
    .unwrap();
    core.connect(
        PortAddr::new("c_ac", "end_b"),
        PortAddr::new("pb", "ac_in"),
    )
    .unwrap();
    core.connect(
        PortAddr::new("c_ac2", "end_a"),
        PortAddr::new("wall", "ac_out2"),
    )
    .unwrap();
    core.connect(
        PortAddr::new("c_lan", "end_a"),
        PortAddr::new("modem", "lan1"),
    )
    .unwrap();
    core.connect(
        PortAddr::new("c_lan", "end_b"),
        PortAddr::new("pb", "lan"),
    )
    .unwrap();
    core.connect(
        PortAddr::new("c_lan2", "end_a"),
        PortAddr::new("modem", "lan2"),
    )
    .unwrap();

    core.dispatch_ui_event("pb", "ui.click:power_btn");

    let mut console_states = ConsoleStates::default();
    console_states.units.insert(
        "pb".into(),
        ConsoleState {
            console_on: true,
            ..default()
        },
    );
    console_states.units.insert("pb2".into(), ConsoleState::default());
    for (idx, id) in rack_server::RACK_DEVICE_IDS.iter().enumerate() {
        console_states.units.insert(
            (*id).into(),
            ConsoleState {
                console_on: idx == 4,
                ..default()
            },
        );
    }
    commands.insert_resource(console_states);

    let boot_wav = audio_sources.add(AudioSource {
        bytes: build_chime_wav(&[523.25, 659.25, 783.99, 1046.50], 110).into(),
    });
    let shutdown_wav = audio_sources.add(AudioSource {
        bytes: build_chime_wav(&[659.25, 493.88, 392.00], 130).into(),
    });
    commands.insert_resource(PhoneAudioHandles {
        boot_wav,
        shutdown_wav,
    });

    // 1b. Muat otomatis modul yang sudah di-publish dari sc-studio (data/modules)
    let mut init_parts_state = parts::PartsState::default();
    load_published_modules(
        &mut core,
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        &mut init_parts_state,
        version.is_lite,
    );
    init_parts_state.sync_module_parts("pb", &pb_manifest_ref.parts);
    init_parts_state.sync_module_parts("pb2", &pb_manifest_ref.parts);
    commands.insert_resource(init_parts_state);

    // 2. Pencahayaan, Ruangan Kantor, Meja, Deskmat, Kursi & Kamera
    office_env::spawn_office_environment(&mut commands, &mut meshes, &mut materials, &mut images);
    let init_cam = OrbitCam::default();
    let init_rot = Quat::from_euler(EulerRot::YXZ, init_cam.yaw, -init_cam.pitch, 0.0);
    commands.spawn((
        Camera3d::default(),
        Msaa::Off,
        Transform::from_translation(init_cam.target + init_rot * Vec3::new(0.0, 0.0, init_cam.distance))
            .looking_at(init_cam.target, Vec3::Y),
    ));

    let startup_layout = load_layout_overrides();

    // 3. Desk Power Outlet Hub (kanan belakang) & Office Fiber Modem (kiri belakang)
    let (wall_off, wall_scale) = if let Some((lpos, lscale)) = startup_layout.get("wall_outlet") {
        (Vec3::from_array(*lpos), *lscale)
    } else {
        (
            Vec3::from_array(wall_manifest_ref.offset.unwrap_or([0.0, 0.055, -0.40])),
            wall_manifest_ref.scale.unwrap_or(1.0),
        )
    };
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.36, 0.11, 0.05))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.93, 0.95, 0.97),
            perceptual_roughness: 0.42,
            metallic: 0.12,
            ..default()
        })),
        Transform::from_translation(wall_off).with_scale(Vec3::splat(wall_scale)),
        ModuleVisualRoot {
            instance_id: "wall".into(),
            manifest_id: "wall_outlet".into(),
        },
        SceneFocusTarget {
            center: wall_off,
            radius: 0.20,
        },
    ));
    spawn_manifest_sockets(
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        "wall",
        &wall_manifest_ref,
        wall_off,
        wall_scale,
        version.is_lite,
    );

    let (modem_pos, modem_scale) = if let Some((lpos, lscale)) = startup_layout.get("office_modem") {
        (Vec3::from_array(*lpos), *lscale)
    } else {
        (
            Vec3::from_array(modem_manifest_ref.offset.unwrap_or([-0.68, 0.0, -0.20])),
            1.0,
        )
    };
    let modem_root = office_env::spawn_modem_visual(&mut commands, &mut meshes, &mut materials, modem_pos);
    commands.entity(modem_root).insert((
        Transform::from_translation(modem_pos).with_scale(Vec3::splat(modem_scale)),
        ModuleVisualRoot {
            instance_id: "modem".into(),
            manifest_id: "office_modem".into(),
        },
        SceneFocusTarget {
            center: modem_pos + Vec3::new(0.0, 0.04, 0.0),
            radius: 0.16,
        },
    ));
    spawn_manifest_sockets(
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        "modem",
        &modem_manifest_ref,
        modem_pos,
        modem_scale,
        version.is_lite,
    );

    // 4. Dual Phonebank Pelican Case (dimundurkan di belakang laptop, keduanya interaktif penuh)
    let mut ui_renderer = ScreenSurfaceRenderer::from_embedded();
    if version.is_lite {
        ui_renderer.downscale_half();
    }
    let (pb_pos, pb_scale) = if let Some((lpos, lscale)) = startup_layout.get("phonebank_commandr") {
        (Vec3::from_array(*lpos), *lscale)
    } else {
        (
            Vec3::from_array(pb_manifest_ref.offset.unwrap_or([-0.34, 0.0, -0.08])),
            pb_manifest_ref.scale.unwrap_or(1.0),
        )
    };
    spawn_phonebank_unit(
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        &mut images,
        &ui_renderer,
        "pb",
        &pb_manifest_ref,
        pb_pos,
        pb_scale,
        true,
        version.is_lite,
    );

    let (pb2_pos, pb2_scale) = if let Some((lpos, lscale)) = startup_layout.get("phonebank_2") {
        (Vec3::from_array(*lpos), *lscale)
    } else {
        (Vec3::new(0.34, 0.0, -0.08), pb_scale)
    };
    spawn_phonebank_unit(
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        &mut images,
        &ui_renderer,
        "pb2",
        &pb_manifest_ref,
        pb2_pos,
        pb2_scale,
        false,
        version.is_lite,
    );

    commands.insert_resource(ScreenUiRes {
        renderer: ui_renderer,
    });

    // 4b. Laptop ASUS ROG Strix G16 HD (rog_strix_g16.glb + state interaktif + tombol power & LED)
    commands.insert_resource(laptop_state::LaptopScreenSurface::from_embedded(&mut images));
    let (laptop_pos, laptop_scale) = if let Some((lpos, lscale)) = startup_layout.get("rog_strix_g16") {
        (Vec3::from_array(*lpos), *lscale)
    } else {
        (
            Vec3::from_array(laptop_manifest_ref.offset.unwrap_or([0.0, 0.0, 0.34])),
            1.0,
        )
    };
    let laptop_btn_ring_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.09, 0.11),
        metallic: 0.4,
        perceptual_roughness: 0.4,
        ..default()
    });
    let laptop_led_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.18, 0.20),
        emissive: LinearRgba::BLACK,
        ..default()
    });
    commands
        .spawn((
            SceneRoot(asset_server.load(glb_for_mode("models/rog_strix_g16.glb#Scene0", version.is_lite))),
            Transform::from_translation(laptop_pos).with_scale(Vec3::splat(laptop_scale)),
            ModuleVisualRoot {
                instance_id: "laptop".into(),
                manifest_id: "rog_strix_g16".into(),
            },
            SceneFocusTarget {
                center: laptop_pos + Vec3::new(0.0, 0.10, 0.0),
                radius: 0.26,
            },
        ))
        .with_children(|p| {
            // Tombol power laptop + LED indikator di pojok kanan atas dek (x=0.150, y=0.025, z=-0.105)
            p.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.0072, 0.0014))),
                MeshMaterial3d(laptop_btn_ring_mat),
                Transform::from_xyz(0.150, 0.0258, -0.105),
                laptop_state::LaptopPowerBtn,
            ));
            p.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.0024, 0.0012))),
                MeshMaterial3d(laptop_led_mat.clone()),
                Transform::from_xyz(0.150, 0.0268, -0.105),
                laptop_state::LaptopPowerLedMat(laptop_led_mat),
            ));
        });
    spawn_manifest_sockets(
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        "laptop",
        &laptop_manifest_ref,
        laptop_pos,
        1.0,
        version.is_lite,
    );

    // 4c. Rack Server Single (5 unit COMMANDR slide-out + pintu kaca depan & pintu belakang + PDU & Switch internal)
    let mut rack_renderer = ScreenSurfaceRenderer::from_rack_embedded();
    if version.is_lite {
        rack_renderer.downscale_half();
    }
    commands.insert_resource(rack_server::RackScreenRendererRes {
        renderer: rack_renderer,
    });
    let (rack_pos, rack_scale) = if let Some((lpos, lscale)) = startup_layout.get("rack_server_single") {
        (Vec3::from_array(*lpos), *lscale)
    } else {
        (rack_server::RACK_DEFAULT_POS, 1.0)
    };
    commands.spawn((
        SceneRoot(asset_server.load(glb_for_mode("models/rack_server_single.glb#Scene0", version.is_lite))),
        Transform::from_translation(rack_pos).with_scale(Vec3::splat(rack_scale)),
        rack_server::RackCabinetRoot,
        ModuleVisualRoot {
            instance_id: "rack_server".into(),
            manifest_id: "rack_server_single".into(),
        },
        SceneFocusTarget {
            center: rack_pos + Vec3::new(0.0, 0.62, 0.0) * rack_scale,
            radius: 0.72 * rack_scale,
        },
    ));
    let rack_dev_m = rack_server::build_rack_device_manifest();
    let rack_pdu_m = rack_server::build_rack_pdu_manifest();
    let rack_sw_m = rack_server::build_rack_switch_manifest();
    spawn_rack_manifest_sockets(
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        "rack_pdu",
        &rack_pdu_m,
        rack_pos,
        rack_scale,
        None,
        true,
        version.is_lite,
    );
    spawn_rack_manifest_sockets(
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        "rack_switch",
        &rack_sw_m,
        rack_pos,
        rack_scale,
        None,
        true,
        version.is_lite,
    );
    for (idx, (&dev_id, &y)) in rack_server::RACK_DEVICE_IDS
        .iter()
        .zip(rack_server::RACK_DEVICE_Y.iter())
        .enumerate()
    {
        let tray_world = rack_pos + Vec3::new(0.0, y, 0.370) * rack_scale;
        spawn_rack_manifest_sockets(
            &mut commands,
            &asset_server,
            &mut meshes,
            &mut materials,
            dev_id,
            &rack_dev_m,
            tray_world,
            rack_scale,
            Some(idx),
            false,
            version.is_lite,
        );
    }

    // 4d. Pedestal Sumber Listrik Dinding & Outlet CEE 16A yang jelas terlihat di belakang-kanan Rack
    let wbox_m = rack_server::build_rack_wall_box_manifest();
    rack_server::spawn_rack_wall_box_visual(
        &mut commands,
        &mut meshes,
        &mut materials,
        rack_server::RACK_WALL_BOX_POS,
        1.0,
    );
    spawn_manifest_sockets(
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        "rack_wall_box",
        &wbox_m,
        rack_server::RACK_WALL_BOX_POS,
        1.0,
        version.is_lite,
    );

    // 4e. Battery Box Device & Hub Power/LAN di meja kosong baru sebelah kiri meja utama
    let bat_box_m = battery_box::build_battery_box_manifest();
    let bat_hub_m = battery_box::build_battery_hub_manifest();
    let bat_box_pos = battery_box::BATTERY_BOX_POS;
    let bat_hub_pos = battery_box::BATTERY_HUB_POS;
    commands.spawn((
        SceneRoot(asset_server.load(glb_for_mode("models/Battery_Box_Device.glb#Scene0", version.is_lite))),
        Transform::from_translation(bat_box_pos),
        battery_box::BatteryBoxRoot,
        ModuleVisualRoot {
            instance_id: "battery_box".into(),
            manifest_id: "battery_box".into(),
        },
        SceneFocusTarget {
            center: bat_box_pos + Vec3::new(0.0, 0.16, 0.0),
            radius: 0.30,
        },
    ));
    spawn_manifest_sockets(
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        "battery_box",
        &bat_box_m,
        bat_box_pos,
        1.0,
        version.is_lite,
    );
    battery_box::spawn_battery_hub_visual(
        &mut commands,
        &mut meshes,
        &mut materials,
        bat_hub_pos,
        1.0,
    );
    spawn_manifest_sockets(
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        "battery_hub",
        &bat_hub_m,
        bat_hub_pos,
        1.0,
        version.is_lite,
    );

    // 5. Kabel Bawaan + Kabel Rack Server + Kabel Battery Box + Auto-Provision Semua Port Modem (3 kabel) & Desk Power / LAN Hub
    let mut phys_map = HashMap::new();
    let mut cable_mats = CableMaterialMap::default();

    let bat_cable_specs = battery_box::init_battery_world_and_cables(
        &mut core,
        bat_box_pos,
        bat_hub_pos,
        &bat_box_m,
        &bat_hub_m,
    );
    for bc in bat_cable_specs {
        let wps: Vec<[f32; 3]> = bc.waypoints.iter().map(|v| v.to_array()).collect();
        spawn_cable_visuals_via(
            &mut commands,
            &asset_server,
            &mut meshes,
            &mut materials,
            &mut cable_mats,
            &mut phys_map,
            &bc.id,
            &bc.connector,
            &bc.connector,
            bc.init_a.to_array(),
            bc.free_b,
            bc.length,
            bc.end_b_plugged,
            &wps,
            version.is_lite,
        );
    }

    let rack_cable_specs = rack_server::init_rack_world_and_cables(
        &mut core,
        rack_pos,
        rack_scale,
        wall_off,
        wall_scale,
        &rack_dev_m,
        &rack_pdu_m,
        &rack_sw_m,
    );
    for rc in rack_cable_specs {
        let wps: Vec<[f32; 3]> = rc.waypoints.iter().map(|v| v.to_array()).collect();
        spawn_cable_visuals_via(
            &mut commands,
            &asset_server,
            &mut meshes,
            &mut materials,
            &mut cable_mats,
            &mut phys_map,
            &rc.id,
            &rc.connector,
            &rc.connector,
            rc.init_a.to_array(),
            rc.free_b,
            rc.length,
            rc.end_b_plugged,
            &wps,
            version.is_lite,
        );
    }

    let cable_defs = [
        ("c_ac",   0.72_f32, true,  [-0.045, 0.067, -0.34], Vec3::new(-0.48, 0.038, 0.12)),
        ("c_ac2",  0.34_f32, false, [0.045, 0.067, -0.34],  Vec3::new(0.16, 0.015, -0.16)),
        ("c_lan",  0.78_f32, true,  [-0.705, 0.015, -0.20], Vec3::new(-0.50, 0.038, 0.36)),
        ("c_lan2", 0.24_f32, false, [-0.650, 0.015, -0.20], Vec3::new(-0.66, 0.015, -0.02)),
    ];

    for (cid, len, end_b_plugged, init_a, free_b_pos) in cable_defs {
        let connector = core
            .instances
            .get(cid)
            .and_then(|inst| inst.ports.get("end_a"))
            .map(|p| p.connector.clone())
            .unwrap_or_else(|| "ac_tactical".to_string());
        spawn_cable_visuals(
            &mut commands,
            &asset_server,
            &mut meshes,
            &mut materials,
            &mut cable_mats,
            &mut phys_map,
            cid,
            &connector,
            &connector,
            init_a,
            free_b_pos,
            len,
            end_b_plugged,
            version.is_lite,
        );
    }

    // Pastikan SEMUA port di Office Modem (3 port) dan Desk Power & LAN Hub selalu punya kabel siap colok
    provision_hub_and_modem_cables(
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        &mut core,
        &mut cable_mats,
        &mut phys_map,
        "modem",
        &modem_manifest_ref.ports,
        modem_pos,
        modem_scale,
        version.is_lite,
    );
    provision_hub_and_modem_cables(
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        &mut core,
        &mut cable_mats,
        &mut phys_map,
        "wall",
        &wall_manifest_ref.ports,
        wall_off,
        wall_scale,
        version.is_lite,
    );

    commands.insert_resource(cable_mats);
    commands.insert_resource(WorldRes(core));
    commands.insert_resource(PhysicsRes {
        cables: phys_map,
        acc: 0.0,
    });

    dev_edit::spawn_dev_edit_ui(&mut commands);
}

pub(crate) fn perform_auto_wire(world: &mut CoreWorld, console_states: &mut ConsoleStates) {
    // Putuskan semua kabel aktif lalu pasang otomatis sesuai tipe port tujuan (Phonebank + Rack Server)
    let cable_ids = ["c_ac", "c_ac2", "c_lan", "c_lan2"];
    for cid in cable_ids {
        for pid in ["end_a", "end_b"] {
            world.disconnect(&PortAddr::new(cid, pid));
        }
    }
    let pairs = [
        (PortAddr::new("wall", "ac_out"), PortAddr::new("pb", "ac_in")),
        (PortAddr::new("modem", "lan1"), PortAddr::new("pb", "lan")),
    ];
    let mut used = std::collections::HashSet::new();
    for (sock_a, sock_b) in pairs {
        for cid in cable_ids {
            if used.contains(cid) {
                continue;
            }
            let end_a = PortAddr::new(cid, "end_a");
            let end_b = PortAddr::new(cid, "end_b");
            if world.can_connect(&end_a, &sock_a).is_ok()
                && world.can_connect(&end_b, &sock_b).is_ok()
            {
                let _ = world.connect(end_a, sock_a.clone());
                let _ = world.connect(end_b, sock_b.clone());
                used.insert(cid);
                break;
            }
        }
    }
    for spare_sock in [PortAddr::new("wall", "ac_out2"), PortAddr::new("modem", "lan2")] {
        for cid in cable_ids {
            if used.contains(cid) {
                continue;
            }
            let end_a = PortAddr::new(cid, "end_a");
            if world.can_connect(&end_a, &spare_sock).is_ok() {
                let _ = world.connect(end_a, spare_sock.clone());
                used.insert(cid);
                break;
            }
        }
    }
    world.set_state("pb", "on");

    // Hubungkan trunk rack & ke-5 unit rack (AC + LAN + USB)
    let _ = world.connect(PortAddr::new("c_rack_mains", "end_a"), PortAddr::new("rack_wall_box", "ac_out"));
    let _ = world.connect(PortAddr::new("c_rack_mains", "end_b"), PortAddr::new("rack_pdu", "ac_in"));
    let _ = world.connect(PortAddr::new("c_rack_uplink", "end_a"), PortAddr::new("wall", "lan_rack"));
    let _ = world.connect(PortAddr::new("c_rack_uplink", "end_b"), PortAddr::new("rack_switch", "uplink"));
    for (idx, dev_id) in rack_server::RACK_DEVICE_IDS.iter().enumerate() {
        let n = idx + 1;
        let _ = world.connect(PortAddr::new(format!("c_rack_ac{n}"), "end_a"), PortAddr::new("rack_pdu", format!("out{n}")));
        let _ = world.connect(PortAddr::new(format!("c_rack_ac{n}"), "end_b"), PortAddr::new(*dev_id, "ac_in"));
        let _ = world.connect(PortAddr::new(format!("c_rack_lan{n}"), "end_a"), PortAddr::new("rack_switch", format!("lan{n}")));
        let _ = world.connect(PortAddr::new(format!("c_rack_lan{n}"), "end_b"), PortAddr::new(*dev_id, "lan"));
        let _ = world.connect(PortAddr::new(format!("c_rack_usb{n}"), "end_a"), PortAddr::new("rack_switch", format!("usb{n}")));
        let _ = world.connect(PortAddr::new(format!("c_rack_usb{n}"), "end_b"), PortAddr::new(*dev_id, "usb3"));
        world.set_state(*dev_id, "on");
        console_states.units.entry((*dev_id).into()).or_default().console_on = true;
    }
    // Hubungkan Power & LAN pada Battery Box Device di meja kiri
    let _ = world.connect(PortAddr::new("c_bat_ac", "end_a"), PortAddr::new("battery_hub", "ac_out"));
    let _ = world.connect(PortAddr::new("c_bat_ac", "end_b"), PortAddr::new("battery_box", "ac_in"));
    let _ = world.connect(PortAddr::new("c_bat_lan", "end_a"), PortAddr::new("battery_hub", "lan_out"));
    let _ = world.connect(PortAddr::new("c_bat_lan", "end_b"), PortAddr::new("battery_box", "lan"));
}

pub(crate) fn perform_unplug_all(world: &mut CoreWorld) {
    let all_cables: Vec<String> = world
        .instances
        .iter()
        .filter(|(_, inst)| inst.kind == ModuleKind::Cable)
        .map(|(id, _)| id.clone())
        .collect();
    for cid in all_cables {
        world.disconnect(&PortAddr::new(&cid, "end_b"));
    }
}

pub(crate) fn perform_toggle_power(world: &mut CoreWorld, console_states: &mut ConsoleStates) {
    for dev_id in std::iter::once("pb").chain(rack_server::RACK_DEVICE_IDS.iter().copied()) {
        let ac_up = world.port_state(dev_id, "ac_in") == Some(PortState::LinkUp);
        if ac_up {
            let st = console_states.units.entry(dev_id.into()).or_default();
            if st.console_on && st.display_off {
                st.display_off = false;
            } else if st.console_on {
                *st = ConsoleState::default();
            } else {
                st.console_on = true;
            }
            world.dispatch_ui_event(dev_id, "ui.click:power_btn");
        }
    }
}

fn spawn_cable_button_system(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    version: Res<AppVersionMode>,
    mut q_btns: Query<(&Interaction, &SpawnCableBtn, &mut BackgroundColor), Changed<Interaction>>,
    mut counter: ResMut<CableSpawnCounter>,
    mut world_res: ResMut<WorldRes>,
    mut physics: ResMut<PhysicsRes>,
    mut cable_mats: ResMut<CableMaterialMap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (interaction, btn, mut bg) in q_btns.iter_mut() {
        match *interaction {
            Interaction::Pressed => {
                *bg = BackgroundColor(Color::srgb(0.22, 0.55, 0.35));
                counter.0 += 1;
                let idx = counter.0;
                let cid = format!("extra_{}_{}", btn.connector, idx);
                let mut cable_m: sc_schema::ModuleManifest = serde_json::from_str(include_str!(
                    "../../../examples/cable_ac_tactical.manifest.json"
                ))
                .expect("cable template");
                cable_m.id = cid.clone();
                cable_m.name = format!("Extra {} #{}", btn.connector, idx);
                for e in &mut cable_m.ends {
                    e.connector = btn.connector.clone();
                }
                world_res.0.register_manifest(cable_m);
                if world_res.0.spawn(&cid, &cid).is_ok() {
                    let spec = connector_registry::lookup_connector(&btn.connector);
                    let cord_col = spec.cable_bevy_color();
                    let cord_radius = spec.cable_radius_m;
                    let c_mat = materials.add(StandardMaterial {
                        base_color: cord_col,
                        perceptual_roughness: 0.72,
                        ..default()
                    });
                    cable_mats.mats.insert(cid.clone(), (c_mat.clone(), cord_col));
                    let x_off = -0.35 + ((idx % 5) as f32) * 0.14;
                    let pos_a = Vec3::new(x_off, 0.025, 0.26);
                    let pos_b = Vec3::new(x_off + 0.08, 0.025, 0.36);

                    spawn_plug_from_registry(
                        &mut commands,
                        &asset_server,
                        &mut meshes,
                        &mut materials,
                        PortAddr::new(&cid, "end_a"),
                        &btn.connector,
                        pos_a,
                        0.0,
                        version.is_lite,
                    );
                    spawn_plug_from_registry(
                        &mut commands,
                        &asset_server,
                        &mut meshes,
                        &mut materials,
                        PortAddr::new(&cid, "end_b"),
                        &btn.connector,
                        pos_b,
                        0.0,
                        version.is_lite,
                    );
                    let cable_mesh = meshes.add(empty_dynamic_cable_mesh());
                    commands.spawn((
                        Mesh3d(cable_mesh.clone()),
                        MeshMaterial3d(c_mat),
                        Transform::IDENTITY,
                        DynamicCable {
                            cable_id: cid.clone(),
                            mesh_handle: cable_mesh,
                            radius: cord_radius,
                        },
                    ));
                    physics.cables.insert(
                        cid,
                        VerletCable::new(pos_a.into(), pos_b.into(), SEG_POINTS, 0.72, cord_radius),
                    );
                }
            }
            Interaction::Hovered => {
                *bg = BackgroundColor(Color::srgb(0.24, 0.36, 0.52));
            }
            Interaction::None => {
                *bg = BackgroundColor(Color::srgb(0.16, 0.24, 0.34));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_plug_from_registry(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    addr: PortAddr,
    connector: &str,
    free_pos: Vec3,
    insert_progress: f32,
    is_lite: bool,
) {
    let spec = connector_registry::lookup_connector(connector);
    let tr = Transform::from_translation(free_pos).with_scale(Vec3::splat(spec.plug_scale));
    let pv = PlugVisual {
        addr,
        connector: connector.to_string(),
        free_pos,
        insert_progress,
        cable_end_entity: None,
        cable_radius: spec.cable_radius_m,
    };
    if !is_lite {
        if let Some(glb) = spec.plug_glb {
            commands.spawn((SceneRoot(asset_server.load(glb_for_mode(glb, is_lite))), tr, pv));
            return;
        }
    }
    let (plug_col, _, plug_mesh, _) = cable_style_for_connector(connector, meshes);
    let p_mat = materials.add(StandardMaterial {
        base_color: plug_col,
        metallic: 0.5,
        unlit: is_lite,
        ..default()
    });
    commands.spawn((Mesh3d(plug_mesh), MeshMaterial3d(p_mat), tr, pv));
}

fn empty_dynamic_cable_mesh() -> Mesh {
    Mesh::new(
        bevy::render::mesh::PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
}

fn apply_lite_unlit_materials_system(
    version: Res<AppVersionMode>,
    mut mat_events: EventReader<AssetEvent<StandardMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !version.is_lite {
        mat_events.clear();
        return;
    }
    for ev in mat_events.read() {
        let id = match ev {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => *id,
            _ => continue,
        };
        if let Some(mat) = materials.get_mut(id) {
            if !mat.unlit {
                mat.unlit = true;
            }
        }
    }
}

fn apply_graphics_quality_system(
    mut quality: ResMut<GraphicsQuality>,
    version: Res<AppVersionMode>,
    mut q_window: Query<&mut Window>,
    mut q_sun: Query<&mut DirectionalLight, With<office_env::PrimarySunLight>>,
    mut q_fill: Query<&mut Visibility, With<office_env::FillDirectionalLight>>,
    mut ambient: ResMut<AmbientLight>,
) {
    if quality.applied == Some(quality.low_power) {
        return;
    }
    quality.applied = Some(quality.low_power);
    if let Ok(mut win) = q_window.get_single_mut() {
        let override_scale = if quality.low_power {
            Some(if version.is_lite { 0.75 } else { 1.0 })
        } else {
            None
        };
        win.resolution.set_scale_factor_override(override_scale);
    }
    for mut dl in q_sun.iter_mut() {
        dl.shadows_enabled = !quality.low_power;
    }
    for mut vis in q_fill.iter_mut() {
        *vis = if quality.low_power {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    ambient.brightness = if quality.low_power { 1150.0 } else { 680.0 };
}

fn clamp_pivot(p: Vec3) -> Vec3 {
    Vec3::new(
        p.x.clamp(-3.40, 3.40),
        p.y.clamp(-0.65, 1.40),
        p.z.clamp(-2.00, 2.20),
    )
}

fn orbit_camera_system(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_btn: Res<ButtonInput<MouseButton>>,
    mut motion_evr: EventReader<MouseMotion>,
    mut scroll_evr: EventReader<MouseWheel>,
    q_window: Query<&Window>,
    ui_state: Res<hud_ui::UiState>,
    mut orbit: ResMut<OrbitCam>,
    mut q_cam: Query<(&Camera, &GlobalTransform, &mut Transform), With<Camera3d>>,
) {
    if ui_state.pointer_over_ui {
        motion_evr.clear();
        scroll_evr.clear();
        return;
    }
    let dt = time.delta_secs().min(0.05);
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let panning_mouse =
        mouse_btn.pressed(MouseButton::Middle) || (shift && mouse_btn.pressed(MouseButton::Right));
    let orbiting_mouse = !shift && mouse_btn.pressed(MouseButton::Right);

    let rot = Quat::from_euler(EulerRot::YXZ, orbit.yaw, -orbit.pitch, 0.0);
    let cam_right = rot * Vec3::X;
    let cam_up = rot * Vec3::Y;

    if panning_mouse || orbiting_mouse {
        for ev in motion_evr.read() {
            if panning_mouse {
                let pan_speed = orbit.distance * 0.0018;
                orbit.target += (-cam_right * ev.delta.x + cam_up * ev.delta.y) * pan_speed;
                orbit.target = clamp_pivot(orbit.target);
            } else {
                orbit.yaw -= ev.delta.x * 0.006;
                orbit.pitch = (orbit.pitch + ev.delta.y * 0.006).clamp(-0.15, 1.48);
            }
        }
    } else {
        motion_evr.clear();
    }

    // Pan keyboard panah / WASD optional disabled; pan penuh via Drag Tengah / Shift+Drag Kanan hingga area Rack Server.

    // Zoom mengarah ke kursor
    let cursor_ray = q_window
        .get_single()
        .ok()
        .and_then(|w| w.cursor_position())
        .and_then(|c| {
            q_cam
                .get_single()
                .ok()
                .and_then(|(cam, gtr, _)| cam.viewport_to_world(gtr, c).ok())
        });

    for ev in scroll_evr.read() {
        let scroll_lines = match ev.unit {
            MouseScrollUnit::Line => ev.y,
            MouseScrollUnit::Pixel => ev.y / 120.0,
        };
        let step = (scroll_lines * 0.06).clamp(-0.25, 0.25);
        let old_dist = orbit.distance;
        let new_dist = (old_dist * (1.0 - step)).clamp(0.18, 4.20);
        if let Some(ray) = cursor_ray {
            let fwd = (rot * Vec3::NEG_Z).normalize_or_zero();
            let denom = ray.direction.dot(fwd);
            if denom.abs() > 1e-3 {
                let t = (orbit.target - ray.origin).dot(fwd) / denom;
                if t > 0.0 {
                    let hit = ray.origin + *ray.direction * t;
                    let zoom_frac = 1.0 - (new_dist / old_dist);
                    orbit.target = clamp_pivot(orbit.target.lerp(hit, zoom_frac * 0.55));
                }
            }
        }
        orbit.distance = new_dist;
    }

    // Smoothing / damping
    let alpha = 1.0 - (-16.0 * dt).exp();
    orbit.cur_target = orbit.cur_target.lerp(orbit.target, alpha);
    orbit.cur_distance = orbit.cur_distance + (orbit.distance - orbit.cur_distance) * alpha;
    orbit.cur_yaw = orbit.cur_yaw + (orbit.yaw - orbit.cur_yaw) * alpha;
    orbit.cur_pitch = orbit.cur_pitch + (orbit.pitch - orbit.cur_pitch) * alpha;

    if let Ok((_, _, mut cam_tr)) = q_cam.get_single_mut() {
        let sm_rot = Quat::from_euler(EulerRot::YXZ, orbit.cur_yaw, -orbit.cur_pitch, 0.0);
        cam_tr.translation = orbit.cur_target + sm_rot * Vec3::new(0.0, 0.0, orbit.cur_distance);
        cam_tr.look_at(orbit.cur_target, Vec3::Y);
    }
}

fn drag_plug_system(
    time: Res<Time>,
    mouse_btn: Res<ButtonInput<MouseButton>>,
    q_window: Query<&Window>,
    q_cam: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut drag: ResMut<DragState>,
    mut dbl: ResMut<DoubleClickRes>,
    mut world_res: ResMut<WorldRes>,
    mut console_ctx: ConsoleAudioCtx,
    mut inspect: ResMut<InspectModeRes>,
    mut orbit: ResMut<OrbitCam>,
    screen_ui: Res<ScreenUiRes>,
    mut q_plugs: Query<(Entity, &mut PlugVisual, &Transform)>,
    q_sockets: Query<(Entity, &SocketVisual)>,
    q_pwr_btn: Query<(&PhonebankPowerBtn, &GlobalTransform)>,
    mut q_screen: Query<(&mut PhonebankScreenMat, &GlobalTransform)>,
    q_focus: Query<&SceneFocusTarget>,
) {
    if console_ctx.dev_edit.active || console_ctx.dev_edit.password_modal_open {
        return;
    }
    if drag.active_plug.is_none() && console_ctx.ui_state.pointer_over_ui {
        return;
    }
    let Ok(window) = q_window.get_single() else {
        return;
    };
    let Ok((camera, cam_tr)) = q_cam.get_single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let Ok(ray) = camera.viewport_to_world(cam_tr, cursor) else {
        return;
    };

    if mouse_btn.just_pressed(MouseButton::Left) {
        // Priority 1: Klik langsung pada layar touchscreen 3D (mendukung semua Phonebank bila tutup lid terbuka)
        for (mut scr, scr_gt) in q_screen.iter_mut() {
            if console_ctx.parts.part_t(&scr.instance_id, "lid").unwrap_or(1.0) < 0.25 {
                continue;
            }
            if ray.direction.y.abs() > 1e-4 {
                let scr_center = scr_gt.translation();
                let scr_scale = scr_gt.to_scale_rotation_translation().0;
                let scr_size = Vec2::new(scr.size.x * scr_scale.x.abs(), scr.size.y * scr_scale.z.abs());
                let t = (scr_center.y - ray.origin.y) / ray.direction.y;
                if t > 0.0 {
                    let hit = ray.origin + *ray.direction * t;
                    let u = (hit.x - (scr_center.x - scr_size.x * 0.5)) / scr_size.x;
                    let v = (hit.z - (scr_center.z - scr_size.y * 0.5)) / scr_size.y;
                    if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                        if !inspect.active || orbit.target.distance(scr_center) > 0.12 {
                            if !inspect.active {
                                inspect.saved_cam = Some((orbit.target, orbit.distance, orbit.yaw, orbit.pitch));
                            }
                            inspect.active = true;
                            orbit.target = scr_center;
                            orbit.distance = 0.22;
                            orbit.pitch = 1.38;
                            orbit.yaw = 0.0;
                            return;
                        } else {
                            let ac_up = world_res.0.port_state(&scr.instance_id, "ac_in")
                                == Some(PortState::LinkUp);
                            let st = console_ctx.states.units.entry(scr.instance_id.clone()).or_default();
                            if ac_up && st.console_on && st.display_off {
                                // Tap layar gelap untuk menyalakan display kembali
                                st.display_off = false;
                                return;
                            }
                            if let Some(btn_id) = screen_ui.renderer.hit_test(u, v) {
                                scr.active_button = Some((btn_id.clone(), 0.15));
                                if ac_up && st.console_on && !st.display_off {
                                    apply_console_touch_action(
                                        &mut console_ctx.commands,
                                        st,
                                        &mut world_res.0,
                                        &console_ctx.audio.boot_wav,
                                        &scr.instance_id,
                                        &btn_id,
                                    );
                                }
                                return;
                            }
                        }
                    }
                }
            }
        }

        // Priority 2: Cek klik tombol power fisik 3D Phonebank & Laptop
        for btn_gt in console_ctx.q_laptop_btn.iter() {
            let btn_pos = btn_gt.translation();
            let proj = (btn_pos - ray.origin).dot(*ray.direction);
            if proj > 0.0 && (ray.origin + *ray.direction * proj).distance(btn_pos) < 0.025 {
                let dc_up = laptop_state::laptop_has_dc_power(&world_res.0);
                laptop_state::press_laptop_power_button(&mut console_ctx.laptop, dc_up);
                return;
            }
        }

        for (btn, btn_gt) in q_pwr_btn.iter() {
            if console_ctx.parts.part_t(&btn.instance_id, "lid").unwrap_or(1.0) < 0.25 {
                continue;
            }
            let btn_pos = btn_gt.translation();
            let proj = (btn_pos - ray.origin).dot(*ray.direction);
            if proj > 0.0 && (ray.origin + *ray.direction * proj).distance(btn_pos) < 0.025 {
                let ac_up = world_res.0.port_state(&btn.instance_id, "ac_in") == Some(PortState::LinkUp);
                if ac_up {
                    let st = console_ctx.states.units.entry(btn.instance_id.clone()).or_default();
                    if st.console_on && st.display_off {
                        st.display_off = false;
                    } else if st.console_on {
                        *st = ConsoleState::default();
                    } else {
                        st.console_on = true;
                    }
                    world_res.0.dispatch_ui_event(&btn.instance_id, "ui.click:power_btn");
                }
                return;
            }
        }

        let mut best: Option<(Entity, f32)> = None;
        for (ent, _, tr) in q_plugs.iter() {
            let proj = (tr.translation - ray.origin).dot(*ray.direction);
            if proj > 0.0 {
                let d = (ray.origin + *ray.direction * proj).distance(tr.translation);
                if d < 0.035 && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((ent, d));
                }
            }
        }
        if let Some((ent, _)) = best {
            if let Ok((_, mut plug, tr)) = q_plugs.get_mut(ent) {
                world_res.0.disconnect(&plug.addr);
                plug.insert_progress = 0.0;
                drag.plane_origin = tr.translation;
                drag.plane_normal = cam_tr.forward().as_vec3();
            }
            drag.active_plug = Some(ent);
        } else if !inspect.active {
            let now = time.elapsed_secs_f64();
            if (now - dbl.last_click_secs) < 0.32 && dbl.last_pos.distance(cursor) < 14.0 {
                let mut best_target: Option<(f32, Vec3, f32)> = None;
                for ft in q_focus.iter() {
                    let to_c = ft.center - ray.origin;
                    let t = to_c.dot(*ray.direction);
                    if t > 0.0 {
                        let closest = ray.origin + *ray.direction * t;
                        if closest.distance(ft.center) <= ft.radius * 1.6
                            && best_target.is_none_or(|(bt, _, _)| t < bt)
                        {
                            best_target = Some((t, ft.center, ft.radius));
                        }
                    }
                }
                if let Some((_, c, r)) = best_target {
                    orbit.target = c;
                    orbit.distance = (r * 2.5).clamp(0.22, 1.8);
                }
                dbl.last_click_secs = 0.0;
            } else {
                dbl.last_click_secs = now;
                dbl.last_pos = cursor;
            }
        }
    }

    if let Some(active_ent) = drag.active_plug {
        if mouse_btn.pressed(MouseButton::Left) {
            let denom = ray.direction.dot(drag.plane_normal);
            if denom.abs() > 1e-4 {
                let t = (drag.plane_origin - ray.origin).dot(drag.plane_normal) / denom;
                if t > 0.0 {
                    let mut hit_pos = ray.origin + *ray.direction * t;
                    hit_pos.y = hit_pos.y.max(min_drag_y_at(hit_pos));

                    if let Ok((_, mut plug, _)) = q_plugs.get_mut(active_ent) {
                        plug.free_pos = hit_pos;
                        // Cari socket terdekat (prioritaskan kecocokan konektor bila berdekatan)
                        let mut nearest: Option<(Entity, PortAddr, bool, f32)> = None;
                        for (s_ent, sock) in q_sockets.iter() {
                            let d_3d = hit_pos.distance(sock.anchor_pos);
                            let proj = (sock.anchor_pos - ray.origin).dot(*ray.direction);
                            let d_ray = if proj > 0.0 {
                                (ray.origin + *ray.direction * proj).distance(sock.anchor_pos)
                            } else {
                                f32::MAX
                            };
                            let d = d_3d.min(d_ray);
                            if d <= sock.snap_radius {
                                let ok = world_res.0.can_connect(&plug.addr, &sock.addr).is_ok();
                                let replace = match &nearest {
                                    None => true,
                                    Some((_, _, best_ok, best_d)) => {
                                        (ok && !*best_ok) || (ok == *best_ok && d < *best_d)
                                    }
                                };
                                if replace {
                                    nearest = Some((s_ent, sock.addr.clone(), ok, d));
                                }
                            }
                        }
                        drag.hovered_socket = nearest.map(|(e, a, ok, _)| (e, a, ok));
                    }
                }
            }
        }

        if mouse_btn.just_released(MouseButton::Left) {
            if let Some((_, sock_addr, true)) = &drag.hovered_socket {
                if let Ok((_, mut plug, _)) = q_plugs.get_mut(active_ent) {
                    let _ = world_res.0.connect(plug.addr.clone(), sock_addr.clone());
                    plug.insert_progress = 0.0; // Mulai animasi insert_depth
                }
            } else if let Ok((_, mut plug, _)) = q_plugs.get_mut(active_ent) {
                plug.free_pos.y = plug.free_pos.y.max(min_drag_y_at(plug.free_pos));
            }
            drag.active_plug = None;
            drag.hovered_socket = None;
        }
    }
}

fn keyboard_controls_system(
    keys: Res<ButtonInput<KeyCode>>,
    dev_edit: Res<dev_edit::DevEditState>,
    mut world_res: ResMut<WorldRes>,
    mut inspect: ResMut<InspectModeRes>,
    mut orbit: ResMut<OrbitCam>,
    q_screen: Query<&GlobalTransform, With<PhonebankScreenMat>>,
    q_focus: Query<&SceneFocusTarget>,
) {
    if dev_edit.password_modal_open {
        return;
    }
    if keys.just_pressed(KeyCode::Escape) && inspect.active {
        inspect.active = false;
        if let Some((t, d, y, p)) = inspect.saved_cam.take() {
            orbit.target = t;
            orbit.distance = d;
            orbit.yaw = y;
            orbit.pitch = p;
        } else {
            let def = OrbitCam::default();
            orbit.target = def.target;
            orbit.distance = def.distance;
            orbit.yaw = def.yaw;
            orbit.pitch = def.pitch;
        }
    }
    if keys.just_pressed(KeyCode::Home) {
        inspect.active = false;
        inspect.saved_cam = None;
        let def = OrbitCam::default();
        orbit.target = def.target;
        orbit.distance = def.distance;
        orbit.yaw = def.yaw;
        orbit.pitch = def.pitch;
    }
    if keys.just_pressed(KeyCode::KeyF) {
        let mut targets: Vec<(Vec3, f32)> = q_focus.iter().map(|f| (f.center, f.radius)).collect();
        targets.sort_by(|a, b| {
            a.0.distance(orbit.target)
                .total_cmp(&b.0.distance(orbit.target))
        });
        if let Some((c, r)) = targets
            .iter()
            .find(|(c, _)| c.distance(orbit.target) > 0.05)
            .or_else(|| targets.first())
            .copied()
        {
            orbit.target = c;
            orbit.distance = (r * 2.5).clamp(0.22, 1.8);
        }
    }
    if keys.just_pressed(KeyCode::KeyI) {
        inspect.active = !inspect.active;
        if inspect.active {
            inspect.saved_cam = Some((orbit.target, orbit.distance, orbit.yaw, orbit.pitch));
            if let Some(scr_gt) = q_screen
                .iter()
                .min_by(|a, b| a.translation().distance(orbit.target).total_cmp(&b.translation().distance(orbit.target)))
            {
                orbit.target = scr_gt.translation();
                orbit.distance = 0.22;
                orbit.pitch = 1.38;
                orbit.yaw = 0.0;
            }
        } else if let Some((t, d, y, p)) = inspect.saved_cam.take() {
            orbit.target = t;
            orbit.distance = d;
            orbit.yaw = y;
            orbit.pitch = p;
        }
    }
    if dev_edit.active {
        return;
    }
    if keys.just_pressed(KeyCode::KeyP) {
        world_res.0.dispatch_ui_event("pb", "ui.click:power_btn");
    }
    if keys.just_pressed(KeyCode::KeyC) {
        world_res.0.dispatch_ui_event("pb", "ui.click:connect");
    }
    if keys.just_pressed(KeyCode::KeyD) {
        world_res.0.dispatch_ui_event("pb", "ui.click:disconnect");
    }
    if keys.just_pressed(KeyCode::Digit1) {
        let end_b = PortAddr::new("c_ac", "end_b");
        world_res.0.disconnect(&end_b);
        let _ = world_res.0.connect(end_b, PortAddr::new("pb", "ac_in"));
    }
    if keys.just_pressed(KeyCode::Digit2) {
        let end_b = PortAddr::new("c_ac", "end_b");
        world_res.0.disconnect(&end_b);
        let _ = world_res.0.connect(end_b, PortAddr::new("pc", "ac_in"));
    }
    if keys.just_pressed(KeyCode::KeyR) {
        world_res.0.disconnect(&PortAddr::new("c_ac", "end_b"));
    }
}

fn min_drag_y_at(pos: Vec3) -> f32 {
    if ((-1.02..=1.02).contains(&pos.x) && (-0.59..=0.65).contains(&pos.z))
        || battery_box::is_on_battery_desk(pos.x, pos.z)
    {
        0.02
    } else {
        -0.72
    }
}

fn collect_cable_obstacles(q_roots: &Query<(&ModuleVisualRoot, &Transform)>) -> Vec<CableObstacle> {
    let mut out = Vec::new();
    // Pelat daun meja kayu solid (meja utama + meja kosong Battery Box kiri) agar kabel tidak menembus sisi/tepi meja
    out.push(CableObstacle {
        min: [-1.03, -0.055, -0.60],
        max: [1.03, -0.008, 0.66],
    });
    out.push(CableObstacle {
        min: [-2.56, -0.055, -0.48],
        max: [-1.34, -0.008, 0.54],
    });
    for (root, tr) in q_roots.iter() {
        let p = tr.translation;
        let s = tr.scale.x.max(0.1);
        if root.instance_id == "rack_server" {
            // Dinding baja kiri/kanan (3.5cm), lantai dasar, atap, serta bodi perangkat depan agar kabel internal tetap di rongga dalam
            out.push(CableObstacle {
                min: [p.x - 0.305 * s, p.y, p.z - 0.45 * s],
                max: [p.x - 0.255 * s, p.y + 1.25 * s, p.z + 0.45 * s],
            });
            out.push(CableObstacle {
                min: [p.x + 0.255 * s, p.y, p.z - 0.45 * s],
                max: [p.x + 0.305 * s, p.y + 1.25 * s, p.z + 0.45 * s],
            });
            out.push(CableObstacle {
                min: [p.x - 0.30 * s, p.y, p.z - 0.45 * s],
                max: [p.x + 0.30 * s, p.y + 0.085 * s, p.z + 0.45 * s],
            });
            out.push(CableObstacle {
                min: [p.x - 0.30 * s, p.y + 1.21 * s, p.z - 0.45 * s],
                max: [p.x + 0.30 * s, p.y + 1.255 * s, p.z + 0.45 * s],
            });
            out.push(CableObstacle {
                min: [p.x - 0.23 * s, p.y + 0.09 * s, p.z - 0.025 * s],
                max: [p.x + 0.23 * s, p.y + 1.12 * s, p.z + 0.42 * s],
            });
            continue;
        }
        let (min_off, max_off) = match root.instance_id.as_str() {
            "pb" | "pb2" => ([-0.150, 0.0, -0.120], [0.150, 0.25, 0.100]),
            "laptop" => ([-0.175, 0.0, -0.130], [0.175, 0.25, 0.125]),
            "modem" => ([-0.110, 0.0, -0.068], [0.110, 0.12, 0.065]),
            "wall" => ([-0.180, -0.06, -0.025], [0.180, 0.06, 0.022]),
            "rack_wall_box" => ([-0.065, 0.0, -0.07], [0.07, 0.44, 0.07]),
            "battery_box" => ([-0.155, 0.0, -0.205], [0.155, 0.24, 0.205]),
            "battery_hub" => ([-0.095, -0.04, -0.045], [0.095, 0.045, 0.045]),
            _ => ([-0.140, 0.0, -0.110], [0.140, 0.22, 0.110]),
        };
        out.push(CableObstacle {
            min: [p.x + min_off[0] * s, p.y + min_off[1] * s, p.z + min_off[2] * s],
            max: [p.x + max_off[0] * s, p.y + max_off[1] * s, p.z + max_off[2] * s],
        });
    }
    out
}

fn step_core_and_physics_system(
    time: Res<Time>,
    drag: Res<DragState>,
    mut world_res: ResMut<WorldRes>,
    mut phys: ResMut<PhysicsRes>,
    q_plugs: Query<(Entity, &PlugVisual, &Transform)>,
    q_roots: Query<(&ModuleVisualRoot, &Transform)>,
    q_gts: Query<&GlobalTransform>,
) {
    let dt = time.delta_secs();
    world_res.0.step(dt as f64);

    let mut obstacles_cache: Option<Vec<CableObstacle>> = None;
    let mut conn_map = HashMap::new();
    for c in &world_res.0.connections {
        conn_map.insert(c.plug.clone(), c.socket.clone());
    }

    for (ent, plug, tr) in q_plugs.iter() {
        let Some(vc) = phys.cables.get_mut(&plug.addr.instance_id) else {
            continue;
        };
        vc.radius = vc.radius.max(plug.cable_radius);
        let (ce_pos, ce_dir) = plug
            .cable_end_entity
            .and_then(|ce| q_gts.get(ce).ok())
            .map(|gt| {
                let (_, rot, p) = gt.to_scale_rotation_translation();
                (p, (rot * Vec3::Z).normalize_or(Vec3::Z))
            })
            .unwrap_or_else(|| {
                let dir = (tr.rotation * Vec3::Z).normalize_or(Vec3::Z);
                (tr.translation + dir * 0.03, dir)
            });

        if conn_map.contains_key(&plug.addr) {
            if plug.addr.port_id == "end_a" {
                vc.set_end_a_pin(ce_pos.into(), ce_dir.into());
            } else {
                vc.set_end_b_pin(ce_pos.into(), ce_dir.into());
            }
        } else if drag.active_plug == Some(ent) {
            let min_y = (min_drag_y_at(ce_pos) - 0.015 + vc.radius).max(-0.745);
            let p = [ce_pos.x, ce_pos.y.max(min_y), ce_pos.z];
            if plug.addr.port_id == "end_a" {
                vc.set_end_a_free(p);
            } else {
                vc.set_end_b_free(p);
            }
            // Panjang kabel dinamis ikut memanjang saat ditarik menjauh ke port tujuan
            let n = vc.points.len().max(2);
            let other = if plug.addr.port_id == "end_a" {
                Vec3::from_array(vc.points[n - 1])
            } else {
                Vec3::from_array(vc.points[0])
            };
            let drag_span = ce_pos.distance(other);
            let min_seg = (drag_span * 1.10) / (n - 1) as f32;
            if vc.segment_len < min_seg {
                vc.segment_len = min_seg;
            }
        } else if plug.addr.port_id == "end_a" {
            if vc.end_a_pin.is_some() {
                vc.end_a_pin = None;
                vc.wake();
            }
        } else if vc.end_b_pin.is_some() {
            vc.end_b_pin = None;
            vc.wake();
        }
    }

    phys.acc += dt.min(0.05);
    const FIXED_DT: f32 = 1.0 / 60.0;
    while phys.acc >= FIXED_DT {
        for vc in phys.cables.values_mut() {
            if vc.sleeping && drag.active_plug.is_none() {
                continue;
            }
            let obstacles = obstacles_cache.get_or_insert_with(|| collect_cable_obstacles(&q_roots));
            let n = vc.points.len();
            if n >= 4 {
                if let (Some((pa, _)), Some((pb, _))) = (vc.end_a_pin, vc.end_b_pin) {
                    let detour = obstacle_detour_length(pa, pb, obstacles, vc.radius + 0.010);
                    let ideal_len = (detour * 1.08).max(vc.init_len).clamp(0.24, 3.80);
                    let ideal_seg = ideal_len / (n - 1) as f32;
                    let diff = ideal_seg - vc.segment_len;
                    if diff.abs() > 0.0004 {
                        vc.segment_len += diff * 0.12;
                        vc.wake();
                    }
                }
            }
            vc.step_with_obstacles(FIXED_DT, obstacles);
        }
        phys.acc -= FIXED_DT;
    }
}

fn step_console_timers_system(
    mut commands: Commands,
    time: Res<Time>,
    world_res: Res<WorldRes>,
    phone_audio: Res<PhoneAudioHandles>,
    mut console_states: ResMut<ConsoleStates>,
) {
    let dt = time.delta_secs();
    for (id, st) in console_states.units.iter_mut() {
        let ac_up = world_res.0.port_state(id, "ac_in") == Some(PortState::LinkUp);
        if !ac_up {
            *st = ConsoleState::default();
            continue;
        }
        if !st.console_on {
            continue;
        }
        if let Some(ref mut rem) = st.wake_timer {
            *rem -= dt;
            if *rem <= 0.0 {
                st.wake_timer = None;
                st.woken = true;
            }
        }
        if let Some(ref mut rem) = st.power_off_timer {
            *rem -= dt;
            if *rem <= 0.0 {
                st.power_off_timer = None;
                st.phones_on = false;
                st.connected = 0;
                st.woken = false;
                st.wake_timer = None;
                commands.spawn((
                    AudioPlayer::new(phone_audio.shutdown_wav.clone()),
                    PlaybackSettings::DESPAWN,
                ));
            }
        }
    }
}

fn find_named_descendant(
    root: Entity,
    target_lower: &str,
    q_children: &Query<&Children>,
    q_names: &Query<&Name>,
) -> Option<Entity> {
    if let Ok(name) = q_names.get(root) {
        if name.as_str().eq_ignore_ascii_case(target_lower) {
            return Some(root);
        }
    }
    if let Ok(children) = q_children.get(root) {
        for &ch in children.iter() {
            if let Some(found) = find_named_descendant(ch, target_lower, q_children, q_names) {
                return Some(found);
            }
        }
    }
    None
}

fn tint_rj45_boot_recursive(
    ent: Entity,
    cable_mat: &Handle<StandardMaterial>,
    q_children: &Query<&Children>,
    q_mats: &mut Query<&mut MeshMaterial3d<StandardMaterial>>,
    materials: &Assets<StandardMaterial>,
) {
    if let Ok(mut mat_comp) = q_mats.get_mut(ent) {
        if let Some(m) = materials.get(&mat_comp.0) {
            let c = m.base_color.to_srgba();
            // Material boot biru bawaan plug_rj45.glb ("cable_lan"): samakan dengan material kabel
            if c.blue > c.red + 0.25 && c.blue > 0.5 && c.alpha > 0.9 {
                mat_comp.0 = cable_mat.clone();
            }
        }
    }
    if let Ok(children) = q_children.get(ent) {
        for &ch in children.iter() {
            tint_rj45_boot_recursive(ch, cable_mat, q_children, q_mats, materials);
        }
    }
}

fn resolve_plug_cable_ends_system(
    cable_mats: Res<CableMaterialMap>,
    materials: Res<Assets<StandardMaterial>>,
    mut q_plugs: Query<(Entity, &mut PlugVisual)>,
    q_children: Query<&Children>,
    q_names: Query<&Name>,
    q_extras: Query<&GltfExtras>,
    mut q_mats: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    for (ent, mut plug) in q_plugs.iter_mut() {
        if plug.cable_end_entity.is_some() {
            continue;
        }
        if let Some(ce_ent) = find_named_descendant(ent, "cable_end", &q_children, &q_names) {
            let spec = connector_registry::lookup_connector(&plug.connector);
            plug.cable_end_entity = Some(ce_ent);
            plug.cable_radius = spec.cable_radius_m;
            if let Ok(extras) = q_extras.get(ce_ent) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&extras.value) {
                    if let Some(r) = val.get("cable_radius_m").and_then(|v| v.as_f64()) {
                        plug.cable_radius = (r as f32).max(spec.cable_radius_m).clamp(0.001, 0.025);
                    }
                }
            }
            if plug.connector == "rj45" {
                if let Some((c_mat, _)) = cable_mats.mats.get(&plug.addr.instance_id) {
                    tint_rj45_boot_recursive(ent, c_mat, &q_children, &mut q_mats, &materials);
                }
            }
        }
    }
}

fn update_plug_positions_system(
    time: Res<Time>,
    drag: Res<DragState>,
    world_res: Res<WorldRes>,
    phys: Res<PhysicsRes>,
    q_sockets: Query<&SocketVisual>,
    mut q_plugs: Query<(Entity, &mut PlugVisual, &mut Transform)>,
    mut socket_map: Local<HashMap<PortAddr, (Vec3, Vec3)>>,
    mut conn_map: Local<HashMap<PortAddr, PortAddr>>,
    mut end_pos_map: Local<HashMap<PortAddr, Vec3>>,
) {
    socket_map.clear();
    for s in q_sockets.iter() {
        socket_map.insert(s.addr.clone(), (s.anchor_pos, s.anchor_normal));
    }
    conn_map.clear();
    for c in &world_res.0.connections {
        conn_map.insert(c.plug.clone(), c.socket.clone());
    }
    end_pos_map.clear();
    for (_, plug, _) in q_plugs.iter() {
        let p = conn_map
            .get(&plug.addr)
            .and_then(|sa| socket_map.get(sa).map(|(pos, _)| *pos))
            .unwrap_or(plug.free_pos);
        end_pos_map.insert(plug.addr.clone(), p);
    }

    let dt = time.delta_secs();
    for (ent, mut plug, mut tr) in q_plugs.iter_mut() {
        let pscale = connector_registry::lookup_connector(&plug.connector).plug_scale;
        let next_scale = Vec3::splat(pscale);
        if let Some(sock_addr) = conn_map.get(&plug.addr) {
            if let Some((pos, norm)) = socket_map.get(sock_addr) {
                if plug.insert_progress < 1.0 {
                    plug.insert_progress = (plug.insert_progress + dt / 0.25).min(1.0);
                }
                let ease = 1.0 - (1.0 - plug.insert_progress).powi(3);
                let offset = 0.030 * (1.0 - ease);
                let next_pos = *pos + *norm * offset;
                let base_rot = if norm.y.abs() > 0.99 {
                    Quat::from_rotation_arc(Vec3::Z, *norm)
                } else {
                    Transform::IDENTITY.looking_to(-*norm, Vec3::Y).rotation
                };
                let next_rot = if plug.connector == "ac_tactical" {
                    let other_port = if plug.addr.port_id == "end_a" { "end_b" } else { "end_a" };
                    let other_pos = end_pos_map
                        .get(&PortAddr::new(&plug.addr.instance_id, other_port))
                        .copied()
                        .unwrap_or(Vec3::ZERO);
                    let world_right = base_rot * Vec3::X;
                    let sign = if (other_pos - *pos).dot(world_right) >= 0.0 {
                        1.0_f32
                    } else {
                        -1.0_f32
                    };
                    base_rot * Quat::from_rotation_z(sign * 1.08)
                } else {
                    base_rot
                };
                if tr.translation.distance_squared(next_pos) > 1e-10 {
                    tr.translation = next_pos;
                }
                if !tr.rotation.abs_diff_eq(next_rot, 1e-5) {
                    tr.rotation = next_rot;
                }
                if tr.scale.distance_squared(next_scale) > 1e-10 {
                    tr.scale = next_scale;
                }
                continue;
            }
        }
        if drag.active_plug == Some(ent) {
            if tr.translation.distance_squared(plug.free_pos) > 1e-10 {
                tr.translation = plug.free_pos;
            }
            if !tr.rotation.abs_diff_eq(Quat::IDENTITY, 1e-5) {
                tr.rotation = Quat::IDENTITY;
            }
            if tr.scale.distance_squared(next_scale) > 1e-10 {
                tr.scale = next_scale;
            }
        } else if let Some(vc) = phys.cables.get(&plug.addr.instance_id) {
            let (end_pt, prev_pt) = if plug.addr.port_id == "end_a" {
                (Vec3::from_array(vc.points[0]), Vec3::from_array(vc.points[2.min(vc.points.len() - 1)]))
            } else {
                let last = vc.points.len() - 1;
                (Vec3::from_array(vc.points[last]), Vec3::from_array(vc.points[last.saturating_sub(2)]))
            };
            let dir_to_cable = (prev_pt - end_pt).normalize_or(Vec3::Z);
            let flat_dir = Vec3::new(dir_to_cable.x, 0.0, dir_to_cable.z).normalize_or(Vec3::Z);
            let boot_offset = match plug.connector.as_str() {
                "ac_tactical" => 0.025,
                "ac_cf" => 0.020,
                "dc_barrel" => 0.039,
                _ => 0.034,
            };
            let mut pos = end_pt - flat_dir * boot_offset;
            let on_any_desk = ((-1.02..=1.02).contains(&pos.x) && (-0.59..=0.65).contains(&pos.z))
                || battery_box::is_on_battery_desk(pos.x, pos.z);
            let desk_min_y = if on_any_desk && pos.y >= -0.05 {
                0.014
            } else if (1.20..=1.80).contains(&pos.x) && (-0.45..=0.40).contains(&pos.z) && pos.y >= -0.71 {
                -0.665 + 0.014
            } else {
                -0.75 + 0.014
            };
            pos.y = pos.y.max(desk_min_y);
            if plug.free_pos.distance_squared(pos) > 1e-10 {
                plug.free_pos = pos;
            }
            if tr.translation.distance_squared(pos) > 1e-10 {
                tr.translation = pos;
            }
            let base_rot = Transform::IDENTITY.looking_to(-flat_dir, Vec3::Y).rotation;
            let next_rot = if plug.connector == "ac_tactical" {
                base_rot * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)
            } else if plug.connector == "ac_cf" {
                base_rot * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
            } else {
                base_rot
            };
            if !tr.rotation.abs_diff_eq(next_rot, 1e-5) {
                tr.rotation = next_rot;
            }
            if tr.scale.distance_squared(next_scale) > 1e-10 {
                tr.scale = next_scale;
            }
        } else {
            if tr.translation.distance_squared(plug.free_pos) > 1e-10 {
                tr.translation = plug.free_pos;
            }
            if !tr.rotation.abs_diff_eq(Quat::IDENTITY, 1e-5) {
                tr.rotation = Quat::IDENTITY;
            }
            if tr.scale.distance_squared(next_scale) > 1e-10 {
                tr.scale = next_scale;
            }
        }
    }
}

fn surface_floor_y(pt: Vec3) -> f32 {
    let on_any_desk = ((-1.02..=1.02).contains(&pt.x) && (-0.59..=0.65).contains(&pt.z))
        || battery_box::is_on_battery_desk(pt.x, pt.z);
    if on_any_desk && pt.y >= -0.04 {
        0.0
    } else if (1.20..=1.80).contains(&pt.x) && (-0.45..=0.40).contains(&pt.z) && pt.y >= -0.71 {
        -0.665
    } else {
        -0.75
    }
}

fn push_spline_point_out_of_obstacles(pt: &mut Vec3, obstacles: &[CableObstacle], pad: f32) {
    for obs in obstacles {
        let min_x = obs.min[0] - pad;
        let max_x = obs.max[0] + pad;
        let min_y = obs.min[1] - pad;
        let max_y = obs.max[1] + pad;
        let min_z = obs.min[2] - pad;
        let max_z = obs.max[2] + pad;
        if pt.x > min_x && pt.x < max_x && pt.y > min_y && pt.y < max_y && pt.z > min_z && pt.z < max_z {
            let d0 = (pt.x - min_x).abs();
            let d1 = (max_x - pt.x).abs();
            let d2 = (pt.z - min_z).abs();
            let d3 = (max_z - pt.z).abs();
            let dy_top = (max_y - pt.y).abs();
            let dy_bot = if obs.min[1] > -0.70 {
                (pt.y - min_y).abs()
            } else {
                f32::MAX
            };
            let is_thin_horiz = (obs.max[1] - obs.min[1]) < 0.14;
            let horiz_min = d0.min(d1).min(d2).min(d3);
            if is_thin_horiz && horiz_min > 0.032 {
                if dy_top <= dy_bot {
                    pt.y = max_y;
                } else {
                    pt.y = min_y;
                }
                continue;
            }
            let m = horiz_min.min(dy_top).min(dy_bot);
            if m == dy_top {
                pt.y = max_y;
            } else if m == dy_bot {
                pt.y = min_y;
            } else if m == d0 {
                pt.x = min_x;
            } else if m == d1 {
                pt.x = max_x;
            } else if m == d2 {
                pt.z = min_z;
            } else {
                pt.z = max_z;
            }
        }
    }
}

fn write_cable_tube_mesh(mesh: &mut Mesh, pts: &[Vec3], radius: f32) {
    const SIDES: usize = 14;
    let n = pts.len();
    if n < 2 {
        return;
    }
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(n * SIDES);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(n * SIDES);
    let mut indices: Vec<u32> = Vec::with_capacity((n - 1) * SIDES * 6);

    let mut tangents: Vec<Vec3> = Vec::with_capacity(n);
    for i in 0..n {
        let t = if i == 0 {
            pts[1] - pts[0]
        } else if i + 1 == n {
            pts[n - 1] - pts[n - 2]
        } else {
            pts[i + 1] - pts[i - 1]
        };
        tangents.push(t.normalize_or(Vec3::Z));
    }

    let mut frame_n = {
        let t0 = tangents[0];
        let up = if t0.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        t0.cross(up).normalize_or(Vec3::X)
    };

    for i in 0..n {
        if i > 0 {
            let rot = Quat::from_rotation_arc(tangents[i - 1], tangents[i]);
            frame_n = (rot * frame_n).normalize_or(frame_n);
        }
        let frame_b = tangents[i].cross(frame_n).normalize_or(Vec3::Y);
        for s in 0..SIDES {
            let ang = (s as f32 / SIDES as f32) * std::f32::consts::TAU;
            let nrm = (frame_n * ang.cos() + frame_b * ang.sin()).normalize_or(Vec3::Y);
            let p = pts[i] + nrm * radius;
            positions.push(p.to_array());
            normals.push(nrm.to_array());
        }
    }

    for i in 0..(n - 1) {
        let row0 = (i * SIDES) as u32;
        let row1 = ((i + 1) * SIDES) as u32;
        for s in 0..SIDES {
            let next_s = (s + 1) % SIDES;
            let a = row0 + s as u32;
            let b = row0 + next_s as u32;
            let c = row1 + next_s as u32;
            let d = row1 + s as u32;
            // Winding CCW outward (+frame_n) agar tidak backface-culled dari atas
            indices.extend_from_slice(&[a, b, d, b, c, d]);
        }
    }

    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_indices(bevy::render::mesh::Indices::U32(indices));
}

fn catmull_rom_point(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

fn update_cable_mesh_system(
    phys: Res<PhysicsRes>,
    version: Res<AppVersionMode>,
    mut meshes: ResMut<Assets<Mesh>>,
    q_cables: Query<&DynamicCable>,
    q_plugs: Query<(&PlugVisual, &GlobalTransform)>,
    q_roots: Query<(&ModuleVisualRoot, &Transform)>,
    q_gts: Query<&GlobalTransform>,
    mut ends_map: Local<HashMap<String, (Option<(Vec3, Vec3, f32)>, Option<(Vec3, Vec3, f32)>)>>,
    mut ctrl_pts: Local<Vec<Vec3>>,
    mut spline_pts: Local<Vec<Vec3>>,
    mut mesh_cache: Local<HashMap<String, (Vec3, Vec3, Vec3, Vec3, f32, bool)>>,
) {
    let mut obstacles_cache: Option<Vec<CableObstacle>> = None;
    ends_map.clear();
    for (plug, p_gt) in q_plugs.iter() {
        let (pos, dir) = if let Some(ce) = plug.cable_end_entity {
            if let Ok(ce_gt) = q_gts.get(ce) {
                let (_, rot, tr) = ce_gt.to_scale_rotation_translation();
                (tr, (rot * Vec3::Z).normalize_or(Vec3::Z))
            } else {
                let (_, rot, tr) = p_gt.to_scale_rotation_translation();
                (tr, (rot * Vec3::Z).normalize_or(Vec3::Z))
            }
        } else {
            let (_, rot, tr) = p_gt.to_scale_rotation_translation();
            (tr, (rot * Vec3::Z).normalize_or(Vec3::Z))
        };
        let entry = ends_map.entry(plug.addr.instance_id.clone()).or_insert((None, None));
        if plug.addr.port_id == "end_a" {
            entry.0 = Some((pos, dir, plug.cable_radius));
        } else {
            entry.1 = Some((pos, dir, plug.cable_radius));
        }
    }

    for cable in q_cables.iter() {
        let Some((Some((p0, dir_a, rad_a)), Some((p1, dir_b, rad_b)))) =
            ends_map.get(&cable.cable_id)
        else {
            continue;
        };
        let radius = rad_a.max(*rad_b).max(cable.radius);
        let is_sleeping = phys
            .cables
            .get(&cable.cable_id)
            .is_some_and(|vc| vc.sleeping);
        if is_sleeping {
            if let Some(&(cp0, cda, cp1, cdb, crad, was_sleeping)) = mesh_cache.get(&cable.cable_id) {
                if was_sleeping
                    && cp0.distance_squared(*p0) < 1e-9
                    && cp1.distance_squared(*p1) < 1e-9
                    && cda.distance_squared(*dir_a) < 1e-7
                    && cdb.distance_squared(*dir_b) < 1e-7
                    && (crad - radius).abs() < 1e-6
                {
                    continue;
                }
            }
        }
        let obstacles = obstacles_cache.get_or_insert_with(|| collect_cable_obstacles(&q_roots));
        mesh_cache.insert(
            cable.cable_id.clone(),
            (*p0, *dir_a, *p1, *dir_b, radius, is_sleeping),
        );
        let dist = p0.distance(*p1);
        let lead = (radius * 2.5).max(0.016).min(dist * 0.25);

        ctrl_pts.clear();
        ctrl_pts.push(*p0);
        let p0_lead = *p0 + *dir_a * lead;
        ctrl_pts.push(Vec3::new(p0_lead.x, p0_lead.y.max(surface_floor_y(p0_lead) + radius), p0_lead.z));

        if let Some(vc) = phys.cables.get(&cable.cable_id) {
            let n = vc.points.len();
            for idx in (2..n.saturating_sub(2)).step_by(2) {
                let mut wp = Vec3::from_array(vc.points[idx]);
                let floor_y = surface_floor_y(wp) + radius;
                if wp.y < floor_y {
                    wp.y = floor_y;
                }
                if ctrl_pts.last().is_none_or(|prev| prev.distance_squared(wp) > 0.0002) {
                    ctrl_pts.push(wp);
                }
            }
        }

        let p1_lead = *p1 + *dir_b * lead;
        ctrl_pts.push(Vec3::new(p1_lead.x, p1_lead.y.max(surface_floor_y(p1_lead) + radius), p1_lead.z));
        ctrl_pts.push(*p1);

        spline_pts.clear();
        let segs = ctrl_pts.len() - 1;
        let sub_per_seg = if version.is_lite { 3usize } else { 6usize };
        for i in 0..segs {
            let a = if i == 0 {
                ctrl_pts[0] * 2.0 - ctrl_pts[1]
            } else {
                ctrl_pts[i - 1]
            };
            let b = ctrl_pts[i];
            let c = ctrl_pts[i + 1];
            let d = if i + 2 < ctrl_pts.len() {
                ctrl_pts[i + 2]
            } else {
                ctrl_pts[segs] * 2.0 - ctrl_pts[segs - 1]
            };
            for s in 0..sub_per_seg {
                let t = s as f32 / sub_per_seg as f32;
                let mut pt = catmull_rom_point(a, b, c, d, t);
                if !(i == 0 && s == 0) {
                    let floor_y = surface_floor_y(pt) + radius;
                    if pt.y < floor_y {
                        pt.y = floor_y;
                    }
                    // Pastikan kurva halus tidak menyentuh atau menembus mesh objek (AABB 3D penuh)
                    let pad = radius + 0.008;
                    if !(i == 0 && s < 2) && !(i + 1 == segs && s > sub_per_seg - 2) {
                        push_spline_point_out_of_obstacles(&mut pt, &obstacles, pad);
                    }
                }
                spline_pts.push(pt);
            }
        }
        spline_pts.push(*p1);

        if let Some(mesh) = meshes.get_mut(&cable.mesh_handle) {
            write_cable_tube_mesh(mesh, &spline_pts, radius);
        }
    }
}

fn update_cable_selection_color_system(
    drag: Res<DragState>,
    q_plugs: Query<&PlugVisual>,
    cable_mats: Res<CableMaterialMap>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut last_selected: Local<Option<String>>,
) {
    let selected_cable = drag
        .active_plug
        .and_then(|e| q_plugs.get(e).ok())
        .map(|p| p.addr.instance_id.clone());
    if *last_selected == selected_cable {
        return;
    }
    *last_selected = selected_cable.clone();
    for (cid, (mat_handle, base_col)) in &cable_mats.mats {
        if let Some(mat) = materials.get_mut(mat_handle) {
            if selected_cable.as_deref() == Some(cid.as_str()) {
                mat.base_color = Color::srgb(0.14, 0.65, 0.96);
                mat.emissive = LinearRgba::rgb(0.05, 0.25, 0.45);
            } else {
                mat.base_color = *base_col;
                mat.emissive = LinearRgba::BLACK;
            }
        }
    }
}

fn update_phonebank_visuals_system(
    time: Res<Time>,
    world_res: Res<WorldRes>,
    console_states: Res<ConsoleStates>,
    screen_ui: Res<ScreenUiRes>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut q_screen: Query<&mut PhonebankScreenMat>,
    q_led: Query<&PhonebankLedMat>,
    mut last_leds: Local<HashMap<String, u8>>,
) {
    let dt = time.delta_secs();
    for mut scr in q_screen.iter_mut() {
        let Some(pb) = world_res.0.instances.get(&scr.instance_id) else {
            continue;
        };
        let ac_up = world_res.0.port_state(&scr.instance_id, "ac_in") == Some(PortState::LinkUp);
        let st = console_states
            .units
            .get(&scr.instance_id)
            .cloned()
            .unwrap_or_default();
        let screen_lit = ac_up && st.console_on && !st.display_off;

        if let Some((_, ref mut ttl)) = scr.active_button {
            *ttl -= dt;
            if *ttl <= 0.0 {
                scr.active_button = None;
            }
        }

        let shown_count = st.connected;
        let temp_l = pb.vars.get("temp_l").and_then(|v| v.as_f64()).unwrap_or(28.4);
        let temp_r = pb.vars.get("temp_r").and_then(|v| v.as_f64()).unwrap_or(24.0);
        let active_btn_name = scr.active_button.as_ref().map(|(s, _)| s.clone());

        let new_key = (
            shown_count,
            (temp_l * 10.0).round() as i64,
            temp_r.round() as i64,
            screen_lit,
            ac_up,
            active_btn_name.clone(),
        );

        if new_key != scr.last_key {
            scr.last_key = new_key;
            let rgba = screen_ui.renderer.render_rgba(
                shown_count,
                temp_l,
                temp_r,
                screen_lit,
                ac_up,
                active_btn_name.as_deref(),
            );
            if let Some(img) = images.get_mut(&scr.image_handle) {
                img.data = rgba;
            }
            if let Some(mat) = materials.get_mut(&scr.mat) {
                if screen_lit {
                    mat.base_color = Color::WHITE;
                    mat.emissive = LinearRgba::rgb(0.9, 0.95, 1.0);
                } else {
                    mat.base_color = Color::srgb(0.03, 0.03, 0.04);
                    mat.emissive = LinearRgba::BLACK;
                }
            }
        }
    }

    let wake_blink = (time.elapsed_secs() * 6.0).sin() > 0.0;
    for led in q_led.iter() {
        let ac_up = world_res.0.port_state(&led.instance_id, "ac_in") == Some(PortState::LinkUp);
        let st = console_states
            .units
            .get(&led.instance_id)
            .cloned()
            .unwrap_or_default();
        let led_state: u8 = if !ac_up || !st.console_on {
            0
        } else if st.woken {
            1
        } else if st.wake_timer.is_some() {
            if wake_blink { 2 } else { 3 }
        } else {
            4
        };
        if last_leds.get(&led.instance_id).copied() == Some(led_state) {
            continue;
        }
        last_leds.insert(led.instance_id.clone(), led_state);
        if let Some(mat) = materials.get_mut(&led.mat) {
            match led_state {
                0 => {
                    mat.base_color = Color::srgb(0.33, 0.33, 0.33);
                    mat.emissive = LinearRgba::BLACK;
                }
                1 => {
                    mat.base_color = Color::srgb(0.15, 0.55, 1.0);
                    mat.emissive = LinearRgba::rgb(0.12, 0.50, 1.0) * 5.0;
                }
                2 => {
                    mat.base_color = Color::srgb(0.2, 0.85, 1.0);
                    mat.emissive = LinearRgba::rgb(0.2, 0.85, 1.0) * 4.0;
                }
                3 => {
                    mat.base_color = Color::srgb(0.08, 0.25, 0.35);
                    mat.emissive = LinearRgba::BLACK;
                }
                _ => {
                    mat.base_color = Color::srgb(0.1, 1.0, 0.25);
                    mat.emissive = LinearRgba::rgb(0.1, 1.0, 0.25) * 4.0;
                }
            }
        }
    }
}

fn draw_socket_highlights_system(
    drag: Res<DragState>,
    world_res: Res<WorldRes>,
    q_sockets: Query<(Entity, &SocketVisual)>,
    mut gizmos: Gizmos,
) {
    for (ent, sock) in q_sockets.iter() {
        let is_hovered = drag.hovered_socket.as_ref().is_some_and(|(e, _, _)| *e == ent);
        let state = world_res
            .0
            .port_state(&sock.addr.instance_id, &sock.addr.port_id)
            .unwrap_or(PortState::Disconnected);

        let color = if is_hovered {
            let ok = drag.hovered_socket.as_ref().is_some_and(|(_, _, ok)| *ok);
            if ok {
                Color::srgb(0.1, 1.0, 0.25)
            } else {
                Color::srgb(1.0, 0.15, 0.15)
            }
        } else if state == PortState::LinkUp {
            Color::srgb(0.2, 0.9, 0.4)
        } else {
            continue;
        };

        let rot = Quat::from_rotation_arc(Vec3::Z, sock.anchor_normal);
        gizmos.circle(
            Isometry3d::new(sock.anchor_pos + sock.anchor_normal * 0.008, rot),
            0.020,
            color,
        );
    }
}

fn update_wall_port_indicators_system(
    world_res: Res<WorldRes>,
    drag: Res<DragState>,
    ui_vis: Res<UiVisibilityState>,
    q_cam: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    q_sockets: Query<&SocketVisual>,
    q_plugs: Query<&PlugVisual>,
    mut q_labels: Query<(
        &WallPortIndicator,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
        &Children,
    )>,
    mut q_texts: Query<&mut Text>,
    mut pos_map: Local<HashMap<PortAddr, Vec3>>,
) {
    if !ui_vis.labels_visible() {
        for (_, mut node, _, _, _) in q_labels.iter_mut() {
            if node.display != Display::None {
                node.display = Display::None;
            }
        }
        return;
    }
    let Ok((cam, cam_gt)) = q_cam.get_single() else {
        return;
    };
    let active_conn: Option<String> = drag.active_plug.and_then(|pe| {
        let pv = q_plugs.get(pe).ok()?;
        let inst = world_res.0.instances.get(&pv.addr.instance_id)?;
        inst.ports.get(&pv.addr.port_id).map(|p| p.connector.clone())
    });

    pos_map.clear();
    for s in q_sockets.iter() {
        if s.addr.instance_id == "wall" {
            pos_map.insert(s.addr.clone(), s.anchor_pos);
        }
    }

    for (ind, mut node, mut bg, mut border, children) in q_labels.iter_mut() {
        let Some(&wpos) = pos_map.get(&ind.addr) else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        };
        let label_world = if ind.row_below {
            wpos + Vec3::new(0.0, -0.018, 0.01)
        } else {
            wpos + Vec3::new(0.0, 0.024, 0.01)
        };
        let Ok(vp) = cam.world_to_viewport(cam_gt, label_world) else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        };
        if node.display != Display::Flex {
            node.display = Display::Flex;
        }
        let next_left = vp.x - 24.0;
        let next_top = if ind.row_below { vp.y + 2.0 } else { vp.y - 16.0 };
        let moved = match (node.left, node.top) {
            (Val::Px(lx), Val::Px(ty)) => (lx - next_left).abs() > 0.35 || (ty - next_top).abs() > 0.35,
            _ => true,
        };
        if moved {
            node.left = Val::Px(next_left);
            node.top = Val::Px(next_top);
        }

        let live_connector = world_res
            .0
            .instances
            .get(&ind.addr.instance_id)
            .and_then(|inst| inst.ports.get(&ind.addr.port_id))
            .map(|p| p.connector.as_str())
            .unwrap_or(ind.connector.as_str());
        let live_spec = connector_registry::lookup_connector(live_connector);
        let live_label = if ind.addr.port_id.ends_with('2') {
            format!("{} #2", live_spec.short_label)
        } else if ind.addr.port_id == "ac_out" || ind.addr.port_id.ends_with('1') {
            format!("{} #1", live_spec.short_label)
        } else {
            ind.label.clone()
        };

        let is_connected = world_res
            .0
            .connections
            .iter()
            .any(|c| c.socket == ind.addr);
        let is_match = active_conn.as_deref() == Some(live_connector);

        let display_txt = if is_match {
            format!("> {}", live_label)
        } else if is_connected {
            format!("* {}", live_label)
        } else {
            live_label
        };
        for &child in children {
            if let Ok(mut t) = q_texts.get_mut(child) {
                if t.0 != display_txt {
                    t.0 = display_txt.clone();
                }
            }
        }

        let border_col = live_spec.indicator_bevy_color();
        let (next_bg, next_border) = if is_match {
            (
                BackgroundColor(Color::srgba(0.10, 0.45, 0.20, 0.95)),
                BorderColor(Color::srgb(0.35, 1.0, 0.45)),
            )
        } else if is_connected {
            (
                BackgroundColor(Color::srgba(0.10, 0.22, 0.32, 0.88)),
                BorderColor(border_col),
            )
        } else if active_conn.is_some() {
            (
                BackgroundColor(Color::srgba(0.04, 0.06, 0.09, 0.45)),
                BorderColor(Color::srgba(0.4, 0.4, 0.45, 0.4)),
            )
        } else {
            (
                BackgroundColor(Color::srgba(0.06, 0.09, 0.14, 0.84)),
                BorderColor(border_col),
            )
        };
        if *bg != next_bg {
            *bg = next_bg;
        }
        if *border != next_border {
            *border = next_border;
        }
    }
}
