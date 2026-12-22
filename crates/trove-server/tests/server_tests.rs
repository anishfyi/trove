use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use serde_json::{json, Value};
use tower::ServiceExt;
use trove_memory::{MemoryInput, MemoryStore, SyncDelta};
use trove_server::{build_router, serve, AppState, ServerConfig};

const DEFAULT_HOST: &str = "127.0.0.1:7370";

fn test_app() -> axum::Router {
    let store = MemoryStore::open_memory().expect("open in-memory store");
    let state = Arc::new(AppState::new(store, ServerConfig::default()).expect("app state"));
    build_router(state)
}

fn test_app_with_config(store: MemoryStore, config: ServerConfig) -> axum::Router {
    let state = Arc::new(AppState::new(store, config).expect("app state"));
    build_router(state)
}

fn get_req(uri: &str) -> Request<Body> {
    Request::builder()
        .method(Method::GET)
        .uri(uri)
        .header(header::HOST, DEFAULT_HOST)
        .body(Body::empty())
        .unwrap()
}

fn json_req(method: Method, uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, DEFAULT_HOST)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

async fn response_json(resp: axum::response::Response) -> Value {
    let bytes = to_bytes(resp.into_body(), 32 * 1024 * 1024)
        .await
        .expect("read body");
    serde_json::from_slice(&bytes).expect("parse json body")
}

async fn response_text(resp: axum::response::Response) -> String {
    let bytes = to_bytes(resp.into_body(), 32 * 1024 * 1024)
        .await
        .expect("read body");
    String::from_utf8(bytes.to_vec()).expect("utf8 body")
}

// ---------------------------------------------------------------------------
// 1. Embedded HQ Studio & Site Assets + static_dir overlay
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_embedded_hq_studio_and_site_assets() {
    let app = test_app();

    let routes = [
        ("/", "text/html", "Trove"),
        ("/app", "text/html", "Trove Studio"),
        ("/app/", "text/html", "studio-graph-canvas"),
        ("/assets/css/site.css", "text/css", "--accent"),
        ("/assets/css/studio.css", "text/css", "Trove Studio"),
        ("/assets/js/site.js", "text/javascript", "theme"),
        ("/assets/js/trove.js", "text/javascript", "budget"),
        (
            "/assets/js/memory-graph.js",
            "text/javascript",
            "MemoryGraphCanvas",
        ),
        (
            "/assets/js/trove-engine-client.js",
            "text/javascript",
            "TroveHQClient",
        ),
        ("/assets/js/studio.js", "text/javascript", "TroveStudioApp"),
        ("/favicon.svg", "image/svg+xml", "<svg"),
    ];

    for (path, expected_ct, expected_snippet) in routes {
        let resp = app.clone().oneshot(get_req(path)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "GET {path} failed");
        let ct = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        assert!(
            ct.contains(expected_ct),
            "GET {path} expected content-type containing {expected_ct}, got {ct}"
        );
        // Verify security headers on every response
        assert!(resp.headers().contains_key(header::CONTENT_SECURITY_POLICY));
        assert_eq!(
            resp.headers()
                .get(header::X_CONTENT_TYPE_OPTIONS)
                .unwrap()
                .to_str()
                .unwrap(),
            "nosniff"
        );
        assert_eq!(
            resp.headers()
                .get(header::REFERRER_POLICY)
                .unwrap()
                .to_str()
                .unwrap(),
            "no-referrer"
        );

        let body = response_text(resp).await;
        assert!(
            body.contains(expected_snippet),
            "GET {path} body did not contain {expected_snippet:?}"
        );
    }
}

