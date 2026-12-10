use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use sc_assets::{AssetBudget, ModuleRegistry};
use sc_core::{CoreWorld, PortAddr};
use std::collections::{HashMap, HashSet};

#[cfg(not(target_arch = "wasm32"))]
use crate::resolve_data_dirs;
use crate::{
    compute_modules_stamp, HotReloadWatcher, ModuleVisualRoot,
    SceneFocusTarget, SocketLedVisual, SocketVisual, StatusPanelNode, WorldRes,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GizmoAxis {
    X,
    Y,
    Z,
    PlaneXZ,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditTarget {
    Object(String),
    Port(PortAddr),
}

#[derive(Clone, Debug)]
pub enum EditAction {
    MoveObject {
        instance_id: String,
        old_pos: Vec3,
        new_pos: Vec3,
    },
    MovePort {
        addr: PortAddr,
        old_anchor_pos: Vec3,
        new_anchor_pos: Vec3,
    },
}

#[derive(Resource, Default)]
pub struct DevEditState {
    pub p_press_count: u8,
    pub last_p_time: f64,
    pub password_modal_open: bool,
    pub password_input: String,
    pub password_error: Option<String>,
    pub active: bool,
    pub selected: Option<EditTarget>,
    pub drag_axis: Option<GizmoAxis>,
    pub drag_start_world: Vec3,
    pub drag_start_pos: Vec3,
    pub drag_last_pos: Vec3,
    pub drag_plane_origin: Vec3,
    pub drag_plane_normal: Vec3,
    pub undo_stack: Vec<EditAction>,
    pub ports_dirty: HashSet<String>,
    pub dirty: bool,
    pub status_banner: Option<(String, f32)>,
}

#[derive(Component)]
pub struct DevPasswordModalNode;

#[derive(Component)]
pub struct DevPasswordInputText;

#[derive(Component)]
pub struct DevPasswordErrorText;

#[derive(Component)]
pub struct DevPasswordSubmitBtn;

#[derive(Component)]
pub struct DevPasswordCancelBtn;

#[derive(Component)]
pub struct DevEditOverlayNode;

#[derive(Component)]
pub struct DevSaveBtn;

#[derive(Component)]
pub struct DevExitEditBtn;

#[derive(Component)]
pub struct DevEditInfoText;

fn scene_key_for_root(root: &ModuleVisualRoot) -> String {
    match root.instance_id.as_str() {
        "pb" => "phonebank_commandr".to_string(),
        "pb2" => "phonebank_2".to_string(),
        "laptop" => "rog_strix_g16".to_string(),
        "modem" => "office_modem".to_string(),
        "wall" => "wall_outlet".to_string(),
        "rack_server" => "rack_server_single".to_string(),
        "rack_wall_box" => "rack_wall_box".to_string(),
        _ => root.manifest_id.clone(),
    }
}

fn label_for_instance(id: &str) -> &str {
    match id {
        "pb" => "Phonebank #1",
        "pb2" => "Phonebank #2",
        "laptop" => "ROG Strix G16",
        "modem" => "Office Modem",
        "wall" => "Power & LAN Hub",
        "rack_server" => "Rack Server (5 Unit)",
        "rack_wall_box" => "Rack AC 16A Wall Box",
        other => other,
    }
}

pub fn spawn_dev_edit_ui(commands: &mut Commands) {
    // 1. Ujung kanan atas: Simpan (Ctrl+S) + Exit Edit Mode (merah) + info status
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(14.0),
                right: Val::Px(14.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: Val::Px(6.0),
                display: Display::None,
                ..default()
            },
            ZIndex(40),
            DevEditOverlayNode,
        ))
        .with_children(|parent| {
            parent
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(9.0)),
                            border: UiRect::all(Val::Px(1.5)),
                            ..default()
                        },
                        BorderColor(Color::srgb(0.45, 0.90, 0.62)),
                        BackgroundColor(Color::srgb(0.10, 0.54, 0.30)),
                        DevSaveBtn,
                    ))
                    .with_children(|btn| {
                        btn.spawn((
                            Text::new("Simpan (Ctrl+S)"),
                            TextFont {
                                font_size: 13.5,
                                ..default()
                            },
                            TextColor(Color::WHITE),
                        ));
                    });

                    row.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(16.0), Val::Px(9.0)),
                            border: UiRect::all(Val::Px(1.5)),
                            ..default()
                        },
                        BorderColor(Color::srgb(1.0, 0.55, 0.55)),
                        BackgroundColor(Color::srgb(0.84, 0.14, 0.18)),
                        DevExitEditBtn,
                    ))
                    .with_children(|btn| {
                        btn.spawn((
                            Text::new("Exit Edit Mode"),
                            TextFont {
                                font_size: 13.5,
                                ..default()
                            },
                            TextColor(Color::WHITE),
                        ));
                    });
                });

            parent
                .spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BorderColor(Color::srgba(0.95, 0.35, 0.35, 0.85)),
                    BackgroundColor(Color::srgba(0.08, 0.10, 0.14, 0.92)),
                ))
                .with_children(|badge| {
                    badge.spawn((
                        Text::new("EDIT MODE | Klik objek/port • Ctrl+Z Undo • Ctrl+S Simpan"),
                        TextFont {
                            font_size: 12.0,
                            ..default()
                        },
                        TextColor(Color::srgb(0.95, 0.97, 1.0)),
                        DevEditInfoText,
                    ));
                });
        });

    // 2. Modal Password Developer Mode (muncul setelah tekan P 10x)
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(0.0),
                bottom: Val::Px(0.0),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.06, 0.10, 0.68)),
            ZIndex(50),
            DevPasswordModalNode,
        ))
        .with_children(|backdrop| {
            backdrop
                .spawn((
                    Node {
                        width: Val::Px(360.0),
                        padding: UiRect::all(Val::Px(20.0)),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(10.0),
                        border: UiRect::all(Val::Px(1.5)),
                        ..default()
                    },
                    BorderColor(Color::srgb(0.28, 0.58, 0.92)),
                    BackgroundColor(Color::srgb(0.10, 0.13, 0.18)),
                ))
                .with_children(|card| {
                    card.spawn((
                        Text::new("Developer Edit Mode"),
                        TextFont {
                            font_size: 17.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                    card.spawn((
                        Text::new("Masukkan password untuk menggeser objek/port:"),
                        TextFont {
                            font_size: 12.5,
                            ..default()
                        },
                        TextColor(Color::srgb(0.75, 0.80, 0.88)),
                    ));
                    card.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BorderColor(Color::srgb(0.35, 0.45, 0.60)),
                        BackgroundColor(Color::srgb(0.05, 0.07, 0.10)),
                    ))
                    .with_children(|input_box| {
                        input_box.spawn((
                            Text::new("_"),
                            TextFont {
                                font_size: 14.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.45, 0.92, 0.65)),
                            DevPasswordInputText,
                        ));
                    });
                    card.spawn((
                        Text::new(""),
                        TextFont {
                            font_size: 12.0,
                            ..default()
                        },
                        TextColor(Color::srgb(1.0, 0.42, 0.42)),
                        DevPasswordErrorText,
                    ));
                    card.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::FlexEnd,
                        column_gap: Val::Px(8.0),
                        margin: UiRect::top(Val::Px(4.0)),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            Button,
                            Node {
                                padding: UiRect::axes(Val::Px(14.0), Val::Px(7.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.28, 0.32, 0.40)),
                            DevPasswordCancelBtn,
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new("Batal"),
                                TextFont {
                                    font_size: 13.0,
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));
                        });
                        row.spawn((
                            Button,
                            Node {
                                padding: UiRect::axes(Val::Px(16.0), Val::Px(7.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.12, 0.54, 0.88)),
                            DevPasswordSubmitBtn,
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new("Masuk"),
                                TextFont {
                                    font_size: 13.0,
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));
                        });
                    });
                });
        });
}

