use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path as AxumPath, Query, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Json, Redirect, Response},
    routing::{get, post},
    Router,
};
use sc_assets::{
    import_asset_bytes, AssetBudget, ImportReport, ModuleRegistry, PackageSummary,
};
use sc_schema::{default_catalog_2026_11, Catalog};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub data_dir: PathBuf,
    pub catalog: Catalog,
    pub budget: AssetBudget,
    pub blender_bin: Option<PathBuf>,
    pub registry: Arc<ModuleRegistry>,
}

impl AppState {
    pub fn new(data_dir: impl Into<PathBuf>, signing_secret: Vec<u8>) -> Self {
        let data_dir = data_dir.into();
        let registry = Arc::new(ModuleRegistry::new(&data_dir, signing_secret));
        Self {
            data_dir,
            catalog: default_catalog_2026_11(),
            budget: AssetBudget::default(),
            blender_bin: None,
            registry,
        }
    }
}

#[derive(Deserialize)]
pub struct ImportQuery {
    pub filename: String,
}

#[derive(Serialize, Deserialize)]
pub struct ImportResponse {
    pub asset_id: String,
    pub report: ImportReport,
}

#[derive(Serialize, Deserialize)]
pub struct PublishRequest {
    pub asset_id: String,
    pub manifest: serde_json::Value,
}

#[derive(Serialize, Deserialize)]
pub struct ErrorBody {
    pub error: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Viewer,
    Creator,
    Admin,
}

fn extract_role(headers: &HeaderMap) -> Role {
    match headers
        .get("x-sc-role")
        .and_then(|v| v.to_str().ok())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("admin") => Role::Admin,
        Some("creator") => Role::Creator,
        _ => Role::Viewer,
    }
}

fn is_safe_segment(s: &str) -> bool {
    !s.is_empty() && !s.contains('/') && !s.contains('\\') && !s.contains("..")
}

async fn security_headers_middleware(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'",
        ),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    resp
}

pub fn build_router(state: AppState) -> Router {
    let max_body = state.budget.max_upload_bytes;
    Router::new()
        .route("/health", get(health))
        .route("/api/catalog", get(get_catalog).post(admin_update_catalog))
        .route("/api/assets/import", post(import_asset))
        .route("/api/modules/publish", post(publish_module))
        .route("/api/modules", get(list_modules))
        .route("/api/modules/:id/:version", get(get_module))
        .route("/api/modules/:id/:version/model.glb", get(get_module_glb))
        .layer(DefaultBodyLimit::max(max_body))
        .layer(middleware::from_fn(security_headers_middleware))
        .with_state(state)
}

async fn admin_update_catalog(
    headers: HeaderMap,
) -> Result<StatusCode, (StatusCode, Json<ErrorBody>)> {
    if extract_role(&headers) != Role::Admin {
        return Err((
            StatusCode::FORBIDDEN,
            Json(ErrorBody {
                error: "Hanya admin yang boleh mengubah katalog platform".into(),
            }),
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn health() -> &'static str {
    "ok"
}

async fn get_catalog(State(st): State<AppState>) -> Json<Catalog> {
    Json(st.catalog)
}

async fn import_asset(
    State(st): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ImportQuery>,
    body: Bytes,
) -> Result<Json<ImportResponse>, (StatusCode, Json<ErrorBody>)> {
    let role = extract_role(&headers);
    if role == Role::Viewer {
        return Err((
            StatusCode::FORBIDDEN,
            Json(ErrorBody {
                error: "Hak akses Viewer tidak diizinkan mengunggah aset".into(),
            }),
        ));
    }
    let imported = import_asset_bytes(
        &q.filename,
        &body,
        st.blender_bin.as_deref(),
        &st.budget,
    )
    .map_err(|e| (StatusCode::BAD_REQUEST, Json(ErrorBody { error: e.to_string() })))?;

    let asset_id = Uuid::new_v4().to_string();
    let staging_dir = st.data_dir.join("staging");
    std::fs::create_dir_all(&staging_dir).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorBody { error: e.to_string() }),
        )
    })?;
    std::fs::write(staging_dir.join(format!("{}.glb", asset_id)), &imported.glb_bytes)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorBody { error: e.to_string() }),
            )
        })?;

    Ok(Json(ImportResponse {
        asset_id,
        report: imported.report,
    }))
}

