use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::primitives::Aabb;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sc_core::{CoreWorld, PortAddr, PortState};
use sc_schema::manifest::{
    CableEndDef, GotoAction, IncAction, RandomWalkAction, SetAction, TimerAction,
};
use sc_schema::{
    ActionDef, BehaviorDef, ModuleKind, ModuleManifest, PortDef, PortGender, PortRole, RouteDef,
    StateDef, TransitionDef, SCHEMA_MODULE_V1,
};
use std::collections::BTreeMap;

pub const RACK_DEFAULT_POS: Vec3 = Vec3::new(1.50, -0.75, -0.05);
pub const RACK_WALL_BOX_POS: Vec3 = Vec3::new(1.90, -0.75, -0.74);
pub const RACK_TRAY_PULL_M: f32 = 0.34;
pub const RACK_DEVICE_IDS: [&str; 5] = ["rack_d1", "rack_d2", "rack_d3", "rack_d4", "rack_d5"];
/// Ketinggian lokal masing-masing unit D1..D5 di dalam rack_server_single.glb (dalam meter, Y-up).
pub const RACK_DEVICE_Y: [f32; 5] = [0.090, 0.31225, 0.5345, 0.75675, 0.9790];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RackDragKind {
    FrontDoor,
    RearDoor,
    Tray(usize),
}

#[derive(Debug, Clone)]
pub struct RackDragState {
    pub kind: RackDragKind,
    pub start_cursor: Vec2,
    pub start_t: f32,
    pub moved_px: f32,
}

#[derive(Resource, Debug, Clone)]
pub struct RackServerState {
    pub front_door_t: f32,
    pub front_door_target: f32,
    pub rear_door_t: f32,
    pub rear_door_target: f32,
    pub tray_t: [f32; 5],
    pub tray_target: [f32; 5],
    pub hint_banner: Option<(String, f32)>,
    pub active_drag: Option<RackDragState>,
}

impl Default for RackServerState {
    fn default() -> Self {
        Self {
            front_door_t: 0.0,
            front_door_target: 0.0,
            rear_door_t: 1.0,
            rear_door_target: 1.0,
            tray_t: [0.0; 5],
            tray_target: [0.0; 5],
            hint_banner: None,
            active_drag: None,
        }
    }
}

impl RackServerState {
    pub fn front_door_open(&self) -> bool {
        self.front_door_t >= 0.35
    }

    pub fn rear_door_open(&self) -> bool {
        self.rear_door_t >= 0.35
    }

    /// Tarik/dorong tray ke target `t` (diblokir jika pintu kaca depan belum terbuka).
    pub fn try_set_tray_target(&mut self, idx: usize, target: f32) -> bool {
        if idx >= 5 {
            return false;
        }
        if !self.front_door_open() && target > 0.05 {
            self.hint_banner = Some((
                "Buka pintu kaca depan Rack Server dahulu sebelum menarik unit keluar!".into(),
                2.8,
            ));
            return false;
        }
        self.tray_target[idx] = target.clamp(0.0, 1.0);
        true
    }

    pub fn step(&mut self, dt: f32) {
        let alpha = 1.0 - (-8.0 * dt.max(0.0)).exp();
        self.front_door_t += (self.front_door_target - self.front_door_t) * alpha;
        self.rear_door_t += (self.rear_door_target - self.rear_door_t) * alpha;
        for i in 0..5 {
            if !self.front_door_open() && self.tray_target[i] > 0.0 && self.active_drag.is_none() {
                // Jangan menutup paksa saat masih tertahan; biarkan user dorong atau tetap aman
            }
            self.tray_t[i] += (self.tray_target[i] - self.tray_t[i]) * alpha;
        }
        if let Some((_, ref mut ttl)) = self.hint_banner {
            *ttl -= dt;
            if *ttl <= 0.0 {
                self.hint_banner = None;
            }
        }
    }
}

#[derive(Component)]
pub struct RackCabinetRoot;

#[derive(Component)]
pub struct RackFrontDoorPivot {
    pub rest_rot: Quat,
}

#[derive(Component)]
pub struct RackRearDoorPivot {
    pub rest_rot: Quat,
}

