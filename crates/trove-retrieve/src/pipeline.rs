use std::collections::{HashMap, HashSet};

use trove_core::compression::CompressionTier;
use trove_core::hierarchy::MemoryLevel;
use trove_core::object::{MemoryKind, MemoryObject};
use trove_core::store::TroveStore;
use trove_index::graph::DependencyGraph;
use trove_index::symbol::Symbol;

use crate::budget::ContextBudget;
use crate::semantic::{
    cosine_similarity, embed_text, expanded_query_terms, is_why_query, looks_like_identifier,
    tokenize as sem_tokenize, unique_tokens,
};

#[derive(Debug, Clone, serde::Serialize)]
pub struct RetrievedItem {
    pub level: MemoryLevel,
    pub object_id: String,
    pub tier: CompressionTier,
    pub content: String,
    pub confidence_reason: String,
    pub retrieval_path: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct AssembledContext {
    pub query: String,
    pub items: Vec<RetrievedItem>,
    pub estimated_tokens: usize,
    pub budget: ContextBudget,
    pub stopped_early: bool,
}

struct Candidate {
    item: RetrievedItem,
    title_tokens: HashSet<String>,
    tf: HashMap<String, u32>,
    len: u32,
    embedding: Vec<f32>,
    level_prior: f32,
    ident_match: bool,
    dedup_key: String,
}

const BM25_K1: f32 = 1.2;
const BM25_B: f32 = 0.75;
const SEMANTIC_FLOOR: f32 = 0.16;
const RRF_K: f32 = 40.0;

pub struct RetrievalPipeline {
    store: TroveStore,
}

impl RetrievalPipeline {
    pub fn new(store: TroveStore) -> Self {
        Self { store }
    }

