//! Battery Box Device: ditempatkan di meja kosong baru sebelah kiri meja utama,
//! dilengkapi fungsi port Power (AC Tactical) & LAN (RJ45), hub daya/LAN ringkas,
//! serta LED indikator merah (`LED_Red`) dengan efek flickering light saat Power terpasang.

use bevy::prelude::*;
use sc_core::{CoreWorld, PortAddr, PortState};
use sc_schema::{
    manifest::GotoAction, ActionDef, BehaviorDef, ModuleKind, ModuleManifest, PortDef, PortGender,
    PortRole, StateDef, TransitionDef, SCHEMA_MODULE_V1,
};
use std::collections::BTreeMap;

pub const BATTERY_DESK_MIN_X: f32 = -2.55;
pub const BATTERY_DESK_MAX_X: f32 = -1.35;
pub const BATTERY_DESK_MIN_Z: f32 = -0.47;
pub const BATTERY_DESK_MAX_Z: f32 = 0.53;

pub const BATTERY_BOX_POS: Vec3 = Vec3::new(-2.06, 0.0, 0.08);
pub const BATTERY_HUB_POS: Vec3 = Vec3::new(-1.56, 0.0375, -0.26);

/// Posisi lokal `LED_Red` pada `Battery_Box_Device.glb` (panel depan `TEST`).
const LED_RED_LOCAL_POS: Vec3 = Vec3::new(-0.0405, 0.1845, 0.1472);
const LED_RED_LIGHT_LOCAL_POS: Vec3 = Vec3::new(-0.0405, 0.1845, 0.168);

#[derive(Component)]
pub struct BatteryBoxRoot;

#[derive(Component)]
pub struct BatteryBoxBoundMarker;

#[derive(Component)]
pub struct BatteryBoxRedLed {
    pub mat: Handle<StandardMaterial>,
    pub light_entity: Entity,
}

#[derive(Clone, Debug)]
pub struct BatteryCableSpec {
    pub id: String,
    pub connector: String,
    pub length: f32,
    pub end_b_plugged: bool,
    pub init_a: Vec3,
    pub free_b: Vec3,
    pub waypoints: Vec<Vec3>,
}

pub fn is_on_battery_desk(x: f32, z: f32) -> bool {
    (BATTERY_DESK_MIN_X..=BATTERY_DESK_MAX_X).contains(&x)
        && (BATTERY_DESK_MIN_Z..=BATTERY_DESK_MAX_Z).contains(&z)
}

pub fn build_battery_box_manifest() -> ModuleManifest {
    let mut states = BTreeMap::new();
    states.insert(
        "off".into(),
        StateDef {
            on_enter: vec![],
            on: vec![TransitionDef {
                event: "signal.up:ac_in".into(),
                when: None,
                actions: vec![ActionDef::Goto(GotoAction { goto: "on".into() })],
            }],
        },
    );
    states.insert(
        "on".into(),
        StateDef {
            on_enter: vec![],
            on: vec![TransitionDef {
                event: "signal.lost:ac_in".into(),
                when: None,
                actions: vec![ActionDef::Goto(GotoAction { goto: "off".into() })],
            }],
        },
    );

    ModuleManifest {
        schema: SCHEMA_MODULE_V1.into(),
        catalog: "2026.11".into(),
        id: "battery_box".into(),
        name: "Battery Box Device".into(),
        version: "1.0.0".into(),
        kind: ModuleKind::Module,
        model: Some("models/Battery_Box_Device.glb".into()),
        unit: Some("m".into()),
        up: Some("Y".into()),
        scale: Some(1.0),
        offset: Some([0.0, 0.0, 0.0]),
        ports: vec![
            // Port bulat mil-spec sisi kanan depan (+X, z=+0.045) -> Power AC Tactical
            PortDef {
                id: "ac_in".into(),
                node: None,
                position: Some([0.165, 0.092, 0.045]),
                normal: Some([1.0, 0.0, 0.0]),
                connector: "ac_tactical".into(),
                gender: PortGender::Socket,
                role: PortRole::Sink,
                insert_depth: Some(0.018),
                snap_radius: Some(0.085),
                requires_state: None,
            },
            // Port kotak pin emas sisi kanan (+X, z=-0.050) -> Ethernet LAN RJ45
            PortDef {
                id: "lan".into(),
                node: None,
                position: Some([0.158, 0.089, -0.050]),
                normal: Some([1.0, 0.0, 0.0]),
                connector: "rj45".into(),
                gender: PortGender::Socket,
                role: PortRole::Peer,
                insert_depth: Some(0.015),
                snap_radius: Some(0.080),
                requires_state: None,
            },
        ],
        routes: vec![],
        ends: vec![],
        length: None,
        radius: None,
        surfaces: vec![],
        buttons: vec![],
        parts: vec![],
        behavior: Some(BehaviorDef {
            initial: "off".into(),
            vars: BTreeMap::new(),
            states,
        }),
        inspect: None,
    }
}

