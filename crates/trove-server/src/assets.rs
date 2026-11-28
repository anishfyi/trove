use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::error::ApiError;
use crate::AppState;

pub const SITE_INDEX_HTML: &str = include_str!("../../../site/index.html");
pub const APP_INDEX_HTML: &str = include_str!("../../../site/app/index.html");
pub const SUPERMEMORY_HQ_CSS: &str = include_str!("../../../site/assets/css/supermemory-hq.css");
pub const FLUID_CANVAS_JS: &str = include_str!("../../../site/assets/js/fluid-canvas.js");
pub const MEMORY_GRAPH_JS: &str = include_str!("../../../site/assets/js/memory-graph.js");
pub const TROVE_ENGINE_CLIENT_JS: &str =
    include_str!("../../../site/assets/js/trove-engine-client.js");
pub const LANDING_JS: &str = include_str!("../../../site/assets/js/landing.js");
pub const STUDIO_JS: &str = include_str!("../../../site/assets/js/studio.js");
pub const FAVICON_SVG: &str = include_str!("../../../site/favicon.svg");

fn content_type_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") | Some("mjs") => "text/javascript; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("txt") => "text/plain; charset=utf-8",
        Some("md") => "text/markdown; charset=utf-8",
        Some("xml") => "application/xml; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Safely resolve `rel_path` under `root` preventing any path traversal.
fn resolve_static_file(root: &Path, rel_path: &str) -> Option<PathBuf> {
    if rel_path.contains('\0') {
        return None;
    }
    let trimmed = rel_path.trim_start_matches('/');
    let mut candidate = root.to_path_buf();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => candidate.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if candidate.is_dir() {
        candidate.push("index.html");
    }
    let canon_root = std::fs::canonicalize(root).ok()?;
    let canon_file = std::fs::canonicalize(&candidate).ok()?;
    if !canon_file.starts_with(&canon_root) || !canon_file.is_file() {
        return None;
    }
    Some(canon_file)
}

async fn try_serve_from_static_dir(static_dir: Option<&Path>, rel_path: &str) -> Option<Response> {
    let root = static_dir?.to_path_buf();
    let rel = rel_path.to_string();
    let file_path = tokio::task::spawn_blocking(move || resolve_static_file(&root, &rel))
        .await
        .ok()??;
    let bytes = tokio::fs::read(&file_path).await.ok()?;
    let mime = content_type_for_path(&file_path);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, HeaderValue::from_static(mime))
        .body(Body::from(bytes))
        .ok()
}

async fn serve_asset_or_embedded(
    state: &AppState,
    rel_path: &str,
    content_type: &'static str,
    embedded: &'static str,
) -> Response {
    if let Some(resp) =
        try_serve_from_static_dir(state.config.static_dir.as_deref(), rel_path).await
    {
        return resp;
    }
    (
        [(header::CONTENT_TYPE, HeaderValue::from_static(content_type))],
        embedded,
    )
        .into_response()
}

pub async fn site_index(State(state): State<Arc<AppState>>) -> Response {
    serve_asset_or_embedded(
        &state,
        "index.html",
        "text/html; charset=utf-8",
        SITE_INDEX_HTML,
    )
    .await
}

pub async fn app_index(State(state): State<Arc<AppState>>) -> Response {
    serve_asset_or_embedded(
        &state,
        "app/index.html",
        "text/html; charset=utf-8",
        APP_INDEX_HTML,
    )
    .await
}

pub async fn supermemory_hq_css(State(state): State<Arc<AppState>>) -> Response {
    serve_asset_or_embedded(
        &state,
        "assets/css/supermemory-hq.css",
        "text/css; charset=utf-8",
        SUPERMEMORY_HQ_CSS,
    )
    .await
}

pub async fn fluid_canvas_js(State(state): State<Arc<AppState>>) -> Response {
    serve_asset_or_embedded(
        &state,
        "assets/js/fluid-canvas.js",
        "text/javascript; charset=utf-8",
        FLUID_CANVAS_JS,
    )
    .await
}

pub async fn memory_graph_js(State(state): State<Arc<AppState>>) -> Response {
    serve_asset_or_embedded(
        &state,
        "assets/js/memory-graph.js",
        "text/javascript; charset=utf-8",
        MEMORY_GRAPH_JS,
    )
    .await
}

pub async fn trove_engine_client_js(State(state): State<Arc<AppState>>) -> Response {
    serve_asset_or_embedded(
        &state,
        "assets/js/trove-engine-client.js",
        "text/javascript; charset=utf-8",
        TROVE_ENGINE_CLIENT_JS,
    )
    .await
}

pub async fn landing_js(State(state): State<Arc<AppState>>) -> Response {
    serve_asset_or_embedded(
        &state,
        "assets/js/landing.js",
        "text/javascript; charset=utf-8",
        LANDING_JS,
    )
    .await
}

pub async fn studio_js(State(state): State<Arc<AppState>>) -> Response {
    serve_asset_or_embedded(
        &state,
        "assets/js/studio.js",
        "text/javascript; charset=utf-8",
        STUDIO_JS,
    )
    .await
}

pub async fn favicon_svg(State(state): State<Arc<AppState>>) -> Response {
    serve_asset_or_embedded(&state, "favicon.svg", "image/svg+xml", FAVICON_SVG).await
}

pub async fn favicon_ico() -> StatusCode {
    StatusCode::NO_CONTENT
}

/// Static directory fallback for non-API GET requests when `static_dir` is configured.
pub async fn static_fallback(State(state): State<Arc<AppState>>, req: Request) -> Response {
    let path = req.uri().path();
    if req.method() == axum::http::Method::GET && !path.starts_with("/api/") {
        if let Some(resp) =
            try_serve_from_static_dir(state.config.static_dir.as_deref(), path).await
        {
            return resp;
        }
    }
    ApiError::not_found("route not found").into_response()
}
