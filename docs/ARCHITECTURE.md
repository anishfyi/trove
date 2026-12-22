# Trove System Architecture

> Principal engineering reference for the unified Trove monorepo (`https://github.com/anishfyi/trove`).
> Local-first knowledge storage, temporal fact-on-fact graph, dreaming consolidation, and hybrid budgeted retrieval across CLI, MCP, HTTP, FFI, and native apps.

---

## 1. System Overview

Trove gives coding agents and engineers a durable, local-first memory substrate that operates offline by default, fits inside strict prompt token budgets, and synchronizes cleanly across devices without a mandatory cloud service.

Rather than dumping raw files into context windows or relying on stateless flat vector stores, Trove unifies two complementary representations inside one Rust workspace:

1. **Structural Codebase Index (`.trove/`)**: Tree-sitter AST extraction across Rust, Python, TypeScript/JavaScript, Go, and Bash producing layered `L1` symbols, `L2` module summaries, `L3` subsystems, `L4` architecture maps, and `L5` historical entries with a module dependency graph.
2. **Temporal Fact-on-Fact Memory Engine (`SQLite WAL`)**: A single-file ACID database combining FTS5 lexical search, 256-dim deterministic hybrid embeddings (quantized to int8 BLOBs) with a pluggable neural `Embedder` trait, typed semantic edges (`Updates`, `Extends`, `Derives`, `References`, `Contradicts`, `DependsOn`, `Contains`), an immutable revision ledger, Ebbinghaus exponential decay, dreaming consolidation, always-on synthesized `UserProfile` state, and a CRDT-friendly Lamport sync changelog.

### End-to-End Pipeline

```text
+------------------------------------------------------------------------------+
|  INPUTS, AGENTS & NATIVE APPS                                                |
|  CLI (trove) | MCP Clients (Claude Code, Dexter, Cursor, Codex, OpenCode, pi)|
|  macOS/iOS (SwiftUI + Share Ext) | Android (Compose + Share Sheet) | Studio  |
+--------------------------------------+---------------------------------------+
                                       |
                                       v
+------------------------------------------------------------------------------+
|  INGESTION, INDEXING & REDACTION BOUNDARY                                    |
|  - trove-redact: fail-closed secret & PII scrubber before LLM/handoff egress |
|  - trove-ingest (trove-memory::ingest): Markdown/Code/PlainText chunker      |
|  - trove-index: tree-sitter AST -> L1 Symbols, L2 Modules, L3/L4, DepGraph   |
+--------------------------------------+---------------------------------------+
                                       |
                                       v
+------------------------------------------------------------------------------+
|  STORAGE CORE: trove-memory (SQLite WAL, busy_timeout=5000ms)                |
|  +------------------------+  +--------------------------------------------+  |
|  | FTS5 Lexical Indices   |  | 256-dim Hybrid Vector Index (int8 BLOB)    |  |
|  | memories_fts,          |  | LocalHybridEmbedder (261 B/vec) or         |  |
|  | chunks_fts,entries_fts |  | pluggable neural Arc<dyn Embedder>         |  |
|  +------------------------+  +--------------------------------------------+  |
|  +------------------------+  +--------------------------------------------+  |
|  | Temporal Fact Graph    |  | Revision Ledger & Sync Changelog           |  |
|  | memories, memory_edges |  | revisions (immutable JSON snapshots),      |  |
|  | valid_from/valid_until |  | optimistic expected_version -> HTTP 409,   |  |
|  | forget_after, is_latest|  | sync_changelog (Lamport seq + HLC)         |  |
|  +------------------------+  +--------------------------------------------+  |
+--------------------------------------+---------------------------------------+
                                       |
                                       v
+------------------------------------------------------------------------------+
|  DREAMING & CONSOLIDATION ENGINE (trove-memory::dream)                       |
|  - DreamExtractor (DeterministicExtractor or LLM-backed extractor)           |
|  - Pairwise consolidation: Updates (atomic supersession) & Extends           |
|  - Cross-memory inference: reviewable Derives nodes (approve/decline)        |
|  - Ebbinghaus decay + access reinforcement + forget_after expiration         |
|  - Always-on UserProfile synthesis: static_facts, dynamic_context, buckets   |
+--------------------------------------+---------------------------------------+
                                       |
                                       v
+------------------------------------------------------------------------------+
|  HYBRID RETRIEVAL & BUDGETED PACKING (trove-memory + trove-retrieve)         |
|  - 4-Signal RRF: BM25 (1.4) + Vector (1.2) + Graph (0.5) + Recency (0.35)    |
|  - Repo ask/query: BM25 + concept expansion + 256-dim n-gram RRF + priors    |
|  - Budgeted Context Packer: ContextBudget (tokens) / RecallPack (max_chars)  |
+--------------------------------------+---------------------------------------+
                                       |
                                       v
+------------------------------------------------------------------------------+
|  DELIVERY SURFACES                                                           |
|  - trove-cli: CLI commands + interactive REPL                                |
|  - trove-mcp: JSON-RPC 2.0 over stdio & HTTP (/api/mcp)                      |
|  - trove-server: Axum HTTP (127.0.0.1:7370) + embedded HQ Studio SPA         |
|  - trove-ffi: panic-safe C-ABI (cdylib/staticlib + include/trove_ffi.h)      |
|  - apps/apple: Swift 6 TroveKit -> TroveMac (macOS) & TroveiOS (iOS/iPadOS)  |
|  - apps/android: Kotlin Compose + JNI TroveNativeBridge + Share Receiver     |
|  - trove-desktop + apps/desktop: Linux/Windows shell + Tauri v2 packaging    |
+------------------------------------------------------------------------------+
```

### Core Architectural Invariants