pub fn build_battery_hub_manifest() -> ModuleManifest {
    ModuleManifest {
        schema: SCHEMA_MODULE_V1.into(),
        catalog: "2026.11".into(),
        id: "battery_hub".into(),
        name: "Battery Desk Power & LAN Hub".into(),
        version: "1.0.0".into(),
        kind: ModuleKind::Utility,
        model: None,
        unit: Some("m".into()),
        up: Some("Y".into()),
        scale: Some(1.0),
        offset: Some([0.0, 0.0, 0.0]),
        ports: vec![
            PortDef {
                id: "ac_out".into(),
                node: None,
                position: Some([-0.045, 0.008, 0.041]),
                normal: Some([0.0, 0.0, 1.0]),
                connector: "ac_tactical".into(),
                gender: PortGender::Socket,
                role: PortRole::Source,
                insert_depth: Some(0.018),
                snap_radius: Some(0.085),
                requires_state: None,
            },
            PortDef {
                id: "lan_out".into(),
                node: None,
                position: Some([0.045, 0.008, 0.041]),
                normal: Some([0.0, 0.0, 1.0]),
                connector: "rj45".into(),
                gender: PortGender::Socket,
                role: PortRole::Peer,
                insert_depth: Some(0.015),
                snap_radius: Some(0.080),
                requires_state: None,
            },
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

/// Visual hub Power & LAN ringkas di meja baru (sebelah kanan-belakang Battery Box).
pub fn spawn_battery_hub_visual(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    pos: Vec3,
    scale: f32,
) {
    let body_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.94, 0.96),
        perceptual_roughness: 0.42,
        metallic: 0.12,
        ..default()
    });
    let accent_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.22, 0.28),
        perceptual_roughness: 0.50,
        metallic: 0.35,
        ..default()
    });
    let led_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.15, 0.95, 0.35),
        emissive: LinearRgba::rgb(0.15, 0.95, 0.35) * 3.0,
        ..default()
    });

    commands
        .spawn((
            Transform::from_translation(pos).with_scale(Vec3::splat(scale)),
            Visibility::Inherited,
            crate::ModuleVisualRoot {
                instance_id: "battery_hub".into(),
                manifest_id: "battery_hub".into(),
            },
            crate::SceneFocusTarget {
                center: pos,
                radius: 0.14 * scale,
            },
        ))
        .with_children(|p| {
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.18, 0.075, 0.08))),
                MeshMaterial3d(body_mat),
                Transform::IDENTITY,
            ));
            p.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.182, 0.012, 0.082))),
                MeshMaterial3d(accent_mat),
                Transform::from_xyz(0.0, -0.032, 0.0),
            ));
            p.spawn((
                Mesh3d(meshes.add(Sphere::new(0.0045))),
                MeshMaterial3d(led_mat),
                Transform::from_xyz(-0.072, 0.025, 0.041),
            ));
        });
}