fn try_submit_password(dev: &mut DevEditState) {
    if dev.password_input == "admin.admin" {
        dev.active = true;
        dev.password_modal_open = false;
        dev.password_input.clear();
        dev.password_error = None;
        dev.p_press_count = 0;
    } else {
        dev.password_error = Some("Password salah!".into());
        dev.password_input.clear();
    }
}

pub fn dev_edit_trigger_and_modal_system(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut key_evr: EventReader<KeyboardInput>,
    mut dev: ResMut<DevEditState>,
    mut q_modal: Query<&mut Node, With<DevPasswordModalNode>>,
    mut q_input_txt: Query<&mut Text, (With<DevPasswordInputText>, Without<DevPasswordErrorText>)>,
    mut q_err_txt: Query<&mut Text, (With<DevPasswordErrorText>, Without<DevPasswordInputText>)>,
    q_submit: Query<&Interaction, (Changed<Interaction>, With<DevPasswordSubmitBtn>)>,
    q_cancel: Query<&Interaction, (Changed<Interaction>, With<DevPasswordCancelBtn>)>,
) {
    let now = time.elapsed_secs_f64();

    if !dev.password_modal_open && !dev.active {
        if keys.just_pressed(KeyCode::KeyP) {
            if now - dev.last_p_time > 3.5 {
                dev.p_press_count = 0;
            }
            dev.last_p_time = now;
            dev.p_press_count = dev.p_press_count.saturating_add(1);
            if dev.p_press_count >= 10 {
                dev.p_press_count = 0;
                dev.password_modal_open = true;
                dev.password_input.clear();
                dev.password_error = None;
                key_evr.clear();
            }
        } else {
            key_evr.clear();
        }
    } else if dev.password_modal_open {
        for ev in key_evr.read() {
            if ev.state != ButtonState::Pressed {
                continue;
            }
            match &ev.logical_key {
                Key::Enter => try_submit_password(&mut dev),
                Key::Escape => {
                    dev.password_modal_open = false;
                    dev.password_input.clear();
                    dev.password_error = None;
                }
                Key::Backspace => {
                    dev.password_input.pop();
                }
                Key::Character(s) => {
                    for ch in s.chars() {
                        if !ch.is_control() && dev.password_input.len() < 32 {
                            dev.password_input.push(ch);
                            dev.password_error = None;
                        }
                    }
                }
                _ => {}
            }
        }
        for inter in q_submit.iter() {
            if *inter == Interaction::Pressed {
                try_submit_password(&mut dev);
            }
        }
        for inter in q_cancel.iter() {
            if *inter == Interaction::Pressed {
                dev.password_modal_open = false;
                dev.password_input.clear();
                dev.password_error = None;
            }
        }
    } else {
        key_evr.clear();
    }

    if let Ok(mut modal_node) = q_modal.get_single_mut() {
        let want = if dev.password_modal_open {
            Display::Flex
        } else {
            Display::None
        };
        if modal_node.display != want {
            modal_node.display = want;
        }
    }
    if dev.password_modal_open {
        if let Ok(mut it) = q_input_txt.get_single_mut() {
            let masked = if dev.password_input.is_empty() {
                "_".to_string()
            } else {
                format!("{}_", "*".repeat(dev.password_input.len()))
            };
            if it.0 != masked {
                it.0 = masked;
            }
        }
        if let Ok(mut et) = q_err_txt.get_single_mut() {
            let err = dev.password_error.as_deref().unwrap_or("");
            if et.0 != err {
                et.0 = err.to_string();
            }
        }
    }
}