#[derive(Component)]
pub struct RackDeviceTray {
    pub index: usize,
    pub rest_pos: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RackMeshRole {
    FrontDoor,
    RearDoor,
    TrayBody(usize),
    LcdScreen(usize),
    PowerBtn(usize),
}

#[derive(Component, Debug, Clone, Copy)]
pub struct RackMeshTag {
    pub role: RackMeshRole,
}

#[derive(Component)]
pub struct RackScreenPanel {
    pub index: usize,
    pub instance_id: String,
    pub mat: Handle<StandardMaterial>,
    pub image_handle: Handle<Image>,
    pub active_button: Option<(String, f32)>,
    pub last_key: (i64, i64, i64, bool, bool, Option<String>),
}

#[derive(Component)]
pub struct RackPowerLedMat {
    pub instance_id: String,
    pub mat: Handle<StandardMaterial>,
    pub is_red_rocker: bool,
}

#[derive(Component)]
pub struct RackFrontPowerBtn {
    pub index: usize,
}

#[derive(Component)]
pub struct RackAttachedSocket {
    pub tray_index: Option<usize>,
    pub local_pos: Vec3,
    pub local_normal: Vec3,
}

#[derive(Resource)]
pub struct RackScreenRendererRes {
    pub renderer: crate::screen_ui::ScreenSurfaceRenderer,
}

#[derive(Component)]
pub struct RackBoundMarker;

pub fn build_rack_device_manifest() -> ModuleManifest {
    let rear_port = |id: &str, pos: [f32; 3], conn: &str, role: PortRole, depth: f32| PortDef {
        id: id.into(),
        node: None,
        position: Some(pos),
        normal: Some([0.0, 0.0, -1.0]),
        connector: conn.into(),
        gender: PortGender::Socket,
        role,
        insert_depth: Some(depth),
        snap_radius: Some(0.065),
        requires_state: None,
    };

    let mut vars = BTreeMap::new();
    vars.insert("connected".into(), serde_json::json!(20));
    vars.insert("temp_l".into(), serde_json::json!(28.4));
    vars.insert("temp_r".into(), serde_json::json!(24));

    let mut states = BTreeMap::new();
    states.insert(
        "off".into(),
        StateDef {
            on_enter: vec![],
            on: vec![TransitionDef {
                event: "ui.click:power_btn".into(),
                when: Some("port.ac_in.link_up".into()),
                actions: vec![ActionDef::Goto(GotoAction { goto: "on".into() })],
            }],
        },
    );
    states.insert(
        "on".into(),
        StateDef {
            on_enter: vec![ActionDef::Timer(TimerAction {
                timer: "temp".into(),
                every: 1.5,
            })],
            on: vec![
                TransitionDef {
                    event: "ui.click:connect".into(),
                    when: Some("port.lan.link_up && port.usb3.link_up".into()),
                    actions: vec![ActionDef::Inc(IncAction {
                        inc: "connected".into(),
                        by: None,
                        max: Some(99.0),
                    })],
                },
                TransitionDef {
                    event: "ui.click:disconnect".into(),
                    when: None,
                    actions: vec![ActionDef::Set(SetAction {
                        set: "connected".into(),
                        to: serde_json::json!(0),
                    })],
                },
                TransitionDef {
                    event: "ui.click:power_on".into(),
                    when: None,
                    actions: vec![ActionDef::Goto(GotoAction { goto: "on".into() })],
                },
                TransitionDef {
                    event: "ui.click:power_off".into(),
                    when: None,
                    actions: vec![ActionDef::Goto(GotoAction { goto: "off".into() })],
                },
                TransitionDef {
                    event: "ui.click:power_btn".into(),
                    when: None,
                    actions: vec![ActionDef::Goto(GotoAction { goto: "off".into() })],
                },
                TransitionDef {
                    event: "signal.lost:ac_in".into(),
                    when: None,
                    actions: vec![ActionDef::Goto(GotoAction { goto: "off".into() })],
                },
                TransitionDef {
                    event: "timer:temp".into(),
                    when: None,
                    actions: vec![
                        ActionDef::RandomWalk(RandomWalkAction {
                            random_walk: "temp_l".into(),
                            step: 0.4,
                            min: 26.0,
                            max: 31.0,
                        }),
                        ActionDef::RandomWalk(RandomWalkAction {
                            random_walk: "temp_r".into(),
                            step: 1.0,
                            min: 22.0,
                            max: 27.0,
                        }),
                    ],
                },
            ],
        },
    );

    ModuleManifest {
        schema: SCHEMA_MODULE_V1.into(),
        catalog: "2026.11".into(),
        id: "rack_phonebank_unit".into(),
        name: "Rack COMMANDR Unit".into(),
        version: "1.0.0".into(),
        kind: ModuleKind::Module,
        model: None,
        unit: Some("m".into()),
        up: Some("Y".into()),
        scale: Some(1.0),
        offset: Some([0.0, 0.0, 0.0]),
        // 7 port hasil identifikasi sisi belakang setiap unit D1..D5 (lokal terhadap R1_Device_i)
        ports: vec![
            rear_port("ac_in", [-0.145, 0.060, -0.410], "ac_iec", PortRole::Sink, 0.015),
            rear_port("usb3", [-0.065, 0.0625, -0.410], "usb_a", PortRole::Device, 0.015),
            rear_port("hdmi1", [0.000, 0.0625, -0.410], "hdmi", PortRole::Peer, 0.015),
            rear_port("hdmi2", [0.075, 0.0625, -0.410], "hdmi", PortRole::Peer, 0.015),
            rear_port("usbc", [-0.050, 0.0255, -0.410], "usb_c", PortRole::Device, 0.015),
            rear_port("usb_a2", [0.010, 0.0255, -0.410], "usb_a", PortRole::Peer, 0.015),
            rear_port("lan", [0.075, 0.0255, -0.410], "rj45", PortRole::Peer, 0.015),
        ],
        routes: vec![],
        ends: vec![],
        length: None,
        radius: None,
        surfaces: vec![],
        buttons: vec![],
        parts: vec![],
        behavior: Some(BehaviorDef {
            vars,
            initial: "off".into(),
            states,
        }),
        inspect: None,
    }
}

pub fn build_rack_wall_box_manifest() -> ModuleManifest {
    ModuleManifest {
        schema: SCHEMA_MODULE_V1.into(),
        catalog: "2026.11".into(),
        id: "rack_wall_box".into(),
        name: "Wall AC 16A Power Source (Rack)".into(),
        version: "1.0.0".into(),
        kind: ModuleKind::Utility,
        model: None,
        unit: Some("m".into()),
        up: Some("Y".into()),
        scale: Some(1.0),
        offset: Some(RACK_WALL_BOX_POS.to_array()),
        ports: vec![PortDef {
            id: "ac_out".into(),
            node: None,
            position: Some([-0.072, 0.29, 0.0]),
            normal: Some([-0.92, 0.0, 0.39]),
            connector: "ac_cee".into(),
            gender: PortGender::Socket,
            role: PortRole::Source,
            insert_depth: Some(0.02),
            snap_radius: Some(0.10),
            requires_state: None,
        }],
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

pub fn spawn_rack_wall_box_visual(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    pos: Vec3,
    scale: f32,
) {
    let body_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.84, 0.87, 0.91),
        perceptual_roughness: 0.42,
        metallic: 0.22,
        ..default()
    });
    let conduit_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.36, 0.42),
        perceptual_roughness: 0.50,
        metallic: 0.60,
        ..default()
    });
    let led_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.15, 0.95, 0.35),
        emissive: LinearRgba::rgb(0.15, 0.95, 0.35) * 3.5,
        ..default()
    });
    let yellow_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.78, 0.12),
        perceptual_roughness: 0.35,
        metallic: 0.15,
        ..default()
    });

    commands
        .spawn((
            Transform::from_translation(pos).with_scale(Vec3::splat(scale)),
            Visibility::Inherited,
            crate::ModuleVisualRoot {
                instance_id: "rack_wall_box".into(),
                manifest_id: "rack_wall_box".into(),
            },
            crate::SceneFocusTarget {
                center: pos + Vec3::new(0.0, 0.24, 0.0) * scale,
                radius: 0.28 * scale,
            },
        ))
        .with_children(|p| {
            // Pedestal distribusi listrik lantai/dinding di samping-belakang rack
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.14, 0.44, 0.14))),
                MeshMaterial3d(body_mat),
                Transform::from_xyz(0.0, 0.22, 0.0),
            ));
            // Strip penanda kuning panel industrial AC 16A
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.144, 0.035, 0.144))),
                MeshMaterial3d(yellow_mat),
                Transform::from_xyz(0.0, 0.39, 0.0),
            ));
            // Indikator LED aktif 230V AC menyala terang
            p.spawn((
                Mesh3d(meshes.add(Sphere::new(0.008))),
                MeshMaterial3d(led_mat),
                Transform::from_xyz(-0.072, 0.39, 0.025),
            ));
            // Pipa konduit feeder dari dinding belakang menuju pedestal
            p.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.018, 2.08))),
                MeshMaterial3d(conduit_mat),
                Transform::from_xyz(0.0, 0.04, -1.04)
                    .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            ));
        });
}

