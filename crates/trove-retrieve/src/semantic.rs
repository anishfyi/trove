//! Shared lexical + semantic primitives for Trove retrieval:
//! - General-purpose identifier splitting (camelCase, PascalCase, snake_case, kebab-case)
//! - Lightweight English suffix stemming
//! - General software-engineering concept expansion
//! - Deterministic 256-dim character n-gram + token hybrid embeddings & cosine similarity
//! - Upgraded `SemanticIndex` over `MemoryObject`s

use std::collections::{BTreeSet, HashMap, HashSet};

use trove_core::object::MemoryObject;

pub const EMBED_DIM: usize = 256;

/// Lowercase word tokens. camelCase and PascalCase identifiers also yield
/// their parts, snake_case/kebab-case split naturally, and English suffixes are stemmed.
pub fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text.split(|c: char| !c.is_alphanumeric()) {
        if raw.is_empty() {
            continue;
        }
        let parts = camel_parts(raw);
        if parts.len() > 1 {
            for p in &parts {
                push_token(&mut out, p);
            }
        }
        push_token(&mut out, raw);
    }
    out
}

fn push_token(out: &mut Vec<String>, raw: &str) {
    let lower = raw.to_lowercase();
    if lower.chars().count() < 2 || is_stopword(&lower) {
        return;
    }
    out.push(stem(lower));
}

pub fn camel_parts(word: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = word.char_indices().collect();
    for w in 1..chars.len() {
        let (i, c) = chars[w];
        let prev = chars[w - 1].1;
        let next_lower = chars.get(w + 1).is_some_and(|(_, n)| n.is_lowercase());
        let boundary = (c.is_uppercase() && prev.is_lowercase())
            || (c.is_uppercase() && prev.is_uppercase() && next_lower)
            || (c.is_ascii_digit() != prev.is_ascii_digit() && prev.is_alphabetic());
        if boundary {
            parts.push(&word[start..i]);
            start = i;
        }
    }
    parts.push(&word[start..]);
    parts
}

/// Lightweight deterministic English suffix stemmer.
pub fn stem(word: String) -> String {
    let n = word.len();
    if n <= 3 || !word.is_ascii() {
        return word;
    }
    if n > 5 && word.ends_with("ies") {
        return format!("{}y", &word[..n - 3]);
    }
    if n > 4 && word.ends_with("ies") {
        return format!("{}y", &word[..n - 3]);
    }
    if n > 4 && word.ends_with("ied") {
        return format!("{}y", &word[..n - 3]);
    }
    if n > 6 && word.ends_with("ation") {
        return word[..n - 5].to_string();
    }
    if n > 5 && word.ends_with("ingly") {
        return word[..n - 5].to_string();
    }
    if n > 5 && word.ends_with("ment") {
        return word[..n - 4].to_string();
    }
    if n > 5 && word.ends_with("ness") {
        return word[..n - 4].to_string();
    }
    if n > 5 && word.ends_with("ing") {
        let base = &word[..n - 3];
        if base.len() >= 2 && base.as_bytes()[base.len() - 1] == base.as_bytes()[base.len() - 2] {
            return base[..base.len() - 1].to_string();
        }
        return base.to_string();
    }
    if n > 4 && word.ends_with("ed") && !word.ends_with("eed") && !word.ends_with("red") {
        let base = &word[..n - 2];
        if base.len() >= 2 && base.as_bytes()[base.len() - 1] == base.as_bytes()[base.len() - 2] {
            return base[..base.len() - 1].to_string();
        }
        return base.to_string();
    }
    if n > 4
        && word.ends_with("er")
        && !word.ends_with("eer")
        && !word.ends_with("ver")
        && !word.ends_with("der")
        && !word.ends_with("ter")
        && !word.ends_with("ker")
    {
        // Keep nouns like server/order/limiter/faster? Actually stem "faster" -> "fast", "slower" -> "slow", "bigger" -> "big"
        if matches!(
            word.as_str(),
            "faster"
                | "slower"
                | "quicker"
                | "larger"
                | "smaller"
                | "higher"
                | "lower"
                | "newer"
                | "older"
        ) {
            return word[..n - 2].to_string();
        }
    }
    if n > 3
        && word.ends_with('s')
        && !word.ends_with("ss")
        && !word.ends_with("us")
        && !word.ends_with("is")
    {
        return word[..n - 1].to_string();
    }
    word
}

