//! Deterministic + LLM-extensible Dreaming & Consolidation Engine.
//!
//! Responsibilities:
//! 1. Atomic candidate extraction from documents and conversations.
//! 2. Semantic + lexical consolidation detecting `Updates` (superseding contradictions),
//!    `Extends` (enrichments), and `Derives` (reviewable cross-memory inferences).
//! 3. Ebbinghaus exponential temporal decay & reinforcement scoring + expiration of `forget_after`.
//! 4. Continuous always-on `UserProfile` synthesis (`static_facts`, `dynamic_context`, topical `buckets`).

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Duration, Utc};

use crate::embed::{cosine_similarity, tokenize_hybrid, Embedder};
use crate::model::{EdgeKind, MemoryClass, MemoryNode, UserProfile};

/// Candidate atomic memory extracted from raw text.
#[derive(Debug, Clone)]
pub struct ExtractedCandidate {
    pub class: MemoryClass,
    pub title: String,
    pub statement: String,
    pub content: String,
    pub reason: String,
    pub confidence: f64,
    pub importance: f64,
    pub tags: Vec<String>,
    pub forget_after: Option<String>,
    pub decay_half_life_days: f64,
}

/// Pluggable extractor trait so an LLM-backed extractor can replace or augment
/// the built-in deterministic extractor.
pub trait DreamExtractor: Send + Sync {
    fn extract(&self, text: &str, now: DateTime<Utc>) -> Vec<ExtractedCandidate>;
}

/// Built-in deterministic rule + cue-based extractor.
#[derive(Debug, Clone, Default)]
pub struct DeterministicExtractor;

impl DeterministicExtractor {
    pub fn new() -> Self {
        Self
    }
}

impl DreamExtractor for DeterministicExtractor {
    fn extract(&self, text: &str, now: DateTime<Utc>) -> Vec<ExtractedCandidate> {
        let mut candidates = Vec::new();
        let mut seen_statements = HashSet::new();

        for raw_segment in split_atomic_segments(text) {
            let segment = raw_segment.trim();
            if segment.chars().count() < 14 {
                continue;
            }
            let lower = segment.to_ascii_lowercase();
            let (class, importance, confidence, explicit_cue) = classify_segment(&lower);
            if !explicit_cue && segment.chars().count() > 260 {
                continue;
            }
            let norm_key = lower
                .chars()
                .filter(|c| c.is_alphanumeric() || c.is_whitespace())
                .collect::<String>();
            if !seen_statements.insert(norm_key) {
                continue;
            }

            let (statement, reason) = split_statement_and_reason(segment);
            let title = synthesize_title(&statement, class);
            let tags = extract_inline_tags(segment, class);
            let (forget_after, half_life) = infer_temporal_bounds(&lower, class, now);

            candidates.push(ExtractedCandidate {
                class,
                title,
                statement,
                content: segment.to_string(),
                reason,
                confidence,
                importance,
                tags,
                forget_after,
                decay_half_life_days: half_life,
            });
        }

        candidates
    }
}

fn split_atomic_segments(text: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut in_fence = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cleaned = trimmed
            .trim_start_matches("- ")
            .trim_start_matches("* ")
            .trim_start_matches("• ")
            .trim();
        if cleaned.is_empty() {
            continue;
        }
        // Split multi-sentence lines into individual statements when long.
        if cleaned.chars().count() <= 220 {
            segments.push(cleaned.to_string());
        } else {
            let mut buf = String::new();
            for ch in cleaned.chars() {
                buf.push(ch);
                if matches!(ch, '.' | '?' | '!') && buf.chars().count() >= 20 {
                    segments.push(buf.trim().to_string());
                    buf.clear();
                }
            }
            if buf.trim().chars().count() >= 14 {
                segments.push(buf.trim().to_string());
            }
        }
    }
    segments
}