pub fn build_rack_pdu_manifest() -> ModuleManifest {
    let mut ports = vec![PortDef {
        id: "ac_in".into(),
        node: None,
        position: Some([0.195, 0.26, -0.370]),
        normal: Some([0.42, 0.0, -0.91]),
        connector: "ac_cee".into(),
        gender: PortGender::Socket,
        role: PortRole::Sink,
        insert_depth: Some(0.02),
        snap_radius: Some(0.08),
        requires_state: None,
    }];
    let mut routes = Vec::new();
    for (idx, y) in RACK_DEVICE_Y.iter().enumerate() {
        let out_id = format!("out{}", idx + 1);
        ports.push(PortDef {
            id: out_id.clone(),
            node: None,
            position: Some([0.190, y + 0.060, -0.320]),
            normal: Some([-0.85, 0.0, 0.53]),
            connector: "ac_iec".into(),
            gender: PortGender::Socket,
            role: PortRole::Peer,
            insert_depth: Some(0.015),
            snap_radius: Some(0.065),
            requires_state: None,
        });
        routes.push(RouteDef {
            from: "ac_in".into(),
            to: out_id,
        });
    }
    ModuleManifest {
        schema: SCHEMA_MODULE_V1.into(),
        catalog: "2026.11".into(),
        id: "rack_pdu".into(),
        name: "Rack AC PDU (5x IEC C14)".into(),
        version: "1.0.0".into(),
        kind: ModuleKind::Utility,
        model: None,
        unit: Some("m".into()),
        up: Some("Y".into()),
        scale: Some(1.0),
        offset: Some([0.0, 0.0, 0.0]),
        ports,
        routes,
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

pub fn build_rack_switch_manifest() -> ModuleManifest {
    let mut ports = vec![PortDef {
        id: "uplink".into(),
        node: None,
        position: Some([-0.188, 0.24, -0.370]),
        normal: Some([0.0, 0.0, -1.0]),
        connector: "rj45".into(),
        gender: PortGender::Socket,
        role: PortRole::Peer,
        insert_depth: Some(0.015),
        snap_radius: Some(0.08),
        requires_state: None,
    }];
    for (idx, y) in RACK_DEVICE_Y.iter().enumerate() {
        ports.push(PortDef {
            id: format!("lan{}", idx + 1),
            node: None,
            position: Some([-0.188, y + 0.025, -0.320]),
            normal: Some([0.85, 0.0, 0.53]),
            connector: "rj45".into(),
            gender: PortGender::Socket,
            role: PortRole::Peer,
            insert_depth: Some(0.015),
            snap_radius: Some(0.065),
            requires_state: None,
        });
        ports.push(PortDef {
            id: format!("usb{}", idx + 1),
            node: None,
            position: Some([-0.188, y + 0.062, -0.320]),
            normal: Some([0.85, 0.0, 0.53]),
            connector: "usb_a".into(),
            gender: PortGender::Socket,
            role: PortRole::Host,
            insert_depth: Some(0.015),
            snap_radius: Some(0.065),
            requires_state: None,
        });
    }
    ModuleManifest {
        schema: SCHEMA_MODULE_V1.into(),
        catalog: "2026.11".into(),
        id: "rack_switch".into(),
        name: "Rack LAN & USB Hub".into(),
        version: "1.0.0".into(),
        kind: ModuleKind::Utility,
        model: None,
        unit: Some("m".into()),
        up: Some("Y".into()),
        scale: Some(1.0),
        offset: Some([0.0, 0.0, 0.0]),
        ports,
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

pub struct RackCableSpec {
    pub id: String,
    pub connector: String,
    pub length: f32,
    pub end_b_plugged: bool,
    pub init_a: Vec3,
    pub free_b: Vec3,
    pub waypoints: Vec<Vec3>,
}

/// Daftarkan modul & kabel rack ke `CoreWorld` serta kembalikan spesifikasi spawn visual kabelnya.
pub fn init_rack_world_and_cables(
    core: &mut CoreWorld,
    rack_pos: Vec3,
    rack_scale: f32,
    wall_pos: Vec3,
    wall_scale: f32,
    dev_manifest: &ModuleManifest,
    pdu_manifest: &ModuleManifest,
    sw_manifest: &ModuleManifest,
) -> Vec<RackCableSpec> {
    let wbox_m = build_rack_wall_box_manifest();
    core.register_manifest(wbox_m);
    core.register_manifest(dev_manifest.clone());
    core.register_manifest(pdu_manifest.clone());
    core.register_manifest(sw_manifest.clone());

    let mut add_cable_manifest = |id: &str, name: &str, connector: &str| {
        if core.catalog.find_connector(connector).is_none() {
            return;
        }
        let m = ModuleManifest {
            schema: SCHEMA_MODULE_V1.into(),
            catalog: "2026.11".into(),
            id: id.into(),
            name: name.into(),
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
                    connector: connector.into(),
                    gender: PortGender::Plug,
                    plug_model: None,
                    insert_depth: None,
                },
                CableEndDef {
                    id: Some("end_b".into()),
                    connector: connector.into(),
                    gender: PortGender::Plug,
                    plug_model: None,
                    insert_depth: None,
                },
            ],
            length: Some(1.0),
            radius: Some(0.004),
            surfaces: vec![],
            buttons: vec![],
            parts: vec![],
            behavior: None,
            inspect: None,
        };
        core.register_manifest(m);
    };
    add_cable_manifest("cable_cee", "CEE 16A AC Trunk", "ac_cee");
    add_cable_manifest("cable_iec", "IEC C13 Power Cable", "ac_iec");
    add_cable_manifest("cable_usba", "USB 3.0 Type-A Cable", "usb_a");

    core.spawn("rack_wall_box", "rack_wall_box").unwrap();
    core.spawn("rack_pdu", "rack_pdu").unwrap();
    core.spawn("rack_switch", "rack_switch").unwrap();
    for id in RACK_DEVICE_IDS {
        core.spawn(id, "rack_phonebank_unit").unwrap();
    }

    let mut specs = Vec::new();

    // 1. Kabel Power AC CEE 16A dari Box Sumber Listrik Dinding (terlihat jelas di belakang-kanan) -> masuk lewat pintu belakang Rack -> PDU
    let wbox_ac = RACK_WALL_BOX_POS + Vec3::new(-0.072, 0.29, 0.0);
    let pdu_in_pos = rack_pos + Vec3::new(0.195, 0.26, -0.370) * rack_scale;
    core.spawn("c_rack_mains", "cable_cee").unwrap();
    let _ = core.connect(PortAddr::new("c_rack_mains", "end_a"), PortAddr::new("rack_wall_box", "ac_out"));
    let _ = core.connect(PortAddr::new("c_rack_mains", "end_b"), PortAddr::new("rack_pdu", "ac_in"));
    specs.push(RackCableSpec {
        id: "c_rack_mains".into(),
        connector: "ac_cee".into(),
        length: 0.56,
        end_b_plugged: true,
        init_a: wbox_ac,
        free_b: pdu_in_pos,
        waypoints: vec![
            wbox_ac,
            Vec3::new(1.74, -0.52, -0.72),
            Vec3::new(1.66, -0.51, -0.58),
            pdu_in_pos,
        ],
    });

    // Kabel Uplink LAN keluar dari port belakang Hub Meja (`lan_rack`) -> menyusuri lantai di belakang meja -> masuk lewat pintu belakang Rack bagian bawah
    let wall_lan_rear = wall_pos + Vec3::new(0.105, 0.008, -0.026) * wall_scale;
    let sw_up_pos = rack_pos + Vec3::new(-0.188, 0.24, -0.370) * rack_scale;
    core.spawn("c_rack_uplink", "cable_rj45").unwrap();
    let _ = core.connect(PortAddr::new("c_rack_uplink", "end_a"), PortAddr::new("wall", "lan_rack"));
    let _ = core.connect(PortAddr::new("c_rack_uplink", "end_b"), PortAddr::new("rack_switch", "uplink"));
    specs.push(RackCableSpec {
        id: "c_rack_uplink".into(),
        connector: "rj45".into(),
        length: 2.02,
        end_b_plugged: true,
        init_a: wall_lan_rear,
        free_b: sw_up_pos,
        waypoints: vec![
            wall_lan_rear,
            Vec3::new(0.105, 0.04, -0.66),
            Vec3::new(0.55, -0.72, -0.70),
            Vec3::new(1.12, -0.72, -0.68),
            Vec3::new(1.312, -0.68, -0.58),
            sw_up_pos,
        ],
    });

    // 2. Kabel internal tiap unit D1..D5 (IEC C13 Power + RJ45 LAN + USB-A) dari PDU & Switch internal.
    // D5 (unit teratas setinggi meja) langsung terpasang & ON; kabel melengkung rapi di ruang tengah belakang agar tidak menembus bodi/rak.
    for (idx, (dev_id, &y)) in RACK_DEVICE_IDS.iter().zip(RACK_DEVICE_Y.iter()).enumerate() {
        let plug_b = idx == 4;
        let ac_cid = format!("c_rack_ac{}", idx + 1);
        let pdu_out = format!("out{}", idx + 1);
        let pdu_p = rack_pos + Vec3::new(0.190, y + 0.060, -0.320) * rack_scale;
        let dev_ac_p = rack_pos + Vec3::new(-0.145, y + 0.060, -0.040) * rack_scale;
        let ac_mid = rack_pos + Vec3::new(0.03, y + 0.055, -0.22) * rack_scale;
        let ac_free = rack_pos + Vec3::new(0.11, y + 0.020, -0.26) * rack_scale;
        core.spawn(&ac_cid, "cable_iec").unwrap();
        let _ = core.connect(PortAddr::new(&ac_cid, "end_a"), PortAddr::new("rack_pdu", &pdu_out));
        if plug_b {
            let _ = core.connect(PortAddr::new(&ac_cid, "end_b"), PortAddr::new(*dev_id, "ac_in"));
        }
        specs.push(RackCableSpec {
            id: ac_cid,
            connector: "ac_iec".into(),
            length: if plug_b { 0.42 } else if idx == 0 { 0.15 } else { 0.19 },
            end_b_plugged: plug_b,
            init_a: pdu_p,
            free_b: if plug_b { dev_ac_p } else { ac_free },
            waypoints: if plug_b {
                vec![pdu_p, ac_mid, dev_ac_p]
            } else {
                vec![pdu_p, ac_free]
            },
        });

        let lan_cid = format!("c_rack_lan{}", idx + 1);
        let sw_lan = format!("lan{}", idx + 1);
        let sw_p = rack_pos + Vec3::new(-0.188, y + 0.025, -0.320) * rack_scale;
        let dev_lan_p = rack_pos + Vec3::new(0.075, y + 0.0255, -0.040) * rack_scale;
        let lan_mid = rack_pos + Vec3::new(-0.04, y + 0.020, -0.21) * rack_scale;
        let lan_free = rack_pos + Vec3::new(-0.11, y - 0.005, -0.25) * rack_scale;
        core.spawn(&lan_cid, "cable_rj45").unwrap();
        let _ = core.connect(PortAddr::new(&lan_cid, "end_a"), PortAddr::new("rack_switch", &sw_lan));
        if plug_b {
            let _ = core.connect(PortAddr::new(&lan_cid, "end_b"), PortAddr::new(*dev_id, "lan"));
        }
        specs.push(RackCableSpec {
            id: lan_cid,
            connector: "rj45".into(),
            length: if plug_b { 0.36 } else if idx == 0 { 0.15 } else { 0.19 },
            end_b_plugged: plug_b,
            init_a: sw_p,
            free_b: if plug_b { dev_lan_p } else { lan_free },
            waypoints: if plug_b {
                vec![sw_p, lan_mid, dev_lan_p]
            } else {
                vec![sw_p, lan_free]
            },
        });

        let usb_cid = format!("c_rack_usb{}", idx + 1);
        let sw_usb = format!("usb{}", idx + 1);
        let sw_u_p = rack_pos + Vec3::new(-0.188, y + 0.062, -0.320) * rack_scale;
        let dev_u_p = rack_pos + Vec3::new(-0.065, y + 0.0625, -0.040) * rack_scale;
        let u_mid = rack_pos + Vec3::new(-0.10, y + 0.055, -0.19) * rack_scale;
        let u_free = rack_pos + Vec3::new(-0.10, y + 0.025, -0.24) * rack_scale;
        core.spawn(&usb_cid, "cable_usba").unwrap();
        let _ = core.connect(PortAddr::new(&usb_cid, "end_a"), PortAddr::new("rack_switch", &sw_usb));
        if plug_b {
            let _ = core.connect(PortAddr::new(&usb_cid, "end_b"), PortAddr::new(*dev_id, "usb3"));
        }
        specs.push(RackCableSpec {
            id: usb_cid,
            connector: "usb_a".into(),
            length: if plug_b { 0.28 } else if idx == 0 { 0.14 } else { 0.18 },
            end_b_plugged: plug_b,
            init_a: sw_u_p,
            free_b: if plug_b { dev_u_p } else { u_free },
            waypoints: if plug_b {
                vec![sw_u_p, u_mid, dev_u_p]
            } else {
                vec![sw_u_p, u_free]
            },
        });
    }

    // Nyalakan unit teratas D5 secara default agar langsung terlihat jelas melalui kaca depan
    core.dispatch_ui_event("rack_d5", "ui.click:power_btn");
    specs
}

/// Bind node GLB `rack_server_single.glb` setelah SceneRoot ter-spawn:
/// - `R1_Door_Pivot` -> `RackFrontDoorPivot` + tag `FrontDoor` pada child mesh
/// - `R1_RearDoor_Pivot` -> `RackRearDoorPivot` + tag `RearDoor` pada child mesh
/// - `R1_Device_1..5` -> `RackDeviceTray` + tag `TrayBody` / `LcdScreen` / `PowerBtn` + material layar & LED
pub fn bind_rack_glb_nodes_system(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    rack_ui: Res<RackScreenRendererRes>,
    console_states: Res<crate::ConsoleStates>,
    q_racks: Query<Entity, (With<RackCabinetRoot>, Without<RackBoundMarker>)>,
    q_names: Query<(&Name, &Transform)>,
    q_children: Query<&Children>,
    mut q_mesh_mat: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    for rack_ent in q_racks.iter() {
        let Ok(top_ch) = q_children.get(rack_ent) else {
            continue;
        };
        let mut stack: Vec<Entity> = top_ch.iter().copied().collect();
        let mut found_door = false;
        let mut found_devices = 0usize;

        while let Some(ent) = stack.pop() {
            if let Ok(ch) = q_children.get(ent) {
                stack.extend(ch.iter().copied());
            }
            let Ok((name, tr)) = q_names.get(ent) else {
                continue;
            };
            let n = name.as_str();
            if n == "R1_Door_Pivot" {
                found_door = true;
                commands.entity(ent).insert(RackFrontDoorPivot {
                    rest_rot: tr.rotation,
                });
                tag_descendants(&mut commands, ent, &q_children, RackMeshRole::FrontDoor);
            } else if n == "R1_RearDoor_Pivot" {
                commands.entity(ent).insert(RackRearDoorPivot {
                    rest_rot: tr.rotation,
                });
                tag_descendants(&mut commands, ent, &q_children, RackMeshRole::RearDoor);
            } else if let Some(rest) = n.strip_prefix("R1_Device_") {
                if let Ok(idx1) = rest.parse::<usize>() {
                    if (1..=5).contains(&idx1) {
                        let idx = idx1 - 1;
                        found_devices += 1;
                        commands.entity(ent).insert(RackDeviceTray {
                            index: idx,
                            rest_pos: tr.translation,
                        });
                        tag_rack_device_children(
                            &mut commands,
                            &mut meshes,
                            &mut images,
                            &mut materials,
                            &rack_ui,
                            &console_states,
                            ent,
                            idx,
                            &q_children,
                            &q_names,
                            &mut q_mesh_mat,
                        );
                    }
                }
            }
        }

        if found_door && found_devices == 5 {
            commands.entity(rack_ent).insert(RackBoundMarker);
        }
    }
}

fn tag_descendants(
    commands: &mut Commands,
    root: Entity,
    q_children: &Query<&Children>,
    role: RackMeshRole,
) {
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        commands.entity(e).insert(RackMeshTag { role });
        if let Ok(ch) = q_children.get(e) {
            stack.extend(ch.iter().copied());
        }
    }
}

fn tag_rack_device_children(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    images: &mut ResMut<Assets<Image>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    rack_ui: &RackScreenRendererRes,
    console_states: &crate::ConsoleStates,
    tray_ent: Entity,
    idx: usize,
    q_children: &Query<&Children>,
    q_names: &Query<(&Name, &Transform)>,
    q_mesh_mat: &mut Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    let inst_id = RACK_DEVICE_IDS[idx];
    let lcd_name = format!("R1_D{}_LCD_Screen", idx + 1);
    let led_g_name = format!("R1_D{}_LED_Green", idx + 1);
    let led_r_name = format!("R1_D{}_LED_Red", idx + 1);
    let st = console_states.units.get(inst_id).cloned().unwrap_or_default();
    let init_on = st.console_on && idx == 4;
    let mut front_btn_mat: Option<Handle<StandardMaterial>> = None;

    let mut stack = vec![tray_ent];
    while let Some(e) = stack.pop() {
        if let Ok(ch) = q_children.get(e) {
            stack.extend(ch.iter().copied());
        }
        let n_str = q_names.get(e).map(|(n, _)| n.as_str()).unwrap_or("");
        if n_str == lcd_name {
            let init_rgba = rack_ui.renderer.render_rgba(st.connected, 28.4, 24.0, init_on, init_on, None);
            let screen_img = Image::new(
                Extent3d {
                    width: rack_ui.renderer.layout.texture.width,
                    height: rack_ui.renderer.layout.texture.height,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                init_rgba,
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            );
            let image_handle = images.add(screen_img);
            let mat = materials.add(StandardMaterial {
                base_color: if init_on { Color::WHITE } else { Color::srgb(0.03, 0.03, 0.04) },
                base_color_texture: Some(image_handle.clone()),
                emissive_texture: Some(image_handle.clone()),
                emissive: if init_on { LinearRgba::rgb(0.9, 0.95, 1.0) } else { LinearRgba::BLACK },
                perceptual_roughness: 0.25,
                ..default()
            });
            set_entity_and_child_mat(e, &mat, q_children, q_mesh_mat);
            insert_role_subtree(commands, e, q_children, RackMeshRole::LcdScreen(idx));
            commands.entity(e).insert(RackScreenPanel {
                index: idx,
                instance_id: inst_id.into(),
                mat,
                image_handle,
                active_button: None,
                last_key: (-1, -1, -1, init_on, init_on, None),
            });
        } else if n_str == led_g_name || n_str == led_r_name {
            let is_red = n_str == led_r_name;
            let mat = materials.add(StandardMaterial {
                base_color: if is_red { Color::srgb(0.75, 0.14, 0.12) } else { Color::srgb(0.30, 0.30, 0.32) },
                emissive: LinearRgba::BLACK,
                ..default()
            });
            if !is_red {
                front_btn_mat = Some(mat.clone());
            }
            set_entity_and_child_mat(e, &mat, q_children, q_mesh_mat);
            insert_role_subtree(commands, e, q_children, RackMeshRole::PowerBtn(idx));
            commands.entity(e).insert(RackPowerLedMat {
                instance_id: inst_id.into(),
                mat,
                is_red_rocker: is_red,
            });
        } else {
            commands.entity(e).insert(RackMeshTag {
                role: RackMeshRole::TrayBody(idx),
            });
        }
    }

    // Tombol power fisik menonjol di panel depan kanan (lingkar kuning + kapsul LED klik-mudah)
    let led_cap_mat = front_btn_mat.unwrap_or_else(|| {
        let m = materials.add(StandardMaterial {
            base_color: Color::srgb(0.30, 0.30, 0.32),
            emissive: LinearRgba::BLACK,
            ..default()
        });
        m
    });
    let yellow_ring_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.96, 0.78, 0.10),
        emissive: LinearRgba::rgb(0.35, 0.25, 0.02),
        metallic: 0.35,
        perceptual_roughness: 0.35,
        ..default()
    });
    commands.entity(tray_ent).with_children(|p| {
        let btn_rot = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        p.spawn((
            Mesh3d(meshes.add(Cylinder::new(0.0125, 0.0032))),
            MeshMaterial3d(yellow_ring_mat),
            Transform::from_xyz(0.1725, 0.0444, 0.0072).with_rotation(btn_rot),
            RackMeshTag { role: RackMeshRole::PowerBtn(idx) },
            RackFrontPowerBtn { index: idx },
        ));
        p.spawn((
            Mesh3d(meshes.add(Cylinder::new(0.0075, 0.0045))),
            MeshMaterial3d(led_cap_mat.clone()),
            Transform::from_xyz(0.1725, 0.0444, 0.0088).with_rotation(btn_rot),
            RackMeshTag { role: RackMeshRole::PowerBtn(idx) },
            RackPowerLedMat {
                instance_id: inst_id.into(),
                mat: led_cap_mat,
                is_red_rocker: false,
            },
        ));
    });
}