pub fn is_stopword(w: &str) -> bool {
    matches!(
        w,
        "the"
            | "and"
            | "for"
            | "with"
            | "this"
            | "that"
            | "from"
            | "into"
            | "are"
            | "was"
            | "were"
            | "is"
            | "be"
            | "to"
            | "of"
            | "in"
            | "on"
            | "at"
            | "by"
            | "an"
            | "or"
            | "it"
            | "its"
            | "as"
            | "do"
            | "does"
            | "did"
            | "how"
            | "what"
            | "where"
            | "when"
            | "which"
            | "who"
            | "why"
            | "can"
            | "could"
            | "should"
            | "would"
            | "will"
            | "my"
            | "me"
            | "we"
            | "our"
            | "you"
            | "your"
            | "there"
            | "here"
            | "about"
            | "use"
            | "used"
            | "using"
            | "work"
            | "works"
            | "make"
            | "makes"
            | "keep"
            | "keeps"
            | "must"
            | "need"
            | "needs"
            | "between"
            | "under"
    )
}

/// Returns true when the query is a single code identifier (camelCase, PascalCase, snake_case, or `::`).
pub fn looks_like_identifier(query: &str) -> bool {
    let q = query.trim();
    if q.is_empty() || q.contains(char::is_whitespace) {
        return false;
    }
    let has_underscore = q.contains('_');
    let has_path_sep = q.contains("::");
    let has_mixed_case = q.chars().any(char::is_uppercase) && q.chars().any(char::is_lowercase);
    has_underscore || has_path_sep || has_mixed_case
}

/// Returns true for architectural/rationale "why" questions.
pub fn is_why_query(query: &str) -> bool {
    let lower = query.trim().to_ascii_lowercase();
    lower.starts_with("why ") || lower.starts_with("reason ") || lower.contains(" rationale")
}

/// General software-engineering concept clusters for offline semantic recall.
/// Maps stemmed tokens to related engineering concepts.
pub fn expand_concepts(token: &str) -> &'static [&'static str] {
    match token {
        // Storage & Databases
        "db" | "database" | "sql" | "sqlite" | "postgres" | "postgresql" | "storage" | "table" => {
            &[
                "database",
                "sqlite",
                "postgres",
                "transaction",
                "wal",
                "insert",
                "write",
            ]
        }
        "change" | "mutate" | "mutation" | "write" | "insert" | "bulk" | "batch" => {
            &["insert", "write", "transaction", "bulk", "batch", "wal"]
        }
        "fast" | "faster" | "speed" | "performance" | "latency" | "throughput" | "slow"
        | "contention" | "lock" => &[
            "transaction",
            "wal",
            "bulk",
            "batch",
            "cache",
            "lock",
            "contention",
            "concurrent",
        ],
        // Rate limiting & Traffic shaping
        "throttle" | "throttl" | "limit" | "limiter" | "quota" | "burst" | "bursty" | "caller"
        | "rate" | "traffic" | "bucket" => &[
            "rate", "limit", "limiter", "token", "bucket", "throttle", "burst",
        ],
        // Networking, Retries & Resilience
        "network" | "http" | "rpc" | "call" | "request" | "fetch" | "client" | "remote" => &[
            "fetch",
            "retry",
            "backoff",
            "network",
            "request",
            "timeout",
            "transient",
        ],
        "fail" | "failing" | "failure" | "error" | "flaky" | "transient" | "timeout" | "retry"
        | "backoff" | "exponential" | "jitter" => &[
            "retry",
            "backoff",
            "exponential",
            "jitter",
            "fetch",
            "failure",
            "transient",
        ],
        // Caching, Builds & Incremental computation
        "cache" | "cach" | "memoize" | "redo" | "redoing" | "recompute" | "repeat" | "finish"
        | "finished" | "avoid" | "skip" | "duplicate" | "incremental" | "artifact" => &[
            "cache",
            "build",
            "incremental",
            "artifact",
            "skip",
            "step",
            "reuse",
            "hash",
        ],
        "build" | "compile" | "step" | "pipeline" | "ci" => {
            &["build", "cache", "step", "artifact", "incremental"]
        }
        // Event sourcing, Streaming & Ordering
        "event" | "stream" | "queue" | "log" | "replay" | "projection" | "publish" | "order"
        | "ordering" | "sequence" | "append" => &[
            "event",
            "order",
            "replay",
            "projection",
            "publish",
            "log",
            "stream",
        ],
        // Auth & Security
        "auth" | "login" | "oauth" | "jwt" | "session" | "credential" | "permission" => {
            &["auth", "token", "session", "jwt", "security"]
        }
        // Deploy & Ops
        "deploy" | "deployment" | "release" | "rollout" | "rollback" | "checklist"
        | "production" => &["deploy", "release", "rollback", "checklist", "production"],
        // Choice / Selection / Architecture
        "pick" | "picked" | "chose" | "choose" | "chosen" | "select" | "decision" | "adr" => {
            &["decision", "adr", "postgres", "tradeoff", "compare"]
        }
        _ => &[],
    }
}