/// Simpan layout (data/scenes/default.json) dan override manifest/port (data/modules/...) persis seperti sc-studio.
pub fn save_all_like_studio<'a, 'b>(
    world: &mut CoreWorld,
    dev: &mut DevEditState,
    roots: impl Iterator<Item = (&'a ModuleVisualRoot, &'a Transform)> + Clone,
    sockets: impl Iterator<Item = &'b SocketVisual> + Clone,
    watcher: &mut HotReloadWatcher,
) {
    let mut obj_map: HashMap<String, (Vec3, f32, String)> = HashMap::new();
    let mut positions: HashMap<String, ([f32; 3], f32)> = HashMap::new();
    for (root, tr) in roots {
        let key = scene_key_for_root(root);
        let scale = tr.scale.x.max(0.01);
        positions.insert(key, (tr.translation.to_array(), scale));
        obj_map.insert(
            root.instance_id.clone(),
            (tr.translation, scale, root.manifest_id.clone()),
        );
    }

    #[cfg(target_arch = "wasm32")]
    {
        let _ = (&positions, &obj_map, &sockets);
        dev.ports_dirty.clear();
        dev.dirty = false;
        watcher.last_stamp = compute_modules_stamp();
        dev.status_banner = Some((
            "Web mode: perubahan hanya aktif di sesi ini (simpan ke disk hanya di desktop).".into(),
            3.2,
        ));
        return;
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
    // 1. Tulis data/scenes/default.json
    for data_dir in resolve_data_dirs() {
        let scene_path = data_dir.join("scenes").join("default.json");
        let mut root_val = std::fs::read_to_string(&scene_path)
            .ok()
            .and_then(|txt| serde_json::from_str::<serde_json::Value>(&txt).ok())
            .unwrap_or_else(|| serde_json::json!({ "objects": [] }));

        if let Some(arr) = root_val.get_mut("objects").and_then(|v| v.as_array_mut()) {
            let mut seen = Vec::new();
            for item in arr.iter_mut() {
                if let Some(id) = item.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()) {
                    if let Some((pos, scale)) = positions.get(&id) {
                        if let Some(obj) = item.as_object_mut() {
                            obj.insert("pos".into(), serde_json::json!([pos[0], pos[1], pos[2]]));
                            obj.insert("scale".into(), serde_json::json!(*scale));
                        }
                        seen.push(id);
                    }
                }
            }
            for (id, (pos, scale)) in &positions {
                if !seen.contains(id) {
                    arr.push(serde_json::json!({
                        "id": id,
                        "pos": [pos[0], pos[1], pos[2]],
                        "scale": *scale,
                        "visible": true
                    }));
                }
            }
        }

        if let Some(parent) = scene_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(pretty) = serde_json::to_string_pretty(&root_val) {
            let _ = std::fs::write(&scene_path, pretty);
        }
    }

    // 2. Simpan perubahan posisi port ke manifest override / paket bertanda-tangan jika ada port yang digeser
    let dirty_insts: Vec<String> = dev.ports_dirty.iter().cloned().collect();
    for inst_id in dirty_insts {
        let Some((root_pos, root_scale, manifest_id)) = obj_map.get(&inst_id).cloned() else {
            continue;
        };
        let Some(mut manifest) = world.manifests.get(&manifest_id).cloned() else {
            continue;
        };
        let mut changed = false;
        for sock in sockets.clone() {
            if sock.addr.instance_id == inst_id {
                let local = (sock.anchor_pos - root_pos) / root_scale;
                if let Some(pdef) = manifest.ports.iter_mut().find(|p| p.id == sock.addr.port_id) {
                    pdef.position = Some(local.to_array());
                    changed = true;
                }
            }
        }
        if !changed {
            continue;
        }
        manifest.offset = Some(root_pos.to_array());
        manifest.scale = Some(root_scale);
        world.register_manifest(manifest.clone());

        let Ok(manifest_json) = serde_json::to_string_pretty(&manifest) else {
            continue;
        };
        for data_dir in resolve_data_dirs() {
            let pkg_dir = data_dir
                .join("modules")
                .join(&manifest.id)
                .join(&manifest.version);
            let glb_path = pkg_dir.join("model.glb");
            if glb_path.is_file() {
                if let Ok(glb_bytes) = std::fs::read(&glb_path) {
                    let reg =
                        ModuleRegistry::new(&data_dir, b"dev-platform-signing-secret-2026".to_vec());
                    let _ = reg.publish(
                        &manifest_json,
                        &glb_bytes,
                        &world.catalog,
                        &AssetBudget::default(),
                    );
                }
            } else if std::fs::create_dir_all(&pkg_dir).is_ok() {
                let _ = std::fs::write(pkg_dir.join("manifest.json"), &manifest_json);
            }
        }
    }

    dev.ports_dirty.clear();
    dev.dirty = false;
    watcher.last_stamp = compute_modules_stamp();
    dev.status_banner = Some(("Tersimpan (default.json & manifest)!".into(), 2.8));
    }
}

