use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{MemoryError, MemoryResult};

// ---------------------------------------------------------------------------
// Backward-compatible Trove Library constants & domain types
// ---------------------------------------------------------------------------

pub const KINDS: &[&str] = &[
    "decision",
    "convention",
    "fact",
    "gotcha",
    "question",
    "research",
    "reference",
];

pub const WRITE_STATUSES: &[&str] = &["proposed", "accepted", "recorded"];

pub const IMPORT_STATUSES: &[&str] = &["proposed", "accepted", "recorded", "superseded"];

pub const LINK_KINDS: &[&str] = &["references", "contradicts"];

pub const IMPORT_LINK_KINDS: &[&str] = &["references", "contradicts", "supersedes"];

pub const COLORS: &[&str] = &["blue", "orange", "green", "purple"];

pub const MAX_ID_CHARS: usize = 240;
pub const MAX_TITLE_CHARS: usize = 240;
pub const MAX_STATEMENT_CHARS: usize = 4_000;
pub const MAX_BODY_CHARS: usize = 40_000;
pub const MAX_REASON_CHARS: usize = 4_000;
pub const MAX_SOURCE_TITLE_CHARS: usize = 300;
pub const MAX_SOURCE_URL_CHARS: usize = 2_000;
pub const MAX_TAGS: usize = 24;
pub const MAX_TAG_CHARS: usize = 80;
pub const MAX_BOOK_TITLE_CHARS: usize = 240;
pub const MAX_SUBTITLE_CHARS: usize = 300;
pub const MAX_CHAPTER_TITLE_CHARS: usize = 240;

