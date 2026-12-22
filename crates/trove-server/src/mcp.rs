use std::str::FromStr;
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use trove_memory::{
    HybridSearchQuery, MemoryClass, MemoryError, MemoryInput, MemoryStore, DEFAULT_NAMESPACE,
};

use crate::error::{ApiError, ApiJson};
use crate::{guard, with_db, AppState};

pub const PROTOCOL_VERSION: &str = "2024-11-05";
pub const SUPPORTED_VERSIONS: &[&str] = &["2024-11-05", "2025-03-26"];

#[derive(Debug, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    #[serde(default)]
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

fn jsonrpc_ok(id: Value, result: Value) -> Response {
    Json(json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    }))
    .into_response()
}

fn jsonrpc_err(id: Value, code: i64, message: &str) -> Response {
    Json(json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    }))
    .into_response()
}

fn negotiate_version(client: Option<&str>) -> &'static str {
    match client {
        Some(v) => SUPPORTED_VERSIONS
            .iter()
            .copied()
            .find(|&supported| supported == v)
            .unwrap_or(PROTOCOL_VERSION),
        None => PROTOCOL_VERSION,
    }
}

fn tool_specs() -> Value {
    json!([
        {
            "name": "search_memory",
            "description": "Hybrid BM25 + dense vector + graph + recency RRF search over memories.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Natural language or keyword query" },
                    "namespace": { "type": "string", "description": "Optional namespace (defaults to 'default')" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 },
                    "include_superseded": { "type": "boolean" },
                    "include_forgotten": { "type": "boolean" },
                    "as_of": { "type": "string", "description": "Optional RFC3339 timestamp for point-in-time queries" },
                    "classes": { "type": "array", "items": { "type": "string" } },
                    "tags": { "type": "array", "items": { "type": "string" } }
                },
                "required": ["query"]
            }
        },
        {
            "name": "get_profile",
            "description": "Fetch the always-on synthesized profile (static facts, dynamic context, topical buckets) for a namespace.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "namespace": { "type": "string", "description": "Namespace ID (defaults to 'default')" }
                }
            }
        },
        {
            "name": "add_memory",
            "description": "Store a new atomic memory node into a namespace and index it for hybrid search.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "content": { "type": "string" },
                    "namespace": { "type": "string" },
                    "class": { "type": "string", "enum": ["fact", "preference", "episode", "decision", "convention", "gotcha", "reference"] },
                    "statement": { "type": "string" },
                    "reason": { "type": "string" },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "importance": { "type": "number", "minimum": 0.0, "maximum": 1.0 },
                    "confidence": { "type": "number", "minimum": 0.0, "maximum": 1.0 },
                    "source_title": { "type": "string" },
                    "source_url": { "type": "string" }
                },
                "required": ["title", "content"]
            }
        },
        {
            "name": "forget_memory",
            "description": "Mark a memory node as forgotten so it is excluded from active recall and profiles.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Memory ID to forget" }
                },
                "required": ["id"]
            }
        },
        {
            "name": "supersede_memory",
            "description": "Atomically replace an existing memory with a newer version and record an updates edge.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Existing memory ID to supersede" },
                    "expected_version": { "type": "integer", "description": "Optional optimistic lock version" },
                    "title": { "type": "string" },
                    "content": { "type": "string" },
                    "class": { "type": "string" },
                    "statement": { "type": "string" },
                    "reason": { "type": "string" },
                    "tags": { "type": "array", "items": { "type": "string" } }
                },
                "required": ["id", "title", "content"]
            }
        },
        {
            "name": "get_graph",
            "description": "Return the full memory graph (nodes, typed edges, and graph statistics) for a namespace.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "namespace": { "type": "string", "description": "Namespace ID (defaults to 'default')" }
                }
            }
        },
        {
            "name": "dream",
            "description": "Run dreaming consolidation over a namespace, optionally extracting atomic memories from provided text first.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "namespace": { "type": "string", "description": "Namespace ID (defaults to 'default')" },
                    "text": { "type": "string", "description": "Optional transcript or notes to extract memories from before consolidation" },
                    "source_title": { "type": "string" }
                }
            }
        },
        {
            "name": "list_spaces",
            "description": "List all knowledge namespaces (spaces) in the Trove store.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }
    ])
}