pub fn dev_edit_ui_system(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut dev: ResMut<DevEditState>,
    mut world_res: ResMut<WorldRes>,
    mut watcher: ResMut<HotReloadWatcher>,
    mut q_overlay: Query<&mut Node, (With<DevEditOverlayNode>, Without<StatusPanelNode>)>,
    mut q_status_panel: Query<&mut Node, (With<StatusPanelNode>, Without<DevEditOverlayNode>)>,
    mut q_info: Query<&mut Text, With<DevEditInfoText>>,
    q_save_btn: Query<&Interaction, (Changed<Interaction>, With<DevSaveBtn>, Without<DevExitEditBtn>)>,
    q_exit_btn: Query<&Interaction, (Changed<Interaction>, With<DevExitEditBtn>, Without<DevSaveBtn>)>,
    q_roots: Query<(&ModuleVisualRoot, &Transform), Without<SocketVisual>>,
    q_sockets: Query<&SocketVisual, Without<ModuleVisualRoot>>,
) {
    let dt = time.delta_secs();
    if let Some((_, ref mut rem)) = dev.status_banner {
        *rem -= dt;
        if *rem <= 0.0 {
            dev.status_banner = None;
        }
    }

    if dev.active {
        let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
        let save_hotkey = ctrl && keys.just_pressed(KeyCode::KeyS);
        let save_clicked = q_save_btn.iter().any(|i| *i == Interaction::Pressed);
        if save_hotkey || save_clicked {
            let roots_snapshot: Vec<(&ModuleVisualRoot, &Transform)> = q_roots.iter().collect();
            let socks_snapshot: Vec<&SocketVisual> = q_sockets.iter().collect();
            save_all_like_studio(
                &mut world_res.0,
                &mut dev,
                roots_snapshot.into_iter(),
                socks_snapshot.into_iter(),
                &mut watcher,
            );
        }

        if q_exit_btn.iter().any(|i| *i == Interaction::Pressed) {
            if dev.dirty {
                let roots_snapshot: Vec<(&ModuleVisualRoot, &Transform)> = q_roots.iter().collect();
                let socks_snapshot: Vec<&SocketVisual> = q_sockets.iter().collect();
                save_all_like_studio(
                    &mut world_res.0,
                    &mut dev,
                    roots_snapshot.into_iter(),
                    socks_snapshot.into_iter(),
                    &mut watcher,
                );
            }
            dev.active = false;
            dev.selected = None;
            dev.drag_axis = None;
            dev.undo_stack.clear();
            dev.status_banner = None;
        }
    }

    if let Ok(mut overlay) = q_overlay.get_single_mut() {
        let want = if dev.active {
            Display::Flex
        } else {
            Display::None
        };
        if overlay.display != want {
            overlay.display = want;
        }
    }
    if let Ok(mut panel) = q_status_panel.get_single_mut() {
        let want = if dev.active {
            Display::None
        } else {
            Display::Flex
        };
        if panel.display != want {
            panel.display = want;
        }
    }

    if dev.active {
        if let Ok(mut txt) = q_info.get_single_mut() {
            let info = if let Some((ref msg, _)) = dev.status_banner {
                msg.clone()
            } else {
                match &dev.selected {
                    Some(EditTarget::Object(sel)) => {
                        let label = label_for_instance(sel);
                        if let Some((_, tr)) = q_roots.iter().find(|(r, _)| &r.instance_id == sel) {
                            format!(
                                "EDIT OBJEK: {} ({:.2}, {:.2}, {:.2}) | Ctrl+Z Undo ({})",
                                label,
                                tr.translation.x,
                                tr.translation.y,
                                tr.translation.z,
                                dev.undo_stack.len()
                            )
                        } else {
                            format!("EDIT OBJEK: {}", label)
                        }
                    }
                    Some(EditTarget::Port(addr)) => {
                        if let Some(sock) = q_sockets.iter().find(|s| &s.addr == addr) {
                            format!(
                                "EDIT PORT: {}:{} ({:.3}, {:.3}, {:.3}) | Ctrl+Z Undo ({})",
                                label_for_instance(&addr.instance_id),
                                addr.port_id,
                                sock.anchor_pos.x,
                                sock.anchor_pos.y,
                                sock.anchor_pos.z,
                                dev.undo_stack.len()
                            )
                        } else {
                            format!("EDIT PORT: {}:{}", addr.instance_id, addr.port_id)
                        }
                    }
                    None => {
                        "EDIT MODE | Klik objek besar (geser semua) atau klik port | Ctrl+Z Undo"
                            .to_string()
                    }
                }
            };
            if txt.0 != info {
                txt.0 = info;
            }
        }
    }
}

