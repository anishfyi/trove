use chrono::{Duration, Utc};
use tempfile::tempdir;
use trove_memory::*;

#[test]
fn t01_wal_persistence_across_reopen() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("trove.sqlite");

    let created_id = {
        let mut store = MemoryStore::open(&db_path).unwrap();
        let m = store
            .remember(
                &MemoryInput::new(
                    "SQLite WAL durability",
                    "Use WAL mode with busy_timeout=5000 for concurrent readers.",
                )
                .with_class(MemoryClass::Decision)
                .with_tags(vec!["sqlite".into(), "storage".into()]),
            )
            .unwrap();
        m.id
    };

    let store = MemoryStore::open(&db_path).unwrap();
    let loaded = store.get_memory(&created_id).unwrap();
    assert_eq!(loaded.title, "SQLite WAL durability");
    assert_eq!(loaded.class, MemoryClass::Decision);
    assert_eq!(loaded.tags, vec!["sqlite", "storage"]);
    assert!(loaded.is_latest);
}

#[test]
fn t02_multitenant_namespace_isolation() {
    let mut store = MemoryStore::open_memory().unwrap();
    let ns_a = store
        .create_namespace(&NamespaceInput {
            id: Some("tenant-alpha".into()),
            name: "Alpha Corp".into(),
            description: "Alpha workspace".into(),
            org_context: "Fintech".into(),
        })
        .unwrap();
    let ns_b = store
        .create_namespace(&NamespaceInput {
            id: Some("tenant-beta".into()),
            name: "Beta Labs".into(),
            description: "Beta workspace".into(),
            org_context: "Biotech".into(),
        })
        .unwrap();

    // Duplicate namespace rejected with 409
    let dup_err = store
        .create_namespace(&NamespaceInput {
            id: Some("tenant-alpha".into()),
            name: "Alpha Duplicate".into(),
            description: String::new(),
            org_context: String::new(),
        })
        .unwrap_err();
    assert_eq!(dup_err.http_status(), 409);

    store
        .remember(
            &MemoryInput::new("Alpha deployment key", "Alpha deploys to us-east-1 ECS.")
                .in_namespace(&ns_a.id),
        )
        .unwrap();
    store
        .remember(
            &MemoryInput::new("Beta deployment key", "Beta deploys to eu-west-1 GKE.")
                .in_namespace(&ns_b.id),
        )
        .unwrap();

    let hits_a = store
        .hybrid_search(&HybridSearchQuery::new("deploys").in_namespace(&ns_a.id))
        .unwrap();
    assert_eq!(hits_a.len(), 1);
    assert_eq!(hits_a[0].memory.namespace, "tenant-alpha");
    assert!(hits_a[0].memory.content.contains("us-east-1"));

    let hits_b = store
        .hybrid_search(&HybridSearchQuery::new("deploys").in_namespace(&ns_b.id))
        .unwrap();
    assert_eq!(hits_b.len(), 1);
    assert_eq!(hits_b[0].memory.namespace, "tenant-beta");
    assert!(hits_b[0].memory.content.contains("eu-west-1"));
}

#[test]
fn t03_fts5_bm25_lexical_search() {
    let mut store = MemoryStore::open_memory().unwrap();
    store
        .remember(&MemoryInput::new(
            "PgBouncer pooling",
            "Use transaction pooling mode in PgBouncer for serverless workloads.",
        ))
        .unwrap();
    store
        .remember(&MemoryInput::new(
            "Redis eviction",
            "Configure allkeys-lru eviction policy for session caches.",
        ))
        .unwrap();

    let hits = store
        .hybrid_search(&HybridSearchQuery::new("PgBouncer transaction pooling"))
        .unwrap();
    assert!(!hits.is_empty());
    assert_eq!(hits[0].memory.title, "PgBouncer pooling");
    assert!(hits[0].bm25_score > 0.0);
}

