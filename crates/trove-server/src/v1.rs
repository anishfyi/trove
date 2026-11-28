use std::str::FromStr;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use trove_memory::{
    DocumentInput, DreamReport, GraphView, HybridSearchHit, HybridSearchQuery, IngestResult,
    MemoryClass, MemoryInput, MemoryNode, Namespace, NamespaceInput, RecallPack, SyncApplyResult,
    SyncDelta, UserProfile,
};

use crate::error::{ApiError, ApiJson, OptionalApiJson};
use crate::{with_db, AppState};

#[derive(Debug, Serialize)]
pub struct NamespacesResponse {
    pub namespaces: Vec<Namespace>,
}

#[derive(Debug, Serialize)]
pub struct MemoriesResponse {
    pub namespace: String,
    pub memories: Vec<MemoryNode>,
    pub count: usize,
}

#[derive(Debug, Serialize)]
pub struct SupersedeMemoryResponse {
    pub previous: MemoryNode,
    pub replacement: MemoryNode,
}

#[derive(Debug, Serialize)]
pub struct HybridSearchResponse {
    pub namespace: String,
    pub query: String,
    pub hits: Vec<HybridSearchHit>,
    pub count: usize,
}

pub async fn list_namespaces(
    State(state): State<Arc<AppState>>,
) -> Result<Json<NamespacesResponse>, ApiError> {
    let namespaces = with_db(&state, |store| store.list_namespaces().map_err(Into::into)).await?;
    Ok(Json(NamespacesResponse { namespaces }))
}

pub async fn create_namespace(
    State(state): State<Arc<AppState>>,
    ApiJson(input): ApiJson<NamespaceInput>,
) -> Result<(StatusCode, Json<Namespace>), ApiError> {
    let ns = with_db(&state, move |store| {
        store.create_namespace(&input).map_err(Into::into)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(ns)))
}

#[derive(Debug, Deserialize, Default)]
pub struct ListMemoriesQuery {
    #[serde(default)]
    pub include_superseded: bool,
    #[serde(default)]
    pub include_forgotten: bool,
    #[serde(default)]
    pub class: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn list_memories(
    State(state): State<Arc<AppState>>,
    Path(ns): Path<String>,
    Query(params): Query<ListMemoriesQuery>,
) -> Result<Json<MemoriesResponse>, ApiError> {
    let class_filter = match &params.class {
        Some(raw) if !raw.trim().is_empty() => Some(MemoryClass::from_str(raw)?),
        _ => None,
    };
    let tag_filter = params
        .tag
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let ns_ret = ns.clone();
    let memories = with_db(&state, move |store| {
        store.get_namespace(&ns)?;
        let mut items = store.list_memories(
            Some(&ns),
            params.include_superseded,
            params.include_forgotten,
        )?;
        if let Some(cls) = class_filter {
            items.retain(|m| m.class == cls);
        }
        if let Some(ref tag) = tag_filter {
            items.retain(|m| m.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)));
        }
        if let Some(limit) = params.limit {
            items.truncate(limit);
        }
        Ok(items)
    })
    .await?;
    let count = memories.len();
    Ok(Json(MemoriesResponse {
        namespace: ns_ret,
        memories,
        count,
    }))
}

pub async fn create_memory(
    State(state): State<Arc<AppState>>,
    Path(ns): Path<String>,
    ApiJson(mut input): ApiJson<MemoryInput>,
) -> Result<(StatusCode, Json<MemoryNode>), ApiError> {
    input.namespace = ns;
    let node = with_db(&state, move |store| {
        store.remember(&input).map_err(Into::into)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(node)))
}

pub async fn ingest_document(
    State(state): State<Arc<AppState>>,
    Path(ns): Path<String>,
    ApiJson(mut input): ApiJson<DocumentInput>,
) -> Result<(StatusCode, Json<IngestResult>), ApiError> {
    input.namespace = ns;
    let res = with_db(&state, move |store| {
        store.ingest_document(&input).map_err(Into::into)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(res)))
}

#[derive(Debug, Deserialize)]
pub struct SupersedeMemoryRequest {
    #[serde(default)]
    pub expected_version: Option<i64>,
    pub replacement: MemoryInput,
}