- **Offline by default**: Indexing, storage, dreaming, and retrieval make zero network calls. External LLM providers (`anthropic`, `ollama`, `cmd`) are strictly opt-in.
- **Bounded context budgets**: Every retrieval path accepts an explicit token or character ceiling and tracks utilization and truncation deterministically.
- **Non-destructive evolution**: Knowledge changes through versioned revisions and atomic supersession (`Updates` edges), never silent overwrites.
- **Fail-closed secret boundary**: `trove-redact` scrubs secrets unconditionally and re-scans output before any LLM request or handoff artifact leaves the host.
- **Single Rust source of truth**: CLI, MCP, HTTP server, desktop shell, and mobile FFI all target the same `trove-memory` and `trove-retrieve` engines.

---

## 2. Workspace Crate Architecture (12 Crates)

All Rust subsystems live under `crates/` in a single Cargo workspace (`resolver = "2"`, Rust 2021 edition, MIT licensed).

| Crate | Kind | Responsibility | Key Modules & Public Types |
|---|---|---|---|
| `trove-core` | lib | Repository memory object model, L0-L6 hierarchy, compression tiers, staleness tracking, `.trove/` persistence | `MemoryObject`, `MemoryKind`, `MemoryLevel`, `CompressionTier`, `Freshness`, `Staleness`, `ExecutionEvent`, `PatchRecord`, `TroveStore` |
| `trove-memory` | lib | Primary SQLite WAL engine: temporal fact graph, FTS5, 256-dim int8 vector index, ingestion, dreaming, profiles, 4-signal RRF, Lamport sync, backward-compatible Book/Chapter/Entry library | `MemoryStore`, `MemoryNode`, `MemoryEdge`, `EdgeKind`, `MemoryClass`, `LocalHybridEmbedder`, `Embedder`, `DreamExtractor`, `UserProfile`, `HybridSearchQuery`, `RecallPack`, `SyncDelta` |
| `trove-index` | lib | Tree-sitter multi-language AST indexer (Rust, Python, JS/TS, Go, Bash) and dependency graph builder | `Indexer`, `IndexOptions`, `IndexReport`, `Symbol`, `SymbolKind`, `DependencyGraph`, `GraphNode`, `GraphEdge`, `build_architecture` |
| `trove-retrieve` | lib | Offline repo-wide retrieval (`ask`) and progressive cross-level context assembly (`query`) with semantic primitives and eval harness | `Corpus`, `Doc`, `SourceKind`, `Hit`, `SearchOptions`, `RetrievalPipeline`, `ContextBudget`, `AssembledContext`, `semantic` |
| `trove-redact` | lib | Shared fail-closed secret & PII detection engine and `.troveignore` allow/deny matcher | `redact_for_llm`, `redact_with`, `LlmRedaction`, `Category`, `Confidence`, `Detector`, `Detection`, `TroveIgnore` |
| `trove-ship` | lib + bin | Sanitized developer handoff document generator with verification pass | `collect`, `docs`, `redact`, `render`, `report`, `ship`, `ShipCli` |
| `trove-tools` | lib | Local installed CLI discovery across `PATH`, man pages, and timeout-guarded `--help` probing | `catalog`, `dirs`, `help`, `man`, `search` |
| `trove-mcp` | lib | Zero-trove-dep Model Context Protocol JSON-RPC 2.0 framing, dispatch, allowlisted resources, prompts, stdio & HTTP handlers | `Handler` trait, JSON-RPC 2.0 router, protocol tests (`SPEC.md`) |
| `trove-server` | lib + bin | Axum HTTP server (`127.0.0.1:7370`) unifying `/api/v1/*`, legacy Book/Chapter/Entry API, `/api/mcp`, security middleware, and embedded HQ Studio SPA | Loopback/LAN guards, v1 + legacy routers, embedded Studio assets |
| `trove-ffi` | cdylib + staticlib + rlib | Panic-catching C-ABI bridge over `trove-memory` exporting `TroveHandle` and JSON-envelope functions | `include/trove_ffi.h`, `trove_open`, `trove_remember_json`, `trove_search_json`, `trove_recall_json`, `trove_profile_json`, `trove_graph_json`, `trove_dream_json`, `trove_sync_*` |
| `trove-desktop` | lib + bin | Native Linux/Windows desktop shell wrapping embedded `trove-server`, data-dir lifecycle, tray/window launch, and Tauri v2 integration | Loopback daemon manager, OS integration, `apps/desktop/tauri.conf.json` |
| `trove-cli` | lib + bin | Unified `trove` binary combining codebase indexing, hybrid memory operations, server launch, MCP stdio, handoff shipping, and REPL | `ask`, `remember`, `tools`, `mcp`, `llm`, `repl`, `paths`, `main` |

### Crate Dependency Flow

```text
trove-redact <------------------------------+----------------------+
                                            |                      |
trove-core <--- trove-index <--- trove-retrieve <--- trove-ship <--+
                                       ^                           |
trove-tools ---------------------------+---------------------------+---> trove-cli
                                       |                           |
trove-memory --------------------------+---> trove-server ---------+---> trove-desktop
     |                                 |         ^
     +---> trove-ffi (C-ABI / JNI)     |         |
                                       +---> trove-mcp
```

---

## 3. SQLite WAL Schema, FTS5 & 256-Dim Vector Index

### 3.1 Connection Configuration & Concurrency

`MemoryStore::open` (`crates/trove-memory/src/store.rs`) configures every SQLite connection with four PRAGMAs before applying schema DDL:

```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;
```

- **`WAL` mode** enables concurrent non-blocking readers (MCP queries, Studio reads, CLI `ask`) while a writer commits memories, chunks, or dreaming passes.
- **`synchronous = NORMAL`** provides crash-safe durability in WAL mode without per-transaction `fsync` stalls.
- **`foreign_keys = ON`** enforces referential integrity across namespaces, edges, documents, chunks, chapters, entries, and revisions.
- **`busy_timeout = 5000`** absorbs brief multi-process write contention between the CLI, MCP server, and desktop daemon.

### 3.2 Complete Relational & FTS5 Schema

`crates/trove-memory/src/store.rs` maintains two tightly integrated table groups inside one SQLite file:

