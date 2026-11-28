use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use trove_memory::{
    Book, BookDetail, BookInput, Chapter, ChapterInput, Entry, EntryDetail, EntryInput,
    EntryUpdate, HealthStatus, ImportPayload, ImportResult, LibraryOverview, Link, LinkInput,
    RecallResult, SearchResults, SupersedeInput, SupersedeResult,
};

use crate::error::{ApiError, ApiJson};
use crate::{with_db, AppState};

pub async fn health(State(state): State<Arc<AppState>>) -> Result<Json<HealthStatus>, ApiError> {
    let status = with_db(&state, |store| store.health().map_err(Into::into))
        .await
        .map_err(|_| ApiError::service_unavailable("database unavailable"))?;
    Ok(Json(status))
}

pub async fn get_library(
    State(state): State<Arc<AppState>>,
) -> Result<Json<LibraryOverview>, ApiError> {
    let overview = with_db(&state, |store| store.library_overview().map_err(Into::into)).await?;
    Ok(Json(overview))
}

pub async fn get_book(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<BookDetail>, ApiError> {
    let detail = with_db(&state, move |store| {
        store.book_detail(&id).map_err(Into::into)
    })
    .await?;
    Ok(Json(detail))
}

pub async fn create_book(
    State(state): State<Arc<AppState>>,
    ApiJson(input): ApiJson<BookInput>,
) -> Result<Json<Book>, ApiError> {
    let book = with_db(&state, move |store| {
        store.create_book(&input).map_err(Into::into)
    })
    .await?;
    Ok(Json(book))
}

pub async fn create_chapter(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    ApiJson(input): ApiJson<ChapterInput>,
) -> Result<Json<Chapter>, ApiError> {
    let chapter = with_db(&state, move |store| {
        store.create_chapter(&id, &input).map_err(Into::into)
    })
    .await?;
    Ok(Json(chapter))
}

pub async fn get_entry(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<EntryDetail>, ApiError> {
    let detail = with_db(&state, move |store| {
        store.entry_detail(&id).map_err(Into::into)
    })
    .await?;
    Ok(Json(detail))
}

pub async fn create_entry(
    State(state): State<Arc<AppState>>,
    ApiJson(input): ApiJson<EntryInput>,
) -> Result<Json<Entry>, ApiError> {
    let entry = with_db(&state, move |store| {
        store.create_entry(&input).map_err(Into::into)
    })
    .await?;
    Ok(Json(entry))
}

pub async fn update_entry(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    ApiJson(input): ApiJson<EntryUpdate>,
) -> Result<Json<Entry>, ApiError> {
    let entry = with_db(&state, move |store| {
        store.update_entry(&id, &input).map_err(Into::into)
    })
    .await?;
    Ok(Json(entry))
}

pub async fn supersede_entry(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    ApiJson(input): ApiJson<SupersedeInput>,
) -> Result<Json<SupersedeResult>, ApiError> {
    let result = with_db(&state, move |store| {
        store.supersede_entry(&id, &input).map_err(Into::into)
    })
    .await?;
    Ok(Json(result))
}

pub async fn create_link(
    State(state): State<Arc<AppState>>,
    ApiJson(input): ApiJson<LinkInput>,
) -> Result<Json<Link>, ApiError> {
    let link = with_db(&state, move |store| {
        store.create_link(&input).map_err(Into::into)
    })
    .await?;
    Ok(Json(link))
}

#[derive(Debug, Deserialize, Default)]
pub struct SearchParams {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub book_id: Option<String>,
    #[serde(default)]
    pub include_history: bool,
}

pub async fn search_entries(
    State(state): State<Arc<AppState>>,
    Query(params): Query<SearchParams>,
) -> Result<Json<SearchResults>, ApiError> {
    let results = with_db(&state, move |store| {
        store
            .search(
                params.q.as_deref().unwrap_or(""),
                params.book_id.as_deref(),
                params.include_history,
            )
            .map_err(Into::into)
    })
    .await?;
    Ok(Json(results))
}

#[derive(Debug, Deserialize, Default)]
pub struct RecallParams {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub book_id: Option<String>,
    #[serde(default)]
    pub max_chars: Option<usize>,
}

pub async fn recall_entries(
    State(state): State<Arc<AppState>>,
    Query(params): Query<RecallParams>,
) -> Result<Json<RecallResult>, ApiError> {
    let result = with_db(&state, move |store| {
        store
            .recall(
                params.q.as_deref().unwrap_or(""),
                params.book_id.as_deref(),
                params.max_chars.unwrap_or(4000),
            )
            .map_err(Into::into)
    })
    .await?;
    Ok(Json(result))
}

#[derive(Debug, Deserialize, Default)]
pub struct ExportParams {
    #[serde(default)]
    pub format: Option<String>,
}

pub async fn export_library(
    State(state): State<Arc<AppState>>,
    Query(params): Query<ExportParams>,
) -> Result<Response, ApiError> {
    if params.format.as_deref() == Some("markdown") {
        let markdown = with_db(&state, |store| store.export_markdown().map_err(Into::into)).await?;
        return Response::builder()
            .header(header::CONTENT_TYPE, "text/markdown; charset=utf-8")
            .header(
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"trove-library.md\"",
            )
            .body(Body::from(markdown))
            .map_err(|_| ApiError::internal());
    }
    let export = with_db(&state, |store| store.export_json().map_err(Into::into)).await?;
    Ok(Json(export).into_response())
}

pub async fn import_library(
    State(state): State<Arc<AppState>>,
    ApiJson(payload): ApiJson<ImportPayload>,
) -> Result<Json<ImportResult>, ApiError> {
    let result = with_db(&state, move |store| {
        store.import_export(&payload).map_err(Into::into)
    })
    .await?;
    Ok(Json(result))
}
