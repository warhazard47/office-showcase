use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use sc_server::{build_router, AppState, ImportResponse};
use serde_json::json;
use tower::ServiceExt;

fn temp_data_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("sc_m4_test_{}_{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn m4_gate_upload_obj_publish_signed_package_and_verify() {
    let data_dir = temp_data_dir("obj");
    let state = AppState::new(&data_dir, b"test-secret-key".to_vec());
    let app = build_router(state.clone());

    // 1. Upload OBJ baru
    let obj_data = b"o cube_box\n\
        v 0 0 0\n\
        v 1 0 0\n\
        v 1 1 0\n\
        v 0 1 0\n\
        f 1 2 3\n\
        f 1 3 4\n";

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/assets/import?filename=cube_box.obj")
                .header("x-sc-role", "creator")
                .body(Body::from(obj_data.as_slice()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let import_res: ImportResponse = serde_json::from_slice(&body).unwrap();
    assert_eq!(import_res.report.format, "obj->glb");
    assert_eq!(import_res.report.triangle_count, 2);
    assert!(import_res.report.node_names.contains(&"cube_box".to_string()));

    // 2. Publish paket valid dengan port yang merujuk node "cube_box"
    let publish_body = json!({
        "asset_id": import_res.asset_id,
        "manifest": {
            "schema": "sc.module/1",
            "catalog": "2026.11",
            "id": "custom_box",
            "name": "Custom OBJ Box",
            "version": "1.0.0",
            "model": "model.glb",
            "unit": "m",
            "up": "Y",
            "ports": [
                { "id": "usb", "node": "cube_box", "connector": "usb_c", "gender": "socket", "role": "device" }
            ]
        }
    });

    let pub_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/modules/publish")
                .header("content-type", "application/json")
                .header("x-sc-role", "creator")
                .body(Body::from(serde_json::to_vec(&publish_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pub_resp.status(), StatusCode::CREATED);

    // 3. Cek registry list & load + signature check
    let list = state.registry.list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "custom_box");

    let loaded = state.registry.load("custom_box", "1.0.0").unwrap();
    assert_eq!(loaded.manifest.id, "custom_box");

    // 4. Uji penolakan: manifest referensi node yang tidak ada di GLB
    let bad_node_body = json!({
        "asset_id": import_res.asset_id,
        "manifest": {
            "schema": "sc.module/1",
            "catalog": "2026.11",
            "id": "bad_box",
            "name": "Bad Box",
            "version": "1.0.0",
            "ports": [
                { "id": "usb", "node": "nonexistent_node", "connector": "usb_c", "gender": "socket", "role": "device" }
            ]
        }
    });
    let bad_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/modules/publish")
                .header("content-type", "application/json")
                .header("x-sc-role", "creator")
                .body(Body::from(serde_json::to_vec(&bad_node_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_resp.status(), StatusCode::BAD_REQUEST);

    // 5. Uji tamper detection: ubah 1 byte model.glb -> load() harus menolak
    let glb_disk_path = data_dir
        .join("modules")
        .join("custom_box")
        .join("1.0.0")
        .join("model.glb");
    let mut tampered = std::fs::read(&glb_disk_path).unwrap();
    tampered[0] ^= 0xFF;
    std::fs::write(&glb_disk_path, tampered).unwrap();
    assert!(state.registry.load("custom_box", "1.0.0").is_err());

    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn m4_import_real_glb_preserves_hierarchy() {
    let data_dir = temp_data_dir("real_glb");
    let state = AppState::new(&data_dir, b"test-secret-key".to_vec());
    let app = build_router(state);

    let glb_bytes = include_bytes!("../../../assets/models/tactical_power_cable.glb");
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/assets/import?filename=tactical_power_cable.glb")
                .header("x-sc-role", "creator")
                .body(Body::from(glb_bytes.as_slice()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let import_res: ImportResponse = serde_json::from_slice(&body).unwrap();
    assert_eq!(import_res.report.format, "glb");
    assert!(import_res.report.triangle_count > 0);
    assert!(import_res
        .report
        .node_names
        .iter()
        .any(|n| n == "port_tactical" || n == "cable_tactical"));

    let _ = std::fs::remove_dir_all(&data_dir);
}