#### Deep Memory Graph, Ingestion, Profile & Sync Tables

| Table | Purpose | Key Columns & Indexes |
|---|---|---|
| `namespaces` | Multi-tenant isolation (`default` auto-seeded) | `id PK`, `name`, `description`, `org_context`, `created_at` |
| `memories` | Canonical atomic memory nodes | `id PK`, `namespace FK`, `class`, `title`, `content`, `statement`, `reason`, `status`, `is_latest`, `is_inferred`, `is_forgotten`, `confidence`, `importance`, `valid_from`, `valid_until`, `forget_after`, `decay_half_life_days`, `access_count`, `last_accessed_at`, `tags_json`, `metadata_json`, `source_title`, `source_url`, `version`, `superseded_by`, `created_at`, `updated_at`; indexes `idx_memories_ns_latest(namespace, is_latest, is_forgotten)`, `idx_memories_class(namespace, class)` |
| `memories_fts` | FTS5 BM25 lexical index over memories | Virtual FTS5: `(title, statement, content, reason, tags, class, memory_id UNINDEXED, namespace UNINDEXED)` |
| `memory_embeddings` | Quantized dense vectors per memory | `memory_id PK FK ON DELETE CASCADE`, `namespace`, `model`, `dim`, `vector_blob BLOB`, `updated_at`; index `idx_memory_embeddings_ns(namespace)` |
| `memory_edges` | Directed typed semantic edges | `id PK`, `namespace`, `from_id FK`, `to_id FK`, `kind`, `weight`, `rationale`, `created_at`, `UNIQUE(from_id, to_id, kind)`; indexes on `(namespace)`, `(from_id)`, `(to_id)` |
| `documents` | Immutable ingested source documents | `id PK`, `namespace FK`, `title`, `source_type`, `source_url`, `content`, `content_hash`, `metadata_json`, `created_at`, `updated_at`; index `idx_documents_ns_hash(namespace, content_hash)` |
| `chunks` | Type-aware document segments | `id PK`, `document_id FK ON DELETE CASCADE`, `namespace`, `chunk_index`, `heading_path`, `content`, `char_start`, `char_end`, `token_estimate`, `created_at`; indexes on `(document_id)`, `(namespace)` |
| `chunks_fts` | FTS5 lexical index over chunks | Virtual FTS5: `(heading_path, content, chunk_id UNINDEXED, document_id UNINDEXED, namespace UNINDEXED)` |
| `chunk_embeddings` | Quantized dense vectors per chunk | `chunk_id PK FK ON DELETE CASCADE`, `namespace`, `model`, `dim`, `vector_blob BLOB` |
| `user_profiles` | Materialized always-on profile brain | `namespace PK FK`, `static_facts_json`, `dynamic_context_json`, `buckets_json`, `updated_at` |
| `sync_changelog` | Append-only Lamport mutation log | `seq INTEGER PK AUTOINCREMENT`, `op`, `entity_type`, `entity_id`, `namespace`, `payload_json`, `node_id`, `hlc_ts`; index `idx_sync_changelog_ns(namespace, seq)` |
| `sync_applied` | Remote delta idempotency ledger | `PRIMARY KEY (node_id, remote_seq)`, `applied_at` |

#### Backward-Compatible Library Tables

| Table | Purpose | Key Columns |
|---|---|---|
| `meta` | Key-value store (`node_id`, library metadata) | `key PK`, `value` |
| `books` | Top-level curated library books | `id PK`, `title`, `subtitle`, `color`, `position` |
| `chapters` | Ordered book chapters | `id PK`, `book_id FK`, `title`, `position` |
| `entries` | Versioned curated entries | `id PK`, `chapter_id FK`, `kind`, `title`, `statement`, `body`, `reason`, `status`, `source_title`, `source_url`, `tags`, `created_at`, `updated_at`, `version`, `superseded_by` |
| `revisions` | Immutable append-only revision ledger | `PRIMARY KEY (entry_id, version)`, `snapshot_json`, `recorded_at` |
| `links` | Entry-to-entry citation/contradiction/supersedes links | `PRIMARY KEY (from_id, to_id, kind)`, `created_at` |
| `entries_fts` | FTS5 lexical index over library entries | Virtual FTS5: `(title, statement, body, reason, tags, book_title, chapter_title, entry_id UNINDEXED)` |

### 3.3 FTS5 Indexing Strategy

- FTS5 tables store `memory_id` / `chunk_id` / `entry_id` and `namespace` as `UNINDEXED` columns so SQLite returns exact IDs alongside `bm25(...)` scores without polluting term frequencies.
- Because SQLite FTS5 `bm25()` returns more negative numbers for stronger matches, `MemoryStore::hybrid_search_at` transforms scores monotonically via `pos_score = (-raw_bm25).max(0.0) + 1.0` before sorting and assigning lexical ranks.
- Queries are sanitized via `build_fts_query` / `build_memory_fts_query` to quote special characters and avoid FTS5 syntax errors on arbitrary user/agent prompts.
- Every memory write, update, supersession, and sync delta atomically updates both `memories_fts` and `memory_embeddings` inside the same SQLite transaction.

### 3.4 Type-Aware Document Chunking (`trove-memory::ingest`)

`ingest_document` hashes raw content with SHA-256 (`content_hash`) and auto-detects `SourceType` (`Markdown`, `Code`, `PlainText`, `Conversation`) from hint, file extension, or structural markers:

- **Defaults**: `ChunkOptions { max_chars: 1200, overlap_chars: 160, min_chars: 32 }`, token estimate `(chars / 4).max(1)`.
- **Markdown**: Tracks a heading stack (`#` / `##` / `###`) into `heading_path` and keeps fenced code blocks intact across splits.
- **Code**: Splits along declaration boundaries (`pub fn`, `fn`, `struct`, `class`, `def`, `function`, `export function`) with configurable overlap.

### 3.5 Deterministic 256-Dim Hybrid Embedding & Int8 Quantization Math