/// Daftarkan `battery_box`, `battery_hub`, dan 2 kabel siap pakai (`c_bat_ac` & `c_bat_lan`) ke `CoreWorld`.
pub fn init_battery_world_and_cables(
    core: &mut CoreWorld,
    box_pos: Vec3,
    hub_pos: Vec3,
    box_manifest: &ModuleManifest,
    hub_manifest: &ModuleManifest,
) -> Vec<BatteryCableSpec> {
    core.register_manifest(box_manifest.clone());
    core.register_manifest(hub_manifest.clone());

    core.spawn("battery_box", "battery_box").unwrap();
    core.spawn("battery_hub", "battery_hub").unwrap();

    // Kabel Power AC Tactical (terpasang default agar LED merah flickering langsung terlihat,
    // dan akan padam jika user mencabut kabel power).
    let ac_a = hub_pos + Vec3::new(-0.045, 0.008, 0.041);
    let ac_b = box_pos + Vec3::new(0.165, 0.092, 0.045);
    let ac_mid = Vec3::new(-1.66, 0.018, 0.09);
    core.spawn("c_bat_ac", "cable_ac_tactical").unwrap();
    let _ = core.connect(PortAddr::new("c_bat_ac", "end_a"), PortAddr::new("battery_hub", "ac_out"));
    let _ = core.connect(PortAddr::new("c_bat_ac", "end_b"), PortAddr::new("battery_box", "ac_in"));

    // Kabel Ethernet LAN RJ45 (ujung A terpasang di hub meja baru, ujung B siap dicolok ke port LAN Battery Box).
    let lan_a = hub_pos + Vec3::new(0.045, 0.008, 0.041);
    let lan_free_b = Vec3::new(-1.54, 0.015, 0.06);
    core.spawn("c_bat_lan", "cable_rj45").unwrap();
    let _ = core.connect(PortAddr::new("c_bat_lan", "end_a"), PortAddr::new("battery_hub", "lan_out"));

    vec![
        BatteryCableSpec {
            id: "c_bat_ac".into(),
            connector: "ac_tactical".into(),
            length: 0.56,
            end_b_plugged: true,
            init_a: ac_a,
            free_b: ac_b,
            waypoints: vec![ac_a, ac_mid, ac_b],
        },
        BatteryCableSpec {
            id: "c_bat_lan".into(),
            connector: "rj45".into(),
            length: 0.44,
            end_b_plugged: false,
            init_a: lan_a,
            free_b: lan_free_b,
            waypoints: vec![lan_a, Vec3::new(-1.52, 0.016, -0.08), lan_free_b],
        },
    ]
}

/// Gelombang flickering light realistis (gabungan kedip utama + shimmer cepat) pada rentang `[0.0, 1.0]`.
pub fn flicker_intensity(t: f32) -> f32 {
    let phase = (t * 2.4).fract();
    // Pola kedip elektronik: nyala terang dengan getar halus + jeda redup singkat
    let base_gate = if phase < 0.58 {
        1.0
    } else if phase < 0.70 {
        0.12
    } else if phase < 0.84 {
        0.85
    } else {
        0.05
    };
    let shimmer = 0.82 + 0.18 * (t * 37.0).sin() * (t * 23.0 + 0.7).cos();
    (base_gate * shimmer).clamp(0.0, 1.0)
}

/// Bind mesh `LED_Red` di dalam `Battery_Box_Device.glb` dan pasang lampu indikator merah + `PointLight` flickering.
pub fn bind_battery_box_led_system(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    q_roots: Query<Entity, (With<BatteryBoxRoot>, Without<BatteryBoxBoundMarker>)>,
    q_names: Query<&Name>,
    q_children: Query<&Children>,
    mut q_mesh_mat: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    for root_ent in q_roots.iter() {
        let Ok(top_ch) = q_children.get(root_ent) else {
            continue;
        };
        let mut stack: Vec<Entity> = top_ch.iter().copied().collect();
        let mut led_ent: Option<Entity> = None;

        while let Some(e) = stack.pop() {
            if let Ok(ch) = q_children.get(e) {
                stack.extend(ch.iter().copied());
            }
            if let Ok(name) = q_names.get(e) {
                if name.as_str() == "LED_Red" {
                    led_ent = Some(e);
                    break;
                }
            }
        }

        let Some(target_led) = led_ent else {
            continue;
        };

        let red_led_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.08, 0.05),
            emissive: LinearRgba::rgb(6.0, 0.2, 0.08),
            perceptual_roughness: 0.2,
            ..default()
        });

        // Terapkan material LED merah ke mesh GLB `LED_Red` beserta turunannya
        let mut mat_stack = vec![target_led];
        while let Some(e) = mat_stack.pop() {
            if let Ok(mut mc) = q_mesh_mat.get_mut(e) {
                mc.0 = red_led_mat.clone();
            }
            if let Ok(ch) = q_children.get(e) {
                mat_stack.extend(ch.iter().copied());
            }
        }

        // Tambah kapsul LED merah sedikit menonjol & PointLight merah yang berkedip (flickering)
        let mut light_entity = Entity::PLACEHOLDER;
        commands.entity(root_ent).with_children(|p| {
            p.spawn((
                Mesh3d(meshes.add(Sphere::new(0.0038))),
                MeshMaterial3d(red_led_mat.clone()),
                Transform::from_translation(LED_RED_LOCAL_POS),
            ));
            light_entity = p
                .spawn((
                    PointLight {
                        color: Color::srgb(1.0, 0.08, 0.04),
                        intensity: 16.0,
                        range: 0.45,
                        radius: 0.008,
                        shadows_enabled: false,
                        ..default()
                    },
                    Transform::from_translation(LED_RED_LIGHT_LOCAL_POS),
                ))
                .id();
        });

        commands.entity(root_ent).insert((
            BatteryBoxBoundMarker,
            BatteryBoxRedLed {
                mat: red_led_mat,
                light_entity,
            },
        ));
    }
}