async fn publish_module(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<PublishRequest>,
) -> Result<(StatusCode, Json<PackageSummary>), (StatusCode, Json<ErrorBody>)> {
    let role = extract_role(&headers);
    if role == Role::Viewer {
        return Err((
            StatusCode::FORBIDDEN,
            Json(ErrorBody {
                error: "Hak akses Viewer tidak diizinkan mempublish paket".into(),
            }),
        ));
    }

    // Sanitize asset_id against path traversal
    if !is_safe_segment(&req.asset_id) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorBody {
                error: "asset_id tidak valid".into(),
            }),
        ));
    }

    let glb_path = st
        .data_dir
        .join("staging")
        .join(format!("{}.glb", req.asset_id));
    let glb_bytes = std::fs::read(&glb_path).map_err(|_| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorBody {
                error: format!("Staging asset '{}' tidak ditemukan", req.asset_id),
            }),
        )
    })?;

    let manifest_str = serde_json::to_string(&req.manifest).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(ErrorBody {
                error: e.to_string(),
            }),
        )
    })?;

    let summary = st
        .registry
        .publish(&manifest_str, &glb_bytes, &st.catalog, &st.budget)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(ErrorBody { error: e.to_string() })))?;

    Ok((StatusCode::CREATED, Json(summary)))
}

async fn list_modules(
    State(st): State<AppState>,
) -> Result<Json<Vec<PackageSummary>>, (StatusCode, Json<ErrorBody>)> {
    let list = st.registry.list().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorBody {
                error: e.to_string(),
            }),
        )
    })?;
    Ok(Json(list))
}

async fn get_module(
    State(st): State<AppState>,
    AxumPath((id, version)): AxumPath<(String, String)>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorBody>)> {
    if !is_safe_segment(&id) || !is_safe_segment(&version) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorBody {
                error: "Parameter id/version tidak valid".into(),
            }),
        ));
    }
    let pkg = st.registry.load(&id, &version).map_err(|e| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorBody {
                error: e.to_string(),
            }),
        )
    })?;
    Ok(Json(serde_json::json!({
        "manifest": pkg.manifest,
        "signature": pkg.signature,
        "report": pkg.report,
    })))
}

async fn get_module_glb(
    State(st): State<AppState>,
    AxumPath((id, version)): AxumPath<(String, String)>,
) -> Result<impl IntoResponse, (StatusCode, Json<ErrorBody>)> {
    if !is_safe_segment(&id) || !is_safe_segment(&version) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorBody {
                error: "Parameter id/version tidak valid".into(),
            }),
        ));
    }
    let pkg = st.registry.load(&id, &version).map_err(|e| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorBody {
                error: e.to_string(),
            }),
        )
    })?;
    Ok((
        [(header::CONTENT_TYPE, "model/gltf-binary")],
        pkg.model_glb,
    ))
}

#[derive(Clone)]
pub struct WebAuthConfig {
    pub dist_dir: PathBuf,
    pub lite_dir: PathBuf,
    pub login_html_path: PathBuf,
    pub credentials_path: PathBuf,
}

#[derive(Clone)]
struct LanWebState {
    cfg: WebAuthConfig,
    sessions: Arc<RwLock<HashSet<String>>>,
}

#[derive(Deserialize)]
struct CredentialsFile {
    username: String,
    password: String,
}

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Serialize)]
struct LoginResponse {
    token: String,
}

#[derive(Deserialize, Default)]
struct IndexQuery {
    sc_token: Option<String>,
    mode: Option<String>,
}

async fn web_security_headers_middleware(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'self'",
        ),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static("SAMEORIGIN"),
    );
    resp
}