    pub fn query(&self, query: &str, budget: ContextBudget) -> anyhow::Result<AssembledContext> {
        let base_terms = unique_tokens(query);
        if base_terms.is_empty() {
            return Ok(AssembledContext {
                query: query.to_string(),
                items: Vec::new(),
                estimated_tokens: 0,
                budget,
                stopped_early: false,
            });
        }

        let weighted_terms = expanded_query_terms(query);
        let is_ident = looks_like_identifier(query);
        let is_why = is_why_query(query);
        let raw_lower = query.trim().to_ascii_lowercase();
        let q_vec = embed_text(query);

        let graph: DependencyGraph = self.store.read_json("graph.json")?.unwrap_or_default();
        let symbols: Vec<Symbol> = self.store.read_json("symbols.json")?.unwrap_or_default();

        // Collect all candidate items across L4, L3, L2, L5, and L1
        let mut candidates: Vec<Candidate> = Vec::new();

        for (kind, level, tier) in [
            (
                MemoryKind::Architecture,
                MemoryLevel::L4Architecture,
                CompressionTier::Summary,
            ),
            (
                MemoryKind::Subsystem,
                MemoryLevel::L3Subsystem,
                CompressionTier::Summary,
            ),
            (
                MemoryKind::Module,
                MemoryLevel::L2Module,
                CompressionTier::Summary,
            ),
            (
                MemoryKind::Historical,
                MemoryLevel::L5Historical,
                CompressionTier::Summary,
            ),
        ] {
            for obj in self.store.read_objects(kind)? {
                let item = match object_to_item(&obj, level, tier) {
                    Some(it) => it,
                    None => continue,
                };
                let title_str = obj
                    .id
                    .split_once(':')
                    .map(|(_, rest)| rest)
                    .unwrap_or(&obj.id);
                let full_text = format!(
                    "{} {} {} {} {}",
                    title_str,
                    obj.path.as_deref().unwrap_or(""),
                    obj.text.summary.as_deref().unwrap_or(""),
                    obj.text.raw.as_deref().unwrap_or(""),
                    obj.text.keywords.join(" ")
                );
                let title_tokens: HashSet<String> = sem_tokenize(title_str).into_iter().collect();
                let mut tf: HashMap<String, u32> = HashMap::new();
                let tokens = sem_tokenize(&full_text);
                let len = (tokens.len() + title_tokens.len()).max(1) as u32;
                for t in tokens.into_iter().chain(title_tokens.iter().cloned()) {
                    *tf.entry(t).or_default() += 1;
                }
                let ident_match = is_ident
                    && (title_str.eq_ignore_ascii_case(&raw_lower)
                        || full_text.to_ascii_lowercase().contains(&raw_lower));
                let level_prior = level_prior_for(level, is_ident, is_why);
                let dedup_key = obj.id.clone();

                candidates.push(Candidate {
                    item,
                    title_tokens,
                    tf,
                    len,
                    embedding: embed_text(&full_text),
                    level_prior,
                    ident_match,
                    dedup_key,
                });
            }
        }

        // Score symbols first so we sort BEFORE taking top 20 (Bug 2 fix!)
        let mut symbol_candidates: Vec<(f32, Candidate)> = Vec::new();
        for sym in &symbols {
            let sig = sym
                .signature
                .clone()
                .unwrap_or_else(|| format!("{} {}", sym.kind.label(), sym.name));
            let full_text = format!("{} {} {}", sym.name, sym.path, sig);
            let title_tokens: HashSet<String> = sem_tokenize(&sym.name).into_iter().collect();
            let mut tf: HashMap<String, u32> = HashMap::new();
            let tokens = sem_tokenize(&full_text);
            let len = (tokens.len() + title_tokens.len()).max(1) as u32;
            for t in tokens.into_iter().chain(title_tokens.iter().cloned()) {
                *tf.entry(t).or_default() += 1;
            }
            let sym_vec = embed_text(&full_text);
            let lex_hits: f32 = weighted_terms
                .iter()
                .filter_map(|(t, w)| tf.get(t).map(|&c| *w * (c as f32).min(3.0)))
                .sum();
            let sim = cosine_similarity(&q_vec, &sym_vec);
            if lex_hits <= 0.0 && sim < SEMANTIC_FLOOR {
                continue;
            }
            let exact_name = sym.name.eq_ignore_ascii_case(&raw_lower);
            let pre_score = lex_hits + sim * 2.0 + if exact_name { 4.0 } else { 0.0 };
            let item = RetrievedItem {
                level: MemoryLevel::L1ActiveSymbols,
                object_id: sym.id.clone(),
                tier: CompressionTier::Summary,
                content: sig,
                confidence_reason: "symbol name/path match".into(),
                retrieval_path: vec!["query".into(), sym.path.clone(), sym.name.clone()],
            };
            symbol_candidates.push((
                pre_score,
                Candidate {
                    item,
                    title_tokens,
                    tf,
                    len,
                    embedding: sym_vec,
                    level_prior: level_prior_for(MemoryLevel::L1ActiveSymbols, is_ident, is_why),
                    ident_match: exact_name,
                    dedup_key: sym.id.clone(),
                },
            ));
        }
        symbol_candidates.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| a.1.dedup_key.cmp(&b.1.dedup_key))
        });
        for (_, cand) in symbol_candidates.into_iter().take(20) {
            candidates.push(cand);
        }

        // Compute global DF and average length across all candidates for unified cross-level BM25
        let n_docs = candidates.len().max(1) as f32;
        let mut df: HashMap<String, u32> = HashMap::new();
        let mut total_len = 0u64;
        for c in &candidates {
            total_len += u64::from(c.len);
            for k in c.tf.keys() {
                *df.entry(k.clone()).or_default() += 1;
            }
        }
        let avg_len = (total_len as f32 / n_docs).max(1.0);

        // 1. Unified BM25 + concept expansion scoring (Bug 1: filter score == 0!)
        let mut lex_scores: Vec<(usize, f32)> = Vec::new();
        for (idx, c) in candidates.iter().enumerate() {
            let len_norm = 1.0 - BM25_B + BM25_B * c.len as f32 / avg_len;
            let mut bm25 = 0.0_f32;
            let mut matched_w = 0.0_f32;
            let mut total_w = 0.0_f32;
            let mut literal_matches = 0usize;

            for (t, w) in &weighted_terms {
                total_w += *w;
                let Some(&f) = c.tf.get(t) else { continue };
                matched_w += *w;
                if *w >= 0.99 {
                    literal_matches += 1;
                }
                let d = *df.get(t).unwrap_or(&0) as f32;
                let idf = (1.0 + (n_docs - d + 0.5) / (d + 0.5)).ln();
                let f = f as f32;
                bm25 += *w * idf * f * (BM25_K1 + 1.0) / (f + BM25_K1 * len_norm);
                if c.title_tokens.contains(t) {
                    bm25 += *w * idf * 1.5;
                }
            }
            if matched_w <= 0.0 {
                continue;
            }
            let cov = (matched_w / total_w.max(1e-6)).clamp(0.0, 1.0);
            let lit_mult = if literal_matches > 0 { 1.2 } else { 0.85 };
            let ident_mult = if c.ident_match { 1.65 } else { 1.0 };
            let s = bm25 * (0.4 + 0.6 * cov) * lit_mult * ident_mult * c.level_prior;
            if s > 0.0 {
                lex_scores.push((idx, s));
            }
        }
        lex_scores.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let lex_rank: HashMap<usize, usize> = lex_scores
            .iter()
            .enumerate()
            .map(|(r, (i, _))| (*i, r + 1))
            .collect();
        let lex_map: HashMap<usize, f32> = lex_scores.iter().copied().collect();

        // 2. Semantic hybrid cosine similarity scoring
        let mut sem_scores: Vec<(usize, f32)> = candidates
            .iter()
            .enumerate()
            .filter_map(|(idx, c)| {
                let sim = cosine_similarity(&q_vec, &c.embedding);
                if sim >= SEMANTIC_FLOOR {
                    Some((idx, sim))
                } else {
                    None
                }
            })
            .collect();
        sem_scores.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let sem_rank: HashMap<usize, usize> = sem_scores
            .iter()
            .enumerate()
            .map(|(r, (i, _))| (*i, r + 1))
            .collect();
        let sem_map: HashMap<usize, f32> = sem_scores.iter().copied().collect();

        // 3. Cross-level RRF fusion (Bug 4 fix: rank candidates across ALL levels by relevance!)
        let max_lex = lex_scores.first().map(|(_, s)| *s).unwrap_or(1.0).max(1e-6);
        let mut active_indices: HashSet<usize> = lex_map.keys().copied().collect();
        for &(idx, _) in sem_scores.iter().take(24) {
            active_indices.insert(idx);
        }

        let mut ranked: Vec<(usize, f32)> = active_indices
            .into_iter()
            .map(|idx| {
                let c = &candidates[idx];
                let r_lex = lex_rank
                    .get(&idx)
                    .map(|&r| 1.5 / (RRF_K + r as f32))
                    .unwrap_or(0.0);
                let r_sem = sem_rank
                    .get(&idx)
                    .map(|&r| 1.0 / (RRF_K + r as f32))
                    .unwrap_or(0.0);
                let norm_lex = lex_map.get(&idx).copied().unwrap_or(0.0) / max_lex;
                let sim = sem_map.get(&idx).copied().unwrap_or(0.0);
                let ident_bonus = if c.ident_match { 0.35 } else { 0.0 };
                let score = ((r_lex + r_sem) * 40.0 + norm_lex * 0.9 + sim * 0.55 + ident_bonus)
                    * c.level_prior;
                (idx, score)
            })
            .filter(|(_, s)| *s > 0.0)
            .collect();
        ranked.sort_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then_with(|| candidates[a.0].dedup_key.cmp(&candidates[b.0].dedup_key))
        });

        // Assemble primary items in relevance order within token budget
        let mut items = Vec::new();
        let mut used_tokens = 0usize;
        let mut stopped_early = false;
        let mut seen_ids: HashSet<String> = HashSet::new();
        let mut positive_module_seeds: Vec<String> = Vec::new();
        let mut per_level: HashMap<MemoryLevel, usize> = HashMap::new();

        for (idx, _score) in ranked {
            let c = &candidates[idx];
            if !seen_ids.insert(c.dedup_key.clone()) {
                continue;
            }
            let level_cap = match c.item.level {
                MemoryLevel::L4Architecture => 1,
                MemoryLevel::L3Subsystem => 3,
                MemoryLevel::L2Module => 8,
                MemoryLevel::L1ActiveSymbols => 12,
                MemoryLevel::L5Historical => 6,
                _ => 6,
            };
            let count = per_level.entry(c.item.level).or_default();
            if *count >= level_cap {
                continue;
            }
            let cost = ContextBudget::estimate_tokens(&c.item.content);
            if !items.is_empty() && used_tokens + cost > budget.total_tokens {
                stopped_early = true;
                break;
            }
            *count += 1;
            used_tokens += cost;
            if c.item.level == MemoryLevel::L2Module {
                positive_module_seeds.push(c.item.object_id.clone());
            }
            items.push(c.item.clone());
        }

        // Bug 3 fix: Seed dependency expansion ONLY from positive-scoring L2 modules!
        if !positive_module_seeds.is_empty() && used_tokens < budget.total_tokens {
            let expanded = graph.expand(&positive_module_seeds, 1);
            let mut dep_budget = 0usize;
            for node_id in expanded.iter().take(10) {
                if dep_budget >= budget.dependency_expansion || used_tokens >= budget.total_tokens {
                    stopped_early = true;
                    break;
                }
                if let Some(sym) = symbols
                    .iter()
                    .find(|s| s.id == *node_id || s.path == *node_id)
                {
                    if !seen_ids.insert(sym.id.clone()) {
                        continue;
                    }
                    let content = format!("neighbor: {} at {}", sym.name, sym.path);
                    let cost = ContextBudget::estimate_tokens(&content);
                    if used_tokens + cost > budget.total_tokens {
                        stopped_early = true;
                        break;
                    }
                    dep_budget += cost;
                    used_tokens += cost;
                    items.push(RetrievedItem {
                        level: MemoryLevel::L1ActiveSymbols,
                        object_id: sym.id.clone(),
                        tier: CompressionTier::UltraSummary,
                        content,
                        confidence_reason: "dependency graph neighbor".into(),
                        retrieval_path: vec!["graph".into(), node_id.clone()],
                    });
                }
            }
        }

        Ok(AssembledContext {
            query: query.to_string(),
            items,
            estimated_tokens: used_tokens,
            budget,
            stopped_early,
        })
    }
}