/// Update efek flickering light pada LED merah berdasarkan status port Power (`ac_in`).
pub fn update_battery_box_led_system(
    time: Res<Time>,
    world_res: Res<crate::WorldRes>,
    quality: Res<crate::GraphicsQuality>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    q_leds: Query<&BatteryBoxRedLed>,
    mut q_lights: Query<&mut PointLight>,
    mut last_f: Local<f32>,
) {
    let ac_up = world_res.0.port_state("battery_box", "ac_in") == Some(PortState::LinkUp);
    let f = if ac_up {
        flicker_intensity(time.elapsed_secs())
    } else {
        -1.0
    };
    if !quality.is_changed() && (f - *last_f).abs() < 0.01 {
        return;
    }
    *last_f = f;

    for led in q_leds.iter() {
        if let Some(m) = materials.get_mut(&led.mat) {
            if ac_up {
                m.base_color = Color::srgb(0.45 + 0.55 * f, 0.05 + 0.08 * f, 0.04);
                m.emissive = LinearRgba::rgb(7.5 * f, 0.25 * f, 0.08 * f);
            } else {
                m.base_color = Color::srgb(0.24, 0.04, 0.04);
                m.emissive = LinearRgba::BLACK;
            }
        }
        if let Ok(mut pl) = q_lights.get_mut(led.light_entity) {
            pl.intensity = if ac_up && !quality.low_power {
                22.0 * f
            } else {
                0.0
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_box_power_and_lan_ports_link_and_flicker_varies() {
        let cat = sc_schema::default_catalog_2026_11();
        let mut core = CoreWorld::new(cat);

        let ac_m: ModuleManifest = serde_json::from_str(include_str!(
            "../../../examples/cable_ac_tactical.manifest.json"
        ))
        .unwrap();
        let mut lan_m = ac_m.clone();
        lan_m.id = "cable_rj45".into();
        lan_m.ends[0].connector = "rj45".into();
        lan_m.ends[1].connector = "rj45".into();
        core.register_manifest(ac_m);
        core.register_manifest(lan_m);

        let box_m = build_battery_box_manifest();
        let hub_m = build_battery_hub_manifest();
        let specs = init_battery_world_and_cables(
            &mut core,
            BATTERY_BOX_POS,
            BATTERY_HUB_POS,
            &box_m,
            &hub_m,
        );
        assert_eq!(specs.len(), 2);

        // Power default terpasang -> LinkUp; LAN belum -> belum LinkUp
        assert_eq!(core.port_state("battery_box", "ac_in"), Some(PortState::LinkUp));
        assert_ne!(core.port_state("battery_box", "lan"), Some(PortState::LinkUp));

        // Colok LAN -> LinkUp
        core.connect(
            PortAddr::new("c_bat_lan", "end_b"),
            PortAddr::new("battery_box", "lan"),
        )
        .unwrap();
        assert_eq!(core.port_state("battery_box", "lan"), Some(PortState::LinkUp));

        // Cabut Power -> tidak lagi LinkUp
        core.disconnect(&PortAddr::new("c_bat_ac", "end_b"));
        assert_ne!(core.port_state("battery_box", "ac_in"), Some(PortState::LinkUp));

        // Verifikasi flickering berubah-ubah antara terang dan redup
        let samples: Vec<f32> = (0..40).map(|i| flicker_intensity(i as f32 * 0.025)).collect();
        let min_f = samples.iter().copied().fold(f32::INFINITY, f32::min);
        let max_f = samples.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(min_f < 0.25 && max_f > 0.75, "flicker range too flat: {min_f}..{max_f}");
    }
}
