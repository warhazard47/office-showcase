// hud_ui.rs — HUD ringkas untuk Showcase (Bevy 0.15 + bevy_egui, egui 0.29)
// Kontrol: tombol H = sembunyikan/tampilkan semua UI.

use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use sc_core::PortState;

use crate::{
    battery_box, connector_registry, dev_edit, laptop_state, perform_auto_wire,
    perform_toggle_power, perform_unplug_all, rack_server, ConsoleStates, FpsOverlayState,
    GraphicsQuality, InspectModeRes, OrbitCam, UiVisibilityState, WorldRes,
};

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = openPanduanModal)]
    fn open_panduan_modal();
    #[wasm_bindgen(js_name = switchAppMode)]
    fn switch_app_mode(to_lite: bool);
}

fn open_panduan_page(ctx: &egui::Context) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = ctx;
        open_panduan_modal();
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        ctx.open_url(egui::OpenUrl::new_tab("panduan-kontrol.html"));
    }
}

#[derive(Resource, Default)]
pub struct UiState {
    pub hidden: bool,
    pub pointer_over_ui: bool,
}

fn chip(ui: &mut egui::Ui, name: &str, color: egui::Color32) {
    egui::Frame::none()
        .fill(egui::Color32::from_rgb(230, 242, 251))
        .rounding(99.0)
        .inner_margin(egui::Margin::symmetric(8.0, 1.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, color);
                ui.label(name);
            });
        });
}

fn unit_status_text(
    world: &sc_core::CoreWorld,
    console_states: &ConsoleStates,
    id: &str,
) -> (&'static str, i64) {
    let ac = world.port_state(id, "ac_in") == Some(PortState::LinkUp);
    let st = console_states.units.get(id).cloned().unwrap_or_default();
    let phase = if !ac {
        "NO AC"
    } else if !st.console_on {
        "OFF"
    } else if st.power_off_timer.is_some() {
        "SHUTTING DOWN..."
    } else if st.wake_timer.is_some() {
        "WAKING..."
    } else if st.display_off {
        "DISP OFF"
    } else if st.phones_on {
        "PHONES ON"
    } else if st.woken {
        "BLUE LED (READY)"
    } else {
        "STANDBY"
    };
    (phase, st.connected)
}