fn insert_role_subtree(
    commands: &mut Commands,
    root: Entity,
    q_children: &Query<&Children>,
    role: RackMeshRole,
) {
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        commands.entity(e).insert(RackMeshTag { role });
        if let Ok(ch) = q_children.get(e) {
            stack.extend(ch.iter().copied());
        }
    }
}

fn set_entity_and_child_mat(
    root: Entity,
    mat: &Handle<StandardMaterial>,
    q_children: &Query<&Children>,
    q_mesh_mat: &mut Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        if let Ok(mut mc) = q_mesh_mat.get_mut(e) {
            mc.0 = mat.clone();
        }
        if let Ok(ch) = q_children.get(e) {
            stack.extend(ch.iter().copied());
        }
    }
}

#[derive(SystemParam)]
pub struct RackInteractCtx<'w, 's> {
    pub mouse_btn: Res<'w, ButtonInput<MouseButton>>,
    pub drag: Res<'w, crate::DragState>,
    pub dev_edit: Res<'w, crate::dev_edit::DevEditState>,
    pub parts_state: Res<'w, crate::parts::PartsState>,
    pub world_res: ResMut<'w, crate::WorldRes>,
    pub console_states: ResMut<'w, crate::ConsoleStates>,
    pub inspect: ResMut<'w, crate::InspectModeRes>,
    pub orbit: ResMut<'w, crate::OrbitCam>,
    pub rack_ui: Res<'w, RackScreenRendererRes>,
    pub audio: Res<'w, crate::PhoneAudioHandles>,
    pub q_window: Query<'w, 's, &'static Window>,
    pub q_cam: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>,
    pub q_aabbs: Query<'w, 's, (Entity, &'static Aabb, &'static GlobalTransform)>,
    pub q_tags: Query<'w, 's, &'static RackMeshTag>,
    pub q_trays: Query<'w, 's, (&'static RackDeviceTray, &'static GlobalTransform)>,
    pub q_pwr_btns: Query<'w, 's, (&'static RackFrontPowerBtn, &'static GlobalTransform)>,
}