fn closest_dist_ray_segment(ray: Ray3d, seg_a: Vec3, seg_b: Vec3) -> (f32, f32) {
    let u = *ray.direction;
    let v = seg_b - seg_a;
    let w = ray.origin - seg_a;
    let a = u.dot(u);
    let b = u.dot(v);
    let c = v.dot(v);
    let d = u.dot(w);
    let e = v.dot(w);
    let denom = a * c - b * b;
    let (mut sc, mut tc) = if denom.abs() < 1e-6 {
        (0.0, if c > 1e-6 { e / c } else { 0.0 })
    } else {
        ((b * e - c * d) / denom, (a * e - b * d) / denom)
    };
    sc = sc.max(0.0);
    tc = tc.clamp(0.0, 1.0);
    let pa = ray.origin + u * sc;
    let pb = seg_a + v * tc;
    (pa.distance(pb), tc)
}

fn ray_axis_param(ray: Ray3d, origin: Vec3, axis_dir: Vec3) -> f32 {
    let u = *ray.direction;
    let v = axis_dir.normalize_or(Vec3::X);
    let w = ray.origin - origin;
    let a = u.dot(u);
    let b = u.dot(v);
    let c = v.dot(v);
    let d = u.dot(w);
    let e = v.dot(w);
    let denom = a * c - b * b;
    if denom.abs() < 1e-6 {
        0.0
    } else {
        (a * e - b * d) / denom
    }
}

fn move_object_by_delta(
    inst_id: &str,
    delta: Vec3,
    q_roots: &mut Query<(&ModuleVisualRoot, &mut Transform)>,
    q_focus: &mut Query<(&mut SceneFocusTarget, Option<&ModuleVisualRoot>), Without<SocketVisual>>,
    q_sockets: &mut Query<
        (&mut SocketVisual, &mut Transform),
        (Without<ModuleVisualRoot>, Without<SocketLedVisual>),
    >,
    q_leds: &mut Query<
        (&SocketLedVisual, &mut Transform),
        (Without<ModuleVisualRoot>, Without<SocketVisual>),
    >,
) {
    for (root, mut tr) in q_roots.iter_mut() {
        if root.instance_id == inst_id {
            tr.translation += delta;
        }
    }
    for (mut ft, mr) in q_focus.iter_mut() {
        if mr.is_some_and(|r| r.instance_id == inst_id) {
            ft.center += delta;
        }
    }
    for (mut sock, mut tr) in q_sockets.iter_mut() {
        if sock.addr.instance_id == inst_id {
            sock.anchor_pos += delta;
            tr.translation += delta;
        }
    }
    for (led, mut tr) in q_leds.iter_mut() {
        if led.instance_id == inst_id {
            tr.translation += delta;
        }
    }
}

fn move_port_by_delta(
    addr: &PortAddr,
    delta: Vec3,
    q_sockets: &mut Query<
        (&mut SocketVisual, &mut Transform),
        (Without<ModuleVisualRoot>, Without<SocketLedVisual>),
    >,
    q_leds: &mut Query<
        (&SocketLedVisual, &mut Transform),
        (Without<ModuleVisualRoot>, Without<SocketVisual>),
    >,
) {
    for (mut sock, mut tr) in q_sockets.iter_mut() {
        if &sock.addr == addr {
            sock.anchor_pos += delta;
            tr.translation += delta;
        }
    }
    for (led, mut tr) in q_leds.iter_mut() {
        if led.instance_id == addr.instance_id && led.port_id == addr.port_id {
            tr.translation += delta;
        }
    }
}