`LocalHybridEmbedder` (`crates/trove-memory/src/embed.rs`, `model_id = "local-hybrid-v1-256"`, `EMBED_DIM = 256`) computes deterministic, zero-dependency dense vectors identically on x86_64, arm64, macOS, iOS, Android, Linux, and Windows:

1. **Hybrid Tokenization (`tokenize_hybrid`)**: Splits on non-alphanumeric boundaries, decomposes `camelCase` / `PascalCase` / digit transitions into sub-tokens while preserving full identifiers, lowercases, and drops stopwords.
2. **Multi-Granularity Feature Extraction**:
   - Exact tokens: weight `2.2`
   - English suffix stems (`stem_token`): weight `1.6`
   - Software-engineering concept expansions (`expand_concepts`): weight `0.75` (and `0.65` for stemmed expansions)
   - Adjacent word bigrams (`w_i + "_" + w_{i+1}`): weight `1.25`
   - Unique padded character 3-grams (`^tok$`) via `BTreeSet` (for bit-exact order): weight `0.48`
   - Unique padded character 4-grams via `BTreeSet`: weight `0.42`
3. **Signed Two-Probe Random Projection**:
   Each feature `(seed, bytes, w)` hashes with FNV-1a 64-bit followed by SplitMix64:
   ```text
   h1 = splitmix64(fnv1a64(seed, bytes))
   h2 = splitmix64(h1 ^ 0x9E3779B97F4A7C15)

   v[h1 mod 256] += sgn(h1 >> 63) * w
   v[h2 mod 256] += sgn(h2 >> 63) * (0.5 * w)
   ```
   The resulting 256-float vector is L2-normalized (`v = v / ||v||_2`).
4. **Compact Symmetric Int8 Quantization (`quantize_i8` / `dequantize_i8`)**:
   ```text
   scale = max_i(|v_i|) / 127.0                     (1.0 if max_i <= 1e-12)
   q_i   = clamp(round(v_i / scale), -127, 127)     as i8
   BLOB  = [0x01, scale (f32 LE, 4 bytes), q_0, q_1, ..., q_255]  (261 bytes total)
   ```
   Dequantization reconstructs `v'_i = (q_i as f32) * scale` and re-normalizes to unit L2 length. Compared to raw `f32` (`FORMAT_F32 = 0x02`, 1,025 bytes), int8 quantization cuts SQLite vector storage by **3.93x** while preserving cosine ranking fidelity.

### 3.6 Pluggable Neural `Embedder` Trait

```rust
pub trait Embedder: Send + Sync {
    fn dim(&self) -> usize;
    fn model_id(&self) -> &str;
    fn embed(&self, text: &str) -> Vec<f32>;
    fn embed_batch(&self, texts: &[&str]) -> Vec<Vec<f32>> { ... }
}
```

Callers inject any neural embedding backend (Ollama, OpenAI, Voyage, CoreML, ONNX) via `MemoryStore::with_embedder(Arc<dyn Embedder>)`. Because `memory_embeddings` stores `(model, dim, vector_blob)` and `decode_embedding` decodes both `0x01` (int8) and `0x02` (f32) transparently, migrating models or dimensions requires no schema migration.

---

## 4. Temporal Fact-on-Fact Graph & Revision Semantics

### 4.1 Memory Classes & Typed Graph Edges

Every memory node belongs to one of 7 `MemoryClass` categories with class-calibrated default half-lives:

| `MemoryClass` | Default Half-Life | Typical Profile Placement |
|---|---|---|
| `episode` | 14 days | `dynamic_context` |
| `gotcha` | 90 days | `dynamic_context` + `buckets["gotchas"]` |
| `fact` | 180 days | `static_facts` (or `dynamic_context` if half-life <= 30d) |
| `preference` | 240 days | `static_facts` + `buckets["preferences"]` |
| `decision` | 365 days | `static_facts` + `buckets["decisions"]` |
| `convention` | 365 days | `static_facts` + `buckets["conventions"]` |
| `reference` | 365 days | `static_facts` |

Directed edges (`memory_edges`, unique on `(from_id, to_id, kind)`) carry one of 7 `EdgeKind` semantics:

| `EdgeKind` | Direction & Semantics | Graph Boost Weight |
|---|---|---|
| `updates` | `newer -> older`: replacement/supersession; flips target `is_latest = 0`, `status = 'superseded'`, `superseded_by = newer.id` | `1.00` |
| `extends` | `newer -> older`: additive enrichment keeping both nodes active | `1.00` |
| `references` | `source -> target`: explicit citation or cross-link | `0.85` |
| `depends_on` | `dependent -> prerequisite`: causal or architectural dependency | `0.85` |
| `derives` | `inferred -> evidence`: dreaming provenance from source facts to inferred node (`is_inferred = true`) | `0.75` |
| `contains` | `parent -> child`: structural containment | `0.65` |
| `contradicts` | `node_a -> node_b`: conflicting statement flagged for review without automatic supersession | `0.50` |

### 4.2 Immutable Revision Ledger & Optimistic Concurrency

- **Immutable snapshots**: In the library engine, every entry creation, edit, and supersession writes a full JSON snapshot into `revisions(entry_id, version, snapshot_json, recorded_at)`. Nothing is silently clobbered.
- **Optimistic locking (`expected_version` -> HTTP 409)**:
  - `update_memory`, `supersede_memory`, `update_entry`, and `supersede_entry` all require `expected_version: i64`.
  - If `expected_version != current.version`, `MemoryStore` returns `MemoryError::VersionConflict { expected, actual }` (`code: "version_conflict"`, HTTP status **409 Conflict**).
  - Attempting to edit or supersede an already-superseded or non-latest record returns `MemoryError::Conflict` / `InvalidTransition` (HTTP **409 Conflict**).

### 4.3 Atomic Same-Book Supersession

`MemoryStore::supersede_entry` executes inside a single SQLite transaction:

1. Verifies the target entry exists, is not already `superseded`, and matches `expected_version`.
2. Enforces the **same-book invariant**: the replacement `chapter_id` must belong to the same `book_id` as the superseded entry, preventing cross-book lineage fragmentation.
3. Inserts the replacement entry (at `version = 1`), records its initial revision, updates the old entry (`status = 'superseded'`, `superseded_by = replacement.id`, `version += 1`), records the old entry's terminal revision, and inserts a `'supersedes'` link in `links`.

### 4.4 Point-in-Time (`as_of`) Queries

Every `MemoryNode` supports bitemporal validity bounds (`valid_from`, `valid_until`). When `HybridSearchQuery.as_of` is supplied (RFC 3339 timestamp):

1. `hybrid_search_at` automatically includes superseded nodes (`include_superseded || point_in_time`).
2. Each candidate is filtered by `is_valid_at(memory, as_of)`: kept iff `valid_from <= as_of < valid_until` (open-ended when `None`).
3. Ebbinghaus retention is evaluated relative to `as_of` rather than wall-clock `Utc::now()`, enabling exact historical recall of what was believed at any past timestamp.

---

## 5. Dreaming Consolidation, Ebbinghaus Decay & Always-On Profile Brain

### 5.1 Dreaming Pipeline (`crates/trove-memory/src/dream.rs`)

Running `trove dream` (or `POST /api/v1/dream` or `ingest_document` with `run_dream = true`) executes a five-stage consolidation pass:

1. **Atomic Extraction (`DreamExtractor`)**:
   - The built-in `DeterministicExtractor` (swappable for an LLM-backed `DreamExtractor`) strips fenced code blocks and headings, splits multi-sentence lines into atomic statements, classifies by lexical cues (`gotcha:`, `prefer`, `decided`, `switched to`, `convention:`, `today`/`temporarily`, URLs, factual predicates), splits `statement` and `reason` (`because`, `since`, `due to`, `so that`), extracts inline `#tags`, and infers temporal expiration (`for today` -> 24h `forget_after`, `temporarily`/`this week` -> 7d `forget_after`).
2. **Expiration Sweep**:
   - Marks nodes whose `forget_after` or `valid_until` has passed at `now` as forgotten and records their IDs in `DreamReport.forgotten_ids`.
3. **Pairwise Link Consolidation (`detect_pairwise_links`)**:
   - Compares each new active node against existing latest nodes in the same namespace using 256-dim cosine similarity (`sim`), token Jaccard overlap (`jaccard`), subject-prefix overlap, update cues (`switched to`, `migrated from`, `replaced`, `no longer`, `instead of`, `deprecated`), and polarity flips.
   - Skips near-identical duplicates (`sim > 0.96 && jaccard > 0.85`).
   - Emits **`Updates`** (with `supersede_target = true`) when `(sim >= 0.40 || jaccard >= 0.25 || shared_subject)` combined with an update cue, negation flip, or replacement mention across compatible classes.
   - Emits **`Extends`** (non-destructive) when `(sim >= 0.44 || (sim >= 0.34 && jaccard >= 0.20))` and the newer node adds substantial content.
4. **Cross-Memory Inference (`synthesize_inferences`)**:
   - Groups authoritative non-inferred memories sharing non-generic tags or prominent title tokens (cosine sanity floor `>= 0.12` or exact shared tag).
   - Emits up to 5 reviewable `MemoryNode`s per pass with `is_inferred = true`, `status = "proposed"`, connected via `EdgeKind::Derives` to every supporting source memory.
   - Inferred nodes stay isolated from the authoritative static profile until promoted via `approve_inferred(id)` or rejected via `decline_inferred(id)`.
5. **Profile Synthesis (`rebuild_profile_at`)**:
   - Recomputes and persists the namespace's `user_profiles` row atomically.

### 5.2 Ebbinghaus Exponential Decay & Access Reinforcement

`retention_score(memory, now)` computes retention `R(t) in [0.0, 1.0]` as an exponential decay curve whose effective half-life grows logarithmically with retrieval reinforcement (`access_count`) and linearly with `importance`:

```text
if is_forgotten || is_expired(memory, now):
    R(t) = 0.0
else:
    anchor           = last_accessed_at ?? updated_at ?? created_at
    elapsed_days     = max(0, (now - anchor).seconds) / 86400.0
    base_half_life   = max(1.0, decay_half_life_days)
    access_boost     = 1.0 + ln(max(0, access_count) + 1.0) * 0.65
    importance_boost = 0.6 + 0.8 * clamp(importance, 0.0, 1.0)
    H_eff            = max(1.0, base_half_life * access_boost * importance_boost)

    R(t)             = clamp(0.5 ^ (elapsed_days / H_eff), 0.0, 1.0)
```

Whenever a hit is surfaced with `touch_access = true`, `touch_memory` increments `access_count` and resets `last_accessed_at = now`, modeling spaced repetition so frequently recalled architectural invariants remain near `R(t) = 1.0` while stale episodes decay smoothly.

### 5.3 Always-On User Profile Brain

`synthesize_profile` continuously distills active, non-expired, non-declined memories into a compact, prompt-ready `UserProfile` ranked by:

```text
rank_score = R(t) * (0.5 + 0.5 * importance) * clamp(confidence, 0.1, 1.0)
```

- **`static_facts`** (cap 20): Durable `Preference` (`*1.10`), `Decision` (`*1.05`), `Convention` (`*1.05`), and long-lived `Fact`/`Reference` nodes (`decay_half_life_days > 30`).
- **`dynamic_context`** (cap 15): Active `Episode`, `Gotcha` (`*0.95`), and short-lived `Fact` nodes (`decay_half_life_days <= 30`).
- **`buckets`** (6 topical lists, cap 12 each): `preferences`, `decisions`, `conventions`, `projects`, `goals`, `gotchas`.

---

## 6. Hybrid 4-Signal RRF Retrieval & Measured Benchmarks

### 6.1 4-Signal Reciprocal Rank Fusion (`trove-memory`)