/// Ray-nearest interaksi untuk:
/// - Buka/tutup pintu kaca depan Rack (`R1_Door_Pivot`)
/// - Buka/tutup pintu belakang Rack (`R1_RearDoor_Pivot`)
/// - Tarik keluar/masukkan 5 unit di dalam Rack (`R1_Device_1..5`, wajib pintu kaca terbuka!)
/// - Klik tombol power fisik & klik layar LCD depan ke-5 unit (syarat identik dengan Phonebank).
pub fn rack_interaction_system(
    mut commands: Commands,
    mut rack_state: ResMut<RackServerState>,
    mut ctx: RackInteractCtx,
    mut q_panels: Query<&mut RackScreenPanel>,
    ui_state: Res<crate::hud_ui::UiState>,
) {
    if ctx.dev_edit.active || ctx.dev_edit.password_modal_open || ctx.drag.active_plug.is_some() || ctx.parts_state.active_drag.is_some() {
        rack_state.active_drag = None;
        return;
    }
    if rack_state.active_drag.is_none() && ui_state.pointer_over_ui {
        return;
    }
    let Ok(window) = ctx.q_window.get_single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        rack_state.active_drag = None;
        return;
    };

    if ctx.mouse_btn.just_released(MouseButton::Left) || !ctx.mouse_btn.pressed(MouseButton::Left) {
        if let Some(active) = rack_state.active_drag.take() {
            if active.moved_px < 5.0 {
                match active.kind {
                    RackDragKind::FrontDoor => {
                        rack_state.front_door_target = if rack_state.front_door_target > 0.5 { 0.0 } else { 1.0 };
                    }
                    RackDragKind::RearDoor => {
                        rack_state.rear_door_target = if rack_state.rear_door_target > 0.5 { 0.0 } else { 1.0 };
                    }
                    RackDragKind::Tray(idx) => {
                        let next = if rack_state.tray_target[idx] > 0.5 { 0.0 } else { 1.0 };
                        rack_state.try_set_tray_target(idx, next);
                    }
                }
            }
        }
        return;
    }

    if let Some(ref mut active) = rack_state.active_drag {
        active.moved_px = active.moved_px.max(active.start_cursor.distance(cursor));
        if active.moved_px >= 5.0 {
            let delta = match active.kind {
                RackDragKind::Tray(_) => (cursor.y - active.start_cursor.y) / 180.0,
                RackDragKind::FrontDoor | RackDragKind::RearDoor => (active.start_cursor.x - cursor.x) / 220.0,
            };
            let new_t = (active.start_t + delta).clamp(0.0, 1.0);
            match active.kind {
                RackDragKind::FrontDoor => {
                    rack_state.front_door_target = new_t;
                    rack_state.front_door_t = new_t;
                }
                RackDragKind::RearDoor => {
                    rack_state.rear_door_target = new_t;
                    rack_state.rear_door_t = new_t;
                }
                RackDragKind::Tray(idx) => {
                    if rack_state.front_door_open() {
                        rack_state.tray_target[idx] = new_t;
                        rack_state.tray_t[idx] = new_t;
                    }
                }
            }
        }
        return;
    }

    if !ctx.mouse_btn.just_pressed(MouseButton::Left) {
        return;
    }
    let Ok((camera, cam_tr)) = ctx.q_cam.get_single() else {
        return;
    };
    let Ok(ray) = camera.viewport_to_world(cam_tr, cursor) else {
        return;
    };

    // Cari mesh rack paling dekat dengan kamera agar pintu kaca tertutup menghalangi klik ke unit dalam
    let mut best_t = f32::INFINITY;
    let mut best_role: Option<RackMeshRole> = None;
    for (ent, aabb, gtr) in ctx.q_aabbs.iter() {
        let Ok(tag) = ctx.q_tags.get(ent) else {
            continue;
        };
        let inv = gtr.compute_matrix().inverse();
        let ro = inv.transform_point3(ray.origin);
        let rd = inv.transform_vector3(*ray.direction);
        if let Some(t_hit) = crate::parts::ray_aabb_intersect(ro, rd, Vec3::from(aabb.min()), Vec3::from(aabb.max())) {
            if t_hit < best_t {
                best_t = t_hit;
                best_role = Some(tag.role);
            }
        }
    }

    let Some(role) = best_role else {
        return;
    };

    // Jika pintu kaca sudah terbuka, prioritaskan tombol power fisik lingkar kuning & panel LCD depan agar tidak tertutup AABB chassis TrayBody
    let resolved_role = if rack_state.front_door_open() && !matches!(role, RackMeshRole::FrontDoor) {
        let mut hit_btn = None;
        let mut best_btn_proj = f32::INFINITY;
        for (btn, b_gt) in ctx.q_pwr_btns.iter() {
            let bpos = b_gt.translation();
            let proj = (bpos - ray.origin).dot(*ray.direction);
            if proj > 0.0 && (ray.origin + *ray.direction * proj).distance(bpos) < 0.024 && proj < best_btn_proj {
                best_btn_proj = proj;
                hit_btn = Some(RackMeshRole::PowerBtn(btn.index));
            }
        }
        if let Some(btn_role) = hit_btn {
            btn_role
        } else {
            let mut hit_lcd = None;
            let mut best_lcd_t = f32::INFINITY;
            for (tray, tray_gt) in ctx.q_trays.iter() {
                let inv = tray_gt.compute_matrix().inverse();
                let ro = inv.transform_point3(ray.origin);
                let rd = inv.transform_vector3(*ray.direction);
                if rd.z.abs() > 1e-4 {
                    let t_local = (0.0041 - ro.z) / rd.z;
                    if t_local > 0.0 {
                        let hit_local = ro + rd * t_local;
                        let u = (hit_local.x - (-0.161)) / 0.116;
                        let v = (0.0675 - hit_local.y) / 0.049;
                        if (-0.08..=1.08).contains(&u) && (-0.08..=1.08).contains(&v) {
                            let world_hit = tray_gt.transform_point(hit_local);
                            let world_t = world_hit.distance(ray.origin);
                            if world_t < best_lcd_t {
                                best_lcd_t = world_t;
                                hit_lcd = Some(RackMeshRole::LcdScreen(tray.index));
                            }
                        }
                    }
                }
            }
            hit_lcd.unwrap_or(role)
        }
    } else {
        role
    };

    match resolved_role {
        RackMeshRole::FrontDoor => {
            rack_state.active_drag = Some(RackDragState {
                kind: RackDragKind::FrontDoor,
                start_cursor: cursor,
                start_t: rack_state.front_door_t,
                moved_px: 0.0,
            });
        }
        RackMeshRole::RearDoor => {
            rack_state.active_drag = Some(RackDragState {
                kind: RackDragKind::RearDoor,
                start_cursor: cursor,
                start_t: rack_state.rear_door_t,
                moved_px: 0.0,
            });
        }
        RackMeshRole::PowerBtn(idx) => {
            let inst_id = RACK_DEVICE_IDS[idx];
            let ac_up = ctx.world_res.0.port_state(inst_id, "ac_in") == Some(PortState::LinkUp);
            if ac_up {
                let st = ctx.console_states.units.entry(inst_id.into()).or_default();
                if st.console_on && st.display_off {
                    st.display_off = false;
                } else if st.console_on {
                    *st = crate::ConsoleState::default();
                } else {
                    st.console_on = true;
                }
                ctx.world_res.0.dispatch_ui_event(inst_id, "ui.click:power_btn");
            } else {
                rack_state.hint_banner = Some((
                    format!("Unit D{}: colok kabel AC IEC C13 di belakang rack dahulu!", idx + 1),
                    2.8,
                ));
            }
        }
        RackMeshRole::LcdScreen(idx) => {
            let Some((_, tray_gt)) = ctx.q_trays.iter().find(|(t, _)| t.index == idx) else {
                return;
            };
            // Hitung posisi tengah layar dalam world space: lokal tray (-0.103, +0.043, +0.0041)
            let scr_world = tray_gt.transform_point(Vec3::new(-0.103, 0.043, 0.0041));
            if !ctx.inspect.active || ctx.orbit.target.distance(scr_world) > 0.05 {
                if !ctx.inspect.active {
                    ctx.inspect.saved_cam = Some((ctx.orbit.target, ctx.orbit.distance, ctx.orbit.yaw, ctx.orbit.pitch));
                }
                ctx.inspect.active = true;
                ctx.orbit.target = scr_world;
                ctx.orbit.distance = 0.24;
                ctx.orbit.pitch = 0.08;
                ctx.orbit.yaw = 0.0;
                return;
            }
            // Transform ray ke ruang lokal tray untuk membaca koordinat (u, v) panel LCD
            let inv = tray_gt.compute_matrix().inverse();
            let ro = inv.transform_point3(ray.origin);
            let rd = inv.transform_vector3(*ray.direction);
            if rd.z.abs() > 1e-4 {
                let t = (0.0041 - ro.z) / rd.z;
                if t > 0.0 {
                    let hit = ro + rd * t;
                    let u = (hit.x - (-0.161)) / 0.116;
                    let v = (0.0675 - hit.y) / 0.049;
                    if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                        let inst_id = RACK_DEVICE_IDS[idx];
                        let ac_up = ctx.world_res.0.port_state(inst_id, "ac_in") == Some(PortState::LinkUp);
                        let st = ctx.console_states.units.entry(inst_id.into()).or_default();
                        if ac_up && st.console_on && st.display_off {
                            st.display_off = false;
                            return;
                        }
                        if let Some(btn_id) = ctx.rack_ui.renderer.hit_test(u, v) {
                            for mut pan in q_panels.iter_mut() {
                                if pan.index == idx {
                                    pan.active_button = Some((btn_id.clone(), 0.15));
                                }
                            }
                            if ac_up && st.console_on && !st.display_off {
                                crate::apply_console_touch_action(
                                    &mut commands,
                                    st,
                                    &mut ctx.world_res.0,
                                    &ctx.audio.boot_wav,
                                    inst_id,
                                    &btn_id,
                                );
                            }
                        }
                    }
                }
            }
        }
        RackMeshRole::TrayBody(idx) => {
            if !rack_state.front_door_open() {
                rack_state.hint_banner = Some((
                    "Buka pintu kaca depan Rack Server dahulu sebelum menarik unit keluar!".into(),
                    2.8,
                ));
                return;
            }
            rack_state.active_drag = Some(RackDragState {
                kind: RackDragKind::Tray(idx),
                start_cursor: cursor,
                start_t: rack_state.tray_t[idx],
                moved_px: 0.0,
            });
        }
    }
}