pub async fn supersede_memory(
    State(state): State<Arc<AppState>>,
    Path((ns, id)): Path<(String, String)>,
    ApiJson(mut req): ApiJson<SupersedeMemoryRequest>,
) -> Result<Json<SupersedeMemoryResponse>, ApiError> {
    req.replacement.namespace = ns.clone();
    let (previous, replacement) = with_db(&state, move |store| {
        let cur = store.get_memory(&id)?;
        if cur.namespace != ns {
            return Err(ApiError::not_found(format!(
                "memory '{id}' not found in namespace '{ns}'"
            )));
        }
        let expected_version = req.expected_version.unwrap_or(cur.version);
        store
            .supersede_memory(&id, &req.replacement, expected_version)
            .map_err(Into::into)
    })
    .await?;
    Ok(Json(SupersedeMemoryResponse {
        previous,
        replacement,
    }))
}

#[derive(Debug, Deserialize, Default)]
pub struct EmptyPayload {}

pub async fn forget_memory(
    State(state): State<Arc<AppState>>,
    Path((ns, id)): Path<(String, String)>,
    OptionalApiJson(_): OptionalApiJson<EmptyPayload>,
) -> Result<Json<MemoryNode>, ApiError> {
    let mem = with_db(&state, move |store| {
        let cur = store.get_memory(&id)?;
        if cur.namespace != ns {
            return Err(ApiError::not_found(format!(
                "memory '{id}' not found in namespace '{ns}'"
            )));
        }
        store.forget_memory(&id).map_err(Into::into)
    })
    .await?;
    Ok(Json(mem))
}

#[derive(Debug, Deserialize)]
pub struct ReviewMemoryRequest {
    pub action: String,
}

pub async fn review_memory(
    State(state): State<Arc<AppState>>,
    Path((ns, id)): Path<(String, String)>,
    ApiJson(req): ApiJson<ReviewMemoryRequest>,
) -> Result<Json<MemoryNode>, ApiError> {
    let action = req.action.trim().to_ascii_lowercase();
    if action != "approve" && action != "decline" {
        return Err(ApiError::bad_request(
            "action must be 'approve' or 'decline'",
        ));
    }
    let mem = with_db(&state, move |store| {
        let cur = store.get_memory(&id)?;
        if cur.namespace != ns {
            return Err(ApiError::not_found(format!(
                "memory '{id}' not found in namespace '{ns}'"
            )));
        }
        if action == "approve" {
            store.approve_inferred(&id).map_err(Into::into)
        } else {
            store.decline_inferred(&id).map_err(Into::into)
        }
    })
    .await?;
    Ok(Json(mem))
}

#[derive(Debug, Deserialize, Default)]
pub struct SearchQueryParams {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
    #[serde(default)]
    pub include_superseded: bool,
    #[serde(default)]
    pub include_forgotten: bool,
    #[serde(default)]
    pub include_inferred: Option<bool>,
    #[serde(default)]
    pub as_of: Option<String>,
    #[serde(default)]
    pub class: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub touch_access: bool,
}

pub async fn search_memories_get(
    State(state): State<Arc<AppState>>,
    Path(ns): Path<String>,
    Query(params): Query<SearchQueryParams>,
) -> Result<Json<HybridSearchResponse>, ApiError> {
    let mut classes = Vec::new();
    if let Some(raw) = &params.class {
        for part in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            classes.push(MemoryClass::from_str(part)?);
        }
    }
    let tags = params
        .tag
        .as_deref()
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let query = HybridSearchQuery {
        query: params.q.unwrap_or_default(),
        namespace: Some(ns.clone()),
        classes,
        tags,
        include_superseded: params.include_superseded,
        include_forgotten: params.include_forgotten,
        include_inferred: params.include_inferred.unwrap_or(true),
        limit: params.limit.unwrap_or(10),
        as_of: params.as_of,
        touch_access: params.touch_access,
    };
    run_hybrid_search(state, ns, query).await
}

pub async fn search_memories_post(
    State(state): State<Arc<AppState>>,
    Path(ns): Path<String>,
    ApiJson(mut query): ApiJson<HybridSearchQuery>,
) -> Result<Json<HybridSearchResponse>, ApiError> {
    query.namespace = Some(ns.clone());
    run_hybrid_search(state, ns, query).await
}