fn resource_specs() -> Value {
    json!([
        {
            "uri": "trove://profile",
            "name": "Trove Profile",
            "description": "Always-on synthesized user/project profile (supports ?namespace=<ns>)",
            "mimeType": "application/json"
        },
        {
            "uri": "trove://spaces",
            "name": "Trove Spaces",
            "description": "All knowledge namespaces in the Trove store",
            "mimeType": "application/json"
        },
        {
            "uri": "trove://graph",
            "name": "Trove Memory Graph",
            "description": "Full memory graph nodes, edges, and stats (supports ?namespace=<ns>)",
            "mimeType": "application/json"
        }
    ])
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

fn str_vec_arg(args: &Value, key: &str) -> Vec<String> {
    args.get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn exec_tool(store: &mut MemoryStore, name: &str, args: &Value) -> Result<Value, MemoryError> {
    match name {
        "search_memory" => {
            let query_str = str_arg(args, "query")
                .ok_or_else(|| MemoryError::validation("query is required"))?;
            let ns = str_arg(args, "namespace")
                .map(ToOwned::to_owned)
                .or_else(|| Some(DEFAULT_NAMESPACE.to_string()));
            let mut classes = Vec::new();
            for raw in str_vec_arg(args, "classes") {
                classes.push(MemoryClass::from_str(&raw)?);
            }
            let tags = str_vec_arg(args, "tags");
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .unwrap_or(10);
            let q = HybridSearchQuery {
                query: query_str.to_string(),
                namespace: ns,
                classes,
                tags,
                include_superseded: args
                    .get("include_superseded")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                include_forgotten: args
                    .get("include_forgotten")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                include_inferred: args
                    .get("include_inferred")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
                limit,
                as_of: str_arg(args, "as_of").map(ToOwned::to_owned),
                touch_access: true,
            };
            let hits = store.hybrid_search(&q)?;
            Ok(serde_json::to_value(hits)?)
        }
        "get_profile" => {
            let ns = str_arg(args, "namespace").unwrap_or(DEFAULT_NAMESPACE);
            let profile = store.get_profile(ns)?;
            Ok(serde_json::to_value(profile)?)
        }
        "add_memory" => {
            let title = str_arg(args, "title")
                .ok_or_else(|| MemoryError::validation("title is required"))?;
            let content = str_arg(args, "content")
                .ok_or_else(|| MemoryError::validation("content is required"))?;
            let ns = str_arg(args, "namespace").unwrap_or(DEFAULT_NAMESPACE);
            let class = match str_arg(args, "class") {
                Some(raw) => MemoryClass::from_str(raw)?,
                None => MemoryClass::Fact,
            };
            let mut input = MemoryInput::new(title, content)
                .in_namespace(ns)
                .with_class(class);
            if let Some(stmt) = str_arg(args, "statement") {
                input = input.with_statement(stmt);
            }
            if let Some(reason) = str_arg(args, "reason") {
                input = input.with_reason(reason);
            }
            let tags = str_vec_arg(args, "tags");
            if !tags.is_empty() {
                input = input.with_tags(tags);
            }
            if let Some(imp) = args.get("importance").and_then(Value::as_f64) {
                input = input.with_importance(imp);
            }
            if let Some(conf) = args.get("confidence").and_then(Value::as_f64) {
                input = input.with_confidence(conf);
            }
            if let Some(st) = str_arg(args, "source_title") {
                input.source_title = st.to_string();
            }
            if let Some(su) = str_arg(args, "source_url") {
                input.source_url = su.to_string();
            }
            let node = store.remember(&input)?;
            Ok(serde_json::to_value(node)?)
        }
        "forget_memory" => {
            let id =
                str_arg(args, "id").ok_or_else(|| MemoryError::validation("id is required"))?;
            let node = store.forget_memory(id)?;
            Ok(serde_json::to_value(node)?)
        }
        "supersede_memory" => {
            let id =
                str_arg(args, "id").ok_or_else(|| MemoryError::validation("id is required"))?;
            let title = str_arg(args, "title")
                .ok_or_else(|| MemoryError::validation("title is required"))?;
            let content = str_arg(args, "content")
                .ok_or_else(|| MemoryError::validation("content is required"))?;
            let existing = store.get_memory(id)?;
            let expected_version = args
                .get("expected_version")
                .and_then(Value::as_i64)
                .unwrap_or(existing.version);
            let class = match str_arg(args, "class") {
                Some(raw) => MemoryClass::from_str(raw)?,
                None => existing.class,
            };
            let mut replacement = MemoryInput::new(title, content)
                .in_namespace(existing.namespace.clone())
                .with_class(class);
            if let Some(stmt) = str_arg(args, "statement") {
                replacement = replacement.with_statement(stmt);
            }
            if let Some(reason) = str_arg(args, "reason") {
                replacement = replacement.with_reason(reason);
            }
            let tags = str_vec_arg(args, "tags");
            if !tags.is_empty() {
                replacement = replacement.with_tags(tags);
            } else {
                replacement = replacement.with_tags(existing.tags);
            }
            let (previous, current) = store.supersede_memory(id, &replacement, expected_version)?;
            Ok(json!({
                "previous": previous,
                "replacement": current,
            }))
        }
        "get_graph" => {
            let ns = str_arg(args, "namespace").unwrap_or(DEFAULT_NAMESPACE);
            let graph = store.get_graph(ns)?;
            Ok(serde_json::to_value(graph)?)
        }
        "dream" => {
            let ns = str_arg(args, "namespace").unwrap_or(DEFAULT_NAMESPACE);
            let report = if let Some(text) = str_arg(args, "text").filter(|t| !t.trim().is_empty())
            {
                let src = str_arg(args, "source_title").unwrap_or("mcp-dream");
                store.dream_text(ns, text, src)?
            } else {
                store.dream(ns)?
            };
            Ok(serde_json::to_value(report)?)
        }
        "list_spaces" => {
            let spaces = store.list_namespaces()?;
            Ok(json!({ "spaces": spaces }))
        }
        _ => Err(MemoryError::validation(format!("unknown tool: {name}"))),
    }
}

fn parse_resource_uri(uri: &str) -> Option<(&str, String)> {
    let rest = uri.strip_prefix("trove://")?;
    let (base, query_opt) = match rest.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (rest, None),
    };
    let (kind, path_ns) = match base.split_once('/') {
        Some((k, n)) if !n.is_empty() => (k, Some(n.to_string())),
        _ => (base, None),
    };
    let query_ns = query_opt.and_then(|q| {
        q.split('&').find_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            if k == "namespace" && !v.is_empty() {
                Some(v.to_string())
            } else {
                None
            }
        })
    });
    let ns = query_ns
        .or(path_ns)
        .unwrap_or_else(|| DEFAULT_NAMESPACE.to_string());
    Some((kind, ns))
}