pub fn step_and_apply_rack_system(
    time: Res<Time>,
    mut rack_state: ResMut<RackServerState>,
    mut q_front: Query<&mut Transform, (With<RackFrontDoorPivot>, Without<RackRearDoorPivot>, Without<RackDeviceTray>)>,
    mut q_rear: Query<&mut Transform, (With<RackRearDoorPivot>, Without<RackFrontDoorPivot>, Without<RackDeviceTray>)>,
    q_front_meta: Query<&RackFrontDoorPivot>,
    q_rear_meta: Query<&RackRearDoorPivot>,
    mut q_trays: Query<(&RackDeviceTray, &mut Transform), (Without<RackFrontDoorPivot>, Without<RackRearDoorPivot>)>,
) {
    rack_state.step(time.delta_secs());
    for (mut tr, meta) in q_front.iter_mut().zip(q_front_meta.iter()) {
        let deg = -110.0 * rack_state.front_door_t.clamp(0.0, 1.0);
        let next_rot = meta.rest_rot * Quat::from_axis_angle(Vec3::Y, deg.to_radians());
        if !tr.rotation.abs_diff_eq(next_rot, 1e-5) {
            tr.rotation = next_rot;
        }
    }
    for (mut tr, meta) in q_rear.iter_mut().zip(q_rear_meta.iter()) {
        let deg = 115.0 * rack_state.rear_door_t.clamp(0.0, 1.0);
        let next_rot = meta.rest_rot * Quat::from_axis_angle(Vec3::Y, deg.to_radians());
        if !tr.rotation.abs_diff_eq(next_rot, 1e-5) {
            tr.rotation = next_rot;
        }
    }
    for (tray, mut tr) in q_trays.iter_mut() {
        let pull = RACK_TRAY_PULL_M * rack_state.tray_t[tray.index].clamp(0.0, 1.0);
        let next_pos = tray.rest_pos + Vec3::new(0.0, 0.0, pull);
        if tr.translation.distance_squared(next_pos) > 1e-10 {
            tr.translation = next_pos;
        }
    }
}

