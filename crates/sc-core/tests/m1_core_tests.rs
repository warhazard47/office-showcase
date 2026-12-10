use proptest::prelude::*;
use sc_core::{
    eval_expr, eval_when, ConnectError, CoreWorld, ExprValue, PortAddr, PortState,
};
use sc_schema::{
    default_catalog_2026_11, CableEndDef, ModuleKind, ModuleManifest, PortDef, PortGender,
    PortRole, RouteDef, SCHEMA_MODULE_V1,
};

fn base_manifest(id: &str, kind: ModuleKind) -> ModuleManifest {
    ModuleManifest {
        schema: SCHEMA_MODULE_V1.into(),
        catalog: "2026.11".into(),
        id: id.into(),
        name: id.into(),
        version: "1.0.0".into(),
        kind,
        model: None,
        unit: Some("m".into()),
        up: Some("Y".into()),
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
        behavior: None,
        inspect: None,
    }
}

fn cable_manifest(id: &str, connector: &str) -> ModuleManifest {
    let mut m = base_manifest(id, ModuleKind::Cable);
    m.ends = vec![
        CableEndDef {
            id: Some("end_a".into()),
            connector: connector.into(),
            gender: PortGender::Plug,
            plug_model: None,
            insert_depth: Some(0.045),
        },
        CableEndDef {
            id: Some("end_b".into()),
            connector: connector.into(),
            gender: PortGender::Plug,
            plug_model: None,
            insert_depth: Some(0.045),
        },
    ];
    m
}

fn setup_world() -> CoreWorld {
    let mut world = CoreWorld::new(default_catalog_2026_11());

    // 1. Colokan dinding (Utility, selalu ON)
    let mut wall = base_manifest("wall_outlet", ModuleKind::Utility);
    wall.ports.push(PortDef {
        id: "ac_out".into(),
        node: Some("n".into()),
        position: None,
        normal: None,
        connector: "ac_tactical".into(),
        gender: PortGender::Socket,
        role: PortRole::Source,
        insert_depth: None,
        snap_radius: None,
        requires_state: None,
    });
    world.register_manifest(wall);

    // 2. Power strip (rantai power: ac_in -> out_1, out_2)
    let mut strip = base_manifest("power_strip", ModuleKind::Module);
    strip.ports = vec![
        PortDef {
            id: "ac_in".into(),
            node: Some("in".into()),
            position: None,
            normal: None,
            connector: "ac_tactical".into(),
            gender: PortGender::Socket,
            role: PortRole::Sink,
            insert_depth: None,
            snap_radius: None,
            requires_state: None,
        },
        PortDef {
            id: "out_1".into(),
            node: Some("o1".into()),
            position: None,
            normal: None,
            connector: "ac_tactical".into(),
            gender: PortGender::Socket,
            role: PortRole::Source,
            insert_depth: None,
            snap_radius: None,
            requires_state: None,
        },
    ];
    strip.routes = vec![RouteDef {
        from: "ac_in".into(),
        to: "out_1".into(),
    }];
    world.register_manifest(strip);

    // 3. Phonebank (dari example manifest bagian 6)
    let phonebank_json = include_str!("../../../examples/phonebank_commandr.manifest.json");
    let phonebank: ModuleManifest = serde_json::from_str(phonebank_json).unwrap();
    world.register_manifest(phonebank);

    // 4. Mini PC (host USB, peer LAN, sink AC)
    let mut pc = base_manifest("mini_pc", ModuleKind::Module);
    pc.ports = vec![
        PortDef {
            id: "ac_in".into(),
            node: Some("ac".into()),
            position: None,
            normal: None,
            connector: "ac_tactical".into(),
            gender: PortGender::Socket,
            role: PortRole::Sink,
            insert_depth: None,
            snap_radius: None,
            requires_state: None,
        },
        PortDef {
            id: "usb_host".into(),
            node: Some("usb".into()),
            position: None,
            normal: None,
            connector: "usb_a".into(),
            gender: PortGender::Socket,
            role: PortRole::Host,
            insert_depth: None,
            snap_radius: None,
            requires_state: None,
        },
        PortDef {
            id: "lan".into(),
            node: Some("lan".into()),
            position: None,
            normal: None,
            connector: "rj45".into(),
            gender: PortGender::Socket,
            role: PortRole::Peer,
            insert_depth: None,
            snap_radius: None,
            requires_state: None,
        },
    ];
    world.register_manifest(pc);

    // 5. Kabel-kabel
    world.register_manifest(cable_manifest("cable_ac", "ac_tactical"));
    world.register_manifest(cable_manifest("cable_usb_a", "usb_a"));
    world.register_manifest(cable_manifest("cable_rj45", "rj45"));

    world
}