#[test]
fn t04_dense_vector_cosine_semantic_search() {
    let mut store = MemoryStore::open_memory().unwrap();
    store
        .remember(
            &MemoryInput::new(
                "Token bucket limiter",
                "Protect backend APIs using a token bucket rate limiter against bursts.",
            )
            .with_class(MemoryClass::Convention),
        )
        .unwrap();
    store
        .remember(
            &MemoryInput::new(
                "Office snacks",
                "Keep sparkling water and almonds stocked in the kitchen pantry.",
            )
            .with_class(MemoryClass::Fact),
        )
        .unwrap();

    // No literal words ("throttle", "quota") appear in the stored text — vector cosine bridges it!
    let hits = store
        .hybrid_search(&HybridSearchQuery::new("throttle quota"))
        .unwrap();
    assert!(!hits.is_empty());
    assert_eq!(hits[0].memory.title, "Token bucket limiter");
    assert!(hits[0].vector_score > 0.05);
}

#[test]
fn t05_rrf_hybrid_fusion_combines_bm25_vector_graph_and_recency() {
    let mut store = MemoryStore::open_memory().unwrap();
    let core = store
        .remember(
            &MemoryInput::new(
                "Event log architecture",
                "Immutable append-only event log drives all downstream projections.",
            )
            .with_class(MemoryClass::Decision)
            .with_importance(0.95),
        )
        .unwrap();
    let companion = store
        .remember(
            &MemoryInput::new(
                "Projection checkpointing",
                "Store consumer offsets atomically alongside materialized views.",
            )
            .with_class(MemoryClass::Convention)
            .with_importance(0.8),
        )
        .unwrap();
    store
        .add_edge(&MemoryEdgeInput {
            namespace: DEFAULT_NAMESPACE.into(),
            from_id: companion.id.clone(),
            to_id: core.id.clone(),
            kind: EdgeKind::DependsOn,
            weight: Some(0.95),
            rationale: "Checkpoints depend on the event log".into(),
        })
        .unwrap();

    let hits = store
        .hybrid_search(&HybridSearchQuery::new("event log projections"))
        .unwrap();
    assert!(hits.len() >= 2);
    assert_eq!(hits[0].memory.id, core.id);
    assert!(hits[0].rrf_score > 0.0);
    assert!(hits[0].recency_score > 0.9);
    assert!(hits[0].graph_score > 0.0);
    assert!(!hits[0].lineage.is_empty());
}

#[test]
fn t06_temporal_decay_and_access_reinforcement() {
    let mut store = MemoryStore::open_memory().unwrap();
    let m = store
        .remember(
            &MemoryInput::new("Cache TTL setting", "Set CDN TTL to 300 seconds.")
                .with_class(MemoryClass::Episode)
                .with_half_life(10.0),
        )
        .unwrap();

    let future = Utc::now() + Duration::days(30);
    let score_before = retention_score(&m, future);

    // Touch via search with touch_access = true
    let mut q = HybridSearchQuery::new("CDN TTL");
    q.touch_access = true;
    for _ in 0..5 {
        let _ = store.hybrid_search(&q).unwrap();
    }
    let reinforced = store.get_memory(&m.id).unwrap();
    assert_eq!(reinforced.access_count, 5);
    assert!(reinforced.last_accessed_at.is_some());

    let score_after = retention_score(&reinforced, future);
    assert!(
        score_after > score_before + 0.15,
        "expected access reinforcement ({score_after}) > unaccessed ({score_before})"
    );
}