const KNOWN_TOOLS: &[&str] = &[
    "search_memory",
    "get_profile",
    "add_memory",
    "forget_memory",
    "supersede_memory",
    "get_graph",
    "dream",
    "list_spaces",
];

/// Tools that keep none of the text they are given. Secret Guard checks the
/// arguments of every other tool, so a new tool is checked until listed here.
const STORES_NO_TEXT: &[&str] = &[
    "search_memory",
    "get_profile",
    "forget_memory",
    "get_graph",
    "list_spaces",
];

pub async fn handle_mcp(
    State(state): State<Arc<AppState>>,
    ApiJson(req): ApiJson<JsonRpcRequest>,
) -> Result<Response, ApiError> {
    if req.jsonrpc != "2.0" {
        return Ok(jsonrpc_err(
            req.id.unwrap_or(Value::Null),
            -32600,
            "Invalid Request: jsonrpc must be '2.0'",
        ));
    }

    // Notifications omit `id` and expect no JSON-RPC response body.
    let Some(id) = req.id else {
        return Ok(StatusCode::ACCEPTED.into_response());
    };

    match req.method.as_str() {
        "initialize" => {
            let client_ver = req.params.get("protocolVersion").and_then(Value::as_str);
            Ok(jsonrpc_ok(
                id,
                json!({
                    "protocolVersion": negotiate_version(client_ver),
                    "capabilities": {
                        "tools": {},
                        "resources": {}
                    },
                    "serverInfo": {
                        "name": "trove-server",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
            ))
        }
        "ping" => Ok(jsonrpc_ok(id, json!({}))),
        "tools/list" => Ok(jsonrpc_ok(id, json!({ "tools": tool_specs() }))),
        "tools/call" => {
            let name = req
                .params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            if !KNOWN_TOOLS.contains(&name.as_str()) {
                return Ok(jsonrpc_err(id, -32602, &format!("unknown tool: {name}")));
            }
            let args = req
                .params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            let exec_res = with_db(&state, move |store| {
                if !STORES_NO_TEXT.contains(&name.as_str()) {
                    if let Some(message) = guard::find_secret(&args) {
                        return Ok(Err(MemoryError::validation(message)));
                    }
                }
                Ok(exec_tool(store, &name, &args))
            })
            .await?;
            match exec_res {
                Ok(val) => {
                    let text = serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into());
                    Ok(jsonrpc_ok(
                        id,
                        json!({
                            "content": [{ "type": "text", "text": text }],
                            "isError": false
                        }),
                    ))
                }
                Err(err) => Ok(jsonrpc_ok(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": err.message() }],
                        "isError": true
                    }),
                )),
            }
        }
        "resources/list" => Ok(jsonrpc_ok(id, json!({ "resources": resource_specs() }))),
        "resources/read" => {
            let uri = req
                .params
                .get("uri")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let Some((kind, ns)) = parse_resource_uri(&uri) else {
                return Ok(jsonrpc_err(id, -32602, &format!("unknown resource: {uri}")));
            };
            let kind = kind.to_string();
            if !matches!(kind.as_str(), "profile" | "spaces" | "graph") {
                return Ok(jsonrpc_err(id, -32602, &format!("unknown resource: {uri}")));
            }
            let read_res = with_db(&state, move |store| {
                let res: Result<Value, MemoryError> = match kind.as_str() {
                    "profile" => store
                        .get_profile(&ns)
                        .and_then(|p| Ok(serde_json::to_value(p)?)),
                    "spaces" => store
                        .list_namespaces()
                        .map(|spaces| json!({ "spaces": spaces })),
                    "graph" => store
                        .get_graph(&ns)
                        .and_then(|g| Ok(serde_json::to_value(g)?)),
                    _ => Err(MemoryError::not_found("unknown resource")),
                };
                Ok(res)
            })
            .await?;

            match read_res {
                Ok(val) => {
                    let text = serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into());
                    Ok(jsonrpc_ok(
                        id,
                        json!({
                            "contents": [{
                                "uri": uri,
                                "mimeType": "application/json",
                                "text": text
                            }]
                        }),
                    ))
                }
                Err(err) => Ok(jsonrpc_err(id, -32602, &err.message())),
            }
        }
        other => Ok(jsonrpc_err(
            id,
            -32601,
            &format!("Method not found: {other}"),
        )),
    }
}