#[test]
fn test_colok_cabut_and_mismatch_rules() {
    let mut w = setup_world();
    w.spawn("pb", "phonebank_commandr").unwrap();
    w.spawn("c_lan", "cable_rj45").unwrap();
    w.spawn("c_lan2", "cable_rj45").unwrap();

    // Salah konektor: RJ45 plug ke USB3 socket -> ditolak
    let err = w
        .connect(PortAddr::new("c_lan", "end_a"), PortAddr::new("pb", "usb3"))
        .unwrap_err();
    assert!(matches!(err, ConnectError::ConnectorMismatch { .. }));

    // Gender sama: socket ke socket -> ditolak
    w.spawn("pc", "mini_pc").unwrap();
    let err = w
        .connect(PortAddr::new("pc", "lan"), PortAddr::new("pb", "lan"))
        .unwrap_err();
    assert!(matches!(err, ConnectError::GenderMismatch { .. }));

    // Colok valid
    w.connect(PortAddr::new("c_lan", "end_a"), PortAddr::new("pb", "lan"))
        .unwrap();
    assert_eq!(w.port_state("pb", "lan"), Some(PortState::Connected));

    // Satu socket hanya boleh satu plug
    let err = w
        .connect(PortAddr::new("c_lan2", "end_a"), PortAddr::new("pb", "lan"))
        .unwrap_err();
    assert!(matches!(err, ConnectError::PortAlreadyOccupied(_)));

    // Cabut
    w.disconnect(&PortAddr::new("c_lan", "end_a"));
    assert_eq!(w.port_state("pb", "lan"), Some(PortState::Disconnected));
}

#[test]
fn test_power_rantai() {
    let mut w = setup_world();
    w.spawn("wall", "wall_outlet").unwrap();
    w.spawn("strip", "power_strip").unwrap();
    w.spawn("pb", "phonebank_commandr").unwrap();
    w.spawn("c1", "cable_ac").unwrap();
    w.spawn("c2", "cable_ac").unwrap();

    // wall -> c1 -> strip -> c2 -> pb
    w.connect(PortAddr::new("c1", "end_a"), PortAddr::new("wall", "ac_out"))
        .unwrap();
    w.connect(PortAddr::new("c1", "end_b"), PortAddr::new("strip", "ac_in"))
        .unwrap();
    w.connect(PortAddr::new("c2", "end_a"), PortAddr::new("strip", "out_1"))
        .unwrap();
    w.connect(PortAddr::new("c2", "end_b"), PortAddr::new("pb", "ac_in"))
        .unwrap();

    assert_eq!(w.port_state("pb", "ac_in"), Some(PortState::LinkUp));
    assert!(eval_when("port.ac_in.link_up", &w.instances["pb"]).unwrap());

    // Putus rantai di kabel pertama -> phonebank kehilangan link_up (tetap Connected fisik)
    w.disconnect(&PortAddr::new("c1", "end_a"));
    assert_eq!(w.port_state("pb", "ac_in"), Some(PortState::Connected));
    assert!(!eval_when("port.ac_in.link_up", &w.instances["pb"]).unwrap());
}