pub const DEFAULT_NAMESPACE: &str = "default";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Book {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub color: String,
    pub position: i64,
    pub chapter_count: i64,
    pub entry_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chapter {
    pub id: String,
    pub book_id: String,
    pub title: String,
    pub position: i64,
}

fn default_version() -> i64 {
    1
}

fn default_color() -> String {
    "blue".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub chapter_id: String,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub statement: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub reason: String,
    pub status: String,
    #[serde(default)]
    pub source_title: String,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default = "default_version")]
    pub version: i64,
    #[serde(default)]
    pub superseded_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexCard {
    pub id: String,
    pub book_id: String,
    pub book_title: String,
    pub chapter_id: String,
    pub chapter_title: String,
    pub kind: String,
    pub title: String,
    pub statement: String,
    pub reason: String,
    pub status: String,
    pub tags: Vec<String>,
    pub source_title: String,
    pub source_url: String,
    pub updated_at: String,
    pub version: i64,
    pub superseded_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Revision {
    pub entry_id: String,
    pub version: i64,
    pub snapshot: serde_json::Value,
    #[serde(default)]
    pub recorded_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Link {
    pub from_id: String,
    pub to_id: String,
    pub kind: String,
    pub created_at: String,
    pub from_title: String,
    pub to_title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterDetail {
    pub id: String,
    pub book_id: String,
    pub title: String,
    pub position: i64,
    pub entries: Vec<IndexCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookDetail {
    pub book: Book,
    pub chapters: Vec<ChapterDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryOverview {
    pub description: String,
    pub books: Vec<Book>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntryDetail {
    pub entry: Entry,
    pub book_id: String,
    pub book_title: String,
    pub chapter_title: String,
    pub revisions: Vec<Revision>,
    pub links: Vec<Link>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchResults {
    pub results: Vec<IndexCard>,
    pub mode: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecallEntry {
    pub id: String,
    pub title: String,
    pub statement: String,
    pub reason: String,
    pub source_url: String,
    pub status: String,
    pub book_id: String,
    pub chapter_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecallResult {
    pub entries: Vec<RecallEntry>,
    pub context: String,
    pub used_chars: usize,
    pub max_chars: usize,
    pub truncated: bool,
    pub mode: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupersedeResult {
    pub previous: Entry,
    pub replacement: Entry,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthCounts {
    pub books: i64,
    pub chapters: i64,
    pub entries: i64,
    pub revisions: i64,
    pub links: i64,
    #[serde(default)]
    pub namespaces: i64,
    #[serde(default)]
    pub memories: i64,
    #[serde(default)]
    pub edges: i64,
    #[serde(default)]
    pub documents: i64,
    #[serde(default)]
    pub chunks: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct HealthStatus {
    pub status: &'static str,
    pub database: &'static str,
    pub counts: HealthCounts,
}

#[derive(Debug, Clone, Serialize)]
pub struct Export {
    pub description: String,
    pub exported_at: String,
    pub books: Vec<serde_json::Value>,
    pub chapters: Vec<serde_json::Value>,
    pub entries: Vec<Entry>,
    pub revisions: Vec<Revision>,
    pub links: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportBook {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default)]
    pub position: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportChapter {
    pub id: String,
    pub book_id: String,
    pub title: String,
    #[serde(default)]
    pub position: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportLink {
    pub from_id: String,
    pub to_id: String,
    pub kind: String,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPayload {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub exported_at: String,
    #[serde(default)]
    pub books: Vec<ExportBook>,
    #[serde(default)]
    pub chapters: Vec<ExportChapter>,
    #[serde(default)]
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub revisions: Vec<Revision>,
    #[serde(default)]
    pub links: Vec<ExportLink>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ImportCounts {
    pub books: usize,
    pub chapters: usize,
    pub entries: usize,
    pub revisions: usize,
    pub links: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ImportResult {
    pub imported: ImportCounts,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BookInput {
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default = "default_color")]
    pub color: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChapterInput {
    pub title: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EntryInput {
    pub chapter_id: String,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub statement: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub reason: String,
    pub status: String,
    #[serde(default)]
    pub source_title: String,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EntryUpdate {
    pub chapter_id: String,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub statement: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub reason: String,
    pub status: String,
    #[serde(default)]
    pub source_title: String,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub expected_version: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SupersedeInput {
    pub expected_version: i64,
    pub replacement: EntryInput,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LinkInput {
    pub from_id: String,
    pub to_id: String,
    pub kind: String,
}

impl From<&EntryUpdate> for EntryInput {
    fn from(u: &EntryUpdate) -> Self {
        EntryInput {
            chapter_id: u.chapter_id.clone(),
            kind: u.kind.clone(),
            title: u.title.clone(),
            statement: u.statement.clone(),
            body: u.body.clone(),
            reason: u.reason.clone(),
            status: u.status.clone(),
            source_title: u.source_title.clone(),
            source_url: u.source_url.clone(),
            tags: u.tags.clone(),
        }
    }
}

// ---------------------------------------------------------------------------
// Deep Memory Graph domain types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Namespace {
    pub id: String,
    pub name: String,
    pub description: String,
    pub org_context: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamespaceInput {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub org_context: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum MemoryClass {
    Fact,
    Preference,
    Episode,
    Decision,
    Convention,
    Gotcha,
    Reference,
}

impl MemoryClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fact => "fact",
            Self::Preference => "preference",
            Self::Episode => "episode",
            Self::Decision => "decision",
            Self::Convention => "convention",
            Self::Gotcha => "gotcha",
            Self::Reference => "reference",
        }
    }

    pub fn default_half_life_days(self) -> f64 {
        match self {
            Self::Episode => 14.0,
            Self::Gotcha => 90.0,
            Self::Fact => 180.0,
            Self::Preference => 240.0,
            Self::Decision => 365.0,
            Self::Convention => 365.0,
            Self::Reference => 365.0,
        }
    }
}

impl fmt::Display for MemoryClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for MemoryClass {
    type Err = MemoryError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "fact" => Ok(Self::Fact),
            "preference" => Ok(Self::Preference),
            "episode" => Ok(Self::Episode),
            "decision" => Ok(Self::Decision),
            "convention" => Ok(Self::Convention),
            "gotcha" => Ok(Self::Gotcha),
            "reference" => Ok(Self::Reference),
            other => Err(MemoryError::validation(format!(
                "unknown memory class: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    Updates,
    Extends,
    Derives,
    References,
    Contradicts,
    DependsOn,
    Contains,
}

impl EdgeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Updates => "updates",
            Self::Extends => "extends",
            Self::Derives => "derives",
            Self::References => "references",
            Self::Contradicts => "contradicts",
            Self::DependsOn => "depends_on",
            Self::Contains => "contains",
        }
    }
}

impl fmt::Display for EdgeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for EdgeKind {
    type Err = MemoryError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "updates" => Ok(Self::Updates),
            "extends" => Ok(Self::Extends),
            "derives" => Ok(Self::Derives),
            "references" => Ok(Self::References),
            "contradicts" => Ok(Self::Contradicts),
            "depends_on" => Ok(Self::DependsOn),
            "contains" => Ok(Self::Contains),
            other => Err(MemoryError::validation(format!(
                "unknown edge kind: {other}"
            ))),
        }
    }
}

pub const MEMORY_STATUSES: &[&str] = &[
    "active",
    "proposed",
    "accepted",
    "recorded",
    "superseded",
    "archived",
    "declined",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryNode {
    pub id: String,
    pub namespace: String,
    pub class: MemoryClass,
    pub title: String,
    pub content: String,
    pub statement: String,
    pub reason: String,
    pub status: String,
    pub is_latest: bool,
    pub is_inferred: bool,
    pub is_forgotten: bool,
    pub confidence: f64,
    pub importance: f64,
    pub valid_from: Option<String>,
    pub valid_until: Option<String>,
    pub forget_after: Option<String>,
    pub decay_half_life_days: f64,
    pub access_count: i64,
    pub last_accessed_at: Option<String>,
    pub tags: Vec<String>,
    pub metadata_json: serde_json::Value,
    pub source_title: String,
    pub source_url: String,
    pub version: i64,
    pub superseded_by: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

fn default_namespace() -> String {
    DEFAULT_NAMESPACE.to_string()
}

fn default_memory_class() -> MemoryClass {
    MemoryClass::Fact
}

fn default_memory_status() -> String {
    "active".to_string()
}

fn default_confidence() -> f64 {
    0.9
}

fn default_importance() -> f64 {
    0.5
}

fn default_metadata() -> serde_json::Value {
    serde_json::Value::Object(serde_json::Map::new())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryInput {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default = "default_namespace")]
    pub namespace: String,
    #[serde(default = "default_memory_class")]
    pub class: MemoryClass,
    pub title: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub statement: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default = "default_memory_status")]
    pub status: String,
    #[serde(default)]
    pub is_inferred: bool,
    #[serde(default = "default_confidence")]
    pub confidence: f64,
    #[serde(default = "default_importance")]
    pub importance: f64,
    #[serde(default)]
    pub valid_from: Option<String>,
    #[serde(default)]
    pub valid_until: Option<String>,
    #[serde(default)]
    pub forget_after: Option<String>,
    #[serde(default)]
    pub decay_half_life_days: Option<f64>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_metadata")]
    pub metadata_json: serde_json::Value,
    #[serde(default)]
    pub source_title: String,
    #[serde(default)]
    pub source_url: String,
}

impl MemoryInput {
    pub fn new(title: impl Into<String>, content: impl Into<String>) -> Self {
        let content = content.into();
        let statement = content.lines().next().unwrap_or("").trim().to_string();
        Self {
            id: None,
            namespace: DEFAULT_NAMESPACE.to_string(),
            class: MemoryClass::Fact,
            title: title.into(),
            content,
            statement,
            reason: String::new(),
            status: "active".to_string(),
            is_inferred: false,
            confidence: 0.9,
            importance: 0.5,
            valid_from: None,
            valid_until: None,
            forget_after: None,
            decay_half_life_days: None,
            tags: Vec::new(),
            metadata_json: default_metadata(),
            source_title: String::new(),
            source_url: String::new(),
        }
    }

    pub fn in_namespace(mut self, ns: impl Into<String>) -> Self {
        self.namespace = ns.into();
        self
    }

    pub fn with_class(mut self, class: MemoryClass) -> Self {
        self.class = class;
        self
    }

    pub fn with_statement(mut self, statement: impl Into<String>) -> Self {
        self.statement = statement.into();
        self
    }

    pub fn with_reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = reason.into();
        self
    }

    pub fn with_tags(mut self, tags: Vec<String>) -> Self {
        self.tags = tags;
        self
    }

    pub fn with_importance(mut self, importance: f64) -> Self {
        self.importance = importance;
        self
    }

    pub fn with_confidence(mut self, confidence: f64) -> Self {
        self.confidence = confidence;
        self
    }

    pub fn with_forget_after(mut self, ts: impl Into<String>) -> Self {
        self.forget_after = Some(ts.into());
        self
    }

    pub fn with_half_life(mut self, days: f64) -> Self {
        self.decay_half_life_days = Some(days);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryUpdate {
    #[serde(default)]
    pub class: Option<MemoryClass>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub statement: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub confidence: Option<f64>,
    #[serde(default)]
    pub importance: Option<f64>,
    #[serde(default)]
    pub valid_until: Option<Option<String>>,
    #[serde(default)]
    pub forget_after: Option<Option<String>>,
    #[serde(default)]
    pub decay_half_life_days: Option<f64>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub metadata_json: Option<serde_json::Value>,
    #[serde(default)]
    pub source_title: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    pub expected_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Document {
    pub id: String,
    pub namespace: String,
    pub title: String,
    pub source_type: String,
    pub source_url: String,
    pub content: String,
    pub content_hash: String,
    pub metadata_json: serde_json::Value,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentInput {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default = "default_namespace")]
    pub namespace: String,
    pub title: String,
    #[serde(default)]
    pub source_type: String,
    #[serde(default)]
    pub source_url: String,
    pub content: String,
    #[serde(default = "default_metadata")]
    pub metadata_json: serde_json::Value,
    #[serde(default)]
    pub run_dream: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chunk {
    pub id: String,
    pub document_id: String,
    pub namespace: String,
    pub chunk_index: i64,
    pub heading_path: String,
    pub content: String,
    pub char_start: i64,
    pub char_end: i64,
    pub token_estimate: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkHit {
    pub chunk: Chunk,
    pub document_title: String,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEdge {
    pub id: String,
    pub namespace: String,
    pub from_id: String,
    pub to_id: String,
    pub kind: EdgeKind,
    pub weight: f64,
    pub rationale: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEdgeInput {
    #[serde(default = "default_namespace")]
    pub namespace: String,
    pub from_id: String,
    pub to_id: String,
    pub kind: EdgeKind,
    #[serde(default)]
    pub weight: Option<f64>,
    #[serde(default)]
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserProfile {
    pub namespace: String,
    pub static_facts: Vec<String>,
    pub dynamic_context: Vec<String>,
    pub buckets: BTreeMap<String, Vec<String>>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncEntry {
    pub seq: i64,
    pub op: String,
    pub entity_type: String,
    pub entity_id: String,
    pub namespace: String,
    pub payload_json: serde_json::Value,
    pub node_id: String,
    pub hlc_ts: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncDelta {
    pub node_id: String,
    pub since_seq: i64,
    pub latest_seq: i64,
    pub entries: Vec<SyncEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncApplyResult {
    pub applied: usize,
    pub skipped: usize,
    pub latest_seq: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GraphStats {
    pub node_count: usize,
    pub edge_count: usize,
    pub latest_count: usize,
    pub inferred_count: usize,
    pub forgotten_count: usize,
    pub by_class: BTreeMap<String, usize>,
    pub by_edge_kind: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphView {
    pub namespace: String,
    pub nodes: Vec<MemoryNode>,
    pub edges: Vec<MemoryEdge>,
    pub stats: GraphStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LineageStep {
    pub memory_id: String,
    pub title: String,
    pub edge_kind: EdgeKind,
    pub direction: String,
    pub is_latest: bool,
}

fn default_search_limit() -> usize {
    10
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HybridSearchQuery {
    pub query: String,
    #[serde(default)]
    pub namespace: Option<String>,
    #[serde(default)]
    pub classes: Vec<MemoryClass>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub include_superseded: bool,
    #[serde(default)]
    pub include_forgotten: bool,
    #[serde(default = "default_true")]
    pub include_inferred: bool,
    #[serde(default = "default_search_limit")]
    pub limit: usize,
    #[serde(default)]
    pub as_of: Option<String>,
    #[serde(default)]
    pub touch_access: bool,
}

impl HybridSearchQuery {
    pub fn new(query: impl Into<String>) -> Self {
        Self {
            query: query.into(),
            namespace: None,
            classes: Vec::new(),
            tags: Vec::new(),
            include_superseded: false,
            include_forgotten: false,
            include_inferred: true,
            limit: 10,
            as_of: None,
            touch_access: false,
        }
    }

    pub fn in_namespace(mut self, ns: impl Into<String>) -> Self {
        self.namespace = Some(ns.into());
        self
    }

    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HybridSearchHit {
    pub memory: MemoryNode,
    pub bm25_score: f64,
    pub vector_score: f64,
    pub graph_score: f64,
    pub recency_score: f64,
    pub rrf_score: f64,
    pub lineage: Vec<LineageStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecallPack {
    pub namespace: String,
    pub query: String,
    pub profile: UserProfile,
    pub hits: Vec<HybridSearchHit>,
    pub chunks: Vec<ChunkHit>,
    pub context: String,
    pub used_chars: usize,
    pub max_chars: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DreamReport {
    pub namespace: String,
    pub extracted_memories: Vec<MemoryNode>,
    pub updates_edges: Vec<MemoryEdge>,
    pub extends_edges: Vec<MemoryEdge>,
    pub derives_edges: Vec<MemoryEdge>,
    pub forgotten_ids: Vec<String>,
    pub reinforced_ids: Vec<String>,
    pub profile: UserProfile,
}

// ---------------------------------------------------------------------------
// Validation functions (100% compatible with trove-pro + memory extensions)
// ---------------------------------------------------------------------------

fn check_len(field: &str, value: &str, max: usize) -> MemoryResult<()> {
    if value.chars().count() > max {
        return Err(MemoryError::validation(format!(
            "{field} exceeds {max} characters"
        )));
    }
    Ok(())
}

pub fn validate_source_url(source_url: &str) -> MemoryResult<()> {
    if source_url.is_empty() {
        return Ok(());
    }
    check_len("source_url", source_url, MAX_SOURCE_URL_CHARS)?;
    if source_url.chars().any(char::is_control) {
        return Err(MemoryError::validation(
            "source_url must not contain control characters",
        ));
    }
    let parsed = url::Url::parse(source_url.trim())
        .map_err(|_| MemoryError::validation("source_url must be a valid http or https URL"))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(MemoryError::validation(
            "source_url must be an http or https URL",
        ));
    }
    if parsed.host_str().is_none() {
        return Err(MemoryError::validation("source_url must include a host"));
    }
    Ok(())
}

pub fn validate_kind(kind: &str) -> MemoryResult<()> {
    if !KINDS.contains(&kind) {
        return Err(MemoryError::validation(format!(
            "kind must be one of: {}",
            KINDS.join(", ")
        )));
    }
    Ok(())
}

pub fn validate_write_status(status: &str) -> MemoryResult<()> {
    if status == "superseded" {
        return Err(MemoryError::validation(
            "status superseded is set only through the supersede lifecycle",
        ));
    }
    if !WRITE_STATUSES.contains(&status) {
        return Err(MemoryError::validation(format!(
            "status must be one of: {}",
            WRITE_STATUSES.join(", ")
        )));
    }
    Ok(())
}

pub fn validate_memory_status(status: &str) -> MemoryResult<()> {
    if !MEMORY_STATUSES.contains(&status) {
        return Err(MemoryError::validation(format!(
            "memory status must be one of: {}",
            MEMORY_STATUSES.join(", ")
        )));
    }
    Ok(())
}

pub fn validate_memory_input(input: &MemoryInput) -> MemoryResult<()> {
    validate_id("namespace", &input.namespace)?;
    validate_memory_status(&input.status)?;
    if input.title.trim().is_empty() {
        return Err(MemoryError::validation("title is required"));
    }
    check_len("title", &input.title, MAX_TITLE_CHARS)?;
    check_len("statement", &input.statement, MAX_STATEMENT_CHARS)?;
    check_len("content", &input.content, MAX_BODY_CHARS)?;
    check_len("reason", &input.reason, MAX_REASON_CHARS)?;
    check_len("source_title", &input.source_title, MAX_SOURCE_TITLE_CHARS)?;
    validate_source_url(&input.source_url)?;
    if !(0.0..=1.0).contains(&input.confidence) {
        return Err(MemoryError::validation(
            "confidence must be between 0.0 and 1.0",
        ));
    }
    if !(0.0..=1.0).contains(&input.importance) {
        return Err(MemoryError::validation(
            "importance must be between 0.0 and 1.0",
        ));
    }
    if let Some(hl) = input.decay_half_life_days {
        if hl <= 0.0 || !hl.is_finite() {
            return Err(MemoryError::validation(
                "decay_half_life_days must be a positive finite number",
            ));
        }
    }
    if input.tags.len() > MAX_TAGS {
        return Err(MemoryError::validation(format!(
            "at most {MAX_TAGS} tags are allowed"
        )));
    }
    for tag in &input.tags {
        if tag.trim().is_empty() {
            return Err(MemoryError::validation("tags must not be empty"));
        }
        check_len("tag", tag, MAX_TAG_CHARS)?;
    }
    Ok(())
}

pub fn validate_entry_input(input: &EntryInput) -> MemoryResult<()> {
    validate_kind(&input.kind)?;
    validate_write_status(&input.status)?;
    if input.title.trim().is_empty() {
        return Err(MemoryError::validation("title is required"));
    }
    check_len("title", &input.title, MAX_TITLE_CHARS)?;
    check_len("statement", &input.statement, MAX_STATEMENT_CHARS)?;
    check_len("body", &input.body, MAX_BODY_CHARS)?;
    check_len("reason", &input.reason, MAX_REASON_CHARS)?;
    check_len("source_title", &input.source_title, MAX_SOURCE_TITLE_CHARS)?;
    validate_source_url(&input.source_url)?;
    if input.tags.len() > MAX_TAGS {
        return Err(MemoryError::validation(format!(
            "at most {MAX_TAGS} tags are allowed"
        )));
    }
    for tag in &input.tags {
        if tag.trim().is_empty() {
            return Err(MemoryError::validation("tags must not be empty"));
        }
        check_len("tag", tag, MAX_TAG_CHARS)?;
    }
    Ok(())
}

pub fn validate_book_input(input: &BookInput) -> MemoryResult<()> {
    if input.title.trim().is_empty() {
        return Err(MemoryError::validation("title is required"));
    }
    check_len("title", &input.title, MAX_BOOK_TITLE_CHARS)?;
    check_len("subtitle", &input.subtitle, MAX_SUBTITLE_CHARS)?;
    if !COLORS.contains(&input.color.as_str()) {
        return Err(MemoryError::validation(format!(
            "color must be one of: {}",
            COLORS.join(", ")
        )));
    }
    Ok(())
}

pub fn validate_chapter_input(input: &ChapterInput) -> MemoryResult<()> {
    if input.title.trim().is_empty() {
        return Err(MemoryError::validation("title is required"));
    }
    check_len("title", &input.title, MAX_CHAPTER_TITLE_CHARS)
}

pub fn validate_link_input(input: &LinkInput) -> MemoryResult<()> {
    if input.from_id == input.to_id {
        return Err(MemoryError::validation(
            "from_id and to_id must be different entries",
        ));
    }
    if !LINK_KINDS.contains(&input.kind.as_str()) {
        return Err(MemoryError::validation(format!(
            "link kind must be one of: {}",
            LINK_KINDS.join(", ")
        )));
    }
    Ok(())
}

pub fn validate_id(field: &str, id: &str) -> MemoryResult<()> {
    if id.is_empty() || id.trim() != id {
        return Err(MemoryError::validation(format!(
            "{field} must be a non-empty identifier without surrounding whitespace"
        )));
    }
    if id.chars().any(char::is_control) {
        return Err(MemoryError::validation(format!(
            "{field} must not contain control characters"
        )));
    }
    check_len(field, id, MAX_ID_CHARS)
}

pub fn validate_import_status(status: &str) -> MemoryResult<()> {
    if !IMPORT_STATUSES.contains(&status) {
        return Err(MemoryError::validation(format!(
            "status must be one of: {}",
            IMPORT_STATUSES.join(", ")
        )));
    }
    Ok(())
}

pub fn validate_import_payload(payload: &ImportPayload) -> MemoryResult<()> {
    for book in &payload.books {
        validate_id("book.id", &book.id)?;
        validate_book_input(&BookInput {
            title: book.title.clone(),
            subtitle: book.subtitle.clone(),
            color: book.color.clone(),
        })?;
    }
    for chapter in &payload.chapters {
        validate_id("chapter.id", &chapter.id)?;
        validate_id("chapter.book_id", &chapter.book_id)?;
        validate_chapter_input(&ChapterInput {
            title: chapter.title.clone(),
        })?;
    }
    for entry in &payload.entries {
        validate_id("entry.id", &entry.id)?;
        validate_id("entry.chapter_id", &entry.chapter_id)?;
        validate_kind(&entry.kind)?;
        validate_import_status(&entry.status)?;
        if entry.title.trim().is_empty() {
            return Err(MemoryError::validation("title is required"));
        }
        check_len("title", &entry.title, MAX_TITLE_CHARS)?;
        check_len("statement", &entry.statement, MAX_STATEMENT_CHARS)?;
        check_len("body", &entry.body, MAX_BODY_CHARS)?;
        check_len("reason", &entry.reason, MAX_REASON_CHARS)?;
        check_len("source_title", &entry.source_title, MAX_SOURCE_TITLE_CHARS)?;
        validate_source_url(&entry.source_url)?;
        if entry.tags.len() > MAX_TAGS {
            return Err(MemoryError::validation(format!(
                "at most {MAX_TAGS} tags are allowed"
            )));
        }
        for tag in &entry.tags {
            if tag.trim().is_empty() {
                return Err(MemoryError::validation("tags must not be empty"));
            }
            check_len("tag", tag, MAX_TAG_CHARS)?;
        }
        if entry.version < 1 {
            return Err(MemoryError::validation("entry version must be at least 1"));
        }
        if let Some(ref target) = entry.superseded_by {
            if entry.status != "superseded" {
                return Err(MemoryError::validation(
                    "superseded_by may only be set when status is superseded",
                ));
            }
            validate_id("entry.superseded_by", target)?;
            if target == &entry.id {
                return Err(MemoryError::validation("entry cannot supersede itself"));
            }
        }
    }
    for rev in &payload.revisions {
        validate_id("revision.entry_id", &rev.entry_id)?;
        if rev.version < 1 {
            return Err(MemoryError::validation(
                "revision version must be at least 1",
            ));
        }
    }
    for link in &payload.links {
        validate_id("link.from_id", &link.from_id)?;
        validate_id("link.to_id", &link.to_id)?;
        if link.from_id == link.to_id {
            return Err(MemoryError::validation(
                "from_id and to_id must be different entries",
            ));
        }
        if !IMPORT_LINK_KINDS.contains(&link.kind.as_str()) {
            return Err(MemoryError::validation(format!(
                "link kind must be one of: {}",
                IMPORT_LINK_KINDS.join(", ")
            )));
        }
    }
    Ok(())
}