/// Produce weighted query terms: original tokens get weight `1.0`,
/// general software-engineering concept expansions get damped weight `0.35`.
pub fn expanded_query_terms(query: &str) -> Vec<(String, f32)> {
    let base: Vec<String> = unique_tokens(query);
    let mut weights: HashMap<String, f32> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for t in &base {
        if !weights.contains_key(t) {
            order.push(t.clone());
        }
        weights.insert(t.clone(), 1.0);
    }

    // Do not dilute exact single-identifier symbol queries with broad synonyms
    if !looks_like_identifier(query) {
        for t in &base {
            for &syn in expand_concepts(t) {
                let s = stem(syn.to_string());
                if s.len() < 2 || is_stopword(&s) {
                    continue;
                }
                if let Some(w) = weights.get_mut(&s) {
                    // Only boost expansion weight if it wasn't already a literal query term
                    if *w < 1.0 {
                        *w = (*w + 0.12).min(0.55);
                    }
                } else {
                    order.push(s.clone());
                    weights.insert(s, 0.35);
                }
            }
        }
    }

    order
        .into_iter()
        .map(|t| {
            let w = weights[&t];
            (t, w)
        })
        .collect()
}

pub fn unique_tokens(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    tokenize(text)
        .into_iter()
        .filter(|t| seen.insert(t.clone()))
        .collect()
}

/// Deterministic 256-dim L2-normalized hybrid embedding combining tokens,
/// concept expansions, word bigrams, and character 3-gram/4-gram shingles.
pub fn embed_text(text: &str) -> Vec<f32> {
    let mut vec = vec![0.0_f32; EMBED_DIM];
    let tokens = tokenize(text);
    if tokens.is_empty() {
        return vec;
    }

    for tok in &tokens {
        project(&mut vec, 0x51A0_0001, tok.as_bytes(), 2.2);
        for &syn in expand_concepts(tok) {
            let s = stem(syn.to_string());
            project(&mut vec, 0x51A0_0002, s.as_bytes(), 0.72);
        }
    }

    for pair in tokens.windows(2) {
        let bigram = format!("{}_{}", pair[0], pair[1]);
        project(&mut vec, 0x51A0_0003, bigram.as_bytes(), 1.2);
    }

    let unique: BTreeSet<&str> = tokens.iter().map(String::as_str).collect();
    for tok in unique {
        let padded = format!("^{tok}$");
        let chars: Vec<char> = padded.chars().collect();
        if chars.len() >= 3 {
            for w in chars.windows(3) {
                let s: String = w.iter().collect();
                project(&mut vec, 0x51A0_0004, s.as_bytes(), 0.45);
            }
        }
        if chars.len() >= 4 {
            for w in chars.windows(4) {
                let s: String = w.iter().collect();
                project(&mut vec, 0x51A0_0005, s.as_bytes(), 0.38);
            }
        }
    }

    l2_normalize(&mut vec);
    vec
}

