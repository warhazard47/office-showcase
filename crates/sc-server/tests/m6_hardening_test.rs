use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use sc_assets::AssetBudget;
use sc_schema::{default_catalog_2026_11, validate_manifest_str, MAX_EXPR_LEN, MAX_PORTS};
use sc_server::{build_router, AppState};
use serde_json::json;
use tower::ServiceExt;

fn temp_data_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("sc_m6_test_{}_{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn m6_abuse_rbac_viewer_and_creator_escalation_blocked() {
    let dir = temp_data_dir("rbac");
    let app = build_router(AppState::new(&dir, b"m6-secret".to_vec()));

    // 1. Viewer (atau tanpa header) tidak boleh upload aset -> 403 FORBIDDEN
    let r1 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/assets/import?filename=hack.obj")
                .body(Body::from("o x\nv 0 0 0\n"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r1.status(), StatusCode::FORBIDDEN);

    // 2. Viewer tidak boleh publish -> 403 FORBIDDEN
    let r2 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/modules/publish")
                .header("content-type", "application/json")
                .header("x-sc-role", "viewer")
                .body(Body::from(r#"{"asset_id":"x","manifest":{}}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r2.status(), StatusCode::FORBIDDEN);

    // 3. Creator tidak boleh mengubah katalog platform -> 403 FORBIDDEN
    let r3 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/catalog")
                .header("x-sc-role", "creator")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r3.status(), StatusCode::FORBIDDEN);

    // 4. Admin diizinkan mengubah katalog
    let r4 = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/catalog")
                .header("x-sc-role", "admin")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r4.status(), StatusCode::NO_CONTENT);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn m6_abuse_csp_and_security_headers_present() {
    let dir = temp_data_dir("csp");
    let app = build_router(AppState::new(&dir, b"m6-secret".to_vec()));

    let resp = app
        .oneshot(Request::builder().uri("/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let csp = resp
        .headers()
        .get(header::CONTENT_SECURITY_POLICY)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(csp.contains("script-src 'self'"));
    assert!(csp.contains("object-src 'none'"));
    assert_eq!(
        resp.headers().get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
        "nosniff"
    );
    assert_eq!(resp.headers().get(header::X_FRAME_OPTIONS).unwrap(), "DENY");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn m6_abuse_path_traversal_and_oversized_upload_blocked() {
    let dir = temp_data_dir("traversal");
    let mut state = AppState::new(&dir, b"m6-secret".to_vec());
    state.budget = AssetBudget {
        max_upload_bytes: 128, // Batas kecil untuk uji DoS upload
        max_triangles: 1000,
        max_nodes: 100,
    };
    let app = build_router(state);

    // 1. Path traversal pada asset_id saat publish
    let trav = json!({
        "asset_id": "../../etc/passwd",
        "manifest": {}
    });
    let r1 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/modules/publish")
                .header("content-type", "application/json")
                .header("x-sc-role", "creator")
                .body(Body::from(serde_json::to_vec(&trav).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r1.status(), StatusCode::BAD_REQUEST);

    // 2. Upload melebihi batas ukuran (128 bytes) -> ditolak 413 PAYLOAD_TOO_LARGE
    let big_payload = vec![b'a'; 512];
    let r2 = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/assets/import?filename=big.obj")
                .header("x-sc-role", "creator")
                .body(Body::from(big_payload))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r2.status(), StatusCode::PAYLOAD_TOO_LARGE);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m6_abuse_schema_resource_limits_enforced() {
    let cat = default_catalog_2026_11();

    // 1. Port melebihi MAX_PORTS (64)
    let mut ports = Vec::new();
    for i in 0..=MAX_PORTS {
        ports.push(json!({
            "id": format!("p{}", i),
            "node": "n",
            "connector": "usb_a",
            "gender": "socket",
            "role": "device"
        }));
    }
    let m_ports = json!({
        "schema": "sc.module/1",
        "catalog": "2026.11",
        "id": "too_many_ports",
        "name": "Too Many Ports",
        "version": "1.0.0",
        "ports": ports
    });
    assert!(validate_manifest_str(&m_ports.to_string(), &cat).is_err());

    // 2. Ekspresi `when` melebihi MAX_EXPR_LEN (256)
    let long_expr = "true && ".repeat(40) + "true";
    assert!(long_expr.len() > MAX_EXPR_LEN);
    let m_expr = json!({
        "schema": "sc.module/1",
        "catalog": "2026.11",
        "id": "long_expr",
        "name": "Long Expr",
        "version": "1.0.0",
        "behavior": {
            "initial": "off",
            "states": {
                "off": {
                    "on": [{ "event": "ui.click:a", "when": long_expr, "do": [{ "goto": "off" }] }]
                }
            }
        }
    });
    assert!(validate_manifest_str(&m_expr.to_string(), &cat).is_err());
}