fn level_prior_for(level: MemoryLevel, is_ident: bool, is_why: bool) -> f32 {
    if is_why {
        match level {
            MemoryLevel::L5Historical => 1.45,
            MemoryLevel::L4Architecture | MemoryLevel::L3Subsystem => 1.0,
            MemoryLevel::L2Module => 0.9,
            MemoryLevel::L1ActiveSymbols => 0.75,
            _ => 0.9,
        }
    } else if is_ident {
        match level {
            MemoryLevel::L5Historical => 1.28,
            MemoryLevel::L1ActiveSymbols => 1.22,
            MemoryLevel::L2Module => 1.0,
            MemoryLevel::L3Subsystem | MemoryLevel::L4Architecture => 0.85,
            _ => 0.9,
        }
    } else {
        match level {
            MemoryLevel::L5Historical => 1.35,
            MemoryLevel::L2Module => 1.0,
            MemoryLevel::L1ActiveSymbols => 0.95,
            MemoryLevel::L3Subsystem | MemoryLevel::L4Architecture => 0.9,
            _ => 0.9,
        }
    }
}

fn object_to_item(
    obj: &MemoryObject,
    level: MemoryLevel,
    tier: CompressionTier,
) -> Option<RetrievedItem> {
    let content = obj.text.at_tier(tier).map(str::to_string).or_else(|| {
        if tier == CompressionTier::Keywords && !obj.text.keywords.is_empty() {
            Some(obj.text.keywords_line())
        } else {
            None
        }
    })?;

    Some(RetrievedItem {
        level,
        object_id: obj.id.clone(),
        tier,
        content,
        confidence_reason: obj
            .confidence
            .as_ref()
            .map(|c| c.reason.clone())
            .unwrap_or_else(|| "indexed".into()),
        retrieval_path: obj
            .confidence
            .as_ref()
            .map(|c| c.retrieval_path.clone())
            .unwrap_or_default(),
    })
}

