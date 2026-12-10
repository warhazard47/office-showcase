use sc_schema::{
    default_catalog_2026_11, generate_json_schemas, validate_manifest_str,
};

#[test]
fn phonebank_manifest_passes_validation() {
    let cat = default_catalog_2026_11();
    let json = include_str!("../../../examples/phonebank_commandr.manifest.json");
    let manifest = validate_manifest_str(json, &cat)
        .expect("Manifest phonebank harus lolos validasi M0");
    assert_eq!(manifest.id, "phonebank_commandr");
    assert_eq!(manifest.ports.len(), 4);
}

#[test]
fn unknown_field_is_rejected() {
    let cat = default_catalog_2026_11();
    let json = include_str!("../../../examples/invalid_unknown_field.manifest.json");
    let errs = validate_manifest_str(json, &cat)
        .expect_err("Manifest dengan field tak dikenal harus ditolak");
    assert!(errs[0].message.contains("unknown field"));
}

#[test]
fn unknown_connector_is_rejected() {
    let cat = default_catalog_2026_11();
    let json = include_str!("../../../examples/invalid_unknown_connector.manifest.json");
    let errs = validate_manifest_str(json, &cat)
        .expect_err("Konektor di luar katalog harus ditolak");
    assert!(errs.iter().any(|e| e.path == "ports[0].connector" && e.message.contains("hdmi_2_1")));
}

#[test]
fn invalid_goto_state_is_rejected() {
    let cat = default_catalog_2026_11();
    let json = r#"{
      "schema": "sc.module/1",
      "catalog": "2026.11",
      "id": "bad_state",
      "name": "Bad State",
      "version": "1.0.0",
      "behavior": {
        "initial": "off",
        "states": {
          "off": {
            "on": [ { "event": "ui.click:power_btn", "do": [ { "goto": "missing_state" } ] } ]
          }
        }
      }
    }"#;
    let errs = validate_manifest_str(json, &cat)
        .expect_err("Target goto yang tidak ada harus ditolak");
    assert!(errs.iter().any(|e| e.message.contains("missing_state")));
}

#[test]
fn duplicate_port_id_is_rejected() {
    let cat = default_catalog_2026_11();
    let json = r#"{
      "schema": "sc.module/1",
      "catalog": "2026.11",
      "id": "dup_port",
      "name": "Dup Port",
      "version": "1.0.0",
      "ports": [
        { "id": "lan", "node": "n1", "connector": "rj45", "gender": "socket", "role": "peer" },
        { "id": "lan", "node": "n2", "connector": "rj45", "gender": "socket", "role": "peer" }
      ]
    }"#;
    let errs = validate_manifest_str(json, &cat)
        .expect_err("Port ID duplikat harus ditolak");
    assert!(errs.iter().any(|e| e.message.contains("duplikat")));
}

#[test]
fn json_schemas_generate_cleanly() {
    let (m, c, s) = generate_json_schemas().expect("Harus menghasilkan JSON schema valid");
    assert!(m.contains("ModuleManifest"));
    assert!(c.contains("Catalog"));
    assert!(s.contains("SceneDef"));
}

#[test]
fn parts_round_trip_and_validation_rules() {
    let cat = default_catalog_2026_11();
    let valid_json = r#"{
      "schema": "sc.module/1",
      "catalog": "2026.11",
      "id": "macbook_pro",
      "name": "MacBook Pro",
      "version": "1.0.0",
      "parts": [
        { "id": "lid", "kind": "hinge", "node": "Hinge_Pivot", "axis": [1, 0, 0], "min_deg": 0, "max_deg": -110, "start": 0.9, "grab": ["Lid_Shell"] },
        { "id": "keys", "kind": "press", "node_prefix": "Key_", "axis": [0, -1, 0], "travel_m": 0.0012 }
      ]
    }"#;
    let m = validate_manifest_str(valid_json, &cat).expect("Manifest parts valid harus lolos");
    assert_eq!(m.parts.len(), 2);
    let re_json = serde_json::to_string(&m).unwrap();
    let m2 = validate_manifest_str(&re_json, &cat).expect("Round-trip JSON parts harus valid");
    assert_eq!(m, m2);

    // 1. Axis nol ditolak
    let zero_axis = valid_json.replace("[1, 0, 0]", "[0, 0, 0]");
    assert!(validate_manifest_str(&zero_axis, &cat).is_err());

    // 2. min_deg == max_deg ditolak
    let same_deg = valid_json.replace("\"max_deg\": -110", "\"max_deg\": 0");
    assert!(validate_manifest_str(&same_deg, &cat).is_err());

    // 3. travel_m > 0.05 atau <= 0 ditolak
    let bad_travel = valid_json.replace("0.0012", "0.08");
    assert!(validate_manifest_str(&bad_travel, &cat).is_err());
    let zero_travel = valid_json.replace("0.0012", "0.0");
    assert!(validate_manifest_str(&zero_travel, &cat).is_err());

    // 4. id duplikat ditolak
    let dup_id = valid_json.replace("\"id\": \"keys\"", "\"id\": \"lid\"");
    assert!(validate_manifest_str(&dup_id, &cat).is_err());
}