fn project(vec: &mut [f32], seed: u64, bytes: &[u8], weight: f32) {
    let h1 = fnv1a64(seed, bytes);
    let h2 = splitmix64(h1 ^ 0x9E37_79B9_7F4A_7C15);

    let i1 = (h1 as usize) % vec.len();
    let s1 = if (h1 >> 63) == 0 { 1.0_f32 } else { -1.0_f32 };
    vec[i1] += s1 * weight;

    let i2 = (h2 as usize) % vec.len();
    let s2 = if (h2 >> 63) == 0 { 1.0_f32 } else { -1.0_f32 };
    vec[i2] += s2 * weight * 0.5;
}

fn fnv1a64(seed: u64, bytes: &[u8]) -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325_u64 ^ seed;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    splitmix64(h)
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn l2_normalize(vec: &mut [f32]) {
    let norm_sq: f32 = vec.iter().map(|v| v * v).sum();
    if norm_sq > 1e-12 {
        let inv = norm_sq.sqrt().recip();
        for v in vec.iter_mut() {
            *v *= inv;
        }
    }
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0_f32;
    let mut na = 0.0_f32;
    let mut nb = 0.0_f32;
    for (&x, &y) in a.iter().zip(b.iter()) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let denom = (na * nb).sqrt();
    if denom <= 1e-12 {
        0.0
    } else {
        (dot / denom).clamp(-1.0, 1.0)
    }
}

/// Upgraded hybrid semantic layer over `MemoryObject`s combining keyword overlap
/// and dense character n-gram + concept-expanded cosine similarity.
#[derive(Debug, Default)]
pub struct SemanticIndex {
    keywords: HashMap<String, Vec<String>>,
    embeddings: HashMap<String, Vec<f32>>,
}

impl SemanticIndex {
    pub fn from_objects(objects: &[MemoryObject]) -> Self {
        let mut keywords = HashMap::new();
        let mut embeddings = HashMap::new();
        for obj in objects {
            let full_text = format!(
                "{} {} {} {} {}",
                obj.id,
                obj.path.as_deref().unwrap_or(""),
                obj.text.summary.as_deref().unwrap_or(""),
                obj.text.raw.as_deref().unwrap_or(""),
                obj.text.keywords.join(" ")
            );
            let toks = unique_tokens(&full_text);
            embeddings.insert(obj.id.clone(), embed_text(&full_text));
            keywords.insert(obj.id.clone(), toks);
        }
        Self {
            keywords,
            embeddings,
        }
    }

    pub fn score(&self, object_id: &str, query_terms: &[String]) -> f32 {
        if query_terms.is_empty() {
            return 0.0;
        }
        let kw_score = match self.keywords.get(object_id) {
            Some(kws) => {
                let hits = query_terms
                    .iter()
                    .filter(|t| kws.iter().any(|k| k == *t || k.contains(t.as_str())))
                    .count();
                hits as f32 / query_terms.len() as f32
            }
            None => 0.0,
        };
        let vec_score = match self.embeddings.get(object_id) {
            Some(v) => {
                let q_vec = embed_text(&query_terms.join(" "));
                cosine_similarity(&q_vec, v).max(0.0)
            }
            None => 0.0,
        };
        0.5 * kw_score + 0.5 * vec_score
    }

    pub fn cosine(&self, object_id: &str, query_vec: &[f32]) -> f32 {
        self.embeddings
            .get(object_id)
            .map(|v| cosine_similarity(query_vec, v).max(0.0))
            .unwrap_or(0.0)
    }
}
