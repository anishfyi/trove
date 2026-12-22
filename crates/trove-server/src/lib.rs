//! `trove-server`: Unified HTTP server exposing:
//! - Embedded HQ Studio & site assets (with optional `static_dir` overlay)
//! - v1 Deep Memory Graph API (`/api/v1/...`)
//! - MCP-over-HTTP JSON-RPC 2.0 endpoint (`POST /api/mcp`)
//! - Backward-compatible `trove-pro` Library API (`/api/health`, `/api/library`, `/api/books`, ...)
//! - Strict local-first security invariants (loopback default, Host validation, Bearer auth,
//!   JSON Content-Type & Origin guard, CORS + Chrome Private Network Access, CSP/nosniff/no-referrer).
//! - Secret Guard: a write that contains a credential is refused before it is stored.

pub mod assets;
pub mod error;
pub mod guard;
pub mod library;
pub mod mcp;
pub mod security;
pub mod v1;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::bail;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{get, post, put};
use axum::Router;
use tokio::net::TcpListener;
use trove_memory::MemoryStore;

use crate::error::ApiError;

pub const DEFAULT_BIND: &str = "127.0.0.1:7370";
pub const MAX_BODY_BYTES: usize = 1 << 20; // 1 MiB
pub const MAX_IMPORT_BODY_BYTES: usize = 16 << 20; // 16 MiB

/// Configuration for the Trove HTTP server.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// Socket address to bind (`IP:PORT`). Defaults to `127.0.0.1:7370`.
    pub bind: String,
    /// Explicitly allow binding to non-loopback interfaces. Requires a non-empty `auth_token`.
    pub allow_lan: bool,
    /// Optional Bearer token required for `/api/*` endpoints. Mandatory on non-loopback binds.
    pub auth_token: Option<String>,
    /// Optional directory to serve static files from (takes precedence over embedded assets).
    pub static_dir: Option<PathBuf>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: DEFAULT_BIND.to_string(),
            allow_lan: false,
            auth_token: None,
            static_dir: None,
        }
    }
}

/// Shared application state passed into all Axum handlers and middleware.
pub struct AppState {
    pub store: Arc<Mutex<MemoryStore>>,
    pub config: ServerConfig,
    pub allowed_hosts: Arc<Vec<String>>,
    pub enforce_host_allowlist: bool,
}

impl AppState {
    /// Validate `config` and construct an `AppState` ready for `build_router`.
    pub fn new(store: MemoryStore, config: ServerConfig) -> anyhow::Result<Self> {
        let addr = validate_and_parse_bind(&config)?;
        Ok(Self::for_bound_addr(store, config, addr))
    }

    /// Construct an `AppState` for an already validated and bound `SocketAddr`.
    pub fn for_bound_addr(store: MemoryStore, config: ServerConfig, addr: SocketAddr) -> Self {
        let enforce_host_allowlist = !(config.allow_lan && addr.ip().is_unspecified());
        let allowed_hosts = hosts_for(&addr);
        Self {
            store: Arc::new(Mutex::new(store)),
            config,
            allowed_hosts: Arc::new(allowed_hosts),
            enforce_host_allowlist,
        }
    }

    pub fn effective_auth_token(&self) -> Option<&str> {
        self.config
            .auth_token
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
    }
}

/// Parse `config.bind` and enforce the loopback / LAN + auth_token security invariant.
pub fn validate_and_parse_bind(config: &ServerConfig) -> anyhow::Result<SocketAddr> {
    let addr: SocketAddr = config.bind.parse().map_err(|_| {
        anyhow::anyhow!(
            "invalid bind address {:?}: expected IP:PORT such as 127.0.0.1:7370",
            config.bind
        )
    })?;

    if !addr.ip().is_loopback() {
        if !config.allow_lan {
            bail!(
                "refusing to bind non-loopback address {:?}: set allow_lan=true and a non-empty auth_token",
                config.bind
            );
        }
        let has_token = config
            .auth_token
            .as_deref()
            .map(str::trim)
            .is_some_and(|t| !t.is_empty());
        if !has_token {
            bail!(
                "refusing to bind non-loopback address {:?} without a non-empty auth_token",
                config.bind
            );
        }
    }

    Ok(addr)
}

/// Compute the allowed HTTP `Host` header values for `addr`.
pub fn hosts_for(addr: &SocketAddr) -> Vec<String> {
    let port = addr.port();
    let mut hosts = vec![addr.to_string()];
    if addr.ip().is_loopback() {
        hosts.push(format!("localhost:{port}"));
        if addr.is_ipv4() {
            hosts.push(format!("[::1]:{port}"));
        } else {
            hosts.push(format!("127.0.0.1:{port}"));
        }
    }
    hosts
}