fn classify_segment(lower: &str) -> (MemoryClass, f64, f64, bool) {
    if lower.contains("gotcha:")
        || lower.contains("warning:")
        || lower.contains("pitfall")
        || lower.contains("caveat")
        || lower.contains("watch out")
    {
        return (MemoryClass::Gotcha, 0.85, 0.92, true);
    }
    if lower.contains("prefer ")
        || lower.contains("prefers ")
        || lower.contains("always use ")
        || lower.contains("never use ")
        || lower.contains("favorite ")
        || lower.contains("dislike")
        || lower.contains("preference:")
    {
        return (MemoryClass::Preference, 0.82, 0.90, true);
    }
    if lower.contains("decided ")
        || lower.contains("decision:")
        || lower.contains("we chose ")
        || lower.contains("we picked ")
        || lower.contains("switched from ")
        || lower.contains("switched to ")
        || lower.contains("migrated from ")
        || lower.contains("migrated to ")
        || lower.contains("instead of ")
        || lower.contains("replaced ")
    {
        return (MemoryClass::Decision, 0.90, 0.92, true);
    }
    if lower.contains("convention:")
        || lower.contains("rule:")
        || lower.contains("must always ")
        || lower.contains("standard is ")
        || lower.contains("policy:")
    {
        return (MemoryClass::Convention, 0.85, 0.90, true);
    }
    if lower.contains("today ")
        || lower.contains("yesterday ")
        || lower.contains("incident")
        || lower.contains("outage")
        || lower.contains("deployed ")
        || lower.contains("fixed bug")
        || lower.contains("for today")
        || lower.contains("temporarily")
        || lower.contains("this week")
    {
        return (MemoryClass::Episode, 0.55, 0.85, true);
    }
    if lower.contains("http://") || lower.contains("https://") || lower.contains("reference:") {
        return (MemoryClass::Reference, 0.65, 0.88, true);
    }
    if lower.contains(" uses ")
        || lower.contains(" runs on ")
        || lower.contains(" works at ")
        || lower.contains(" lives in ")
        || lower.contains(" is built with ")
        || lower.contains(" defaults to ")
        || lower.contains(" port ")
        || lower.contains(" now uses ")
    {
        return (MemoryClass::Fact, 0.72, 0.88, true);
    }
    (MemoryClass::Fact, 0.50, 0.75, false)
}

fn split_statement_and_reason(segment: &str) -> (String, String) {
    let lower = segment.to_ascii_lowercase();
    for marker in [" because ", " since ", " due to ", " so that "] {
        if let Some(pos) = lower.find(marker) {
            let stmt = segment[..pos].trim().trim_end_matches(',').to_string();
            let reason = segment[pos + 1..].trim().to_string();
            if !stmt.is_empty() {
                return (stmt, reason);
            }
        }
    }
    (segment.to_string(), String::new())
}

fn synthesize_title(statement: &str, class: MemoryClass) -> String {
    let cleaned = statement
        .trim_start_matches("Decision:")
        .trim_start_matches("Preference:")
        .trim_start_matches("Convention:")
        .trim_start_matches("Gotcha:")
        .trim_start_matches("Reference:")
        .trim();
    let short: String = cleaned.chars().take(72).collect();
    if short.is_empty() {
        format!("{} memory", class.as_str())
    } else {
        short.trim_end_matches(['.', ',', ';', ':']).to_string()
    }
}

fn extract_inline_tags(segment: &str, class: MemoryClass) -> Vec<String> {
    let mut tags = Vec::new();
    tags.push(class.as_str().to_string());
    for word in segment.split_whitespace() {
        if let Some(rest) = word.strip_prefix('#') {
            let clean: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if clean.len() >= 2 {
                let lower = clean.to_ascii_lowercase();
                if !tags.contains(&lower) {
                    tags.push(lower);
                }
            }
        }
    }
    tags
}