fn extract_session_cookie(headers: &HeaderMap) -> Option<String> {
    let cookie_hdr = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in cookie_hdr.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix("sc_session=") {
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn extract_referer_token(headers: &HeaderMap) -> Option<String> {
    let referer = headers.get(header::REFERER)?.to_str().ok()?;
    let query = referer.split_once('?')?.1.split('#').next()?;
    for pair in query.split('&') {
        if let Some(val) = pair.strip_prefix("sc_token=") {
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn extract_session_token(headers: &HeaderMap) -> Option<String> {
    extract_session_cookie(headers).or_else(|| extract_referer_token(headers))
}

async fn is_authenticated(st: &LanWebState, headers: &HeaderMap) -> bool {
    let Some(tok) = extract_session_token(headers) else {
        return false;
    };
    st.sessions.read().await.contains(&tok)
}

fn content_type_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("glb") => "model/gltf-binary",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        _ => "application/octet-stream",
    }
}

fn safe_dist_join(dist_dir: &Path, rel: &str) -> Option<PathBuf> {
    let rel_clean = rel.trim_start_matches('/');
    let rel_path = Path::new(rel_clean);
    let mut out = dist_dir.to_path_buf();
    for comp in rel_path.components() {
        match comp {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(out)
}

pub fn build_lan_web_router(api_state: AppState, cfg: WebAuthConfig) -> Router {
    let web_state = LanWebState {
        cfg,
        sessions: Arc::new(RwLock::new(HashSet::new())),
    };

    let web_routes = Router::new()
        .route("/favicon.ico", get(|| async { StatusCode::NO_CONTENT }))
        .route("/login", get(serve_login_page))
        .route("/panduan", get(serve_panduan_guarded))
        .route("/api/login", post(api_login))
        .route("/api/logout", post(api_logout))
        .route("/", get(serve_index_guarded))
        .route("/*path", get(serve_dist_guarded))
        .with_state(web_state);

    let api_routes = Router::new()
        .route("/health", get(health))
        .route("/api/catalog", get(get_catalog).post(admin_update_catalog))
        .route("/api/assets/import", post(import_asset))
        .route("/api/modules/publish", post(publish_module))
        .route("/api/modules", get(list_modules))
        .route("/api/modules/:id/:version", get(get_module))
        .route("/api/modules/:id/:version/model.glb", get(get_module_glb))
        .layer(DefaultBodyLimit::max(api_state.budget.max_upload_bytes))
        .with_state(api_state);

    api_routes
        .merge(web_routes)
        .layer(middleware::from_fn(web_security_headers_middleware))
        .layer(tower_http::compression::CompressionLayer::new())
}

async fn serve_login_page(State(st): State<LanWebState>) -> Response {
    match tokio::fs::read(&st.cfg.login_html_path).await {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "login.html tidak ditemukan",
        )
            .into_response(),
    }
}

async fn api_login(
    State(st): State<LanWebState>,
    Json(req): Json<LoginRequest>,
) -> Result<Response, (StatusCode, Json<ErrorBody>)> {
    let cred_raw = tokio::fs::read_to_string(&st.cfg.credentials_path)
        .await
        .map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorBody {
                    error: "File credentials.json tidak ditemukan di server.".into(),
                }),
            )
        })?;
    let cred_clean = cred_raw.trim_start_matches('\u{feff}');
    let cred: CredentialsFile = serde_json::from_str(cred_clean).map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorBody {
                error: "Format credentials.json tidak valid.".into(),
            }),
        )
    })?;

    if cred.username.trim().is_empty() || cred.password.trim().is_empty() {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorBody {
                error: "Username/password di credentials.json belum diisi.".into(),
            }),
        ));
    }

    let req_user = req.username.trim();
    let user_ok = req_user.eq_ignore_ascii_case(cred.username.trim());
    let pass_ok = req.password == cred.password || req.password.trim() == cred.password.trim();
    if !user_ok || !pass_ok {
        eprintln!(
            "[AUTH] Login gagal (username/password salah) untuk user '{}'",
            req_user
        );
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(ErrorBody {
                error: "Username atau password salah.".into(),
            }),
        ));
    }
    println!("[AUTH] Login berhasil untuk user '{}'", req_user);

    let token = Uuid::new_v4().to_string();
    st.sessions.write().await.insert(token.clone());

    let mut resp = Json(LoginResponse {
        token: token.clone(),
    })
    .into_response();
    let cookie = format!(
        "sc_session={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=86400",
        token
    );
    if let Ok(hv) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, hv);
    }
    Ok(resp)
}