#[test]
fn test_usb_host_device_and_network_peer() {
    let mut w = setup_world();
    w.spawn("pc", "mini_pc").unwrap();
    w.spawn("pb", "phonebank_commandr").unwrap();
    w.spawn("c_usb", "cable_usb_a").unwrap();
    w.spawn("c_lan", "cable_rj45").unwrap();

    w.connect(PortAddr::new("c_usb", "end_a"), PortAddr::new("pc", "usb_host"))
        .unwrap();
    w.connect(PortAddr::new("c_usb", "end_b"), PortAddr::new("pb", "usb3"))
        .unwrap();

    w.connect(PortAddr::new("c_lan", "end_a"), PortAddr::new("pc", "lan"))
        .unwrap();
    w.connect(PortAddr::new("c_lan", "end_b"), PortAddr::new("pb", "lan"))
        .unwrap();

    // Keduanya OFF -> Connected, belum LinkUp
    assert_eq!(w.port_state("pb", "usb3"), Some(PortState::Connected));
    assert_eq!(w.port_state("pb", "lan"), Some(PortState::Connected));

    // Nyalakan PC (host USB ON) -> USB LinkUp, tapi LAN belum (PB masih OFF)
    w.set_state("pc", "on");
    assert_eq!(w.port_state("pb", "usb3"), Some(PortState::LinkUp));
    assert_eq!(w.port_state("pb", "lan"), Some(PortState::Connected));

    // Nyalakan Phonebank -> LAN (peer-to-peer) menjadi LinkUp
    w.set_state("pb", "on");
    assert_eq!(w.port_state("pb", "lan"), Some(PortState::LinkUp));

    // Ekspresi gabungan dari Section 5
    let pb = &w.instances["pb"];
    assert!(eval_when("port.lan.link_up && port.usb3.link_up", pb).unwrap());
    assert_eq!(
        eval_expr("port.usb3.link_up ? var.connected : 0", pb).unwrap(),
        ExprValue::Number(20.0)
    );

    // Matikan PC -> USB dan LAN turun ke Connected
    w.set_state("pc", "off");
    assert_eq!(w.port_state("pb", "usb3"), Some(PortState::Connected));
    assert_eq!(w.port_state("pb", "lan"), Some(PortState::Connected));
    assert_eq!(
        eval_expr("port.usb3.link_up ? var.connected : 0", &w.instances["pb"]).unwrap(),
        ExprValue::Number(0.0)
    );
}

#[derive(Debug, Clone)]
enum Op {
    Connect(usize, usize),
    Disconnect(usize),
    TogglePc,
    TogglePb,
}

fn op_strategy() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0usize..6, 0usize..6).prop_map(|(a, b)| Op::Connect(a, b)),
        (0usize..6).prop_map(Op::Disconnect),
        Just(Op::TogglePc),
        Just(Op::TogglePb),
    ]
}

proptest! {
    #[test]
    fn prop_graph_invariants_and_idempotent_resolve(ops in prop::collection::vec(op_strategy(), 1..40)) {
        let mut w = setup_world();
        w.spawn("wall", "wall_outlet").unwrap();
        w.spawn("pc", "mini_pc").unwrap();
        w.spawn("pb", "phonebank_commandr").unwrap();
        w.spawn("c_ac", "cable_ac").unwrap();
        w.spawn("c_usb", "cable_usb_a").unwrap();
        w.spawn("c_lan", "cable_rj45").unwrap();

        let plugs = [
            PortAddr::new("c_ac", "end_a"),
            PortAddr::new("c_ac", "end_b"),
            PortAddr::new("c_usb", "end_a"),
            PortAddr::new("c_usb", "end_b"),
            PortAddr::new("c_lan", "end_a"),
            PortAddr::new("c_lan", "end_b"),
        ];
        let sockets = [
            PortAddr::new("wall", "ac_out"),
            PortAddr::new("pc", "ac_in"),
            PortAddr::new("pb", "ac_in"),
            PortAddr::new("pc", "usb_host"),
            PortAddr::new("pb", "usb3"),
            PortAddr::new("pb", "lan"),
        ];

        let mut pc_on = false;
        let mut pb_on = false;

        for op in ops {
            match op {
                Op::Connect(pi, si) => {
                    let _ = w.connect(plugs[pi].clone(), sockets[si].clone());
                }
                Op::Disconnect(pi) => {
                    w.disconnect(&plugs[pi]);
                }
                Op::TogglePc => {
                    pc_on = !pc_on;
                    w.set_state("pc", if pc_on { "on" } else { "off" });
                }
                Op::TogglePb => {
                    pb_on = !pb_on;
                    w.set_state("pb", if pb_on { "on" } else { "off" });
                }
            }

            // Invariant 1: resolve() harus idempoten
            let second_events = w.resolve();
            prop_assert!(second_events.is_empty());

            // Invariant 2: tidak ada port yang dipakai di lebih dari 1 koneksi
            let mut seen = std::collections::HashSet::new();
            for c in &w.connections {
                prop_assert!(seen.insert(c.plug.clone()));
                prop_assert!(seen.insert(c.socket.clone()));
            }

            // Invariant 3: port yang tidak ada di koneksi selalu Disconnected
            for (iid, inst) in &w.instances {
                for (pid, port) in &inst.ports {
                    let addr = PortAddr::new(iid, pid);
                    if !seen.contains(&addr) {
                        prop_assert_eq!(port.state, PortState::Disconnected);
                    } else {
                        prop_assert_ne!(port.state, PortState::Disconnected);
                    }
                }
            }
        }
    }
}