/// Sinkronkan anchor semua soket milik unit rack (`rack_d1..d5`), `rack_pdu`, dan `rack_switch`
/// mengikuti pergerakan tray (tarik keluar/masuk) serta pergerakan kabinet (Dev Edit Mode).
pub fn sync_rack_sockets_system(
    q_cab: Query<&GlobalTransform, With<RackCabinetRoot>>,
    q_trays: Query<(&RackDeviceTray, &GlobalTransform)>,
    mut q_sockets: Query<(&RackAttachedSocket, &mut crate::SocketVisual, &mut Transform)>,
) {
    let Ok(cab_gt) = q_cab.get_single() else {
        return;
    };
    let mut tray_gts: [Option<GlobalTransform>; 5] = [None; 5];
    for (t, gt) in q_trays.iter() {
        if t.index < 5 {
            tray_gts[t.index] = Some(*gt);
        }
    }

    for (att, mut sock, mut tr) in q_sockets.iter_mut() {
        let parent_gt = match att.tray_index {
            Some(i) => match tray_gts.get(i).copied().flatten() {
                Some(gt) => gt,
                None => *cab_gt,
            },
            None => *cab_gt,
        };
        let (scale, rot, _) = parent_gt.to_scale_rotation_translation();
        let wpos = parent_gt.transform_point(att.local_pos);
        let wnrm = (rot * att.local_normal).normalize_or(Vec3::NEG_Z);
        let next_rot = Quat::from_rotation_arc(Vec3::Z, wnrm);
        let spec = crate::connector_registry::lookup_connector(&sock.connector);
        let next_scale = Vec3::splat(spec.socket_scale * scale.x.max(0.1));
        if sock.anchor_pos.distance_squared(wpos) > 1e-10 {
            sock.anchor_pos = wpos;
        }
        if sock.anchor_normal.distance_squared(wnrm) > 1e-8 {
            sock.anchor_normal = wnrm;
        }
        if tr.translation.distance_squared(wpos) > 1e-10 {
            tr.translation = wpos;
        }
        if !tr.rotation.abs_diff_eq(next_rot, 1e-5) {
            tr.rotation = next_rot;
        }
        if tr.scale.distance_squared(next_scale) > 1e-10 {
            tr.scale = next_scale;
        }
    }
}