async fn api_logout(State(st): State<LanWebState>, headers: HeaderMap) -> Response {
    if let Some(tok) = extract_session_token(&headers) {
        st.sessions.write().await.remove(&tok);
    }
    let mut resp = StatusCode::NO_CONTENT.into_response();
    resp.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_static("sc_session=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0"),
    );
    resp
}

async fn serve_index_guarded(
    State(st): State<LanWebState>,
    Query(q): Query<IndexQuery>,
    headers: HeaderMap,
) -> Response {
    let query_token = match q.sc_token.as_deref() {
        Some(tok) if !tok.is_empty() && st.sessions.read().await.contains(tok) => {
            Some(tok.to_string())
        }
        _ => None,
    };
    if query_token.is_none() && !is_authenticated(&st, &headers).await {
        let login_url = if q.mode.as_deref() == Some("lite") {
            "/login?mode=lite"
        } else {
            "/login"
        };
        return Redirect::to(login_url).into_response();
    }
    let mut resp = if q.mode.as_deref() == Some("lite") {
        serve_dist_file(&st.cfg.lite_dir, "index.html").await
    } else {
        serve_dist_file(&st.cfg.dist_dir, "index.html").await
    };
    if let Some(tok) = query_token {
        let cookie = format!(
            "sc_session={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=86400",
            tok
        );
        if let Ok(hv) = HeaderValue::from_str(&cookie) {
            resp.headers_mut().insert(header::SET_COOKIE, hv);
        }
    }
    resp
}

async fn serve_panduan_guarded(State(st): State<LanWebState>, headers: HeaderMap) -> Response {
    if !is_authenticated(&st, &headers).await {
        return Redirect::to("/login").into_response();
    }
    serve_dist_file(&st.cfg.dist_dir, "panduan-kontrol.html").await
}

async fn serve_dist_guarded(
    State(st): State<LanWebState>,
    AxumPath(path): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    if !is_authenticated(&st, &headers).await {
        if path == "index.html" {
            return Redirect::to("/login").into_response();
        }
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }
    let target = if path.is_empty() { "index.html" } else { &path };
    if let Some(lite_rel) = target.strip_prefix("lite/") {
        return serve_dist_file(&st.cfg.lite_dir, lite_rel).await;
    }
    serve_dist_file(&st.cfg.dist_dir, target).await
}

async fn serve_dist_file(dist_dir: &Path, rel: &str) -> Response {
    let Some(full_path) = safe_dist_join(dist_dir, rel) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Ok(bytes) = tokio::fs::read(&full_path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = content_type_for_path(&full_path);
    let cache = if mime.starts_with("text/html") {
        "no-store"
    } else {
        "public, max-age=3600"
    };
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache)],
        bytes,
    )
        .into_response()
}