pub fn import_historical(store: &TroveStore, trove_dir: &std::path::Path) -> anyhow::Result<usize> {
    let index_path = trove_dir.join("INDEX.md");
    if !index_path.exists() {
        return Ok(0);
    }
    let index = std::fs::read_to_string(index_path)?;
    let mut imported = 0usize;
    let mut seen = HashSet::new();

    for path in trove_core::layout::entry_files(trove_dir) {
        let content = std::fs::read_to_string(&path)?;
        let slug = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("entry")
            .to_string();
        if !seen.insert(slug.clone()) {
            continue;
        }
        let hash = trove_core::store::content_hash(content.as_bytes());
        let mut obj = MemoryObject::new(format!("historical:{slug}"), MemoryKind::Historical, hash);
        obj.path = Some(path.to_string_lossy().into());
        obj.text = trove_core::compression::CompressedText::from_raw(content);
        obj.text.compress_heuristic();
        obj.confidence = Some(trove_core::memory::Confidence::high(
            "imported from Claude trove entries",
            vec!["import".into(), slug],
        ));
        store.write_objects(MemoryKind::Historical, std::slice::from_ref(&obj))?;
        imported += 1;
    }

    // Also index the INDEX.md itself as L6 repository memory
    let hash = trove_core::store::content_hash(index.as_bytes());
    let mut repo_obj = MemoryObject::new("repository:index", MemoryKind::Repository, hash);
    repo_obj.text = trove_core::compression::CompressedText::from_raw(index);
    repo_obj.text.compress_heuristic();
    store.write_objects(MemoryKind::Repository, std::slice::from_ref(&repo_obj))?;

    Ok(imported)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_historical_reads_sectioned_entries() {
        let repo =
            std::env::temp_dir().join(format!("trove-import-sectioned-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&repo);
        let trove = repo.join(".claude/trove");
        std::fs::create_dir_all(trove.join("memory/entries")).unwrap();
        std::fs::write(trove.join("INDEX.md"), "# Project trove\n").unwrap();
        std::fs::write(
            trove.join("memory/entries/wal-gotcha.md"),
            "---\ntitle: WAL gotcha\n---\nBulk inserts need one transaction.\n",
        )
        .unwrap();
        let store = TroveStore::open(&repo).unwrap();
        let imported = import_historical(&store, &trove).unwrap();
        assert_eq!(imported, 1);
        let objects = store.read_objects(MemoryKind::Historical).unwrap();
        assert!(objects.iter().any(|o| o.id == "historical:wal-gotcha"
            && o.path.as_deref()
                == Some(
                    trove
                        .join("memory/entries/wal-gotcha.md")
                        .to_string_lossy()
                        .as_ref()
                )));
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn pipeline_filters_zero_scoring_items() {
        let repo = std::env::temp_dir().join(format!("trove-zero-filter-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&repo);
        let trove = repo.join(".claude/trove");
        std::fs::create_dir_all(trove.join("memory/entries")).unwrap();
        std::fs::write(trove.join("INDEX.md"), "# Project trove\n").unwrap();
        std::fs::write(
            trove.join("memory/entries/wal-gotcha.md"),
            "---\ntitle: WAL gotcha\n---\nBulk inserts need one transaction.\n",
        )
        .unwrap();
        let store = TroveStore::open(&repo).unwrap();
        import_historical(&store, &trove).unwrap();
        let pipeline = RetrievalPipeline::new(store);
        let ctx = pipeline
            .query(
                "zzz_completely_unrelated_xyz",
                ContextBudget::for_total(200_000),
            )
            .unwrap();
        assert!(ctx.items.is_empty());
        let _ = std::fs::remove_dir_all(&repo);
    }
}