/// Every file the embedded pages ask for must be embedded too: `trove serve`
/// has no other place to get it from.
#[tokio::test]
async fn test_embedded_pages_load_only_embedded_files() {
    let app = test_app();
    for page in ["/", "/app/"] {
        let html = response_text(app.clone().oneshot(get_req(page)).await.unwrap()).await;
        let mut found = 0;
        for attr in [
            "src=\"/",
            "href=\"/assets/",
            "href=\"/fonts/",
            "href=\"/favicon",
        ] {
            for (at, _) in html.match_indices(attr) {
                let from = at + attr.find('/').unwrap();
                let path = html[from..].split('"').next().unwrap();
                let resp = app.clone().oneshot(get_req(path)).await.unwrap();
                assert_eq!(resp.status(), StatusCode::OK, "{page} needs {path}");
                found += 1;
            }
        }
        assert!(found >= 3, "{page} should load its styles and scripts");
    }

    let font = app
        .clone()
        .oneshot(get_req("/fonts/ysabeau.woff2"))
        .await
        .unwrap();
    assert_eq!(font.headers()[header::CONTENT_TYPE], "font/woff2");
    let missing = app.oneshot(get_req("/assets/js/nope.js")).await.unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_static_dir_overlay_and_traversal_blocked() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("custom.txt"), "hello-static-dir").unwrap();
    std::fs::create_dir_all(dir.path().join("app")).unwrap();
    std::fs::write(
        dir.path().join("app/index.html"),
        "<html>override-studio</html>",
    )
    .unwrap();

    let store = MemoryStore::open_memory().unwrap();
    let cfg = ServerConfig {
        static_dir: Some(dir.path().to_path_buf()),
        ..ServerConfig::default()
    };
    let app = test_app_with_config(store, cfg);

    // Override embedded /app/
    let resp = app.clone().oneshot(get_req("/app/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(response_text(resp).await, "<html>override-studio</html>");

    // Fallback serves custom file from static_dir
    let resp = app.clone().oneshot(get_req("/custom.txt")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(response_text(resp).await, "hello-static-dir");

    // Path traversal is rejected with 404
    let resp = app
        .clone()
        .oneshot(get_req("/../Cargo.toml"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------------------
// 2. v1 Deep Memory Graph API
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_v1_namespaces_and_memories_crud() {
    let app = test_app();

    // Default namespace exists
    let resp = app
        .clone()
        .oneshot(get_req("/api/v1/namespaces"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = response_json(resp).await;
    assert_eq!(body["namespaces"][0]["id"], "default");

    // Create custom namespace
    let resp = app
        .clone()
        .oneshot(json_req(
            Method::POST,
            "/api/v1/namespaces",
            json!({
                "id": "eng",
                "name": "Engineering",
                "description": "Core architecture decisions"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let ns = response_json(resp).await;
    assert_eq!(ns["id"], "eng");

    // Create memory in namespace
    let resp = app
        .clone()
        .oneshot(json_req(
            Method::POST,
            "/api/v1/ns/eng/memories",
            json!({
                "class": "decision",
                "title": "Use SQLite WAL mode",
                "content": "We switched local storage to SQLite WAL mode for concurrent reads.",
                "tags": ["sqlite", "wal"],
                "importance": 0.9
            }),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let mem = response_json(resp).await;
    assert_eq!(mem["namespace"], "eng");
    assert_eq!(mem["class"], "decision");
    assert_eq!(mem["version"], 1);

    // List memories in namespace
    let resp = app
        .clone()
        .oneshot(get_req("/api/v1/ns/eng/memories?class=decision&tag=wal"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let list = response_json(resp).await;
    assert_eq!(list["count"], 1);
    assert_eq!(list["memories"][0]["title"], "Use SQLite WAL mode");
}

#[tokio::test]
async fn test_v1_supersede_and_forget_memory() {
    let app = test_app();

    let created = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/v1/ns/default/memories",
                json!({
                    "class": "decision",
                    "title": "Auth token storage v1",
                    "content": "Store refresh tokens in Redis.",
                    "tags": ["auth"]
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    let id = created["id"].as_str().unwrap().to_string();

    // Version conflict returns 409
    let conflict_resp = app
        .clone()
        .oneshot(json_req(
            Method::POST,
            &format!("/api/v1/ns/default/memories/{id}/supersede"),
            json!({
                "expected_version": 99,
                "replacement": {
                    "class": "decision",
                    "title": "Auth token storage v2",
                    "content": "Store refresh tokens in SQLite WAL."
                }
            }),
        ))
        .await
        .unwrap();
    assert_eq!(conflict_resp.status(), StatusCode::CONFLICT);

    // Valid supersession
    let sup_resp = app
        .clone()
        .oneshot(json_req(
            Method::POST,
            &format!("/api/v1/ns/default/memories/{id}/supersede"),
            json!({
                "expected_version": 1,
                "replacement": {
                    "class": "decision",
                    "title": "Auth token storage v2",
                    "content": "Store refresh tokens in SQLite WAL with monotonic counters.",
                    "tags": ["auth", "sqlite"]
                }
            }),
        ))
        .await
        .unwrap();
    assert_eq!(sup_resp.status(), StatusCode::OK);
    let sup = response_json(sup_resp).await;
    assert_eq!(sup["previous"]["status"], "superseded");
    assert_eq!(sup["previous"]["is_latest"], false);
    assert_eq!(sup["replacement"]["is_latest"], true);
    let new_id = sup["replacement"]["id"].as_str().unwrap().to_string();

    // Forget the replacement
    let forget_resp = app
        .clone()
        .oneshot(json_req(
            Method::POST,
            &format!("/api/v1/ns/default/memories/{new_id}/forget"),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(forget_resp.status(), StatusCode::OK);
    let forgotten = response_json(forget_resp).await;
    assert_eq!(forgotten["is_forgotten"], true);
}

#[tokio::test]
async fn test_v1_review_inferred_memory() {
    let app = test_app();

    // Create two inferred memories
    let m1 = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/v1/ns/default/memories",
                json!({
                    "class": "convention",
                    "title": "Inferred rule A",
                    "content": "Always run clippy before pushing.",
                    "status": "proposed",
                    "is_inferred": true,
                    "confidence": 0.7
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    let m2 = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/v1/ns/default/memories",
                json!({
                    "class": "convention",
                    "title": "Inferred rule B",
                    "content": "Noisy derived candidate.",
                    "status": "proposed",
                    "is_inferred": true,
                    "confidence": 0.65
                }),
            ))
            .await
            .unwrap(),
    )
    .await;

    let id1 = m1["id"].as_str().unwrap();
    let id2 = m2["id"].as_str().unwrap();

    // Approve m1
    let resp = app
        .clone()
        .oneshot(json_req(
            Method::POST,
            &format!("/api/v1/ns/default/memories/{id1}/review"),
            json!({ "action": "approve" }),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let approved = response_json(resp).await;
    assert_eq!(approved["status"], "accepted");
    assert!(approved["confidence"].as_f64().unwrap() >= 0.9);

    // Decline m2
    let resp = app
        .clone()
        .oneshot(json_req(
            Method::POST,
            &format!("/api/v1/ns/default/memories/{id2}/review"),
            json!({ "action": "decline" }),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let declined = response_json(resp).await;
    assert_eq!(declined["status"], "declined");
    assert_eq!(declined["is_forgotten"], true);

    // Invalid action returns 400
    let bad = app
        .clone()
        .oneshot(json_req(
            Method::POST,
            &format!("/api/v1/ns/default/memories/{id1}/review"),
            json!({ "action": "maybe" }),
        ))
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_v1_documents_search_recall_profile_graph_dream() {
    let app = test_app();

    // Ingest document with run_dream = true
    let ingest_resp = app
        .clone()
        .oneshot(json_req(
            Method::POST,
            "/api/v1/ns/default/documents",
            json!({
                "title": "ADR-014 SQLite WAL.md",
                "source_type": "markdown",
                "content": "# Storage Architecture\n\nWe decided to use SQLite WAL mode with FTS5 for sub-15ms hybrid search.\n\n## Conventions\n\nAlways enforce Secret Guard redaction before persisting credentials or tokens.",
                "run_dream": true
            }),
        ))
        .await
        .unwrap();
    assert_eq!(ingest_resp.status(), StatusCode::CREATED);
    let ingested = response_json(ingest_resp).await;
    assert!(!ingested["chunks"].as_array().unwrap().is_empty());
    assert!(ingested["dream"].is_object());

    // Add explicit memory too
    let _ = app
        .clone()
        .oneshot(json_req(
            Method::POST,
            "/api/v1/ns/default/memories",
            json!({
                "class": "preference",
                "title": "Prefer Rust workspace crates",
                "content": "We prefer modular Rust workspace crates with zero-daemon local execution.",
                "tags": ["rust", "architecture"]
            }),
        ))
        .await
        .unwrap();

    // GET search
    let get_search = app
        .clone()
        .oneshot(get_req("/api/v1/ns/default/search?q=SQLite+WAL&limit=5"))
        .await
        .unwrap();
    assert_eq!(get_search.status(), StatusCode::OK);
    let get_search_json = response_json(get_search).await;
    assert!(get_search_json["count"].as_u64().unwrap() >= 1);

    // POST search
    let post_search = app
        .clone()
        .oneshot(json_req(
            Method::POST,
            "/api/v1/ns/default/search",
            json!({
                "query": "Rust workspace crates",
                "limit": 5
            }),
        ))
        .await
        .unwrap();
    assert_eq!(post_search.status(), StatusCode::OK);
    let post_search_json = response_json(post_search).await;
    assert!(post_search_json["count"].as_u64().unwrap() >= 1);

    // GET recall & POST recall
    let get_recall = app
        .clone()
        .oneshot(get_req("/api/v1/ns/default/recall?q=SQLite&max_chars=2000"))
        .await
        .unwrap();
    assert_eq!(get_recall.status(), StatusCode::OK);
    let pack = response_json(get_recall).await;
    assert_eq!(pack["namespace"], "default");
    assert!(pack["used_chars"].as_u64().unwrap() <= 2000);

    let post_recall = app
        .clone()
        .oneshot(json_req(
            Method::POST,
            "/api/v1/ns/default/recall",
            json!({ "query": "SQLite WAL", "max_chars": 2500 }),
        ))
        .await
        .unwrap();
    assert_eq!(post_recall.status(), StatusCode::OK);
    let pack2 = response_json(post_recall).await;
    assert!(!pack2["context"].as_str().unwrap().is_empty());

    // Profile
    let profile_resp = app
        .clone()
        .oneshot(get_req("/api/v1/ns/default/profile"))
        .await
        .unwrap();
    assert_eq!(profile_resp.status(), StatusCode::OK);
    let profile = response_json(profile_resp).await;
    assert_eq!(profile["namespace"], "default");

    // Graph
    let graph_resp = app
        .clone()
        .oneshot(get_req("/api/v1/ns/default/graph"))
        .await
        .unwrap();
    assert_eq!(graph_resp.status(), StatusCode::OK);
    let graph = response_json(graph_resp).await;
    assert!(graph["stats"]["node_count"].as_u64().unwrap() >= 1);

    // Dream endpoint (both text extraction and consolidation-only)
    let dream_resp = app
        .clone()
        .oneshot(json_req(
            Method::POST,
            "/api/v1/ns/default/dream",
            json!({
                "text": "Gotcha: Level-major sorting buries historical L5 decisions past rank 12 unless hybrid RRF interleave is active.",
                "source_title": "eval-notes"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(dream_resp.status(), StatusCode::OK);
    let dream_report = response_json(dream_resp).await;
    assert_eq!(dream_report["namespace"], "default");
}

#[tokio::test]
async fn test_v1_sync_pull_and_push_between_nodes() {
    // Node A creates a memory
    let mut store_a = MemoryStore::open_memory()
        .unwrap()
        .with_node_id("node-alpha")
        .unwrap();
    store_a
        .remember(
            &MemoryInput::new(
                "Sync test memory",
                "Replicated across devices via HLC changelog.",
            )
            .in_namespace("default"),
        )
        .unwrap();
    let app_a = test_app_with_config(store_a, ServerConfig::default());

    // Pull delta from Node A
    let pull_resp = app_a
        .oneshot(get_req("/api/v1/ns/default/sync?since_seq=0"))
        .await
        .unwrap();
    assert_eq!(pull_resp.status(), StatusCode::OK);
    let delta_val = response_json(pull_resp).await;
    let delta: SyncDelta = serde_json::from_value(delta_val.clone()).unwrap();
    assert_eq!(delta.node_id, "node-alpha");
    assert!(!delta.entries.is_empty());

    // Node B receives delta via POST /api/v1/ns/default/sync
    let store_b = MemoryStore::open_memory()
        .unwrap()
        .with_node_id("node-beta")
        .unwrap();
    let app_b = test_app_with_config(store_b, ServerConfig::default());

    let push_resp = app_b
        .clone()
        .oneshot(json_req(
            Method::POST,
            "/api/v1/ns/default/sync",
            delta_val.clone(),
        ))
        .await
        .unwrap();
    assert_eq!(push_resp.status(), StatusCode::OK);
    let applied = response_json(push_resp).await;
    assert!(applied["applied"].as_u64().unwrap() >= 1);

    // Re-applying same delta is idempotent (skipped)
    let push_again = app_b
        .clone()
        .oneshot(json_req(Method::POST, "/api/v1/ns/default/sync", delta_val))
        .await
        .unwrap();
    assert_eq!(push_again.status(), StatusCode::OK);
    let applied2 = response_json(push_again).await;
    assert_eq!(applied2["applied"], 0);
    assert!(applied2["skipped"].as_u64().unwrap() >= 1);

    // Verify Node B now holds the synced memory
    let list_b = response_json(
        app_b
            .oneshot(get_req("/api/v1/ns/default/memories"))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(list_b["count"], 1);
    assert_eq!(list_b["memories"][0]["title"], "Sync test memory");
}

// ---------------------------------------------------------------------------
// 3. Backward-compatible trove-pro Library API
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_legacy_library_books_chapters_entries_links_search_recall() {
    let app = test_app();

    // Health
    let health = response_json(app.clone().oneshot(get_req("/api/health")).await.unwrap()).await;
    assert_eq!(health["status"], "ok");
    assert_eq!(health["database"], "ok");

    // Create book
    let book = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/books",
                json!({
                    "title": "Architecture Handbook",
                    "subtitle": "Core engineering ADRs",
                    "color": "blue"
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    let book_id = book["id"].as_str().unwrap().to_string();

    // Library overview lists book
    let lib = response_json(app.clone().oneshot(get_req("/api/library")).await.unwrap()).await;
    assert_eq!(lib["books"].as_array().unwrap().len(), 1);

    // Create chapter
    let chapter = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                &format!("/api/books/{book_id}/chapters"),
                json!({ "title": "Storage" }),
            ))
            .await
            .unwrap(),
    )
    .await;
    let chapter_id = chapter["id"].as_str().unwrap().to_string();

    // Create two entries
    let e1 = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/entries",
                json!({
                    "chapter_id": chapter_id,
                    "kind": "decision",
                    "title": "Use SQLite WAL",
                    "statement": "SQLite WAL enables concurrent readers and writers.",
                    "reason": "Avoid blocking MCP readers during indexing",
                    "status": "accepted",
                    "tags": ["sqlite", "wal"]
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    let e1_id = e1["id"].as_str().unwrap().to_string();

    let e2 = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/entries",
                json!({
                    "chapter_id": chapter_id,
                    "kind": "convention",
                    "title": "Always parameterize SQL queries",
                    "statement": "Never interpolate user strings into SQL.",
                    "status": "recorded",
                    "tags": ["security"]
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    let e2_id = e2["id"].as_str().unwrap().to_string();

    // Update entry e1 via PUT
    let updated = response_json(
        app.clone()
            .oneshot(json_req(
                Method::PUT,
                &format!("/api/entries/{e1_id}"),
                json!({
                    "chapter_id": chapter_id,
                    "kind": "decision",
                    "title": "Use SQLite WAL with FTS5",
                    "statement": "SQLite WAL + FTS5 enables concurrent hybrid search.",
                    "reason": "Sub-15ms reads",
                    "status": "accepted",
                    "tags": ["sqlite", "wal", "fts5"],
                    "expected_version": 1
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(updated["version"], 2);

    // Link e2 -> e1
    let link_resp = app
        .clone()
        .oneshot(json_req(
            Method::POST,
            "/api/links",
            json!({
                "from_id": e2_id,
                "to_id": e1_id,
                "kind": "references"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(link_resp.status(), StatusCode::OK);

    // GET book detail & entry detail
    let book_detail = response_json(
        app.clone()
            .oneshot(get_req(&format!("/api/books/{book_id}")))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(book_detail["chapters"].as_array().unwrap().len(), 1);

    let entry_detail = response_json(
        app.clone()
            .oneshot(get_req(&format!("/api/entries/{e1_id}")))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(entry_detail["revisions"].as_array().unwrap().len(), 2);
    assert_eq!(entry_detail["links"].as_array().unwrap().len(), 1);

    // Supersede entry e1
    let sup = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                &format!("/api/entries/{e1_id}/supersede"),
                json!({
                    "expected_version": 2,
                    "replacement": {
                        "chapter_id": chapter_id,
                        "kind": "decision",
                        "title": "Use SQLite WAL + FTS5 + quantized vectors",
                        "statement": "Add int8 embeddings alongside FTS5.",
                        "status": "accepted",
                        "tags": ["sqlite", "vectors"]
                    }
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(sup["previous"]["status"], "superseded");
    assert_eq!(sup["replacement"]["status"], "accepted");

    // Search & Recall
    let search = response_json(
        app.clone()
            .oneshot(get_req("/api/search?q=SQLite+quantized"))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(search["mode"], "full-text");
    assert!(!search["results"].as_array().unwrap().is_empty());

    let recall = response_json(
        app.clone()
            .oneshot(get_req("/api/recall?q=SQLite&max_chars=1024"))
            .await
            .unwrap(),
    )
    .await;
    assert!(!recall["context"].as_str().unwrap().is_empty());
}

#[tokio::test]
async fn test_legacy_export_json_markdown_and_import_roundtrip() {
    let mut src_store = MemoryStore::open_memory().unwrap();
    src_store.import_seed().unwrap();
    let app_src = test_app_with_config(src_store, ServerConfig::default());

    // Export JSON
    let export_resp = app_src
        .clone()
        .oneshot(get_req("/api/export"))
        .await
        .unwrap();
    assert_eq!(export_resp.status(), StatusCode::OK);
    let exported = response_json(export_resp).await;
    assert!(!exported["books"].as_array().unwrap().is_empty());

    // Export Markdown
    let md_resp = app_src
        .oneshot(get_req("/api/export?format=markdown"))
        .await
        .unwrap();
    assert_eq!(md_resp.status(), StatusCode::OK);
    assert!(md_resp
        .headers()
        .get(header::CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .contains("text/markdown"));
    let md_text = response_text(md_resp).await;
    assert!(md_text.contains("# Trove Library"));

    // Import into fresh server
    let app_dst = test_app();
    let import_resp = app_dst
        .clone()
        .oneshot(json_req(Method::POST, "/api/import", exported))
        .await
        .unwrap();
    assert_eq!(import_resp.status(), StatusCode::OK);
    let imported = response_json(import_resp).await;
    assert!(imported["imported"]["books"].as_u64().unwrap() >= 1);
    assert!(imported["imported"]["entries"].as_u64().unwrap() >= 1);
}

#[tokio::test]
async fn test_body_limit_default_1mib_and_import_16mib() {
    let app = test_app();

    // > 1 MiB body rejected on standard mutation route
    let huge_body = format!("{{\"title\":\"{}\"}}", "a".repeat(1_200_000));
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/books")
        .header(header::HOST, DEFAULT_HOST)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(huge_body))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // > 1 MiB valid JSON payload accepted on /api/import (under 16 MiB limit)
    let padding = "x".repeat(1_200_000);
    let big_import = json!({
        "description": padding,
        "books": [],
        "chapters": [],
        "entries": [],
        "revisions": [],
        "links": []
    });
    let resp = app
        .oneshot(json_req(Method::POST, "/api/import", big_import))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

// ---------------------------------------------------------------------------
// 4. MCP-over-HTTP JSON-RPC 2.0
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_mcp_initialize_tools_list_and_resources_list() {
    let app = test_app();

    // initialize
    let init = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/mcp",
                json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": { "protocolVersion": "2025-03-26" }
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(init["jsonrpc"], "2.0");
    assert_eq!(init["id"], 1);
    assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(init["result"]["serverInfo"]["name"], "trove-server");

    // tools/list
    let tools = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/mcp",
                json!({
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "tools/list",
                    "params": {}
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for required in [
        "search_memory",
        "get_profile",
        "add_memory",
        "forget_memory",
        "supersede_memory",
        "get_graph",
        "dream",
        "list_spaces",
    ] {
        assert!(names.contains(&required), "missing MCP tool {required}");
    }

    // resources/list
    let resources = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/mcp",
                json!({
                    "jsonrpc": "2.0",
                    "id": 3,
                    "method": "resources/list",
                    "params": {}
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    let uris: Vec<&str> = resources["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["uri"].as_str().unwrap())
        .collect();
    assert!(uris.contains(&"trove://profile"));
    assert!(uris.contains(&"trove://spaces"));
    assert!(uris.contains(&"trove://graph"));
}

#[tokio::test]
async fn test_mcp_tool_calls_full_lifecycle_and_resources_read() {
    let app = test_app();

    // 1. add_memory
    let add = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/mcp",
                json!({
                    "jsonrpc": "2.0",
                    "id": 10,
                    "method": "tools/call",
                    "params": {
                        "name": "add_memory",
                        "arguments": {
                            "title": "MCP over HTTP spec",
                            "content": "Trove exposes JSON-RPC 2.0 MCP over HTTP at POST /api/mcp.",
                            "class": "fact",
                            "tags": ["mcp", "http"]
                        }
                    }
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(add["result"]["isError"], false);
    let added_mem: Value =
        serde_json::from_str(add["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let mem_id = added_mem["id"].as_str().unwrap().to_string();

    // 2. search_memory
    let search = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/mcp",
                json!({
                    "jsonrpc": "2.0",
                    "id": 11,
                    "method": "tools/call",
                    "params": {
                        "name": "search_memory",
                        "arguments": { "query": "JSON-RPC MCP HTTP" }
                    }
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(search["result"]["isError"], false);
    let hits: Value =
        serde_json::from_str(search["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(!hits.as_array().unwrap().is_empty());

    // 3. supersede_memory
    let sup = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/mcp",
                json!({
                    "jsonrpc": "2.0",
                    "id": 12,
                    "method": "tools/call",
                    "params": {
                        "name": "supersede_memory",
                        "arguments": {
                            "id": mem_id,
                            "title": "MCP over HTTP v2",
                            "content": "Trove exposes JSON-RPC 2.0 MCP at POST /api/mcp with 8 tools and 3 resources."
                        }
                    }
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(sup["result"]["isError"], false);
    let sup_json: Value =
        serde_json::from_str(sup["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let replacement_id = sup_json["replacement"]["id"].as_str().unwrap().to_string();

    // 4. get_profile, get_graph, list_spaces, dream
    for (id, tool_name, args) in [
        (13, "get_profile", json!({})),
        (14, "get_graph", json!({})),
        (15, "list_spaces", json!({})),
        (
            16,
            "dream",
            json!({ "text": "Preference: Always keep local-first zero-telemetry defaults." }),
        ),
    ] {
        let res = response_json(
            app.clone()
                .oneshot(json_req(
                    Method::POST,
                    "/api/mcp",
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "method": "tools/call",
                        "params": { "name": tool_name, "arguments": args }
                    }),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(
            res["result"]["isError"], false,
            "MCP tool {tool_name} failed: {res}"
        );
    }

    // 5. forget_memory
    let forget = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/mcp",
                json!({
                    "jsonrpc": "2.0",
                    "id": 17,
                    "method": "tools/call",
                    "params": {
                        "name": "forget_memory",
                        "arguments": { "id": replacement_id }
                    }
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(forget["result"]["isError"], false);

    // 6. resources/read for all three URIs
    for (id, uri) in [
        (20, "trove://profile"),
        (21, "trove://spaces"),
        (22, "trove://graph"),
    ] {
        let res = response_json(
            app.clone()
                .oneshot(json_req(
                    Method::POST,
                    "/api/mcp",
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "method": "resources/read",
                        "params": { "uri": uri }
                    }),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(res["result"]["contents"][0]["uri"], uri);
        assert_eq!(res["result"]["contents"][0]["mimeType"], "application/json");
    }

    // 7. Unknown tool & unknown method return proper JSON-RPC errors
    let unknown_tool = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/mcp",
                json!({
                    "jsonrpc": "2.0",
                    "id": 30,
                    "method": "tools/call",
                    "params": { "name": "nonexistent_tool", "arguments": {} }
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(unknown_tool["error"]["code"], -32602);

    let unknown_method = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/mcp",
                json!({
                    "jsonrpc": "2.0",
                    "id": 31,
                    "method": "bogus/method",
                    "params": {}
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(unknown_method["error"]["code"], -32601);

    // 8. Notification (no id) returns 202 Accepted
    let notif = app
        .oneshot(json_req(
            Method::POST,
            "/api/mcp",
            json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized",
                "params": {}
            }),
        ))
        .await
        .unwrap();
    assert_eq!(notif.status(), StatusCode::ACCEPTED);
}

// ---------------------------------------------------------------------------
// 5. Security Invariants: Non-loopback rejection, Bearer Auth, Host/Origin/CT, CORS & PNA
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_non_loopback_bind_rejected_without_allow_lan_and_auth_token() {
    // Non-loopback with allow_lan = false -> rejected
    let store = MemoryStore::open_memory().unwrap();
    let err = AppState::new(
        store,
        ServerConfig {
            bind: "0.0.0.0:7370".to_string(),
            allow_lan: false,
            auth_token: None,
            static_dir: None,
        },
    );
    assert!(err.is_err());

    // Non-loopback with allow_lan = true but no auth_token -> rejected
    let store = MemoryStore::open_memory().unwrap();
    let err = AppState::new(
        store,
        ServerConfig {
            bind: "0.0.0.0:7370".to_string(),
            allow_lan: true,
            auth_token: None,
            static_dir: None,
        },
    );
    assert!(err.is_err());

    // Non-loopback with allow_lan = true and whitespace-only auth_token -> rejected
    let store = MemoryStore::open_memory().unwrap();
    let err = serve(
        store,
        ServerConfig {
            bind: "0.0.0.0:7370".to_string(),
            allow_lan: true,
            auth_token: Some("   ".to_string()),
            static_dir: None,
        },
    )
    .await;
    assert!(err.is_err());

    // Non-loopback with allow_lan = true AND non-empty auth_token -> allowed
    let store = MemoryStore::open_memory().unwrap();
    let ok = AppState::new(
        store,
        ServerConfig {
            bind: "0.0.0.0:7370".to_string(),
            allow_lan: true,
            auth_token: Some("super-secret-lan-token".to_string()),
            static_dir: None,
        },
    );
    assert!(ok.is_ok());
}

#[tokio::test]
async fn test_bearer_auth_enforced_on_api_routes_not_static_assets() {
    let store = MemoryStore::open_memory().unwrap();
    let cfg = ServerConfig {
        bind: "127.0.0.1:7370".to_string(),
        allow_lan: false,
        auth_token: Some("tok-live-98765".to_string()),
        static_dir: None,
    };
    let app = test_app_with_config(store, cfg);

    // Missing token on /api/v1/namespaces -> 401
    let resp = app
        .clone()
        .oneshot(get_req("/api/v1/namespaces"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        resp.headers()
            .get(header::WWW_AUTHENTICATE)
            .unwrap()
            .to_str()
            .unwrap(),
        "Bearer"
    );

    // Wrong token -> 401
    let bad_req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/namespaces")
        .header(header::HOST, DEFAULT_HOST)
        .header(header::AUTHORIZATION, "Bearer wrong-token")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(bad_req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // Correct Bearer token -> 200
    let ok_req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/namespaces")
        .header(header::HOST, DEFAULT_HOST)
        .header(header::AUTHORIZATION, "Bearer tok-live-98765")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(ok_req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // Static HQ Studio asset loads without Bearer header -> 200
    let resp = app.clone().oneshot(get_req("/app/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // CORS preflight OPTIONS works without Bearer header -> 204
    let opt_req = Request::builder()
        .method(Method::OPTIONS)
        .uri("/api/v1/namespaces")
        .header(header::HOST, DEFAULT_HOST)
        .header(header::ORIGIN, "https://trove.velofy.co")
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(opt_req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn test_host_validation_content_type_and_cross_origin_rejection() {
    let app = test_app();

    // DNS rebinding / unexpected Host header -> 403
    let bad_host = Request::builder()
        .method(Method::GET)
        .uri("/api/health")
        .header(header::HOST, "evil.attacker.com:7370")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(bad_host).await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // localhost:7370 is allowed
    let localhost_req = Request::builder()
        .method(Method::GET)
        .uri("/api/health")
        .header(header::HOST, "localhost:7370")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(localhost_req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // Mutation without application/json Content-Type -> 415
    let bad_ct = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/ns/default/memories")
        .header(header::HOST, DEFAULT_HOST)
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from("title=oops"))
        .unwrap();
    let resp = app.clone().oneshot(bad_ct).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);

    // Cross-origin mutation from untrusted origin -> 403
    let evil_origin = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/ns/default/memories")
        .header(header::HOST, DEFAULT_HOST)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ORIGIN, "https://evil.example")
        .body(Body::from(
            json!({ "title": "x", "content": "y" }).to_string(),
        ))
        .unwrap();
    let resp = app.oneshot(evil_origin).await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn test_cors_and_chrome_private_network_access_preflight() {
    let app = test_app();

    // Preflight from https://trove.velofy.co with Access-Control-Request-Private-Network
    let pna_preflight = Request::builder()
        .method(Method::OPTIONS)
        .uri("/api/v1/ns/default/memories")
        .header(header::HOST, DEFAULT_HOST)
        .header(header::ORIGIN, "https://trove.velofy.co")
        .header("access-control-request-method", "POST")
        .header(
            "access-control-request-headers",
            "content-type, authorization",
        )
        .header("access-control-request-private-network", "true")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(pna_preflight).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        resp.headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap()
            .to_str()
            .unwrap(),
        "https://trove.velofy.co"
    );
    assert_eq!(
        resp.headers()
            .get("access-control-allow-private-network")
            .unwrap()
            .to_str()
            .unwrap(),
        "true"
    );
    assert!(resp
        .headers()
        .get(header::ACCESS_CONTROL_ALLOW_METHODS)
        .unwrap()
        .to_str()
        .unwrap()
        .contains("POST"));

    // Preflight from loopback origin http://localhost:5173
    let local_preflight = Request::builder()
        .method(Method::OPTIONS)
        .uri("/api/health")
        .header(header::HOST, DEFAULT_HOST)
        .header(header::ORIGIN, "http://localhost:5173")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(local_preflight).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        resp.headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap()
            .to_str()
            .unwrap(),
        "http://localhost:5173"
    );
    assert_eq!(
        resp.headers()
            .get("access-control-allow-private-network")
            .unwrap()
            .to_str()
            .unwrap(),
        "true"
    );

    // Preflight from untrusted origin is rejected
    let evil_preflight = Request::builder()
        .method(Method::OPTIONS)
        .uri("/api/health")
        .header(header::HOST, DEFAULT_HOST)
        .header(header::ORIGIN, "https://evil.example")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(evil_preflight).await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    assert!(!resp
        .headers()
        .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN));

    // Actual GET from https://trove.velofy.co receives CORS + PNA headers
    let bridged_get = Request::builder()
        .method(Method::GET)
        .uri("/api/health")
        .header(header::HOST, DEFAULT_HOST)
        .header(header::ORIGIN, "https://trove.velofy.co")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(bridged_get).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap()
            .to_str()
            .unwrap(),
        "https://trove.velofy.co"
    );
    assert_eq!(
        resp.headers()
            .get("access-control-allow-private-network")
            .unwrap()
            .to_str()
            .unwrap(),
        "true"
    );

    // Actual POST from https://trove.velofy.co succeeds
    let bridged_post = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/ns/default/memories")
        .header(header::HOST, DEFAULT_HOST)
        .header(header::ORIGIN, "https://trove.velofy.co")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "title": "Cross-origin bridge test",
                "content": "Bridged cleanly from trove.velofy.co to 127.0.0.1:7370."
            })
            .to_string(),
        ))
        .unwrap();
    let resp = app.oneshot(bridged_post).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn test_unknown_namespace_and_missing_memory_return_404() {
    let app = test_app();

    let resp = app
        .clone()
        .oneshot(get_req("/api/v1/ns/does-not-exist/profile"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    let resp = app
        .clone()
        .oneshot(get_req("/api/v1/ns/does-not-exist/graph"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    let resp = app
        .oneshot(json_req(
            Method::POST,
            "/api/v1/ns/default/memories/missing-id/forget",
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_cross_namespace_memory_mutation_rejected() {
    let app = test_app();

    // Create memory in ns "alpha"
    let mem = response_json(
        app.clone()
            .oneshot(json_req(
                Method::POST,
                "/api/v1/ns/alpha/memories",
                json!({
                    "title": "Alpha secret",
                    "content": "Scoped strictly to alpha namespace."
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    let id = mem["id"].as_str().unwrap();

    // Attempting to forget it via namespace "default" must return 404
    let resp = app
        .oneshot(json_req(
            Method::POST,
            &format!("/api/v1/ns/default/memories/{id}/forget"),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_lan_mode_with_bearer_token_allows_lan_host_and_enforces_auth() {
    let store = MemoryStore::open_memory().unwrap();
    let cfg = ServerConfig {
        bind: "0.0.0.0:7370".to_string(),
        allow_lan: true,
        auth_token: Some("lan-token-xyz".to_string()),
        static_dir: None,
    };
    let app = test_app_with_config(store, cfg);

    // Without auth on LAN IP host -> 401
    let no_auth = Request::builder()
        .method(Method::GET)
        .uri("/api/health")
        .header(header::HOST, "192.168.1.42:7370")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(no_auth).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // With valid Bearer token on LAN IP host -> 200
    let with_auth = Request::builder()
        .method(Method::GET)
        .uri("/api/health")
        .header(header::HOST, "192.168.1.42:7370")
        .header(header::AUTHORIZATION, "Bearer lan-token-xyz")
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(with_auth).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

// ---------------------------------------------------------------------------
// Secret Guard: nothing with a credential in it reaches the store
// ---------------------------------------------------------------------------

/// A made-up token, joined at runtime so no scannable literal ships.
fn fake_token() -> String {
    ["ghp_", &"Ab12Cd34Ef56".repeat(3)].concat()
}

/// A library with one book, chapter and entry, plus one memory: enough for every
/// write route to have something real to change.
async fn app_with_content() -> (axum::Router, Value) {
    let app = test_app();
    let send = |method, uri: String, body| {
        let app = app.clone();
        async move {
            let resp = app.oneshot(json_req(method, &uri, body)).await.unwrap();
            assert!(resp.status().is_success(), "{uri}: {}", resp.status());
            response_json(resp).await
        }
    };
    let book = send(
        Method::POST,
        "/api/books".into(),
        json!({ "title": "Book" }),
    )
    .await;
    let chapter = send(
        Method::POST,
        format!("/api/books/{}/chapters", book["id"].as_str().unwrap()),
        json!({ "title": "Chapter" }),
    )
    .await;
    let entry = send(
        Method::POST,
        "/api/entries".into(),
        json!({ "chapter_id": chapter["id"], "kind": "decision", "title": "Entry",
                "statement": "Use SQLite.", "status": "proposed" }),
    )
    .await;
    let memory = send(
        Method::POST,
        "/api/v1/ns/default/memories".into(),
        json!({ "title": "Memory", "content": "Use SQLite." }),
    )
    .await;
    let ids = json!({ "book": book["id"], "chapter": chapter["id"],
                      "entry": entry["id"], "memory": memory["id"] });
    (app, ids)
}

/// Everything the server will hand back, as one string.
async fn everything_stored(app: &axum::Router) -> String {
    let mut all = String::new();
    for uri in [
        "/api/export",
        "/api/v1/namespaces",
        "/api/v1/ns/default/memories?include_superseded=true&include_forgotten=true",
        "/api/v1/ns/default/graph",
        "/api/v1/ns/default/sync?since_seq=0",
    ] {
        let resp = app.clone().oneshot(get_req(uri)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{uri}");
        let mut body = response_json(resp).await;
        if let Some(export) = body.as_object_mut() {
            export.remove("exported_at"); // the time of asking, not content
        }
        all.push_str(&body.to_string());
    }
    all
}

#[tokio::test]
async fn test_every_write_route_refuses_a_secret() {
    let (app, ids) = app_with_content().await;
    let id = |k: &str| ids[k].as_str().unwrap().to_string();
    let bad = format!("Deploy with {}", fake_token());
    let entry = json!({ "chapter_id": ids["chapter"], "kind": "decision", "title": "New",
                        "statement": "s", "body": bad, "status": "proposed" });
    let mut update = entry.clone();
    update["expected_version"] = json!(1);

    let writes = [
        (
            Method::POST,
            "/api/v1/namespaces".to_string(),
            json!({ "name": "Team", "org_context": bad }),
            "org_context",
        ),
        (
            Method::POST,
            "/api/v1/ns/default/memories".to_string(),
            json!({ "title": "t", "content": bad }),
            "content",
        ),
        (
            Method::POST,
            "/api/v1/ns/default/memories".to_string(),
            json!({ "title": "t", "content": "c", "tags": ["ok", bad] }),
            "tags[1]",
        ),
        (
            Method::POST,
            format!("/api/v1/ns/default/memories/{}/supersede", id("memory")),
            json!({ "replacement": { "title": "t", "reason": bad } }),
            "replacement.reason",
        ),
        (
            Method::POST,
            "/api/v1/ns/default/documents".to_string(),
            json!({ "title": "t", "content": format!("# Runbook\n\n{bad}") }),
            "content, line 3",
        ),
        (
            Method::POST,
            "/api/v1/ns/default/dream".to_string(),
            json!({ "text": bad }),
            "text",
        ),
        (
            Method::POST,
            "/api/v1/ns/default/sync".to_string(),
            json!({ "node_id": "other", "since_seq": 0, "latest_seq": 1, "entries": [{
            "seq": 1, "op": "upsert", "entity_type": "namespace", "entity_id": "x", "namespace": "x", "node_id": "other", "hlc_ts": "1",
            "payload_json": { "id": "x", "name": "x", "description": bad, "org_context": "", "created_at": "2026-01-01T00:00:00Z" } }] }),
            "entries[0].payload_json.description",
        ),
        (
            Method::POST,
            "/api/books".to_string(),
            json!({ "title": "t", "subtitle": bad }),
            "subtitle",
        ),
        (
            Method::POST,
            format!("/api/books/{}/chapters", id("book")),
            json!({ "title": bad }),
            "title",
        ),
        (
            Method::POST,
            "/api/entries".to_string(),
            entry.clone(),
            "body",
        ),
        (
            Method::PUT,
            format!("/api/entries/{}", id("entry")),
            update,
            "body",
        ),
        (
            Method::POST,
            format!("/api/entries/{}/supersede", id("entry")),
            json!({ "expected_version": 1, "replacement": entry }),
            "replacement.body",
        ),
        (
            Method::POST,
            "/api/links".to_string(),
            json!({ "from_id": ids["entry"], "to_id": bad, "kind": "related" }),
            "to_id",
        ),
        (
            Method::POST,
            "/api/import".to_string(),
            json!({ "description": bad }),
            "description",
        ),
        // A secret in the address, not in the body.
        (
            Method::POST,
            format!("/api/v1/ns/{}/memories", fake_token()),
            json!({ "title": "t", "content": "c" }),
            "ns",
        ),
    ];

    let before = everything_stored(&app).await;
    for (method, uri, body, place) in writes {
        let resp = app
            .clone()
            .oneshot(json_req(method.clone(), &uri, body))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "{method} {uri}");
        let error = response_json(resp).await["error"].clone();
        assert_eq!(error["code"], "possible_secret", "{method} {uri}: {error}");
        let message = error["message"].as_str().unwrap();
        assert!(
            message.contains(&format!("secret in {place}")),
            "{method} {uri}: {message}"
        );
        assert!(
            !message.contains(&fake_token()),
            "{method} {uri} echoed the secret"
        );
    }
    assert_eq!(
        before,
        everything_stored(&app).await,
        "a refused write changed the store"
    );
}

#[tokio::test]
async fn test_mcp_tools_that_write_refuse_a_secret() {
    let (app, ids) = app_with_content().await;
    let bad = format!("Deploy with {}", fake_token());
    let call = |name: &str, arguments: Value| {
        let app = app.clone();
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                           "params": { "name": name, "arguments": arguments } });
        async move {
            let resp = app
                .oneshot(json_req(Method::POST, "/api/mcp", body))
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::OK);
            response_json(resp).await["result"].clone()
        }
    };

    let before = everything_stored(&app).await;
    for (name, arguments) in [
        ("add_memory", json!({ "title": "t", "content": bad })),
        (
            "supersede_memory",
            json!({ "id": ids["memory"], "title": bad, "content": "c" }),
        ),
        ("dream", json!({ "text": bad })),
    ] {
        let result = call(name, arguments).await;
        assert_eq!(result["isError"], true, "{name}");
        let text = result["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("possible secret"), "{name}: {text}");
        assert!(!text.contains(&fake_token()), "{name} echoed the secret");
    }
    assert_eq!(
        before,
        everything_stored(&app).await,
        "a refused tool call changed the store"
    );

    // Searching for a leaked key is how someone finds out where it went.
    let result = call("search_memory", json!({ "query": bad })).await;
    assert_eq!(result["isError"], false);
    let clean = call(
        "add_memory",
        json!({ "title": "t", "content": "Rotate keys monthly." }),
    )
    .await;
    assert_eq!(clean["isError"], false);
}

#[tokio::test]
async fn test_secret_guard_leaves_reads_large_documents_and_bad_json_alone() {
    let (app, _) = app_with_content().await;
    let search = json!({ "query": fake_token() });
    for uri in ["/api/v1/ns/default/search", "/api/v1/ns/default/recall"] {
        let resp = app
            .clone()
            .oneshot(json_req(Method::POST, uri, search.clone()))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{uri}");
    }

    // Past the 1 MiB default, inside the 16 MiB limit for documents.
    let mut content = "A line about the storage engine.\n".repeat(40_000);
    let doc = |content: &str| {
        json_req(
            Method::POST,
            "/api/v1/ns/default/documents",
            json!({ "title": "Big", "content": content }),
        )
    };
    content.push_str(&fake_token());
    let resp = app.clone().oneshot(doc(&content)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let error = response_json(resp).await["error"].clone();
    assert!(
        error["message"].as_str().unwrap().contains("line 40001"),
        "{error}"
    );
    content.truncate(content.len() - fake_token().len());
    let resp = app.clone().oneshot(doc(&content)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    // Bodies the handler would reject anyway keep their usual answers.
    let huge = json!({ "title": "t", "content": "a ".repeat(700_000) });
    let resp = app
        .clone()
        .oneshot(json_req(Method::POST, "/api/v1/ns/default/memories", huge))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let mut broken = json_req(Method::POST, "/api/books", json!({}));
    *broken.body_mut() = Body::from("{ not json");
    let resp = app.clone().oneshot(broken).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        response_json(resp).await["error"]["code"],
        "invalid_request"
    );
    let resp = app
        .clone()
        .oneshot(json_req(Method::DELETE, "/api/books", json!({})))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::METHOD_NOT_ALLOWED);
}
