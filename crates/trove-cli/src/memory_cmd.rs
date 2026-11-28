//! Unified CLI commands for the deep SQLite WAL + Hybrid RRF + Temporal Graph
//! memory engine (`trove-memory`) and embedded HQ Studio server (`trove-server`).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use trove_memory::{ImportPayload, MemoryStore, SyncDelta};
use trove_server::ServerConfig;

/// Resolve the default SQLite memory database path (`<repo>/.trove/memory.db`
/// or `TROVE_DB` environment variable if set).
pub fn resolve_db_path(explicit: Option<&Path>, repo: &Path) -> PathBuf {
    if let Some(p) = explicit {
        return p.to_path_buf();
    }
    if let Ok(env_path) = std::env::var("TROVE_DB") {
        let trimmed = env_path.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    repo.join(".trove").join("memory.db")
}

/// Open the SQLite WAL memory store, ensuring its parent directory exists.
pub fn open_store(db_path: &Path, seed: bool) -> Result<MemoryStore> {
    if let Some(parent) = db_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create db directory {}", parent.display()))?;
        }
    }
    let mut store = MemoryStore::open(db_path)
        .with_context(|| format!("open trove memory store at {}", db_path.display()))?;
    if seed {
        store.import_seed().context("import starter seed library")?;
    }
    Ok(store)
}

pub fn run_serve(
    db_path: &Path,
    bind: String,
    allow_lan: bool,
    auth_token: Option<String>,
    static_dir: Option<PathBuf>,
    seed: bool,
) -> Result<()> {
    let store = open_store(db_path, seed)?;
    let config = ServerConfig {
        bind: bind.clone(),
        allow_lan,
        auth_token,
        static_dir,
    };
    eprintln!(
        "Trove HQ Studio & Memory Server listening on http://{bind} (db: {})",
        db_path.display()
    );
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("build tokio runtime")?;
    rt.block_on(trove_server::serve(store, config))
}

pub fn run_dream(db_path: &Path, namespace: &str, json: bool) -> Result<()> {
    let mut store = open_store(db_path, false)?;
    let report = store.dream(namespace)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "Dream cycle [{}]: {} extracted, {} updates, {} extends, {} derivations, {} expired, {} reinforced",
            report.namespace,
            report.extracted_memories.len(),
            report.updates_edges.len(),
            report.extends_edges.len(),
            report.derives_edges.len(),
            report.forgotten_ids.len(),
            report.reinforced_ids.len(),
        );
    }
    Ok(())
}

pub fn run_profile(db_path: &Path, namespace: &str, rebuild: bool, json: bool) -> Result<()> {
    let mut store = open_store(db_path, false)?;
    let profile = if rebuild {
        store.rebuild_profile(namespace)?
    } else {
        store.get_profile(namespace)?
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&profile)?);
    } else {
        println!("# Trove Profile [{}]", profile.namespace);
        println!("\n## Static Facts ({})", profile.static_facts.len());
        for fact in &profile.static_facts {
            println!("- {fact}");
        }
        println!("\n## Dynamic Context ({})", profile.dynamic_context.len());
        for item in &profile.dynamic_context {
            println!("- {item}");
        }
        for (bucket, items) in &profile.buckets {
            println!("\n## Bucket: {bucket} ({})", items.len());
            for item in items {
                println!("- {item}");
            }
        }
    }
    Ok(())
}

pub fn run_graph(db_path: &Path, namespace: &str, include_history: bool, json: bool) -> Result<()> {
    let store = open_store(db_path, false)?;
    let mut graph = store.get_graph(namespace)?;
    if !include_history {
        graph.nodes.retain(|n| n.is_latest && !n.is_forgotten);
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&graph)?);
    } else {
        println!(
            "Trove Graph [{}]: {} nodes, {} edges ({} latest, {} inferred, {} forgotten)",
            namespace,
            graph.nodes.len(),
            graph.edges.len(),
            graph.stats.latest_count,
            graph.stats.inferred_count,
            graph.stats.forgotten_count,
        );
        for node in graph.nodes.iter().take(20) {
            println!("  [{:?}] {} - {}", node.class, node.id, node.title);
        }
    }
    Ok(())
}

pub fn run_forget(db_path: &Path, id: &str, json: bool) -> Result<()> {
    let mut store = open_store(db_path, false)?;
    let node = store.forget_memory(id)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&node)?);
    } else {
        println!("Forgot memory {} ({})", node.id, node.title);
    }
    Ok(())
}

pub fn run_sync(
    db_path: &Path,
    namespace: &str,
    since: i64,
    import_file: Option<&Path>,
    json: bool,
) -> Result<()> {
    let mut store = open_store(db_path, false)?;
    if let Some(path) = import_file {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("read sync delta {}", path.display()))?;
        let delta: SyncDelta = serde_json::from_str(&raw).context("parse sync delta JSON")?;
        let result = store.apply_sync_delta(&delta)?;
        if json {
            println!("{}", serde_json::to_string_pretty(&result)?);
        } else {
            println!(
                "Applied {} sync changelog entries ({} skipped, latest seq: {})",
                result.applied, result.skipped, result.latest_seq
            );
        }
        return Ok(());
    }
    let delta = store.export_sync_since(since, Some(namespace))?;
    if json {
        println!("{}", serde_json::to_string_pretty(&delta)?);
    } else {
        println!(
            "Sync delta [{}]: {} entries (since: {}, latest: {})",
            namespace,
            delta.entries.len(),
            delta.since_seq,
            delta.latest_seq,
        );
    }
    Ok(())
}

pub fn run_export(db_path: &Path, format: &str) -> Result<()> {
    let store = open_store(db_path, false)?;
    if format.eq_ignore_ascii_case("markdown") || format.eq_ignore_ascii_case("md") {
        println!("{}", store.export_markdown()?);
    } else {
        let payload = store.export_json()?;
        println!("{}", serde_json::to_string_pretty(&payload)?);
    }
    Ok(())
}

pub fn run_import(db_path: &Path, file: &Path, json: bool) -> Result<()> {
    let mut store = open_store(db_path, false)?;
    let raw = std::fs::read_to_string(file)
        .with_context(|| format!("read import file {}", file.display()))?;
    let payload: ImportPayload = serde_json::from_str(&raw).context("parse export JSON")?;
    let report = store.import_export(&payload)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "Imported {} books, {} chapters, {} entries, {} links",
            report.imported.books,
            report.imported.chapters,
            report.imported.entries,
            report.imported.links
        );
    }
    Ok(())
}