pub fn dev_edit_interaction_and_gizmo_system(
    keys: Res<ButtonInput<KeyCode>>,
    mouse_btn: Res<ButtonInput<MouseButton>>,
    q_window: Query<&Window>,
    q_cam: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut dev: ResMut<DevEditState>,
    q_btns: Query<&Interaction, Or<(With<DevExitEditBtn>, With<DevSaveBtn>)>>,
    mut q_roots: Query<(&ModuleVisualRoot, &mut Transform)>,
    mut q_focus: Query<(&mut SceneFocusTarget, Option<&ModuleVisualRoot>), Without<SocketVisual>>,
    mut q_sockets: Query<
        (&mut SocketVisual, &mut Transform),
        (Without<ModuleVisualRoot>, Without<SocketLedVisual>),
    >,
    mut q_leds: Query<
        (&SocketLedVisual, &mut Transform),
        (Without<ModuleVisualRoot>, Without<SocketVisual>),
    >,
    mut gizmos: Gizmos,
) {
    if !dev.active {
        return;
    }

    // 1. Ctrl + Z Undo
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    if ctrl && keys.just_pressed(KeyCode::KeyZ) && dev.drag_axis.is_none() {
        if let Some(act) = dev.undo_stack.pop() {
            match act {
                EditAction::MoveObject {
                    instance_id,
                    old_pos,
                    ..
                } => {
                    if let Some((_, tr)) = q_roots.iter().find(|(r, _)| r.instance_id == instance_id)
                    {
                        let delta = old_pos - tr.translation;
                        move_object_by_delta(
                            &instance_id,
                            delta,
                            &mut q_roots,
                            &mut q_focus,
                            &mut q_sockets,
                            &mut q_leds,
                        );
                        dev.selected = Some(EditTarget::Object(instance_id));
                        dev.dirty = true;
                        dev.status_banner = Some(("Undo geser objek".into(), 1.8));
                    }
                }
                EditAction::MovePort {
                    addr,
                    old_anchor_pos,
                    ..
                } => {
                    if let Some((sock, _)) = q_sockets.iter().find(|(s, _)| s.addr == addr) {
                        let delta = old_anchor_pos - sock.anchor_pos;
                        move_port_by_delta(&addr, delta, &mut q_sockets, &mut q_leds);
                        dev.ports_dirty.insert(addr.instance_id.clone());
                        dev.selected = Some(EditTarget::Port(addr));
                        dev.dirty = true;
                        dev.status_banner = Some(("Undo geser port".into(), 1.8));
                    }
                }
            }
        }
    }

    let over_ui = q_btns.iter().any(|i| *i != Interaction::None);

    let Ok(window) = q_window.get_single() else {
        return;
    };
    let Ok((camera, cam_gt)) = q_cam.get_single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let Ok(ray) = camera.viewport_to_world(cam_gt, cursor) else {
        return;
    };

    // Hitung gizmo center target terpilih (Objek Besar atau Port tertentu)
    let selected_info: Option<(Vec3, f32)> = match &dev.selected {
        Some(EditTarget::Object(sel)) => {
            let center = q_focus
                .iter()
                .find(|(_, mr)| mr.is_some_and(|r| &r.instance_id == sel))
                .map(|(ft, _)| ft.center)
                .or_else(|| {
                    q_roots
                        .iter()
                        .find(|(r, _)| &r.instance_id == sel)
                        .map(|(_, tr)| tr.translation + Vec3::new(0.0, 0.08, 0.0))
                });
            center.map(|c| (c, 0.24))
        }
        Some(EditTarget::Port(addr)) => q_sockets
            .iter()
            .find(|(s, _)| &s.addr == addr)
            .map(|(s, _)| (s.anchor_pos, 0.14)),
        None => None,
    };

    if mouse_btn.just_pressed(MouseButton::Left) && !over_ui && cursor.y < window.height() - 64.0 {
        let mut started_axis = false;
        if let (Some(target), Some((gc, axis_len))) = (&dev.selected, selected_info) {
            let axes = [
                (GizmoAxis::X, gc + Vec3::X * axis_len, Vec3::X),
                (GizmoAxis::Y, gc + Vec3::Y * axis_len, Vec3::Y),
                (GizmoAxis::Z, gc + Vec3::Z * axis_len, Vec3::Z),
            ];
            let mut best_ax: Option<(GizmoAxis, Vec3, f32)> = None;
            for (ax, end, dir) in axes {
                let (dist, _) = closest_dist_ray_segment(ray, gc, end);
                if dist < 0.025 && best_ax.is_none_or(|(_, _, bd)| dist < bd) {
                    best_ax = Some((ax, dir, dist));
                }
            }
            if let Some((ax, dir, _)) = best_ax {
                let base_pos = match target {
                    EditTarget::Object(sel) => q_roots
                        .iter()
                        .find(|(r, _)| &r.instance_id == sel)
                        .map(|(_, tr)| tr.translation),
                    EditTarget::Port(addr) => q_sockets
                        .iter()
                        .find(|(s, _)| &s.addr == addr)
                        .map(|(s, _)| s.anchor_pos),
                };
                if let Some(p) = base_pos {
                    dev.drag_axis = Some(ax);
                    dev.drag_start_pos = p;
                    dev.drag_last_pos = p;
                    let t_ax = ray_axis_param(ray, gc, dir);
                    dev.drag_start_world = gc + dir * t_ax;
                    started_axis = true;
                }
            }
        }

        if !started_axis {
            // Prioritas 2: Cek klik langsung pada port tertentu (radius 3.4 cm)
            let mut best_port: Option<(f32, PortAddr, Vec3)> = None;
            for (sock, _) in q_sockets.iter() {
                let proj = (sock.anchor_pos - ray.origin).dot(*ray.direction);
                if proj > 0.0 {
                    let dist = (ray.origin + *ray.direction * proj).distance(sock.anchor_pos);
                    if dist < 0.034 && best_port.as_ref().is_none_or(|(bp, _, _)| proj < *bp) {
                        best_port = Some((proj, sock.addr.clone(), sock.anchor_pos));
                    }
                }
            }

            if let Some((_, addr, pos)) = best_port {
                dev.selected = Some(EditTarget::Port(addr));
                dev.drag_axis = Some(GizmoAxis::PlaneXZ);
                dev.drag_start_pos = pos;
                dev.drag_last_pos = pos;
                dev.drag_plane_origin = pos;
                dev.drag_plane_normal = Vec3::Y;
                let denom = ray.direction.dot(Vec3::Y);
                if denom.abs() > 1e-4 {
                    let t = (pos.y - ray.origin.y) / denom;
                    if t > 0.0 {
                        dev.drag_start_world = ray.origin + *ray.direction * t;
                    }
                }
            } else {
                // Prioritas 3: Klik objek besar (geser semua)
                let mut best_obj: Option<(f32, String, Vec3, Vec3)> = None;
                for (root, tr) in q_roots.iter() {
                    let (center, radius) = q_focus
                        .iter()
                        .find(|(_, mr)| mr.is_some_and(|r| r.instance_id == root.instance_id))
                        .map(|(ft, _)| (ft.center, ft.radius.max(0.14)))
                        .unwrap_or((tr.translation + Vec3::new(0.0, 0.06, 0.0), 0.18));
                    let proj = (center - ray.origin).dot(*ray.direction);
                    if proj > 0.0 {
                        let closest = ray.origin + *ray.direction * proj;
                        if closest.distance(center) <= radius * 1.15
                            && best_obj.as_ref().is_none_or(|(bd, _, _, _)| proj < *bd)
                        {
                            best_obj = Some((proj, root.instance_id.clone(), tr.translation, center));
                        }
                    }
                }

                if let Some((_, inst_id, root_pos, center)) = best_obj {
                    dev.selected = Some(EditTarget::Object(inst_id));
                    dev.drag_axis = Some(GizmoAxis::PlaneXZ);
                    dev.drag_start_pos = root_pos;
                    dev.drag_last_pos = root_pos;
                    dev.drag_plane_origin = center;
                    dev.drag_plane_normal = Vec3::Y;
                    let denom = ray.direction.dot(Vec3::Y);
                    if denom.abs() > 1e-4 {
                        let t = (center.y - ray.origin.y) / denom;
                        if t > 0.0 {
                            dev.drag_start_world = ray.origin + *ray.direction * t;
                        }
                    }
                } else {
                    dev.selected = None;
                    dev.drag_axis = None;
                }
            }
        }
    }

    if let (Some(target), Some(axis)) = (dev.selected.clone(), dev.drag_axis) {
        if mouse_btn.pressed(MouseButton::Left) {
            let new_pos_opt = match axis {
                GizmoAxis::X | GizmoAxis::Y | GizmoAxis::Z => {
                    let dir = match axis {
                        GizmoAxis::X => Vec3::X,
                        GizmoAxis::Y => Vec3::Y,
                        _ => Vec3::Z,
                    };
                    let origin = selected_info.map(|(c, _)| c).unwrap_or(dev.drag_start_pos);
                    let t_now = ray_axis_param(ray, origin, dir);
                    let world_now = origin + dir * t_now;
                    let delta_ax = (world_now - dev.drag_start_world).dot(dir);
                    Some(dev.drag_start_pos + dir * delta_ax)
                }
                GizmoAxis::PlaneXZ => {
                    let denom = ray.direction.dot(dev.drag_plane_normal);
                    if denom.abs() > 1e-4 {
                        let t = (dev.drag_plane_origin - ray.origin).dot(dev.drag_plane_normal) / denom;
                        if t > 0.0 {
                            let hit = ray.origin + *ray.direction * t;
                            let dx = hit.x - dev.drag_start_world.x;
                            let dz = hit.z - dev.drag_start_world.z;
                            Some(Vec3::new(
                                (dev.drag_start_pos.x + dx).clamp(-1.4, 1.4),
                                dev.drag_start_pos.y,
                                (dev.drag_start_pos.z + dz).clamp(-0.9, 0.9),
                            ))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
            };

            if let Some(mut new_pos) = new_pos_opt {
                new_pos.y = new_pos.y.clamp(-0.05, 0.65);
                match target {
                    EditTarget::Object(ref inst_id) => {
                        let delta = new_pos - dev.drag_last_pos;
                        if delta.length_squared() > 1e-8 {
                            move_object_by_delta(
                                inst_id,
                                delta,
                                &mut q_roots,
                                &mut q_focus,
                                &mut q_sockets,
                                &mut q_leds,
                            );
                            dev.drag_last_pos = new_pos;
                            dev.dirty = true;
                        }
                    }
                    EditTarget::Port(ref addr) => {
                        let delta = new_pos - dev.drag_last_pos;
                        if delta.length_squared() > 1e-8 {
                            move_port_by_delta(addr, delta, &mut q_sockets, &mut q_leds);
                            dev.drag_last_pos = new_pos;
                            dev.ports_dirty.insert(addr.instance_id.clone());
                            dev.dirty = true;
                        }
                    }
                }
            }
        } else if mouse_btn.just_released(MouseButton::Left) {
            if dev.drag_last_pos.distance_squared(dev.drag_start_pos) > 1e-7 {
                let action = match target {
                    EditTarget::Object(instance_id) => EditAction::MoveObject {
                        instance_id,
                        old_pos: dev.drag_start_pos,
                        new_pos: dev.drag_last_pos,
                    },
                    EditTarget::Port(addr) => EditAction::MovePort {
                        addr,
                        old_anchor_pos: dev.drag_start_pos,
                        new_anchor_pos: dev.drag_last_pos,
                    },
                };
                if dev.undo_stack.len() >= 64 {
                    dev.undo_stack.remove(0);
                }
                dev.undo_stack.push(action);
            }
            dev.drag_axis = None;
        }
    }

    // Gambar penanda port yang bisa diklik di Edit Mode
    for (sock, _) in q_sockets.iter() {
        let is_port_sel = matches!(&dev.selected, Some(EditTarget::Port(a)) if a == &sock.addr);
        let col = if is_port_sel {
            Color::srgb(1.0, 0.90, 0.15)
        } else {
            Color::srgba(1.0, 0.55, 0.15, 0.85)
        };
        gizmos.circle(
            Isometry3d::new(sock.anchor_pos, Quat::from_rotation_arc(Vec3::Z, sock.anchor_normal)),
            if is_port_sel { 0.022 } else { 0.013 },
            col,
        );
    }

    // Gambar Gizmo XYZ & Wireframe Box pada target terpilih
    if let (Some(target), Some((gc, len))) = (&dev.selected, selected_info) {
        if let EditTarget::Object(sel) = target {
            let radius = q_focus
                .iter()
                .find(|(_, mr)| mr.is_some_and(|r| &r.instance_id == sel))
                .map(|(ft, _)| ft.radius)
                .unwrap_or(0.18);
            gizmos.cuboid(
                Transform::from_translation(gc).with_scale(Vec3::splat(radius * 1.65)),
                Color::srgba(0.25, 0.78, 1.0, 0.85),
            );
        }

        let x_col = if dev.drag_axis == Some(GizmoAxis::X) {
            Color::srgb(1.0, 0.95, 0.2)
        } else {
            Color::srgb(0.95, 0.22, 0.22)
        };
        let y_col = if dev.drag_axis == Some(GizmoAxis::Y) {
            Color::srgb(1.0, 0.95, 0.2)
        } else {
            Color::srgb(0.22, 0.92, 0.35)
        };
        let z_col = if dev.drag_axis == Some(GizmoAxis::Z) {
            Color::srgb(1.0, 0.95, 0.2)
        } else {
            Color::srgb(0.25, 0.55, 1.0)
        };

        gizmos.line(gc, gc + Vec3::X * len, x_col);
        gizmos.circle(
            Isometry3d::new(gc + Vec3::X * len, Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
            0.014,
            x_col,
        );
        gizmos.line(gc, gc + Vec3::Y * len, y_col);
        gizmos.circle(
            Isometry3d::new(gc + Vec3::Y * len, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            0.014,
            y_col,
        );
        gizmos.line(gc, gc + Vec3::Z * len, z_col);
        gizmos.circle(Isometry3d::new(gc + Vec3::Z * len, Quat::IDENTITY), 0.014, z_col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_validation_accepts_only_admin_admin() {
        let mut dev = DevEditState {
            password_modal_open: true,
            password_input: "wrong".into(),
            ..default()
        };
        try_submit_password(&mut dev);
        assert!(!dev.active);
        assert!(dev.password_modal_open);
        assert!(dev.password_error.is_some());

        dev.password_input = "admin.admin".into();
        try_submit_password(&mut dev);
        assert!(dev.active);
        assert!(!dev.password_modal_open);
        assert!(dev.password_error.is_none());
    }

    #[test]
    fn undo_stack_records_and_pops_object_and_port_moves() {
        let mut dev = DevEditState::default();
        dev.undo_stack.push(EditAction::MoveObject {
            instance_id: "pb2".into(),
            old_pos: Vec3::new(0.5, 0.0, 0.0),
            new_pos: Vec3::new(0.7, 0.0, 0.1),
        });
        dev.undo_stack.push(EditAction::MovePort {
            addr: PortAddr::new("pb2", "ac_in"),
            old_anchor_pos: Vec3::new(0.5, 0.04, -0.1),
            new_anchor_pos: Vec3::new(0.52, 0.04, -0.1),
        });
        assert_eq!(dev.undo_stack.len(), 2);
        assert!(matches!(dev.undo_stack.pop(), Some(EditAction::MovePort { .. })));
        assert!(matches!(dev.undo_stack.pop(), Some(EditAction::MoveObject { .. })));
    }
}