`MemoryStore::hybrid_search_at` ranks filtered candidates across four independent signals and fuses their 1-indexed ranks with constant `RRF_K = 60.0`:

1. **FTS5 BM25 (`w = 1.40`)**: Top 120 matches from `memories_fts` scoped to namespace.
2. **Dense Vector Cosine (`w = 1.20`)**: Cosine similarity between query embedding and each candidate's 256-dim vector (`sim > 0.01`).
3. **1-Hop Graph Proximity & Centrality (`w = 0.50`)**: Takes the union of top-5 BM25 hits and top-5 vector hits as seed nodes; neighbors connected to a seed accumulate `edge.weight * kind_weight(edge.kind)`, while non-seed edges contribute `0.1 * edge.weight`.
4. **Ebbinghaus Temporal Retention (`w = 0.35`)**: Ranked by `retention_score(mem, as_of)`.

Combined ranking score:

```text
quality_mult = (0.7 + 0.3 * clamp(importance, 0.0, 1.0))
             * (0.7 + 0.3 * clamp(confidence, 0.0, 1.0))

RRF(m) = (  1.40 / (60.0 + rank_bm25(m))
          + 1.20 / (60.0 + rank_vec(m))
          + 0.50 / (60.0 + rank_graph(m))
          + 0.35 / (60.0 + rank_recency(m)) ) * quality_mult
       + 0.015 * vector_score(m)
       + 0.005 * recency_score(m)
```

For each top-`limit` hit, `hybrid_search_at` attaches up to 2 hops of graph provenance (`get_lineage(id, 2)`). `recall_pack(namespace, query, max_chars)` then packs `UserProfile` + top `HybridSearchHit`s + top `ChunkHit`s inside `max_chars` (validated to `128..=64_000`) and reports `used_chars` and `truncated`.

### 6.2 Repository Retrieval & Budgeted Context Packer (`trove-retrieve`)

For repository-level `trove ask` (`Corpus`) and `trove query` (`RetrievalPipeline`), `crates/trove-retrieve` uses `RRF_K = 40.0`, BM25 (`k1 = 1.2, b = 0.75`), title boost (`1.65` in `ask`, `1.50` in `query`), `SEMANTIC_FLOOR = 0.16`, identifier-aware and `why`-aware source priors, English suffix stemming, software-engineering concept expansion (`0.35` damped weight, disabled for single-identifier queries), and 256-dim hybrid embeddings.

Four structural defects recorded in `evals/BASELINE.md` were resolved:

1. **Title & identifier discrimination**: Exact symbol/title matches get a `2.0x` boost on identifier queries, and `why` questions elevate curated `Personal`/`Project`/`Doc` rationales over raw code bodies.
2. **Semantic & synonym recall**: Stemming, concept clusters, and 256-dim char n-gram embeddings bridge vocabulary gaps where pure lexical BM25 scored zero.
3. **Symbol pre-ranking**: `RetrievalPipeline` now scores and sorts all matching symbols before capping to top 20 candidates.
4. **Cross-level RRF ordering**: `trove query` fuses candidates across `L4Architecture`, `L3Subsystem`, `L2Module`, `L5Historical`, and `L1ActiveSymbols` into a unified relevance ranking instead of burying `L5Historical` entries at rank 12-15 behind lower-relevance structural summaries, while honoring `ContextBudget::for_total(N)` allocations (`working_memory 10%`, `architecture 15%`, `active_files 20%`, `dependency_expansion 20%`, `code 20%`, `tool_output 15%`).

### 6.3 Real Measured Retrieval Benchmarks (Before vs. After)

Measured directly by `cargo test -p trove-retrieve --test eval -- --nocapture` over the 16-query fixture in `evals/queries.json` (4 exact, 4 synonym, 4 symbol, 4 why; `ask` corpus = 46 docs, `query` corpus = 10 historical objects + indexed repo):

| System / Class | n | S4 Baseline R@1 | Upgraded R@1 | S4 Baseline R@5 | Upgraded R@5 | S4 Baseline MRR | Upgraded MRR | S4 Baseline nDCG@5 | Upgraded nDCG@5 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `ask/exact` | 4 | 0.000 | **0.750** | 1.000 | **1.000** | 0.458 | **0.875** | 0.598 | **0.908** |
| `ask/synonym` | 4 | 0.000 | **1.000** | 0.500 | **1.000** | 0.208 | **1.000** | 0.283 | **1.000** |
| `ask/symbol` | 4 | 0.000 | **1.000** | 1.000 | **1.000** | 0.417 | **1.000** | 0.565 | **1.000** |
| `ask/why` | 4 | 0.000 | **1.000** | 0.750 | **1.000** | 0.227 | **1.000** | 0.329 | **1.000** |
| **`ask/ALL`** | **16** | **0.000** | **0.938** | **0.812** | **1.000** | **0.328** | **0.969** | **0.444** | **0.977** |
| `query/exact` | 4 | 0.000 | **1.000** | 0.000 | **1.000** | 0.077 | **1.000** | 0.000 | **1.000** |
| `query/synonym` | 4 | 0.000 | **1.000** | 0.000 | **1.000** | 0.042 | **1.000** | 0.000 | **1.000** |
| `query/symbol` | 4 | 0.000 | **0.500** | 0.000 | **1.000** | 0.076 | **0.750** | 0.000 | **0.815** |
| `query/why` | 4 | 0.000 | **1.000** | 0.000 | **1.000** | 0.076 | **1.000** | 0.000 | **1.000** |
| **`query/ALL`** | **16** | **0.000** | **0.875** | **0.000** | **1.000** | **0.068** | **0.938** | **0.000** | **0.954** |

- **Eval gate result**: `EVAL_GATE: PASS (ask: r@1=0.938 r@5=1.000 mrr=0.969; query: r@5=1.000 mrr=0.938)`
- **Timing (16 queries)**: `ask` **11 ms** (down from 14 ms), `query` **243 ms**.

