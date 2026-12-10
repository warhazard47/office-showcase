use sc_assets::ModuleRegistry;
use sc_core::PortState;
use sc_schema::{default_catalog_2026_11, PortGender, PortRole};
use sc_studio::{
    build_sandbox_world, lint_project, publish_project, test_plug_in_sandbox, LintSeverity,
    StudioProject,
};

#[test]
fn m5_gate_upload_new_object_add_usb_port_plug_existing_cable_and_publish() {
    let catalog = default_catalog_2026_11();
    let mut project = StudioProject::new_empty(&catalog.version);
    project.manifest.id = "usb_sensor_box".into();
    project.manifest.name = "USB Sensor Box".into();

    // 1. Upload objek baru (OBJ)
    let obj_data = b"o sensor_chassis\n\
        v -0.05 0 -0.05\n\
        v  0.05 0 -0.05\n\
        v  0.05 0.06 0.05\n\
        v -0.05 0.06 0.05\n\
        f 1 2 3\n\
        f 1 3 4\n";
    let report = project.upload_asset("sensor.obj", obj_data, None).unwrap();
    assert!(report.node_names.contains(&"sensor_chassis".to_string()));

    // 2. Beri port USB-A dari Outliner + Gizmo form
    project.add_port(
        "usb_in",
        Some("sensor_chassis".into()),
        "usb_a",
        PortGender::Socket,
        PortRole::Device,
        0.02,
    );

    // 3. Lint: 0 error
    let issues = lint_project(&project, &catalog);
    assert!(
        !issues.iter().any(|i| i.severity == LintSeverity::Error),
        "Lint harus bebas error: {:?}",
        issues
    );

    // 4. Uji di Sandbox: colok dengan kabel USB-A yang sudah ada -> LinkUp!
    let mut world = build_sandbox_world(&project, &catalog).unwrap();
    let port_state = test_plug_in_sandbox(&mut world, "usb_a", "usb_in").unwrap();
    assert_eq!(port_state, PortState::LinkUp);

    // 5. Publish paket bertanda tangan ke registry
    let reg_dir = std::env::temp_dir().join(format!("sc_m5_reg_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&reg_dir);
    let registry = ModuleRegistry::new(&reg_dir, b"studio-secret".to_vec());
    let summary = publish_project(&project, &registry, &catalog).unwrap();
    assert_eq!(summary.id, "usb_sensor_box");

    let loaded = registry.load("usb_sensor_box", "1.0.0").unwrap();
    assert_eq!(loaded.manifest.ports[0].id, "usb_in");

    let _ = std::fs::remove_dir_all(&reg_dir);
}
