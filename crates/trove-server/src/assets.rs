use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, StatusCode, Uri};
use axum::response::{IntoResponse, Response};

use crate::error::ApiError;
use crate::AppState;

/// The Studio, the home page and everything they load, carried in the binary so
/// `trove serve` works offline. Paths match the published site.
const EMBEDDED: &[(&str, &[u8])] = &[
    ("index.html", include_bytes!("../../../site/index.html")),
    (
        "app/index.html",
        include_bytes!("../../../site/app/index.html"),
    ),
    ("favicon.svg", include_bytes!("../../../site/favicon.svg")),
    (
        "assets/css/site.css",
        include_bytes!("../../../site/assets/css/site.css"),
    ),
    (
        "assets/css/studio.css",
        include_bytes!("../../../site/assets/css/studio.css"),
    ),
    (
        "assets/js/theme.js",
        include_bytes!("../../../site/assets/js/theme.js"),
    ),
    (
        "assets/js/site.js",
        include_bytes!("../../../site/assets/js/site.js"),
    ),
    (
        "assets/js/trove.js",
        include_bytes!("../../../site/assets/js/trove.js"),
    ),
    (
        "assets/js/trunk.js",
        include_bytes!("../../../site/assets/js/trunk.js"),
    ),
    (
        "assets/js/studio.js",
        include_bytes!("../../../site/assets/js/studio.js"),
    ),
    (
        "assets/js/trove-sources.js",
        include_bytes!("../../../site/assets/js/trove-sources.js"),
    ),
    (
        "assets/js/memory-graph.js",
        include_bytes!("../../../site/assets/js/memory-graph.js"),
    ),
    (
        "assets/js/trove-engine-client.js",
        include_bytes!("../../../site/assets/js/trove-engine-client.js"),
    ),
    (
        "assets/img/studio.webp",
        include_bytes!("../../../site/assets/img/studio.webp"),
    ),
    (
        "assets/img/studio-phone.webp",
        include_bytes!("../../../site/assets/img/studio-phone.webp"),
    ),
    (
        "fonts/ysabeau.woff2",
        include_bytes!("../../../site/fonts/ysabeau.woff2"),
    ),
    (
        "fonts/commit-mono.woff2",
        include_bytes!("../../../site/fonts/commit-mono.woff2"),
    ),
];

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

/// Serve `rel_path` from the static directory when one is configured, and from
/// the embedded copy otherwise.
async fn serve_asset(state: &AppState, rel_path: &str) -> Response {
    if let Some(resp) =
        try_serve_from_static_dir(state.config.static_dir.as_deref(), rel_path).await
    {
        return resp;
    }
    match EMBEDDED.iter().find(|(path, _)| *path == rel_path) {
        Some((path, bytes)) => (
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static(content_type_for_path(Path::new(path))),
            )],
            *bytes,
        )
            .into_response(),
        None => ApiError::not_found("route not found").into_response(),
    }
}

pub async fn site_index(State(state): State<Arc<AppState>>) -> Response {
    serve_asset(&state, "index.html").await
}

pub async fn app_index(State(state): State<Arc<AppState>>) -> Response {
    serve_asset(&state, "app/index.html").await
}

/// `/assets/**`, `/fonts/**` and `/favicon.svg`.
pub async fn site_asset(State(state): State<Arc<AppState>>, uri: Uri) -> Response {
    serve_asset(&state, uri.path().trim_start_matches('/')).await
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