---

## 7. CRDT-Friendly Lamport Sync Changelog Protocol

Trove synchronizes SQLite vaults peer-to-peer or client-to-server across macOS, iOS, Android, Linux, and Windows without requiring a centralized cloud database.

### 7.1 Wire Model

Each device generates a persistent `node_id` (`node-<12 hex>` persisted in `meta`, overridable via `MemoryStore::with_node_id`). Every local write to `namespaces`, `memories`, `memory_edges`, or `documents` appends an immutable row to `sync_changelog`:

```rust
pub struct SyncEntry {
    pub seq: i64,                      // monotonic local AUTOINCREMENT sequence
    pub op: String,                    // "upsert" | "supersede" | "forget" | ...
    pub entity_type: String,           // "namespace" | "memory" | "edge" | "document"
    pub entity_id: String,
    pub namespace: String,
    pub payload_json: serde_json::Value,
    pub node_id: String,
    pub hlc_ts: String,                // RFC 3339 millisecond HLC timestamp
}
```

### 7.2 Export & Idempotent Merge (`export_sync_since` / `apply_sync_delta`)

1. **Pull / Export**: Peer A calls `export_sync_since(since_seq, optional_namespace)` (or `GET /api/v1/sync/export?since_seq=N`), receiving a `SyncDelta { node_id, since_seq, latest_seq, entries }`.
2. **Apply**: Peer B passes `SyncDelta` to `apply_sync_delta` (or `POST /api/v1/sync/import`), which executes inside a single SQLite transaction:
   - **Loop prevention**: Entries with `entry.node_id == self.node_id` are counted as `skipped`.
   - **Idempotency**: Entries already present in `sync_applied(node_id, remote_seq)` are skipped safely, allowing retries and overlapping sync windows.
   - **Deterministic CRDT-style convergence**: For `memory` entities, incoming state wins iff:
     ```text
     local is None
       OR incoming.version > local.version
       OR (incoming.version == local.version && incoming.updated_at > local.updated_at)
     ```
     Winning memories are written with `INSERT OR REPLACE` and immediately re-indexed in both `memories_fts` and `memory_embeddings` inside the same transaction.
   - **Referential safety**: `edge` rows are applied only when both `from_id` and `to_id` exist locally (`INSERT OR IGNORE`).
   - **Post-commit synthesis**: After committing, `user_profiles` is rebuilt for every touched namespace so each device's Profile Brain converges identically.

---

## 8. Security Model & Threat Boundaries

### 8.1 Fail-Closed Redaction Boundary (`trove-redact`)

Every outbound LLM prompt (`trove ask --provider anthropic|ollama|cmd`) and every handoff document (`trove ship`) passes through `crates/trove-redact`:

- **10 Detection Categories**: `Secret`, `Email`, `Phone`, `InternalHost`, `IpAddress`, `LocalPath`, `Username`, `CustomerName`, `Denylisted`, `AgentFlagged`.
- **Zero Opt-Out for Secrets**: `redact_for_llm(text, keep_non_secret)` always scrubs `Category::Secret` even when `--no-redact-nonsecret` is set.
- **Opaque Placeholders**: Matches are replaced with `[REDACTED:<tag>-<n>]` (e.g., `[REDACTED:secret-1]`, `[REDACTED:email-1]`), never leaking prefixes, lengths, or substrings.
- **Fail-Closed Re-Scan**: After span merging and replacement, `redact_with` re-runs the full detector registry over the output. Any residual `Category::Secret` finding or span inconsistency aborts immediately with an error before any network send or file write occurs.
- **Repository Tuning**: `.troveignore` (`TroveIgnore`) supports project-level allowlists and custom denylists without weakening secret verification.

### 8.2 HTTP Server Security (`trove-server`)

- **Loopback-Only Default**: Binds strictly to `127.0.0.1:7370`. Zero external network egress and zero telemetry.
- **Browser & DNS-Rebinding Defenses**:
  - Strict `Host` header allowlist rejecting non-loopback hosts by default.
  - Explicit `Origin` validation on cross-origin requests.
  - Strict `Content-Security-Policy` (CSP), `X-Content-Type-Options: nosniff`, and JSON `Content-Type` enforcement on state-mutating endpoints.
- **Secret Guard on Writes**: Every route and MCP tool that stores text (memories, documents, dream text, sync deltas, library entries, imports) is checked with the `trove-redact` detectors first. A write with a `Category::Secret` match is refused whole with `400 possible_secret`; the message names the field and line and never the value. Searches are not checked.
- **Mandatory Bearer Token for `--allow-lan`**: Exposing the server on a LAN or Tailscale interface (`--allow-lan`) requires an explicit Bearer token (`Authorization: Bearer <token>`), refusing unauthenticated network exposure.
- **Chrome Private Network Access (PNA)**: Handles `Access-Control-Request-Private-Network` preflights with `Access-Control-Allow-Private-Network: true` for allowlisted Studio origins so `https://trove.velofy.co/app/` can connect seamlessly to a user's local `127.0.0.1:7370` vault when running.

### 8.3 MCP Transport Boundary (`trove-mcp`)

- Stdio transport (`trove mcp serve`) enforces strict stdout purity (only newline-delimited JSON-RPC 2.0 frames; diagnostics go to stderr).
- Resource URIs (`trove://index`, `trove://skills/conventions`, `trove://skills/memory`, `trove://skills/context`) are matched against a fixed allowlist before touching disk; arbitrary filesystem traversal is rejected with `-32602`.
- Never spawns shell commands from client inputs and never calls an LLM provider during `trove_ask`.

---

## 9. Cross-Platform Native App Architecture

Every native platform shares one storage schema, one sync protocol, and one Rust FFI contract.