fn infer_temporal_bounds(
    lower: &str,
    class: MemoryClass,
    now: DateTime<Utc>,
) -> (Option<String>, f64) {
    if lower.contains("for today") || lower.contains("until tomorrow") {
        let exp = now + Duration::hours(24);
        return (
            Some(exp.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
            1.0,
        );
    }
    if lower.contains("temporarily") || lower.contains("this week") {
        let exp = now + Duration::days(7);
        return (
            Some(exp.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
            4.0,
        );
    }
    (None, class.default_half_life_days())
}

// ---------------------------------------------------------------------------
// Ebbinghaus / Exponential Temporal Decay & Reinforcement
// ---------------------------------------------------------------------------

/// Compute retention score `R(t) in [0.0, 1.0]` using an Ebbinghaus exponential
/// decay curve whose effective half-life grows with `access_count` and `importance`.
pub fn retention_score(memory: &MemoryNode, now: DateTime<Utc>) -> f64 {
    if memory.is_forgotten {
        return 0.0;
    }
    if is_expired(memory, now) {
        return 0.0;
    }
    let anchor_str = memory
        .last_accessed_at
        .as_deref()
        .unwrap_or(&memory.updated_at);
    let anchor = parse_ts(anchor_str)
        .or_else(|| parse_ts(&memory.created_at))
        .unwrap_or(now);
    let elapsed_secs = (now - anchor).num_seconds().max(0) as f64;
    let elapsed_days = elapsed_secs / 86_400.0;

    let base_half_life = memory.decay_half_life_days.max(1.0);
    let access_boost = 1.0 + ((memory.access_count.max(0) as f64) + 1.0).ln() * 0.65;
    let importance_boost = 0.6 + 0.8 * memory.importance.clamp(0.0, 1.0);
    let effective_half_life = (base_half_life * access_boost * importance_boost).max(1.0);

    0.5_f64
        .powf(elapsed_days / effective_half_life)
        .clamp(0.0, 1.0)
}

/// Returns true if `forget_after` or `valid_until` has passed at `now`.
pub fn is_expired(memory: &MemoryNode, now: DateTime<Utc>) -> bool {
    if let Some(ref ts) = memory.forget_after {
        if let Some(dt) = parse_ts(ts) {
            if now >= dt {
                return true;
            }
        }
    }
    if let Some(ref ts) = memory.valid_until {
        if let Some(dt) = parse_ts(ts) {
            if now >= dt {
                return true;
            }
        }
    }
    false
}

/// Check if a memory is valid at a point in time `as_of`.
pub fn is_valid_at(memory: &MemoryNode, as_of: DateTime<Utc>) -> bool {
    if let Some(ref from) = memory.valid_from {
        if let Some(dt) = parse_ts(from) {
            if as_of < dt {
                return false;
            }
        }
    }
    if let Some(ref until) = memory.valid_until {
        if let Some(dt) = parse_ts(until) {
            if as_of >= dt {
                return false;
            }
        }
    }
    true
}

pub fn parse_ts(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

// ---------------------------------------------------------------------------
// Consolidation Relations (`Updates`, `Extends`, `Derives`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ConsolidationLink {
    pub from_id: String,
    pub to_id: String,
    pub kind: EdgeKind,
    pub weight: f64,
    pub rationale: String,
    pub supersede_target: bool,
}

#[derive(Debug, Clone)]
pub struct DerivedInference {
    pub class: MemoryClass,
    pub title: String,
    pub statement: String,
    pub content: String,
    pub reason: String,
    pub tags: Vec<String>,
    pub source_ids: Vec<String>,
}

/// Compare a newer memory against older latest memories in the same namespace
/// to detect `Updates` (contradictions/replacements) and `Extends` (enrichments).
pub fn detect_pairwise_links(
    newer: &MemoryNode,
    newer_vec: &[f32],
    existing: &[(MemoryNode, Vec<f32>)],
) -> Vec<ConsolidationLink> {
    let mut links = Vec::new();
    let newer_text = format!("{} {} {}", newer.title, newer.statement, newer.content);
    let newer_lower = newer_text.to_ascii_lowercase();
    let newer_tokens: HashSet<String> = tokenize_hybrid(&newer_text).into_iter().collect();
    let newer_has_update_cue = has_update_cue(&newer_lower);
    let newer_negated = has_negation(&newer_lower);

    for (old, old_vec) in existing {
        if old.id == newer.id || !old.is_latest || old.is_forgotten || old.status == "declined" {
            continue;
        }
        let sim = cosine_similarity(newer_vec, old_vec) as f64;
        let old_text = format!("{} {} {}", old.title, old.statement, old.content);
        let old_lower = old_text.to_ascii_lowercase();
        let old_tokens: HashSet<String> = tokenize_hybrid(&old_text).into_iter().collect();
        let jaccard = token_jaccard(&newer_tokens, &old_tokens);
        let shared_subject = shares_subject_prefix(&newer_lower, &old_lower);

        // Near-identical duplicate text shouldn't supersede itself as a contradiction.
        if sim > 0.96 && jaccard > 0.85 {
            continue;
        }

        let old_negated = has_negation(&old_lower);
        let polarity_flip = newer_negated != old_negated;
        let mentions_old_value = mentions_replacement_of(&newer_lower, &old_tokens);

        let is_update = (sim >= 0.40 || jaccard >= 0.25 || shared_subject)
            && (newer_has_update_cue || polarity_flip || mentions_old_value)
            && (newer.class == old.class
                || matches!(
                    (newer.class, old.class),
                    (MemoryClass::Decision, MemoryClass::Fact)
                        | (MemoryClass::Fact, MemoryClass::Decision)
                        | (MemoryClass::Preference, MemoryClass::Fact)
                        | (MemoryClass::Fact, MemoryClass::Preference)
                ));

        if is_update {
            links.push(ConsolidationLink {
                from_id: newer.id.clone(),
                to_id: old.id.clone(),
                kind: EdgeKind::Updates,
                weight: sim.clamp(0.6, 1.0),
                rationale: format!(
                    "newer memory '{}' updates '{}' (sim={:.2})",
                    newer.title, old.title, sim
                ),
                supersede_target: true,
            });
            continue;
        }

        // Enrichment / extension: semantically close & complementary without contradiction.
        if (sim >= 0.44 || (sim >= 0.34 && jaccard >= 0.20))
            && newer.content.len() >= old.content.len() / 2
        {
            links.push(ConsolidationLink {
                from_id: newer.id.clone(),
                to_id: old.id.clone(),
                kind: EdgeKind::Extends,
                weight: sim.clamp(0.35, 0.95),
                rationale: format!(
                    "memory '{}' extends '{}' with complementary detail (sim={:.2})",
                    newer.title, old.title, sim
                ),
                supersede_target: false,
            });
        }
    }

    links
}

/// Synthesize reviewable cross-memory inferences (`is_inferred = true`) from
/// clusters of active authoritative memories sharing strong themes/tags/entities.
pub fn synthesize_inferences(
    active: &[MemoryNode],
    embedder: &dyn Embedder,
) -> Vec<DerivedInference> {
    let mut inferences = Vec::new();
    let authoritative: Vec<&MemoryNode> = active
        .iter()
        .filter(|m| m.is_latest && !m.is_forgotten && !m.is_inferred && m.status != "declined")
        .collect();
    if authoritative.len() < 2 {
        return inferences;
    }

    // Group by non-generic shared tags or high-IDF shared content tokens.
    let mut topic_groups: HashMap<String, Vec<&MemoryNode>> = HashMap::new();
    for mem in &authoritative {
        let mut keys = HashSet::new();
        for tag in &mem.tags {
            let t = tag.to_ascii_lowercase();
            if !is_generic_class_tag(&t) && t.len() >= 3 {
                keys.insert(t);
            }
        }
        // Also extract prominent nouns/identifiers from title.
        for tok in tokenize_hybrid(&mem.title) {
            if tok.len() >= 4 && !is_generic_class_tag(&tok) {
                keys.insert(tok);
            }
        }
        for key in keys {
            topic_groups.entry(key).or_default().push(mem);
        }
    }

    let mut topic_keys: Vec<String> = topic_groups.keys().cloned().collect();
    topic_keys.sort();

    let mut emitted_pairs: HashSet<Vec<String>> = HashSet::new();
    for topic in topic_keys {
        let group = &topic_groups[&topic];
        if group.len() < 2 {
            continue;
        }
        // Ensure at least two memories in the group are genuinely related.
        let mut ids: Vec<String> = group.iter().map(|m| m.id.clone()).collect();
        ids.sort();
        ids.dedup();
        if ids.len() < 2 || !emitted_pairs.insert(ids.clone()) {
            continue;
        }

        let v0 = embedder.embed(&format!("{} {}", group[0].title, group[0].statement));
        let v1 = embedder.embed(&format!("{} {}", group[1].title, group[1].statement));
        let sim = cosine_similarity(&v0, &v1);
        if sim < 0.12
            && !group
                .iter()
                .all(|m| m.tags.iter().any(|t| t.eq_ignore_ascii_case(&topic)))
        {
            continue;
        }

        let all_prefs = group.iter().all(|m| m.class == MemoryClass::Preference);
        let derived_class = if all_prefs {
            MemoryClass::Preference
        } else {
            MemoryClass::Fact
        };
        let summaries: Vec<String> = group
            .iter()
            .take(3)
            .map(|m| {
                if m.statement.is_empty() {
                    m.title.clone()
                } else {
                    m.statement.clone()
                }
            })
            .collect();
        let title = format!("Inferred pattern around {topic}");
        let statement = format!(
            "Recurring {topic} pattern synthesized from {} memories: {}",
            group.len(),
            summaries.join("; ")
        );
        inferences.push(DerivedInference {
            class: derived_class,
            title,
            statement: statement.clone(),
            content: statement,
            reason: format!(
                "Derived by dreaming consolidation across {} memories sharing topic '{topic}'",
                group.len()
            ),
            tags: vec!["inferred".to_string(), topic],
            source_ids: ids,
        });
        if inferences.len() >= 5 {
            break;
        }
    }

    inferences
}

fn is_generic_class_tag(t: &str) -> bool {
    matches!(
        t,
        "fact"
            | "preference"
            | "episode"
            | "decision"
            | "convention"
            | "gotcha"
            | "reference"
            | "inferred"
            | "memory"
            | "note"
            | "pattern"
            | "always"
            | "never"
            | "prefer"
            | "prefers"
            | "uses"
            | "using"
    )
}

fn has_update_cue(lower: &str) -> bool {
    [
        "switched to",
        "switched from",
        "migrated to",
        "migrated from",
        "replaced",
        "no longer",
        "instead of",
        "now uses",
        "now prefers",
        "updated to",
        "changed to",
        "moved to",
        "deprecated",
        "supersedes",
    ]
    .iter()
    .any(|cue| lower.contains(cue))
}

fn has_negation(lower: &str) -> bool {
    let padded = format!(" {lower} ");
    [
        " not ",
        " never ",
        " no longer ",
        " don't ",
        " doesn't ",
        " avoid ",
        " stopped ",
    ]
    .iter()
    .any(|n| padded.contains(n))
}

fn token_jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = a.union(b).count() as f64;
    inter / union
}

fn shares_subject_prefix(a: &str, b: &str) -> bool {
    let aw: Vec<&str> = a.split_whitespace().take(3).collect();
    let bw: Vec<&str> = b.split_whitespace().take(3).collect();
    aw.len() >= 2 && bw.len() >= 2 && aw[0] == bw[0] && aw[1] == bw[1]
}

fn mentions_replacement_of(newer_lower: &str, old_tokens: &HashSet<String>) -> bool {
    for cue in ["instead of ", "from ", "replaced ", "no longer "] {
        if let Some(pos) = newer_lower.find(cue) {
            let tail = &newer_lower[pos + cue.len()..];
            let tail_tokens = tokenize_hybrid(&tail.chars().take(60).collect::<String>());
            if tail_tokens.iter().any(|t| old_tokens.contains(t)) {
                return true;
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Always-on UserProfile Synthesis
// ---------------------------------------------------------------------------

/// Continuously synthesize a `UserProfile` (`static_facts`, `dynamic_context`,
/// and topical `buckets`) from active authoritative memories in a namespace.
pub fn synthesize_profile(
    namespace: &str,
    memories: &[MemoryNode],
    now: DateTime<Utc>,
) -> UserProfile {
    let mut static_scored: Vec<(f64, String)> = Vec::new();
    let mut dynamic_scored: Vec<(f64, String)> = Vec::new();
    let mut buckets: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for key in [
        "preferences",
        "decisions",
        "conventions",
        "projects",
        "goals",
        "gotchas",
    ] {
        buckets.insert(key.to_string(), Vec::new());
    }

    for mem in memories {
        if !mem.is_latest
            || mem.is_forgotten
            || mem.status == "declined"
            || mem.status == "superseded"
        {
            continue;
        }
        if is_expired(mem, now) {
            continue;
        }
        // Unapproved inferred facts stay out of authoritative static profile until approved.
        if mem.is_inferred && mem.status == "proposed" {
            continue;
        }

        let retention = retention_score(mem, now);
        let summary = if !mem.statement.trim().is_empty() {
            mem.statement.trim().to_string()
        } else {
            format!("{}: {}", mem.title.trim(), mem.content.trim())
        };
        let rank_score = retention * (0.5 + 0.5 * mem.importance) * mem.confidence.clamp(0.1, 1.0);

        match mem.class {
            MemoryClass::Episode => {
                dynamic_scored.push((rank_score, summary.clone()));
            }
            MemoryClass::Gotcha => {
                dynamic_scored.push((rank_score * 0.95, summary.clone()));
                push_unique(
                    buckets.entry("gotchas".to_string()).or_default(),
                    &summary,
                    12,
                );
            }
            MemoryClass::Preference => {
                static_scored.push((rank_score * 1.1, summary.clone()));
                push_unique(
                    buckets.entry("preferences".to_string()).or_default(),
                    &summary,
                    12,
                );
            }
            MemoryClass::Decision => {
                static_scored.push((rank_score * 1.05, summary.clone()));
                push_unique(
                    buckets.entry("decisions".to_string()).or_default(),
                    &summary,
                    12,
                );
            }
            MemoryClass::Convention => {
                static_scored.push((rank_score * 1.05, summary.clone()));
                push_unique(
                    buckets.entry("conventions".to_string()).or_default(),
                    &summary,
                    12,
                );
            }
            MemoryClass::Fact | MemoryClass::Reference => {
                if mem.decay_half_life_days <= 30.0 {
                    dynamic_scored.push((rank_score, summary.clone()));
                } else {
                    static_scored.push((rank_score, summary.clone()));
                }
            }
        }

        let lower = summary.to_ascii_lowercase();
        let has_tag = |needle: &str| mem.tags.iter().any(|t| t.eq_ignore_ascii_case(needle));
        if has_tag("project")
            || has_tag("projects")
            || lower.contains("project ")
            || lower.contains("building ")
            || lower.contains("working on ")
        {
            push_unique(
                buckets.entry("projects".to_string()).or_default(),
                &summary,
                12,
            );
        }
        if has_tag("goal")
            || has_tag("goals")
            || lower.contains("goal:")
            || lower.contains("aiming to ")
            || lower.contains("plan to ")
            || lower.contains("roadmap")
        {
            push_unique(
                buckets.entry("goals".to_string()).or_default(),
                &summary,
                12,
            );
        }
    }

    static_scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    dynamic_scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let mut static_facts = Vec::new();
    for (_, s) in static_scored {
        push_unique(&mut static_facts, &s, 20);
    }
    let mut dynamic_context = Vec::new();
    for (_, s) in dynamic_scored {
        push_unique(&mut dynamic_context, &s, 15);
    }

    UserProfile {
        namespace: namespace.to_string(),
        static_facts,
        dynamic_context,
        buckets,
        updated_at: now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    }
}

fn push_unique(vec: &mut Vec<String>, item: &str, cap: usize) {
    if vec.len() < cap && !vec.iter().any(|v| v == item) {
        vec.push(item.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embed::LocalHybridEmbedder;

    fn sample_node(id: &str, class: MemoryClass, title: &str, content: &str) -> MemoryNode {
        let now = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        MemoryNode {
            id: id.to_string(),
            namespace: "default".to_string(),
            class,
            title: title.to_string(),
            content: content.to_string(),
            statement: content.to_string(),
            reason: String::new(),
            status: "active".to_string(),
            is_latest: true,
            is_inferred: false,
            is_forgotten: false,
            confidence: 0.9,
            importance: 0.8,
            valid_from: None,
            valid_until: None,
            forget_after: None,
            decay_half_life_days: 30.0,
            access_count: 0,
            last_accessed_at: None,
            tags: Vec::new(),
            metadata_json: serde_json::json!({}),
            source_title: String::new(),
            source_url: String::new(),
            version: 1,
            superseded_by: None,
            created_at: now.clone(),
            updated_at: now,
        }
    }

    #[test]
    fn ebbinghaus_decay_decreases_over_time_and_reinforces_with_access() {
        let now = Utc::now();
        let mut m1 = sample_node("m1", MemoryClass::Episode, "Sprint note", "Shipped v1");
        m1.decay_half_life_days = 10.0;
        m1.updated_at =
            (now - Duration::days(20)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let r_unaccessed = retention_score(&m1, now);

        m1.access_count = 15;
        let r_reinforced = retention_score(&m1, now);
        assert!(
            r_unaccessed < 0.5,
            "expected decayed score, got {r_unaccessed}"
        );
        assert!(
            r_reinforced > r_unaccessed + 0.15,
            "access reinforcement failed: {r_reinforced} vs {r_unaccessed}"
        );
    }

    #[test]
    fn consolidation_detects_updates_on_replacement_cue() {
        let embedder = LocalHybridEmbedder::new();
        let old = sample_node(
            "m-old",
            MemoryClass::Decision,
            "Primary database",
            "Backend uses MySQL as primary database",
        );
        let newer = sample_node(
            "m-new",
            MemoryClass::Decision,
            "Primary database switched to Postgres",
            "Backend switched from MySQL to PostgreSQL as primary database",
        );
        let old_vec = embedder.embed(&format!("{} {}", old.title, old.content));
        let new_vec = embedder.embed(&format!("{} {}", newer.title, newer.content));
        let links = detect_pairwise_links(&newer, &new_vec, &[(old, old_vec)]);
        assert!(
            links
                .iter()
                .any(|l| l.kind == EdgeKind::Updates && l.supersede_target),
            "expected Updates edge, got {links:?}"
        );
    }
}