#[test]
fn t07_forget_after_expiration_during_dream() {
    let mut store = MemoryStore::open_memory().unwrap();
    let expires =
        (Utc::now() + Duration::hours(2)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let ephemeral = store
        .remember(
            &MemoryInput::new("Temporary feature flag", "Enable canary routing for today.")
                .with_class(MemoryClass::Episode)
                .with_forget_after(expires),
        )
        .unwrap();
    let durable = store
        .remember(
            &MemoryInput::new("Primary language", "Core services are written in Rust.")
                .with_class(MemoryClass::Fact),
        )
        .unwrap();

    let report = store
        .dream_at(DEFAULT_NAMESPACE, Utc::now() + Duration::hours(4))
        .unwrap();
    assert!(report.forgotten_ids.contains(&ephemeral.id));
    assert!(!report.forgotten_ids.contains(&durable.id));

    let reloaded = store.get_memory(&ephemeral.id).unwrap();
    assert!(reloaded.is_forgotten);
    assert!(!reloaded.is_latest);

    let active_hits = store
        .hybrid_search(&HybridSearchQuery::new("canary routing"))
        .unwrap();
    assert!(active_hits.iter().all(|h| h.memory.id != ephemeral.id));
}

#[test]
fn t08_point_in_time_as_of_query() {
    let mut store = MemoryStore::open_memory().unwrap();
    let t0 = Utc::now() - Duration::days(10);
    let t1 = Utc::now() - Duration::days(5);
    let t2 = Utc::now();

    let mut old_in = MemoryInput::new("Queue backend", "Service uses RabbitMQ for job queue.");
    old_in.valid_from = Some(t0.to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
    old_in.valid_until = Some(t1.to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
    let old = store.remember(&old_in).unwrap();

    let mut new_in = MemoryInput::new(
        "Queue backend",
        "Service uses NATS JetStream for job queue.",
    );
    new_in.valid_from = Some(t1.to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
    let newer = store.remember(&new_in).unwrap();

    let mut q_past = HybridSearchQuery::new("job queue backend");
    q_past.as_of =
        Some((t0 + Duration::days(2)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
    let past_hits = store.hybrid_search(&q_past).unwrap();
    assert_eq!(past_hits.len(), 1);
    assert_eq!(past_hits[0].memory.id, old.id);

    let mut q_now = HybridSearchQuery::new("job queue backend");
    q_now.as_of = Some(t2.to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
    let now_hits = store.hybrid_search(&q_now).unwrap();
    assert_eq!(now_hits.len(), 1);
    assert_eq!(now_hits[0].memory.id, newer.id);
}

#[test]
fn t09_dream_text_extracts_typed_atomic_memories() {
    let mut store = MemoryStore::open_memory().unwrap();
    let notes = "\
- Preference: Always use ripgrep instead of grep for code search #tooling
- Decision: We chose PostgreSQL for the event store because it supports parallel writers #database
- Gotcha: Never forget to wrap SQLite bulk inserts in a single transaction #sqlite
- Today we deployed release v2.4 to staging for today
";
    let report = store
        .dream_text(DEFAULT_NAMESPACE, notes, "engineering-notes")
        .unwrap();
    assert!(report.extracted_memories.len() >= 4);
    assert!(report
        .extracted_memories
        .iter()
        .any(|m| m.class == MemoryClass::Preference));
    assert!(report
        .extracted_memories
        .iter()
        .any(|m| m.class == MemoryClass::Decision));
    assert!(report
        .extracted_memories
        .iter()
        .any(|m| m.class == MemoryClass::Gotcha));
    assert!(report
        .extracted_memories
        .iter()
        .any(|m| m.class == MemoryClass::Episode && m.forget_after.is_some()));
}

#[test]
fn t10_dream_detects_updates_and_marks_older_not_latest() {
    let mut store = MemoryStore::open_memory().unwrap();
    let old = store
        .remember(
            &MemoryInput::new(
                "Primary database engine",
                "Backend uses MySQL as the primary database engine.",
            )
            .with_class(MemoryClass::Decision),
        )
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let newer = store
        .remember(
            &MemoryInput::new(
                "Primary database engine migrated",
                "Backend switched from MySQL to PostgreSQL as the primary database engine.",
            )
            .with_class(MemoryClass::Decision),
        )
        .unwrap();

    let report = store.dream(DEFAULT_NAMESPACE).unwrap();
    assert!(
        report
            .updates_edges
            .iter()
            .any(|e| e.from_id == newer.id && e.to_id == old.id && e.kind == EdgeKind::Updates),
        "expected Updates edge, got {:?}",
        report.updates_edges
    );

    let reloaded_old = store.get_memory(&old.id).unwrap();
    assert!(!reloaded_old.is_latest);
    assert_eq!(reloaded_old.status, "superseded");
    assert_eq!(
        reloaded_old.superseded_by.as_deref(),
        Some(newer.id.as_str())
    );
}

#[test]
fn t11_dream_detects_extends_enrichment() {
    let mut store = MemoryStore::open_memory().unwrap();
    let base = store
        .remember(
            &MemoryInput::new(
                "Retry policy",
                "HTTP client retries failed requests with exponential backoff.",
            )
            .with_class(MemoryClass::Convention),
        )
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let detail = store
        .remember(
            &MemoryInput::new(
                "Retry policy jitter and cap",
                "HTTP client retries failed requests with exponential backoff plus full jitter capped at 30 seconds and max 5 attempts.",
            )
            .with_class(MemoryClass::Convention),
        )
        .unwrap();

    let report = store.dream(DEFAULT_NAMESPACE).unwrap();
    assert!(
        report
            .extends_edges
            .iter()
            .any(|e| e.from_id == detail.id && e.to_id == base.id && e.kind == EdgeKind::Extends),
        "expected Extends edge, got {:?}",
        report.extends_edges
    );
    // Base remains latest for Extends (non-contradictory)
    assert!(store.get_memory(&base.id).unwrap().is_latest);
}

#[test]
fn t12_dream_derives_inferred_memories_and_approve_flow() {
    let mut store = MemoryStore::open_memory().unwrap();
    store
        .remember(
            &MemoryInput::new(
                "Rust error handling",
                "Prefer thiserror in Rust library crates.",
            )
            .with_class(MemoryClass::Preference)
            .with_tags(vec!["rust".into()]),
        )
        .unwrap();
    store
        .remember(
            &MemoryInput::new(
                "Rust linting",
                "Always run cargo clippy with -D warnings in Rust.",
            )
            .with_class(MemoryClass::Preference)
            .with_tags(vec!["rust".into()]),
        )
        .unwrap();

    let report = store.dream(DEFAULT_NAMESPACE).unwrap();
    assert!(!report.derives_edges.is_empty(), "expected Derives edges");

    let inferred_id = report.derives_edges[0].from_id.clone();
    let inferred = store.get_memory(&inferred_id).unwrap();
    assert!(inferred.is_inferred);
    assert_eq!(inferred.status, "proposed");

    let approved = store.approve_inferred(&inferred_id).unwrap();
    assert_eq!(approved.status, "accepted");
    assert!(approved.confidence >= 0.9);
    assert!(approved.is_latest);

    // Running dream again is idempotent (no duplicate inferred nodes)
    let report2 = store.dream(DEFAULT_NAMESPACE).unwrap();
    assert!(report2.derives_edges.is_empty());
}

#[test]
fn t13_decline_inferred_hides_memory_from_recall_and_profile() {
    let mut store = MemoryStore::open_memory().unwrap();
    store
        .remember(
            &MemoryInput::new("GraphQL schema", "Use typed GraphQL fragments in frontend.")
                .with_class(MemoryClass::Convention)
                .with_tags(vec!["graphql".into()]),
        )
        .unwrap();
    store
        .remember(
            &MemoryInput::new(
                "GraphQL caching",
                "Normalize GraphQL cache keys by typename.",
            )
            .with_class(MemoryClass::Convention)
            .with_tags(vec!["graphql".into()]),
        )
        .unwrap();

    let report = store.dream(DEFAULT_NAMESPACE).unwrap();
    let inferred_id = report.derives_edges[0].from_id.clone();
    let declined = store.decline_inferred(&inferred_id).unwrap();
    assert_eq!(declined.status, "declined");
    assert!(declined.is_forgotten);
    assert!(!declined.is_latest);

    let hits = store
        .hybrid_search(&HybridSearchQuery::new("Inferred pattern around graphql"))
        .unwrap();
    assert!(hits.iter().all(|h| h.memory.id != inferred_id));
}

#[test]
fn t14_always_on_profile_synthesis() {
    let mut store = MemoryStore::open_memory().unwrap();
    store
        .remember(
            &MemoryInput::new("Editor preference", "Prefers Neovim with rust-analyzer.")
                .with_class(MemoryClass::Preference),
        )
        .unwrap();
    store
        .remember(
            &MemoryInput::new(
                "Database decision",
                "Chose SQLite WAL for local-first storage.",
            )
            .with_class(MemoryClass::Decision),
        )
        .unwrap();
    store
        .remember(
            &MemoryInput::new("Active project", "Building Trove knowledge engine project.")
                .with_class(MemoryClass::Fact)
                .with_tags(vec!["project".into()]),
        )
        .unwrap();
    store
        .remember(
            &MemoryInput::new(
                "Q4 goal",
                "Goal: ship zero-latency FFI SDK for iOS and macOS.",
            )
            .with_class(MemoryClass::Fact)
            .with_tags(vec!["goal".into()]),
        )
        .unwrap();
    store
        .remember(
            &MemoryInput::new(
                "Recent incident",
                "Investigated WAL checkpoint spike today.",
            )
            .with_class(MemoryClass::Episode),
        )
        .unwrap();

    let profile = store.get_profile(DEFAULT_NAMESPACE).unwrap();
    assert!(!profile.static_facts.is_empty());
    assert!(!profile.dynamic_context.is_empty());
    assert!(!profile.buckets["preferences"].is_empty());
    assert!(!profile.buckets["decisions"].is_empty());
    assert!(!profile.buckets["projects"].is_empty());
    assert!(!profile.buckets["goals"].is_empty());
}

#[test]
fn t15_graph_view_stats_and_lineage_traversal() {
    let mut store = MemoryStore::open_memory().unwrap();
    let a = store
        .remember(&MemoryInput::new("Node A", "Root architecture concept."))
        .unwrap();
    let b = store
        .remember(&MemoryInput::new("Node B", "Intermediate subsystem."))
        .unwrap();
    let c = store
        .remember(&MemoryInput::new(
            "Node C",
            "Concrete implementation detail.",
        ))
        .unwrap();

    store
        .add_edge(&MemoryEdgeInput {
            namespace: DEFAULT_NAMESPACE.into(),
            from_id: b.id.clone(),
            to_id: a.id.clone(),
            kind: EdgeKind::DependsOn,
            weight: Some(0.9),
            rationale: "B depends on A".into(),
        })
        .unwrap();
    store
        .add_edge(&MemoryEdgeInput {
            namespace: DEFAULT_NAMESPACE.into(),
            from_id: c.id.clone(),
            to_id: b.id.clone(),
            kind: EdgeKind::References,
            weight: Some(0.8),
            rationale: "C references B".into(),
        })
        .unwrap();

    let lineage = store.get_lineage(&c.id, 2).unwrap();
    assert_eq!(lineage.len(), 2);
    assert!(lineage.iter().any(|s| s.memory_id == b.id));
    assert!(lineage.iter().any(|s| s.memory_id == a.id));

    let graph = store.get_graph(DEFAULT_NAMESPACE).unwrap();
    assert_eq!(graph.stats.node_count, 3);
    assert_eq!(graph.stats.edge_count, 2);
    assert_eq!(graph.stats.by_edge_kind["depends_on"], 1);
    assert_eq!(graph.stats.by_edge_kind["references"], 1);
}

#[test]
fn t16_document_ingestion_chunking_and_budgeted_recall_pack() {
    let mut store = MemoryStore::open_memory().unwrap();
    let md = "\
# Architecture

## Storage Layer
Decision: We chose SQLite WAL mode because it gives single-file durability.

```sql
# comment inside fence should not split heading
PRAGMA journal_mode = WAL;
```

## Search Layer
Hybrid retrieval combines BM25 FTS5 with normalized dense vectors via RRF.
";
    let res = store
        .ingest_document(&DocumentInput {
            id: None,
            namespace: DEFAULT_NAMESPACE.into(),
            title: "design.md".into(),
            source_type: "markdown".into(),
            source_url: "https://example.com/design".into(),
            content: md.into(),
            metadata_json: serde_json::json!({ "author": "anish" }),
            run_dream: true,
        })
        .unwrap();

    assert_eq!(res.document.source_type, "markdown");
    assert!(res.chunks.len() >= 2);
    assert!(res
        .chunks
        .iter()
        .any(|c| c.heading_path.contains("Storage Layer")
            && c.content.contains("PRAGMA journal_mode")));
    assert!(res.dream.is_some());

    let pack = store
        .recall_pack(DEFAULT_NAMESPACE, "SQLite WAL hybrid retrieval", 600)
        .unwrap();
    assert!(pack.used_chars <= 600);
    assert!(!pack.context.is_empty());
    assert!(!pack.chunks.is_empty() || !pack.hits.is_empty());
}

#[test]
fn t17_sync_changelog_push_pull_and_idempotency() {
    let mut node_a = MemoryStore::open_memory()
        .unwrap()
        .with_node_id("device-laptop")
        .unwrap();
    let mut node_b = MemoryStore::open_memory()
        .unwrap()
        .with_node_id("device-server")
        .unwrap();

    let m1 = node_a
        .remember(
            &MemoryInput::new("Synced preference", "Prefers dark mode in all terminals.")
                .with_class(MemoryClass::Preference),
        )
        .unwrap();
    let m2 = node_a
        .remember(
            &MemoryInput::new(
                "Synced decision",
                "Use zstd compression for archival backups.",
            )
            .with_class(MemoryClass::Decision),
        )
        .unwrap();
    node_a
        .add_edge(&MemoryEdgeInput {
            namespace: DEFAULT_NAMESPACE.into(),
            from_id: m2.id.clone(),
            to_id: m1.id.clone(),
            kind: EdgeKind::References,
            weight: Some(0.7),
            rationale: "test edge".into(),
        })
        .unwrap();

    let delta = node_a.export_sync_since(0, None).unwrap();
    assert!(delta.entries.len() >= 3);

    let first_apply = node_b.apply_sync_delta(&delta).unwrap();
    assert!(first_apply.applied >= 3);
    assert_eq!(first_apply.skipped, 0);

    // Second apply of identical delta must be strictly idempotent!
    let second_apply = node_b.apply_sync_delta(&delta).unwrap();
    assert_eq!(second_apply.applied, 0);
    assert_eq!(second_apply.skipped, delta.entries.len());

    // Synced memory is immediately searchable via FTS + vector on node B!
    let hits = node_b
        .hybrid_search(&HybridSearchQuery::new("zstd compression backups"))
        .unwrap();
    assert!(!hits.is_empty());
    assert_eq!(hits[0].memory.id, m2.id);
    assert_eq!(node_b.get_edges(&m2.id).unwrap().len(), 1);
}

#[test]
fn t18_memory_optimistic_concurrency_and_atomic_supersession() {
    let mut store = MemoryStore::open_memory().unwrap();
    let m = store
        .remember(&MemoryInput::new("API version", "Current API is v1."))
        .unwrap();
    assert_eq!(m.version, 1);

    // Wrong version returns 409 VersionConflict
    let err = store
        .update_memory(
            &m.id,
            &MemoryUpdate {
                class: None,
                title: Some("API version updated".into()),
                content: None,
                statement: None,
                reason: None,
                status: None,
                confidence: None,
                importance: None,
                valid_until: None,
                forget_after: None,
                decay_half_life_days: None,
                tags: None,
                metadata_json: None,
                source_title: None,
                source_url: None,
                expected_version: 99,
            },
        )
        .unwrap_err();
    assert_eq!(err.http_status(), 409);
    assert_eq!(err.code(), "version_conflict");

    // Atomic supersession
    let (prev, repl) = store
        .supersede_memory(
            &m.id,
            &MemoryInput::new(
                "API version v2",
                "Current API is v2 with cursor pagination.",
            ),
            1,
        )
        .unwrap();
    assert_eq!(prev.status, "superseded");
    assert!(!prev.is_latest);
    assert_eq!(prev.superseded_by.as_deref(), Some(repl.id.as_str()));
    assert_eq!(prev.version, 2);
    assert!(repl.is_latest);
    assert_eq!(repl.version, 1);
}

#[test]
fn t19_backward_compat_library_seed_overview_and_health() {
    let mut store = MemoryStore::open_memory().unwrap();
    store.import_seed().unwrap();

    let lib = store.get_library().unwrap();
    assert!(!lib.books.is_empty());
    let first_book = &lib.books[0];
    let detail = store.get_book(&first_book.id).unwrap();
    assert!(!detail.chapters.is_empty());

    let health = store.health().unwrap();
    assert_eq!(health.status, "ok");
    assert_eq!(health.database, "ok");
    assert!(health.counts.books > 0);
    assert!(health.counts.entries > 0);
    assert!(health.counts.revisions >= health.counts.entries);
}

#[test]
fn t20_backward_compat_library_crud_and_optimistic_409() {
    let mut store = MemoryStore::open_memory().unwrap();
    let book = store
        .create_book(&BookInput {
            title: "Systems Engineering".into(),
            subtitle: "Core architecture notes".into(),
            color: "blue".into(),
        })
        .unwrap();
    let chapter = store
        .create_chapter(
            &book.id,
            &ChapterInput {
                title: "Storage".into(),
            },
        )
        .unwrap();
    let entry = store
        .create_entry(&EntryInput {
            chapter_id: chapter.id.clone(),
            kind: "decision".into(),
            title: "Use SQLite WAL".into(),
            statement: "Enable WAL mode on every connection.".into(),
            body: "WAL allows concurrent readers alongside a single writer.".into(),
            reason: "Low latency local reads".into(),
            status: "accepted".into(),
            source_title: "SQLite Docs".into(),
            source_url: "https://sqlite.org/wal.html".into(),
            tags: vec!["sqlite".into(), "wal".into()],
        })
        .unwrap();
    assert_eq!(entry.version, 1);

    // Wrong expected_version fails with 409
    let conflict = store
        .update_entry(
            &entry.id,
            &EntryUpdate {
                chapter_id: chapter.id.clone(),
                kind: "decision".into(),
                title: "Use SQLite WAL v2".into(),
                statement: "Enable WAL mode.".into(),
                body: String::new(),
                reason: String::new(),
                status: "accepted".into(),
                source_title: String::new(),
                source_url: String::new(),
                tags: vec![],
                expected_version: 5,
            },
        )
        .unwrap_err();
    assert_eq!(conflict.http_status(), 409);

    // Correct version succeeds and creates revision 2
    let updated = store
        .update_entry(
            &entry.id,
            &EntryUpdate {
                chapter_id: chapter.id.clone(),
                kind: "decision".into(),
                title: "Use SQLite WAL with NORMAL sync".into(),
                statement: "Enable WAL mode and synchronous=NORMAL.".into(),
                body: entry.body.clone(),
                reason: entry.reason.clone(),
                status: "accepted".into(),
                source_title: entry.source_title.clone(),
                source_url: entry.source_url.clone(),
                tags: entry.tags.clone(),
                expected_version: 1,
            },
        )
        .unwrap();
    assert_eq!(updated.version, 2);
    let detail = store.get_entry(&entry.id).unwrap();
    assert_eq!(detail.revisions.len(), 2);
}

#[test]
fn t21_backward_compat_atomic_supersede_same_book_and_links() {
    let mut store = MemoryStore::open_memory().unwrap();
    let book1 = store
        .create_book(&BookInput {
            title: "Book One".into(),
            subtitle: String::new(),
            color: "green".into(),
        })
        .unwrap();
    let ch1 = store
        .create_chapter(
            &book1.id,
            &ChapterInput {
                title: "Ch 1".into(),
            },
        )
        .unwrap();
    let book2 = store
        .create_book(&BookInput {
            title: "Book Two".into(),
            subtitle: String::new(),
            color: "orange".into(),
        })
        .unwrap();
    let ch2 = store
        .create_chapter(
            &book2.id,
            &ChapterInput {
                title: "Ch 2".into(),
            },
        )
        .unwrap();

    let e1 = store
        .create_entry(&EntryInput {
            chapter_id: ch1.id.clone(),
            kind: "convention".into(),
            title: "Old convention".into(),
            statement: "Use REST v1.".into(),
            body: String::new(),
            reason: String::new(),
            status: "accepted".into(),
            source_title: String::new(),
            source_url: String::new(),
            tags: vec![],
        })
        .unwrap();

    // Cross-book supersession must fail with 400
    let cross_err = store
        .supersede_entry(
            &e1.id,
            &SupersedeInput {
                expected_version: 1,
                replacement: EntryInput {
                    chapter_id: ch2.id.clone(),
                    kind: "convention".into(),
                    title: "Cross book".into(),
                    statement: "Invalid".into(),
                    body: String::new(),
                    reason: String::new(),
                    status: "accepted".into(),
                    source_title: String::new(),
                    source_url: String::new(),
                    tags: vec![],
                },
            },
        )
        .unwrap_err();
    assert_eq!(cross_err.http_status(), 400);

    // Same-book supersession succeeds atomically
    let res = store
        .supersede_entry(
            &e1.id,
            &SupersedeInput {
                expected_version: 1,
                replacement: EntryInput {
                    chapter_id: ch1.id.clone(),
                    kind: "convention".into(),
                    title: "New convention".into(),
                    statement: "Use REST v2.".into(),
                    body: String::new(),
                    reason: "Cursor pagination".into(),
                    status: "accepted".into(),
                    source_title: String::new(),
                    source_url: String::new(),
                    tags: vec!["api".into()],
                },
            },
        )
        .unwrap();
    assert_eq!(res.previous.status, "superseded");
    assert_eq!(
        res.previous.superseded_by.as_deref(),
        Some(res.replacement.id.as_str())
    );

    let e2 = store
        .create_entry(&EntryInput {
            chapter_id: ch2.id.clone(),
            kind: "reference".into(),
            title: "API Spec".into(),
            statement: "OpenAPI 3.1".into(),
            body: String::new(),
            reason: String::new(),
            status: "recorded".into(),
            source_title: String::new(),
            source_url: String::new(),
            tags: vec![],
        })
        .unwrap();
    let link = store
        .create_link(&LinkInput {
            from_id: res.replacement.id.clone(),
            to_id: e2.id.clone(),
            kind: "references".into(),
        })
        .unwrap();
    assert_eq!(link.kind, "references");
}

#[test]
fn t22_backward_compat_search_recall_export_and_import_roundtrip() {
    let mut store = MemoryStore::open_memory().unwrap();
    store.import_seed().unwrap();

    let search = store.search("attention", None, false).unwrap();
    assert_eq!(search.mode, "full-text");
    assert!(!search.results.is_empty());

    let recall = store.recall("attention", None, 400).unwrap();
    assert!(recall.used_chars <= 400);
    assert!(!recall.context.is_empty());

    let md = store.export_markdown().unwrap();
    assert!(md.starts_with("# Trove Library"));

    let exported = store.export_json().unwrap();
    let payload: ImportPayload =
        serde_json::from_value(serde_json::to_value(&exported).unwrap()).unwrap();

    let mut fresh = MemoryStore::open_memory().unwrap();
    let imported = fresh.import_export(&payload).unwrap();
    assert_eq!(imported.imported.books, exported.books.len());
    assert_eq!(imported.imported.entries, exported.entries.len());
    assert_eq!(imported.imported.revisions, exported.revisions.len());
}