pub fn update_rack_visuals_system(
    time: Res<Time>,
    world_res: Res<crate::WorldRes>,
    console_states: Res<crate::ConsoleStates>,
    rack_ui: Res<RackScreenRendererRes>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut q_panels: Query<&mut RackScreenPanel>,
    q_leds: Query<(Entity, &RackPowerLedMat)>,
    mut last_leds: Local<std::collections::HashMap<Entity, u8>>,
) {
    let dt = time.delta_secs();
    for mut scr in q_panels.iter_mut() {
        let Some(inst) = world_res.0.instances.get(&scr.instance_id) else {
            continue;
        };
        let ac_up = world_res.0.port_state(&scr.instance_id, "ac_in") == Some(PortState::LinkUp);
        let st = console_states.units.get(&scr.instance_id).cloned().unwrap_or_default();
        let screen_lit = ac_up && st.console_on && !st.display_off;

        if let Some((_, ref mut ttl)) = scr.active_button {
            *ttl -= dt;
            if *ttl <= 0.0 {
                scr.active_button = None;
            }
        }
        let temp_l = inst.vars.get("temp_l").and_then(|v| v.as_f64()).unwrap_or(28.4);
        let temp_r = inst.vars.get("temp_r").and_then(|v| v.as_f64()).unwrap_or(24.0);
        let active_btn_name = scr.active_button.as_ref().map(|(s, _)| s.clone());

        let new_key = (
            st.connected,
            (temp_l * 10.0).round() as i64,
            temp_r.round() as i64,
            screen_lit,
            ac_up,
            active_btn_name.clone(),
        );
        if new_key != scr.last_key {
            scr.last_key = new_key;
            let rgba = rack_ui.renderer.render_rgba(
                st.connected,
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

    let blink = (time.elapsed_secs() * 6.0).sin() > 0.0;
    for (led_ent, led) in q_leds.iter() {
        let ac_up = world_res.0.port_state(&led.instance_id, "ac_in") == Some(PortState::LinkUp);
        let st = console_states.units.get(&led.instance_id).cloned().unwrap_or_default();
        let state_code: u8 = if led.is_red_rocker {
            if ac_up && st.console_on { 10 } else { 11 }
        } else if !ac_up || !st.console_on {
            0
        } else if st.woken {
            1
        } else if st.wake_timer.is_some() {
            if blink { 2 } else { 3 }
        } else {
            4
        };
        if last_leds.get(&led_ent).copied() == Some(state_code) {
            continue;
        }
        last_leds.insert(led_ent, state_code);
        if let Some(mat) = materials.get_mut(&led.mat) {
            match state_code {
                10 => {
                    mat.base_color = Color::srgb(1.0, 0.25, 0.12);
                    mat.emissive = LinearRgba::rgb(1.0, 0.22, 0.08) * 3.0;
                }
                11 => {
                    mat.base_color = Color::srgb(0.55, 0.12, 0.10);
                    mat.emissive = LinearRgba::BLACK;
                }
                0 => {
                    mat.base_color = Color::srgb(0.30, 0.30, 0.32);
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

#[cfg(test)]
mod tests {
    use super::*;
    use sc_schema::default_catalog_2026_11;

    #[test]
    fn rack_tray_cannot_pull_out_when_front_door_closed() {
        let mut st = RackServerState::default();
        assert!(!st.front_door_open());
        assert!(!st.try_set_tray_target(0, 1.0));
        assert_eq!(st.tray_target[0], 0.0);
        assert!(st.hint_banner.is_some());

        st.front_door_target = 1.0;
        st.front_door_t = 1.0;
        assert!(st.front_door_open());
        assert!(st.try_set_tray_target(0, 1.0));
        assert_eq!(st.tray_target[0], 1.0);
    }

    #[test]
    fn rack_pdu_routes_ac_power_from_wall_and_unit_behaves_like_phonebank() {
        let cat = default_catalog_2026_11();
        let mut core = CoreWorld::new(cat.clone());
        let wall_m: ModuleManifest = sc_schema::validate_manifest_str(
            include_str!("../../../data/modules/builtin/wall_outlet.json"),
            &cat,
        )
        .unwrap();
        core.register_manifest(wall_m);
        let mut lan_m = sc_schema::validate_manifest_str(
            include_str!("../../../examples/cable_ac_tactical.manifest.json"),
            &cat,
        )
        .unwrap();
        lan_m.id = "cable_rj45".into();
        for e in &mut lan_m.ends {
            e.connector = "rj45".into();
        }
        core.register_manifest(lan_m);
        core.spawn("wall", "wall_outlet").unwrap();

        let dev_m = build_rack_device_manifest();
        let pdu_m = build_rack_pdu_manifest();
        let sw_m = build_rack_switch_manifest();
        let specs = init_rack_world_and_cables(
            &mut core,
            RACK_DEFAULT_POS,
            1.0,
            Vec3::new(0.0, 0.055, -0.40),
            1.0,
            &dev_m,
            &pdu_m,
            &sw_m,
        );

        let wall_x_min = RACK_DEFAULT_POS.x - 0.305;
        let wall_x_max = RACK_DEFAULT_POS.x - 0.255;
        let p = RACK_DEFAULT_POS;
        let obs = [
            sc_core::CableObstacle { min: [-1.03, -0.055, -0.60], max: [1.03, -0.008, 0.66] },
            sc_core::CableObstacle { min: [wall_x_min, p.y, p.z - 0.45], max: [wall_x_max, p.y + 1.25, p.z + 0.45] },
            sc_core::CableObstacle { min: [p.x + 0.255, p.y, p.z - 0.45], max: [p.x + 0.305, p.y + 1.25, p.z + 0.45] },
            sc_core::CableObstacle { min: [p.x - 0.30, p.y, p.z - 0.45], max: [p.x + 0.30, p.y + 0.085, p.z + 0.45] },
            sc_core::CableObstacle { min: [p.x - 0.30, p.y + 1.21, p.z - 0.45], max: [p.x + 0.30, p.y + 1.255, p.z + 0.45] },
            sc_core::CableObstacle { min: [p.x - 0.23, p.y + 0.09, p.z - 0.025], max: [p.x + 0.23, p.y + 1.12, p.z + 0.42] },
        ];
        for spec in &specs {
            let wps: Vec<[f32; 3]> = spec.waypoints.iter().map(|v| v.to_array()).collect();
            let mut vc = sc_core::VerletCable::new_via(&wps, 36, spec.length, 0.004);
            let dir_a = if spec.id.starts_with("c_rack_ac") {
                [-0.85, 0.0, 0.53]
            } else if spec.id.starts_with("c_rack_lan") || spec.id.starts_with("c_rack_usb") {
                [0.85, 0.0, 0.53]
            } else if spec.id == "c_rack_uplink" {
                [0.0, 0.0, -1.0]
            } else {
                [-0.92, 0.0, 0.39]
            };
            vc.set_end_a_pin((spec.init_a + Vec3::from_array(dir_a) * 0.08).into(), dir_a);
            if spec.end_b_plugged {
                let dir_b = [0.0, 0.0, -1.0];
                vc.set_end_b_pin((spec.free_b + Vec3::from_array(dir_b) * 0.08).into(), dir_b);
            }
            for _ in 0..100 {
                let detour = sc_core::obstacle_detour_length(
                    vc.end_a_pin.unwrap().0,
                    vc.end_b_pin.map(|b| b.0).unwrap_or(spec.free_b.into()),
                    &obs,
                    0.014,
                );
                let ideal_len = (detour * 1.08).max(vc.init_len).clamp(0.24, 3.80);
                vc.segment_len = ideal_len / (vc.points.len() - 1) as f32;
                vc.step_with_obstacles(1.0 / 60.0, &obs);
            }
            if spec.id != "c_rack_uplink" && spec.id != "c_rack_mains" {
                for (pi, pt) in vc.points.iter().enumerate() {
                    assert!(pt[0] > wall_x_max, "Internal rack cable {} pt {} exited left wall: {:?}", spec.id, pi, pt);
                }
            }
        }

        // Unit D5 (teratas) mendapat AC LinkUp, LAN LinkUp, dan USB LinkUp, serta menyala
        assert_eq!(core.port_state("rack_d5", "ac_in"), Some(PortState::LinkUp));
        assert_eq!(core.port_state("rack_d5", "lan"), Some(PortState::LinkUp));
        assert_eq!(core.port_state("rack_d5", "usb3"), Some(PortState::LinkUp));
        assert_eq!(core.port_state("rack_d1", "ac_in"), Some(PortState::Disconnected));

        // Memutus trunk mains membuat D5 kehilangan daya AC (turun dari LinkUp ke Connected) sama seperti Phonebank
        core.disconnect(&PortAddr::new("c_rack_mains", "end_b"));
        assert_eq!(core.port_state("rack_d5", "ac_in"), Some(PortState::Connected));
        // Mencabut kabel AC unit membuat status menjadi Disconnected
        core.disconnect(&PortAddr::new("c_rack_ac5", "end_b"));
        assert_eq!(core.port_state("rack_d5", "ac_in"), Some(PortState::Disconnected));
    }
}