#[cfg(test)]
mod web_auth_tests {
    use super::*;
    use axum::body::Body;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[tokio::test]
    async fn lan_web_auth_blocks_unauthenticated_and_allows_after_login() {
        let base = std::env::temp_dir().join(format!("sc_web_auth_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dist = base.join("dist");
        let data = base.join("data");
        std::fs::create_dir_all(&dist).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(dist.join("index.html"), "<html>ok-showcase</html>").unwrap();
        std::fs::write(dist.join("app.wasm"), b"\0asm").unwrap();
        let login_html = base.join("login.html");
        std::fs::write(&login_html, "<html>login-page</html>").unwrap();
        let cred_path = base.join("credentials.json");
        std::fs::write(
            &cred_path,
            r#"{"username":"operator","password":"secret-lan-pw"}"#,
        )
        .unwrap();

        let app = build_lan_web_router(
            AppState::new(&data, b"secret".to_vec()),
            WebAuthConfig {
                dist_dir: dist.clone(),
                lite_dir: dist,
                login_html_path: login_html,
                credentials_path: cred_path,
            },
        );

        // 1. Unauthenticated / redirects to /login
        let r1 = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r1.status(), StatusCode::SEE_OTHER);
        assert_eq!(r1.headers().get(header::LOCATION).unwrap(), "/login");

        // 2. Unauthenticated asset returns 401
        let r2 = app
            .clone()
            .oneshot(Request::builder().uri("/app.wasm").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r2.status(), StatusCode::UNAUTHORIZED);

        // 3. Wrong password returns 401
        let r3 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/login")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"username":"operator","password":"wrong"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r3.status(), StatusCode::UNAUTHORIZED);

        // 4. Valid login returns 200 + Set-Cookie
        let r4 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"username":"operator","password":"secret-lan-pw"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r4.status(), StatusCode::OK);
        let set_cookie = r4
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        let session_pair = set_cookie.split(';').next().unwrap().to_string();

        // 5. Authenticated / returns index.html and /app.wasm returns application/wasm
        let r5 = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header(header::COOKIE, &session_pair)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r5.status(), StatusCode::OK);
        let b5 = r5.into_body().collect().await.unwrap().to_bytes();
        assert!(String::from_utf8_lossy(&b5).contains("ok-showcase"));

        let r6 = app
            .oneshot(
                Request::builder()
                    .uri("/app.wasm")
                    .header(header::COOKIE, &session_pair)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r6.status(), StatusCode::OK);
        assert_eq!(
            r6.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/wasm"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn lan_web_auth_case_insensitive_user_and_cookieless_token_fallback() {
        let base = std::env::temp_dir().join(format!("sc_web_auth_fb_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dist = base.join("dist");
        let data = base.join("data");
        std::fs::create_dir_all(&dist).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(dist.join("index.html"), "<html>ok-showcase</html>").unwrap();
        std::fs::write(dist.join("app.wasm"), b"\0asm").unwrap();
        let login_html = base.join("login.html");
        std::fs::write(&login_html, "<html>login-page</html>").unwrap();
        let cred_path = base.join("credentials.json");
        std::fs::write(
            &cred_path,
            "\u{feff}{\"username\":\"operator\",\"password\":\"secret-lan-pw\"}",
        )
        .unwrap();

        let app = build_lan_web_router(
            AppState::new(&data, b"secret".to_vec()),
            WebAuthConfig {
                dist_dir: dist.clone(),
                lite_dir: dist,
                login_html_path: login_html,
                credentials_path: cred_path,
            },
        );

        // Wrong password case still rejected
        let bad_pw = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"username":"Operator","password":"Secret-lan-pw"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_pw.status(), StatusCode::UNAUTHORIZED);

        // Capitalized username + trailing space in password succeeds
        let ok_login = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"username":"Operator","password":"secret-lan-pw "}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_login.status(), StatusCode::OK);
        let login_bytes = ok_login.into_body().collect().await.unwrap().to_bytes();
        let login_json: serde_json::Value = serde_json::from_slice(&login_bytes).unwrap();
        let token = login_json["token"].as_str().unwrap().to_string();

        // Access /?sc_token=<token> without Cookie returns 200 + Set-Cookie
        let idx = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/?sc_token={}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(idx.status(), StatusCode::OK);
        assert!(idx.headers().get(header::SET_COOKIE).is_some());

        // Access /app.wasm without Cookie but with Referer ?sc_token=<token> returns 200
        let wasm_ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/app.wasm")
                    .header(
                        header::REFERER,
                        format!("http://desktop.local:8080/?sc_token={}", token),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(wasm_ok.status(), StatusCode::OK);

        // Bogus sc_token still blocked
        let wasm_bad = app
            .oneshot(
                Request::builder()
                    .uri("/app.wasm")
                    .header(header::REFERER, "http://desktop.local:8080/?sc_token=bogus")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(wasm_bad.status(), StatusCode::UNAUTHORIZED);

        let _ = std::fs::remove_dir_all(&base);
    }
}
