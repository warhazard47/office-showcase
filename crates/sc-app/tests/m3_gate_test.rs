use sc_core::{eval_expr, CoreWorld, ExprValue, PortAddr, RenderEffect, VerletCable};
use sc_schema::{default_catalog_2026_11, validate_manifest_str};

fn setup_m3_world() -> CoreWorld {
    let cat = default_catalog_2026_11();
    let mut w = CoreWorld::new(cat.clone());

    let pb_m = validate_manifest_str(
        include_str!("../../../examples/phonebank_commandr.manifest.json"),
        &cat,
    )
    .unwrap();
    let pc_m = validate_manifest_str(
        include_str!("../../../examples/mini_pc.manifest.json"),
        &cat,
    )
    .unwrap();
    let wall_m = validate_manifest_str(
        include_str!("../../../examples/wall_outlet.manifest.json"),
        &cat,
    )
    .unwrap();
    let cable_ac_m = validate_manifest_str(
        include_str!("../../../examples/cable_ac_tactical.manifest.json"),
        &cat,
    )
    .unwrap();

    let mut cable_usb_m = cable_ac_m.clone();
    cable_usb_m.id = "cable_usb_a".into();
    for e in &mut cable_usb_m.ends {
        e.connector = "usb_a".into();
    }

    let mut cable_lan_m = cable_ac_m.clone();
    cable_lan_m.id = "cable_rj45".into();
    for e in &mut cable_lan_m.ends {
        e.connector = "rj45".into();
    }

    w.register_manifest(pb_m);
    w.register_manifest(pc_m);
    w.register_manifest(wall_m);
    w.register_manifest(cable_ac_m);
    w.register_manifest(cable_usb_m);
    w.register_manifest(cable_lan_m);

    w.spawn("wall", "wall_outlet").unwrap();
    w.spawn("pb", "phonebank_commandr").unwrap();
    w.spawn("pc", "mini_pc").unwrap();
    w.spawn("c_ac", "cable_ac_tactical").unwrap();
    w.spawn("c_usb", "cable_usb_a").unwrap();
    w.spawn("c_lan", "cable_rj45").unwrap();

    w
}

#[test]
fn m3_gate_phonebank_behavior_and_surface_match_legacy() {
    let mut w = setup_m3_world();

    // 1. Tanpa AC power, tombol power tidak bisa menyalakan phonebank
    w.dispatch_ui_event("pb", "ui.click:power_btn");
    assert_eq!(w.instances["pb"].current_state, "off");

    // 2. Pasang AC -> tombol power menyalakan phonebank + nyalakan PC
    w.connect(PortAddr::new("c_ac", "end_a"), PortAddr::new("wall", "ac_out")).unwrap();
    w.connect(PortAddr::new("c_ac", "end_b"), PortAddr::new("pb", "ac_in")).unwrap();
    w.connect(PortAddr::new("c_usb", "end_a"), PortAddr::new("pc", "usb1")).unwrap();
    w.connect(PortAddr::new("c_usb", "end_b"), PortAddr::new("pb", "usb3")).unwrap();
    w.connect(PortAddr::new("c_lan", "end_a"), PortAddr::new("pc", "lan")).unwrap();
    w.connect(PortAddr::new("c_lan", "end_b"), PortAddr::new("pb", "lan")).unwrap();
    w.set_state("pc", "on");

    let effects = w.dispatch_ui_event("pb", "ui.click:power_btn");
    assert_eq!(w.instances["pb"].current_state, "on");
    assert!(effects.iter().any(|e| matches!(
        e,
        RenderEffect::Emissive { target, value, .. } if target == "led_green" && (*value - 8.0).abs() < 1e-5
    )));

    // 3. CONNECT menambah angka saat LAN & USB3 LinkUp
    w.dispatch_ui_event("pb", "ui.click:connect");
    assert_eq!(w.instances["pb"].vars["connected"].as_i64(), Some(21));

    // 4. Cabut LAN -> CONNECT diam (tetap 21)
    w.disconnect(&PortAddr::new("c_lan", "end_b"));
    w.dispatch_ui_event("pb", "ui.click:connect");
    assert_eq!(w.instances["pb"].vars["connected"].as_i64(), Some(21));

    // 5. Cabut USB3 -> tampilan surface menjadi 0 walau nilai internal masih 21
    w.disconnect(&PortAddr::new("c_usb", "end_b"));
    let shown = eval_expr("port.usb3.link_up ? var.connected : 0", &w.instances["pb"]).unwrap();
    assert_eq!(shown, ExprValue::Number(0.0));
    assert_eq!(w.instances["pb"].vars["connected"].as_i64(), Some(21));

    // 6. Timer suhu berjalan saat ON (setiap 1.5s)
    let t_before = w.instances["pb"].vars["temp_l"].as_f64().unwrap();
    w.step(1.6);
    let t_after = w.instances["pb"].vars["temp_l"].as_f64().unwrap();
    assert!((26.0..=31.0).contains(&t_after));
    assert!((t_after - t_before).abs() > 1e-9);

    // 7. DISCONNECT reset connected ke 0
    w.dispatch_ui_event("pb", "ui.click:disconnect");
    assert_eq!(w.instances["pb"].vars["connected"].as_i64(), Some(0));

    // 8. Cabut AC -> signal.lost:ac_in -> otomatis mati total (off) & suhu membeku
    w.disconnect(&PortAddr::new("c_ac", "end_b"));
    assert_eq!(w.instances["pb"].current_state, "off");
    let t_frozen = w.instances["pb"].vars["temp_l"].as_f64().unwrap();
    w.step(2.0);
    assert_eq!(w.instances["pb"].vars["temp_l"].as_f64().unwrap(), t_frozen);
}

#[test]
fn m3_verlet_cable_physics_respects_table_and_strain_relief() {
    let mut vc = VerletCable::new([0.0, 0.10, 0.0], [0.3, 0.10, 0.0], 20, 0.6, 0.005);
    vc.end_a_pin = Some(([0.0, 0.10, 0.0], [0.0, 0.0, 1.0]));
    vc.end_b_pin = Some(([0.3, 0.10, 0.0], [0.0, 0.0, 1.0]));

    for _ in 0..120 {
        vc.step(1.0 / 60.0);
    }

    // Semua titik tidak menembus meja (y >= radius)
    for p in &vc.points {
        assert!(p[1] >= 0.005 - 1e-5);
    }
    // Strain relief: titik 1 sejajar normal +Z dari ujung A
    assert!((vc.points[1][0] - 0.0).abs() < 1e-4);
    assert!(vc.points[1][2] > vc.points[0][2]);
}