pub fn hud_ui(
    mut contexts: EguiContexts,
    keys: Res<ButtonInput<KeyCode>>,
    mut st: ResMut<UiState>,
    dev_edit_state: Res<dev_edit::DevEditState>,
    mut world_res: ResMut<WorldRes>,
    mut console_states: ResMut<ConsoleStates>,
    laptop_st: Res<laptop_state::LaptopState>,
    rack_st: Res<rack_server::RackServerState>,
    mut orbit: ResMut<OrbitCam>,
    mut inspect: ResMut<InspectModeRes>,
    mut fps_state: ResMut<FpsOverlayState>,
    mut ui_vis: ResMut<UiVisibilityState>,
    mut quality: ResMut<GraphicsQuality>,
    version: Res<crate::AppVersionMode>,
    diagnostics: Res<DiagnosticsStore>,
) {
    if !dev_edit_state.password_modal_open
        && !dev_edit_state.active
        && keys.just_pressed(KeyCode::KeyH)
    {
        st.hidden = !st.hidden;
    }

    let Some(ctx) = contexts.try_ctx_mut() else {
        st.pointer_over_ui = false;
        return;
    };

    if st.hidden {
        st.pointer_over_ui = false;
        return;
    }

    let frame = egui::Frame::window(&ctx.style())
        .fill(egui::Color32::from_rgba_unmultiplied(245, 250, 255, 215))
        .rounding(10.0);

    // 1) Info & kontrol — kiri atas, default tertutup
    let ac_up = world_res.0.port_state("pb", "ac_in") == Some(PortState::LinkUp);
    let lan_up = world_res.0.port_state("pb", "lan") == Some(PortState::LinkUp);
    let ac_conn = world_res
        .0
        .instances
        .get("wall")
        .and_then(|w| w.ports.get("ac_out"))
        .map(|p| p.connector.as_str())
        .unwrap_or("ac_tactical");
    let lan_conn = world_res
        .0
        .instances
        .get("pb")
        .and_then(|p| p.ports.get("lan"))
        .map(|p| p.connector.as_str())
        .unwrap_or("rj45");
    let ac_type_lbl = connector_registry::lookup_connector(ac_conn).label;
    let lan_type_lbl = connector_registry::lookup_connector(lan_conn).label;

    egui::Window::new("Info & Kontrol")
        .anchor(egui::Align2::LEFT_TOP, [10.0, 10.0])
        .default_open(false)
        .resizable(false)
        .frame(frame.clone())
        .show(ctx, |ui| {
            ui.label(format!(
                "Kabel Power ({}): {}\nKabel ({}): {}",
                ac_type_lbl,
                if ac_up { "Terpasang" } else { "Terputus" },
                lan_type_lbl,
                if lan_up { "Terhubung" } else { "Terputus" },
            ));
            ui.separator();
            ui.label(
                "Orbit: Klik Kanan\n\
                 Geser: Tengah / Shift+Kanan\n\
                 Zoom: Scroll\n\
                 Drag Kiri: Colok/Cabut Kabel\n\
                 H: Sembunyikan UI",
            );
            if ui.button("Buka Panduan Lengkap").clicked() {
                open_panduan_page(ui.ctx());
            }
        });

    // 2) Status — kanan atas, chip berwarna + detail bisa dilipat (sembunyi saat Dev Edit aktif)
    if !dev_edit_state.active {
        let ok = egui::Color32::from_rgb(22, 163, 74);
        let warn = egui::Color32::from_rgb(245, 158, 11);
        let off = egui::Color32::from_gray(156);

        let (pb1_phase, pb1_conn) = unit_status_text(&world_res.0, &console_states, "pb");
        let (pb2_phase, pb2_conn) = unit_status_text(&world_res.0, &console_states, "pb2");
        let chip_col_for_unit = |phase: &str| match phase {
            "NO AC" | "OFF" => off,
            "STANDBY" | "WAKING..." | "SHUTTING DOWN..." | "DISP OFF" => warn,
            _ => ok,
        };

        let laptop_status = match laptop_st.phase {
            laptop_state::LaptopPhase::OffBatteryLow => {
                if laptop_state::laptop_has_dc_power(&world_res.0) {
                    "ADAPTER OK (OFF)".to_string()
                } else {
                    "BATTERY LOW".to_string()
                }
            }
            laptop_state::LaptopPhase::LowBatteryFlash(_) => "BATTERY LOW!".to_string(),
            laptop_state::LaptopPhase::BootLoading(rem) => format!("LOADING {:.1}s", rem.max(0.0)),
            laptop_state::LaptopPhase::NoConnection => "NO CONNECTION".to_string(),
            laptop_state::LaptopPhase::OnlineReady => "ONLINE (LAN OK)".to_string(),
        };
        let laptop_col = match laptop_st.phase {
            laptop_state::LaptopPhase::OnlineReady => ok,
            laptop_state::LaptopPhase::BootLoading(_) | laptop_state::LaptopPhase::NoConnection => {
                warn
            }
            _ => {
                if laptop_state::laptop_has_dc_power(&world_res.0) {
                    warn
                } else {
                    off
                }
            }
        };

        let rack_on_cnt = rack_server::RACK_DEVICE_IDS
            .iter()
            .filter(|id| {
                world_res.0.port_state(id, "ac_in") == Some(PortState::LinkUp)
                    && console_states.units.get(**id).is_some_and(|s| s.console_on)
            })
            .count();
        let rack_col = if rack_on_cnt > 0 { ok } else { off };
        let door_lbl = format!(
            "Kaca:{} Blkg:{}",
            if rack_st.front_door_open() {
                "Buka"
            } else {
                "Tutup"
            },
            if rack_st.rear_door_open() {
                "Buka"
            } else {
                "Tutup"
            }
        );

        let bat_ac = world_res.0.port_state("battery_box", "ac_in") == Some(PortState::LinkUp);
        let bat_lan = world_res.0.port_state("battery_box", "lan") == Some(PortState::LinkUp);
        let bat_status = match (bat_ac, bat_lan) {
            (true, true) => "AC+LAN (LED Flicker)",
            (true, false) => "AC ON (LED Flicker) | LAN OFF",
            (false, true) => "NO AC | LAN OK",
            (false, false) => "NO AC",
        };
        let bat_col = if bat_ac {
            ok
        } else if bat_lan {
            warn
        } else {
            off
        };

        egui::Window::new("COMMANDR Status")
            .anchor(egui::Align2::RIGHT_TOP, [-10.0, 10.0])
            .default_open(true)
            .resizable(false)
            .frame(frame.clone())
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    chip(ui, "PB#1", chip_col_for_unit(pb1_phase));
                    chip(ui, "PB#2", chip_col_for_unit(pb2_phase));
                    chip(ui, "Laptop", laptop_col);
                    chip(ui, &format!("Rack {}/5", rack_on_cnt), rack_col);
                    chip(ui, "BatBox", bat_col);
                });

                if fps_state.visible {
                    let fps = diagnostics
                        .get(&FrameTimeDiagnosticsPlugin::FPS)
                        .and_then(|d| d.smoothed())
                        .unwrap_or(0.0);
                    let ms = diagnostics
                        .get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)
                        .and_then(|d| d.smoothed())
                        .unwrap_or(0.0);
                    ui.label(format!("FPS: {:.0} ({:.1} ms)", fps, ms));
                }

                egui::CollapsingHeader::new("Detail")
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.label(format!("PB#1: {} | Conn: {}", pb1_phase, pb1_conn));
                        ui.label(format!("PB#2: {} | Conn: {}", pb2_phase, pb2_conn));
                        ui.label(format!("Laptop: {}", laptop_status));
                        ui.label(format!("Rack: {}/5 ON ({})", rack_on_cnt, door_lbl));
                        ui.label(format!("BatBox: {}", bat_status));
                        if let Some((ref m, _)) = rack_st.hint_banner {
                            ui.colored_label(egui::Color32::from_rgb(180, 83, 9), m);
                        }
                    });
            });
    }

    // 3) Dock bawah — 1 baris, memudar saat kursor jauh dari bawah
    let near = ctx
        .pointer_hover_pos()
        .is_some_and(|p| p.y > ctx.screen_rect().bottom() - 120.0);
    let alpha = ctx.animate_value_with_time(
        egui::Id::new("dock_alpha"),
        if near { 1.0 } else { 0.65 },
        0.2,
    );

    let presets = [
        ("Isometric", Vec3::new(0.42, -0.06, 0.02), 2.18, 0.16, 0.36),
        ("Ruang Kantor", Vec3::new(0.45, -0.05, 0.02), 2.95, 0.36, 0.34),
        ("Tampak Atas", Vec3::new(0.0, 0.05, -0.02), 1.40, 0.0, 1.44),
        ("Phonebank #1", Vec3::new(-0.34, 0.08, -0.08), 0.46, 0.12, 0.62),
        ("Phonebank #2", Vec3::new(0.34, 0.08, -0.08), 0.46, -0.12, 0.62),
        ("ROG Strix G16", Vec3::new(0.0, 0.11, 0.30), 0.50, 0.0, 0.36),
        ("Modem & Hub", Vec3::new(-0.06, 0.06, -0.34), 0.72, 0.15, 0.48),
        (
            "Rack Server",
            rack_server::RACK_DEFAULT_POS + Vec3::new(0.08, 0.60, 0.0),
            1.75,
            0.28,
            0.22,
        ),
        (
            "Battery Box",
            battery_box::BATTERY_BOX_POS + Vec3::new(0.18, 0.16, 0.0),
            0.92,
            0.42,
            0.34,
        ),
    ];

    egui::Area::new(egui::Id::new("dock"))
        .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -10.0])
        .show(ctx, |ui| {
            ui.set_opacity(alpha);
            frame.show(ui, |ui| {
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("cam_presets")
                            .selected_text("Kamera")
                            .show_ui(ui, |ui| {
                                for (name, target, distance, yaw, pitch) in presets {
                                    if ui.selectable_label(false, name).clicked() {
                                        inspect.active = false;
                                        inspect.saved_cam = None;
                                        orbit.target = target;
                                        orbit.distance = distance;
                                        orbit.yaw = yaw;
                                        orbit.pitch = pitch;
                                    }
                                }
                            });
                        ui.separator();
                        if ui.button("Auto-Wire").clicked() {
                            perform_auto_wire(&mut world_res.0, &mut console_states);
                        }
                        if ui.button("Cabut Semua").clicked() {
                            perform_unplug_all(&mut world_res.0);
                        }
                        if ui.button("Power").clicked() {
                            perform_toggle_power(&mut world_res.0, &mut console_states);
                        }
                        if ui.selectable_label(fps_state.visible, "FPS").clicked() {
                            fps_state.visible = !fps_state.visible;
                        }
                        if ui.selectable_label(ui_vis.show_labels, "Lid").clicked() {
                            ui_vis.show_labels = !ui_vis.show_labels;
                        }
                        if ui.button("Panduan").clicked() {
                            open_panduan_page(ui.ctx());
                        }
                        let q_lbl = if quality.low_power {
                            "Grafis: Ringan"
                        } else {
                            "Grafis: Normal"
                        };
                        if ui.selectable_label(!quality.low_power, q_lbl).clicked() {
                            quality.low_power = !quality.low_power;
                        }
                        let v_lbl = if version.is_lite {
                            "Versi: Lite"
                        } else {
                            "Versi: HD"
                        };
                        if ui.selectable_label(version.is_lite, v_lbl).clicked() {
                            #[cfg(target_arch = "wasm32")]
                            switch_app_mode(!version.is_lite);
                        }
                    });
                });
            });
        });

    st.pointer_over_ui = ctx.is_pointer_over_area() || ctx.wants_pointer_input();
}