```text
                       +-----------------------------+
                       |   crates/trove-memory       |
                       |   (SQLite WAL + RRF + Sync) |
                       +--------------+--------------+
                                      |
             +------------------------+------------------------+
             |                                                 |
             v                                                 v
+-------------------------+                       +-------------------------+
|   crates/trove-ffi      |                       |   crates/trove-server   |
|   C-ABI (trove_ffi.h)   |                       |   Axum (127.0.0.1:7370) |
|   cdylib + staticlib    |                       |   + Embedded HQ Studio  |
+----+---------------+----+                       +----+---------------+----+
     |               |                                 |               |
     v               v                                 v               v
+----------+   +-----------+                     +-----------+   +-----------+
| Apple    |   | Android   |                     | Desktop   |   | Web HQ    |
| TroveKit |   | Kotlin +  |                     | trove-    |   | Studio    |
| Swift 6  |   | Compose   |                     | desktop + |   | /app/     |
| Mac/iOS  |   | JNI +     |                     | Tauri v2  |   | Browser   |
| ShareExt |   | ShareSheet|                     | Linux/Win |   | + Offline |
+----------+   +-----------+                     +-----------+   +-----------+
```

### 9.1 C-ABI FFI Layer (`crates/trove-ffi`)

- Exports an opaque thread-safe `TroveHandle` (`Arc<Mutex<MemoryStore>>`) declared in `crates/trove-ffi/include/trove_ffi.h`.
- Every `extern "C"` function wraps execution in `std::panic::catch_unwind` so Rust panics never unwind across C/Swift/JNI boundaries.
- Exported surface:
  - Lifecycle: `trove_open(db_path)`, `trove_close(handle)`, `trove_free_string(ptr)`
  - Operations: `trove_remember_json`, `trove_search_json`, `trove_recall_json`, `trove_profile_json`, `trove_graph_json`, `trove_dream_json`, `trove_sync_export_json`, `trove_sync_import_json`
- Uniform UTF-8 JSON response envelope:
  - Success: `{"ok": true, "data": <payload>}`
  - Error: `{"ok": false, "error": {"code": "<stable_code>", "status": <http_u16>, "message": "..."}}`

### 9.2 Apple Platforms (`apps/apple/`)

- **`apps/apple/Packages/TroveKit`** (Swift 6 SPM package with `StrictConcurrency`):
  - `Models.swift`: Codable domain types mirroring `trove-memory` v1 JSON.
  - `FFIBridge.swift`: Safe Swift wrapper over `trove_ffi.h` freeing every C string deterministically.
  - `TroveClient.swift`: Async URLSession HTTP + Lamport sync client.
  - `LocalHybridEngine.swift`: Pure-Swift offline fallback engine enabling zero-network operation and Linux `swift test` verification.
  - `GraphLayout.swift` & `Theme.swift`: Deterministic force-directed graph layout and Paper-Light / Obsidian-Night editorial tokens.
- **`apps/apple/TroveMac`** (macOS 14+ SwiftUI, XcodeGen `project.yml`):
  - HQ Studio split workspace, interactive SwiftUI `Canvas` Memory Graph (document rectangles + memory hexagons + typed Bezier edges), `MenuBarExtra` quick-capture, `Cmd+K` Spotlight recall, local `trove serve` daemon controller, and bundled `trove` / `trove-mcp` binaries.
- **`apps/apple/TroveiOS`** (iOS 17+ / iPadOS SwiftUI, XcodeGen `project.yml`):
  - Adaptive `TabView` (iPhone) and `NavigationSplitView` (iPad), touch pan/zoom Graph Canvas, Profile Brain, `TroveShareExtension` backed by App Group `group.co.velofy.trove`, Siri/Shortcuts `AppIntents` (`RememberIntent`, `RecallMemoryIntent`), and LAN/Tailscale delta sync.

### 9.3 Android (`apps/android/`)

- Native Kotlin + Jetpack Compose + Material 3 (`co.velofy.trove`, `compileSdk = 35`, `minSdk = 26`).
- **UDF State**: `TroveViewModel` exposes a single immutable `TroveUiState` `StateFlow`.
- **Engine & JNI**: `TroveNativeBridge.kt` binds `libtrove_ffi.so` (cross-compiled with `cargo-ndk` for `arm64-v8a` and `x86_64`) and automatically falls back to `TroveLocalStore.kt` (Android `SQLiteOpenHelper` WAL + FTS4 + `sync_changelog`) and `TroveRanker.kt` (BM25 + char-trigram + Ebbinghaus + RRF + graph layout) when native `.so` files are absent.
- **Surfaces**: `MemoryGraphCanvas.kt`, `HomeFeedScreen.kt`, `SearchRecallScreen.kt`, `ProfileBrainScreen.kt`, `DreamStudioScreen.kt`, and `ShareReceiverActivity.kt` (`ACTION_SEND` translucent bottom-sheet capture from Chrome and any Android app).
- **Sync**: `TroveApiClient.kt` connects to `http://10.0.2.2:7370` on emulators or any LAN/Tailscale URL with Bearer authentication.

### 9.4 Linux & Windows Desktop (`crates/trove-desktop` & `apps/desktop/`)

- **`crates/trove-desktop`**: Native Rust desktop shell that boots the embedded `trove-server` on loopback (`127.0.0.1:7370`), initializes OS-standard data directories (`$XDG_DATA_HOME/trove` on Linux, `%APPDATA%\Trove` on Windows), and manages the native app window and lifecycle.
- **`apps/desktop/`**: Tauri v2 desktop configuration (`tauri.conf.json`) and packaging manifests producing Linux (`AppImage`, `.deb`, `.rpm`) and Windows (`.msi`, `.exe`/NSIS) installers built via `.github/workflows/release-apps.yml`.

---

## 10. Related Specifications

- [Retrieval Baseline (`evals/BASELINE.md`)](../evals/BASELINE.md)
- [MCP Protocol Specification (`crates/trove-mcp/SPEC.md`)](../crates/trove-mcp/SPEC.md)
- [Contributing Guide (`CONTRIBUTING.md`)](../CONTRIBUTING.md)
- [Memory Hierarchy Vision (`VISION.md`)](../VISION.md)