async fn run_hybrid_search(
    state: Arc<AppState>,
    ns: String,
    query: HybridSearchQuery,
) -> Result<Json<HybridSearchResponse>, ApiError> {
    let q_echo = query.query.clone();
    let ns_echo = ns.clone();
    let hits = with_db(&state, move |store| {
        store.get_namespace(&ns)?;
        store.hybrid_search(&query).map_err(Into::into)
    })
    .await?;
    let count = hits.len();
    Ok(Json(HybridSearchResponse {
        namespace: ns_echo,
        query: q_echo,
        hits,
        count,
    }))
}

#[derive(Debug, Deserialize, Default)]
pub struct RecallQueryParams {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub max_chars: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct RecallPostRequest {
    #[serde(default, alias = "q")]
    pub query: String,
    #[serde(default)]
    pub max_chars: Option<usize>,
}

pub async fn recall_get(
    State(state): State<Arc<AppState>>,
    Path(ns): Path<String>,
    Query(params): Query<RecallQueryParams>,
) -> Result<Json<RecallPack>, ApiError> {
    let query = params.q.unwrap_or_default();
    let max_chars = params.max_chars.unwrap_or(4000);
    let pack = with_db(&state, move |store| {
        store
            .recall_pack(&ns, &query, max_chars)
            .map_err(Into::into)
    })
    .await?;
    Ok(Json(pack))
}

pub async fn recall_post(
    State(state): State<Arc<AppState>>,
    Path(ns): Path<String>,
    ApiJson(req): ApiJson<RecallPostRequest>,
) -> Result<Json<RecallPack>, ApiError> {
    let max_chars = req.max_chars.unwrap_or(4000);
    let pack = with_db(&state, move |store| {
        store
            .recall_pack(&ns, &req.query, max_chars)
            .map_err(Into::into)
    })
    .await?;
    Ok(Json(pack))
}

pub async fn get_profile(
    State(state): State<Arc<AppState>>,
    Path(ns): Path<String>,
) -> Result<Json<UserProfile>, ApiError> {
    let profile = with_db(&state, move |store| {
        store.get_profile(&ns).map_err(Into::into)
    })
    .await?;
    Ok(Json(profile))
}

pub async fn get_graph(
    State(state): State<Arc<AppState>>,
    Path(ns): Path<String>,
) -> Result<Json<GraphView>, ApiError> {
    let graph = with_db(&state, move |store| {
        store.get_graph(&ns).map_err(Into::into)
    })
    .await?;
    Ok(Json(graph))
}

#[derive(Debug, Deserialize, Default)]
pub struct DreamRequest {
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub source_title: Option<String>,
}

pub async fn dream(
    State(state): State<Arc<AppState>>,
    Path(ns): Path<String>,
    OptionalApiJson(req): OptionalApiJson<DreamRequest>,
) -> Result<Json<DreamReport>, ApiError> {
    let report = with_db(&state, move |store| {
        if let Some(ref text) = req.text {
            if !text.trim().is_empty() {
                let title = req.source_title.as_deref().unwrap_or("dream-input");
                return store.dream_text(&ns, text, title).map_err(Into::into);
            }
        }
        store.dream(&ns).map_err(Into::into)
    })
    .await?;
    Ok(Json(report))
}

#[derive(Debug, Deserialize, Default)]
pub struct SyncQueryParams {
    #[serde(default)]
    pub since_seq: i64,
}

pub async fn sync_pull(
    State(state): State<Arc<AppState>>,
    Path(ns): Path<String>,
    Query(params): Query<SyncQueryParams>,
) -> Result<Json<SyncDelta>, ApiError> {
    let delta = with_db(&state, move |store| {
        store.get_namespace(&ns)?;
        store
            .export_sync_since(params.since_seq, Some(&ns))
            .map_err(Into::into)
    })
    .await?;
    Ok(Json(delta))
}

pub async fn sync_push(
    State(state): State<Arc<AppState>>,
    Path(ns): Path<String>,
    ApiJson(delta): ApiJson<SyncDelta>,
) -> Result<Json<SyncApplyResult>, ApiError> {
    let result = with_db(&state, move |store| {
        store.ensure_namespace(&ns)?;
        store.apply_sync_delta(&delta).map_err(Into::into)
    })
    .await?;
    Ok(Json(result))
}
