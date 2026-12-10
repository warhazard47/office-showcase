use sc_core::{CoreWorld, PortAddr, PortState};
use sc_schema::{default_catalog_2026_11, validate_manifest_str};

#[test]
fn m2_gate_same_cable_plugs_into_phonebank_and_mini_pc() {
    let cat = default_catalog_2026_11();
    let mut world = CoreWorld::new(cat.clone());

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
    let cable_m = validate_manifest_str(
        include_str!("../../../examples/cable_ac_tactical.manifest.json"),
        &cat,
    )
    .unwrap();

    world.register_manifest(pb_m);
    world.register_manifest(pc_m);
    world.register_manifest(wall_m);
    world.register_manifest(cable_m);

    world.spawn("wall", "wall_outlet").unwrap();
    world.spawn("pb", "phonebank_commandr").unwrap();
    world.spawn("pc", "mini_pc").unwrap();
    world.spawn("c_ac", "cable_ac_tactical").unwrap();

    let end_a = PortAddr::new("c_ac", "end_a");
    let end_b = PortAddr::new("c_ac", "end_b");

    world
        .connect(end_a, PortAddr::new("wall", "ac_out"))
        .unwrap();

    // Highlight check: pb.usb3 -> Merah (Err), pb.ac_in -> Hijau (Ok), pc.ac_in -> Hijau (Ok)
    assert!(world
        .can_connect(&end_b, &PortAddr::new("pb", "usb3"))
        .is_err());
    assert!(world
        .can_connect(&end_b, &PortAddr::new("pb", "ac_in"))
        .is_ok());
    assert!(world
        .can_connect(&end_b, &PortAddr::new("pc", "ac_in"))
        .is_ok());

    // 1. Colok ke Phonebank
    world
        .connect(end_b.clone(), PortAddr::new("pb", "ac_in"))
        .unwrap();
    assert_eq!(world.port_state("pb", "ac_in"), Some(PortState::LinkUp));
    assert_eq!(
        world.port_state("pc", "ac_in"),
        Some(PortState::Disconnected)
    );

    // 2. Cabut dan colok kabel YANG SAMA ke Mini PC
    world.disconnect(&end_b);
    assert_eq!(
        world.port_state("pb", "ac_in"),
        Some(PortState::Disconnected)
    );

    world.connect(end_b, PortAddr::new("pc", "ac_in")).unwrap();
    assert_eq!(world.port_state("pc", "ac_in"), Some(PortState::LinkUp));
}