/// Run a blocking `MemoryStore` closure on Tokio's blocking thread pool.
pub(crate) async fn with_db<T, F>(state: &Arc<AppState>, f: F) -> Result<T, ApiError>
where
    F: FnOnce(&mut MemoryStore) -> Result<T, ApiError> + Send + 'static,
    T: Send + 'static,
{
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = store.lock().map_err(|_| ApiError::internal())?;
        f(&mut guard)
    })
    .await
    .map_err(|_| ApiError::internal())?
}

/// Routes that store text sent by the client. Secret Guard runs in front of all
/// of them, so add a new write route here and not in `build_router`.
fn write_routes() -> Router<Arc<AppState>> {
    // The body limit must sit outside the guard, which reads the whole body.
    let large = Router::new()
        .route("/api/v1/ns/{ns}/documents", post(v1::ingest_document))
        .route("/api/v1/ns/{ns}/sync", post(v1::sync_push))
        .route("/api/import", post(library::import_library))
        .route_layer(middleware::from_fn(guard::refuse_secrets))
        .route_layer(DefaultBodyLimit::max(MAX_IMPORT_BODY_BYTES));

    Router::new()
        .route("/api/v1/namespaces", post(v1::create_namespace))
        .route("/api/v1/ns/{ns}/memories", post(v1::create_memory))
        .route(
            "/api/v1/ns/{ns}/memories/{id}/supersede",
            post(v1::supersede_memory),
        )
        .route("/api/v1/ns/{ns}/dream", post(v1::dream))
        .route("/api/books", post(library::create_book))
        .route("/api/books/{id}/chapters", post(library::create_chapter))
        .route("/api/entries", post(library::create_entry))
        .route("/api/entries/{id}", put(library::update_entry))
        .route(
            "/api/entries/{id}/supersede",
            post(library::supersede_entry),
        )
        .route("/api/links", post(library::create_link))
        .route_layer(middleware::from_fn(guard::refuse_secrets))
        .merge(large)
}

/// Build the complete Axum router with all embedded assets, v1 API, MCP-over-HTTP,
/// backward-compatible Library API, body limits, and security middleware.
pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        // Embedded HQ Studio & site assets
        .route("/", get(assets::site_index))
        .route("/app", get(assets::app_index))
        .route("/app/", get(assets::app_index))
        .route("/assets/{*path}", get(assets::site_asset))
        .route("/fonts/{*path}", get(assets::site_asset))
        .route("/favicon.svg", get(assets::site_asset))
        .route("/favicon.ico", get(assets::favicon_ico))
        // v1 Deep Memory Graph API: reads, and actions that store no new text
        .route("/api/v1/namespaces", get(v1::list_namespaces))
        .route("/api/v1/ns/{ns}/memories", get(v1::list_memories))
        .route(
            "/api/v1/ns/{ns}/memories/{id}/forget",
            post(v1::forget_memory),
        )
        .route(
            "/api/v1/ns/{ns}/memories/{id}/review",
            post(v1::review_memory),
        )
        .route(
            "/api/v1/ns/{ns}/search",
            get(v1::search_memories_get).post(v1::search_memories_post),
        )
        .route(
            "/api/v1/ns/{ns}/recall",
            get(v1::recall_get).post(v1::recall_post),
        )
        .route("/api/v1/ns/{ns}/profile", get(v1::get_profile))
        .route("/api/v1/ns/{ns}/graph", get(v1::get_graph))
        .route("/api/v1/ns/{ns}/sync", get(v1::sync_pull))
        // MCP-over-HTTP JSON-RPC 2.0 (runs Secret Guard on the tools that write)
        .route("/api/mcp", post(mcp::handle_mcp))
        // Backward-compatible trove-pro Library API
        .route("/api/health", get(library::health))
        .route("/api/library", get(library::get_library))
        .route("/api/books/{id}", get(library::get_book))
        .route("/api/entries/{id}", get(library::get_entry))
        .route("/api/search", get(library::search_entries))
        .route("/api/recall", get(library::recall_entries))
        .route("/api/export", get(library::export_library))
        .merge(write_routes())
        // Static directory fallback (when static_dir is configured)
        .fallback(assets::static_fallback)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            security::security_guard,
        ))
        .with_state(state)
}

/// Start the Trove HTTP server using `store` and `config`.
pub async fn serve(store: MemoryStore, config: ServerConfig) -> anyhow::Result<()> {
    let addr = validate_and_parse_bind(&config)?;
    let listener = TcpListener::bind(addr).await?;
    let local_addr = listener.local_addr()?;
    let state = Arc::new(AppState::for_bound_addr(store, config, local_addr));
    let app = build_router(state);
    axum::serve(listener, app).await?;
    Ok(())
}
