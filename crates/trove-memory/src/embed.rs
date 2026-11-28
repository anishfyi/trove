//! Built-in local deterministic hybrid vector embedder + pluggable `Embedder` trait.
//!
//! Combines word tokens, camelCase/snake_case identifier splits, lightweight English
//! stemming, general conceptual expansion, word bigrams, and character 3-gram/4-gram
//! feature hashing with signed random projection and L2 normalization.
//! Supports compact int8 quantization for SQLite BLOB storage.

use std::collections::BTreeSet;

pub const EMBED_DIM: usize = 256;

const FORMAT_I8: u8 = 0x01;
const FORMAT_F32: u8 = 0x02;

/// Pluggable embedding interface so local deterministic embeddings or external
/// providers (Ollama, OpenAI, Voyage, etc.) can back `MemoryStore`.
pub trait Embedder: Send + Sync {
    fn dim(&self) -> usize;
    fn model_id(&self) -> &str;
    fn embed(&self, text: &str) -> Vec<f32>;

    fn embed_batch(&self, texts: &[&str]) -> Vec<Vec<f32>> {
        texts.iter().map(|t| self.embed(t)).collect()
    }
}

/// Deterministic, zero-dependency local hybrid embedder (`DIM = 256`).
#[derive(Debug, Clone, Default)]
pub struct LocalHybridEmbedder;

impl LocalHybridEmbedder {
    pub fn new() -> Self {
        Self
    }
}

impl Embedder for LocalHybridEmbedder {
    fn dim(&self) -> usize {
        EMBED_DIM
    }

    fn model_id(&self) -> &str {
        "local-hybrid-v1-256"
    }

    fn embed(&self, text: &str) -> Vec<f32> {
        let mut vec = vec![0.0_f32; EMBED_DIM];
        let tokens = tokenize_hybrid(text);
        if tokens.is_empty() {
            return vec;
        }

        // 1. Word & identifier tokens (high weight) + stemmed forms + concept expansions.
        for tok in &tokens {
            project_feature(&mut vec, 0xA1B2_C3D4_E5F6_0001, tok.as_bytes(), 2.2);
            let stemmed = stem_token(tok);
            if stemmed != *tok {
                project_feature(&mut vec, 0xA1B2_C3D4_E5F6_0002, stemmed.as_bytes(), 1.6);
            }
            for syn in expand_concepts(tok) {
                project_feature(&mut vec, 0xA1B2_C3D4_E5F6_0003, syn.as_bytes(), 0.75);
            }
            if stemmed != *tok {
                for syn in expand_concepts(&stemmed) {
                    project_feature(&mut vec, 0xA1B2_C3D4_E5F6_0003, syn.as_bytes(), 0.65);
                }
            }
        }

        // 2. Adjacent word bigrams for phrase sensitivity.
        for pair in tokens.windows(2) {
            let mut bigram = String::with_capacity(pair[0].len() + pair[1].len() + 1);
            bigram.push_str(&pair[0]);
            bigram.push('_');
            bigram.push_str(&pair[1]);
            project_feature(&mut vec, 0xA1B2_C3D4_E5F6_0004, bigram.as_bytes(), 1.25);
        }

        // 3. Character 3-grams and 4-grams across unique normalized tokens (BTreeSet for bit-exact determinism).
        let unique: BTreeSet<&str> = tokens.iter().map(String::as_str).collect();
        for tok in unique {
            let padded = format!("^{tok}$");
            let chars: Vec<char> = padded.chars().collect();
            if chars.len() >= 3 {
                for w in chars.windows(3) {
                    let s: String = w.iter().collect();
                    project_feature(&mut vec, 0xA1B2_C3D4_E5F6_0005, s.as_bytes(), 0.48);
                }
            }
            if chars.len() >= 4 {
                for w in chars.windows(4) {
                    let s: String = w.iter().collect();
                    project_feature(&mut vec, 0xA1B2_C3D4_E5F6_0006, s.as_bytes(), 0.42);
                }
            }
        }

        l2_normalize(&mut vec);
        vec
    }
}

/// Signed two-probe random projection into `EMBED_DIM` dimensions.
fn project_feature(vec: &mut [f32], seed: u64, bytes: &[u8], weight: f32) {
    let h1 = fnv1a64(seed, bytes);
    let h2 = splitmix64(h1 ^ 0x9E37_79B9_7F4A_7C15);

    let idx1 = (h1 as usize) % vec.len();
    let sign1 = if (h1 >> 63) == 0 { 1.0_f32 } else { -1.0_f32 };
    vec[idx1] += sign1 * weight;

    let idx2 = (h2 as usize) % vec.len();
    let sign2 = if (h2 >> 63) == 0 { 1.0_f32 } else { -1.0_f32 };
    vec[idx2] += sign2 * weight * 0.5;
}

fn fnv1a64(seed: u64, bytes: &[u8]) -> u64 {
    let mut hash = 0xCBF2_9CE4_8422_2325_u64 ^ seed;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    splitmix64(hash)
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

pub fn l2_normalize(vec: &mut [f32]) {
    let norm_sq: f32 = vec.iter().map(|v| v * v).sum();
    if norm_sq > 1e-12 {
        let inv = norm_sq.sqrt().recip();
        for v in vec.iter_mut() {
            *v *= inv;
        }
    }
}

/// Cosine similarity in `[-1.0, 1.0]` (0.0 for empty/zero/mismatched vectors).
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

/// Compact int8 symmetric quantization: `[0x01, scale(f32 LE), q0(i8), q1(i8), ...]`.
pub fn quantize_i8(vec: &[f32]) -> Vec<u8> {
    let max_abs = vec.iter().fold(0.0_f32, |acc, &v| acc.max(v.abs()));
    let scale = if max_abs <= 1e-12 {
        1.0_f32
    } else {
        max_abs / 127.0_f32
    };
    let mut out = Vec::with_capacity(1 + 4 + vec.len());
    out.push(FORMAT_I8);
    out.extend_from_slice(&scale.to_le_bytes());
    for &v in vec {
        let q = (v / scale).round().clamp(-127.0, 127.0) as i8;
        out.push(q as u8);
    }
    out
}

/// Dequantize compact int8 vector back into normalized `Vec<f32>`.
pub fn dequantize_i8(blob: &[u8]) -> Vec<f32> {
    if blob.len() < 5 || blob[0] != FORMAT_I8 {
        return Vec::new();
    }
    let scale = f32::from_le_bytes([blob[1], blob[2], blob[3], blob[4]]);
    let mut out: Vec<f32> = blob[5..]
        .iter()
        .map(|&b| (b as i8) as f32 * scale)
        .collect();
    l2_normalize(&mut out);
    out
}

/// Encode raw f32 vector: `[0x02, f32 LE ...]`.
pub fn encode_f32(vec: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + vec.len() * 4);
    out.push(FORMAT_F32);
    for &v in vec {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// Decode either int8-quantized or raw f32 BLOB transparently.
pub fn decode_embedding(blob: &[u8]) -> Vec<f32> {
    if blob.is_empty() {
        return Vec::new();
    }
    match blob[0] {
        FORMAT_I8 => dequantize_i8(blob),
        FORMAT_F32 => {
            let body = &blob[1..];
            if !body.len().is_multiple_of(4) {
                return Vec::new();
            }
            let (chunks, _) = body.as_chunks::<4>();
            chunks.iter().map(|c| f32::from_le_bytes(*c)).collect()
        }
        _ => Vec::new(),
    }
}

/// Tokenize text with camelCase, PascalCase, and snake_case splitting + stopword removal.
pub fn tokenize_hybrid(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text.split(|c: char| !c.is_alphanumeric()) {
        if raw.is_empty() {
            continue;
        }
        let parts = split_camel_case(raw);
        if parts.len() > 1 {
            for p in &parts {
                let lower = p.to_lowercase();
                if lower.chars().count() >= 2 && !is_stopword(&lower) {
                    out.push(lower);
                }
            }
        }
        let lower = raw.to_lowercase();
        if lower.chars().count() >= 2 && !is_stopword(&lower) {
            out.push(lower);
        }
    }
    out
}

pub fn split_camel_case(word: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = word.char_indices().collect();
    for w in 1..chars.len() {
        let (idx, c) = chars[w];
        let prev = chars[w - 1].1;
        let next_lower = chars.get(w + 1).is_some_and(|(_, n)| n.is_lowercase());
        let boundary = (c.is_uppercase() && prev.is_lowercase())
            || (c.is_uppercase() && prev.is_uppercase() && next_lower)
            || (c.is_ascii_digit() != prev.is_ascii_digit() && prev.is_alphabetic());
        if boundary {
            parts.push(&word[start..idx]);
            start = idx;
        }
    }
    parts.push(&word[start..]);
    parts
}

/// Lightweight deterministic English suffix stemmer.
pub fn stem_token(word: &str) -> String {
    let n = word.len();
    if n <= 3 || !word.is_ascii() {
        return word.to_string();
    }
    if n > 5 && word.ends_with("ation") {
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
    if n > 4 && word.ends_with("ies") {
        return format!("{}y", &word[..n - 3]);
    }
    if n > 4 && word.ends_with("ied") {
        return format!("{}y", &word[..n - 3]);
    }
    if n > 5 && word.ends_with("ing") {
        let base = &word[..n - 3];
        if base.len() >= 2 && base.as_bytes()[base.len() - 1] == base.as_bytes()[base.len() - 2] {
            return base[..base.len() - 1].to_string();
        }
        return base.to_string();
    }
    if n > 4 && word.ends_with("ed") && !word.ends_with("eed") {
        let base = &word[..n - 2];
        if base.len() >= 2 && base.as_bytes()[base.len() - 1] == base.as_bytes()[base.len() - 2] {
            return base[..base.len() - 1].to_string();
        }
        return base.to_string();
    }
    if n > 4 && word.ends_with("es") && !word.ends_with("ses") {
        return word[..n - 2].to_string();
    }
    if n > 3
        && word.ends_with('s')
        && !word.ends_with("ss")
        && !word.ends_with("us")
        && !word.ends_with("is")
    {
        return word[..n - 1].to_string();
    }
    word.to_string()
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
            | "have"
            | "has"
            | "had"
            | "been"
            | "also"
            | "than"
            | "then"
            | "very"
            | "just"
    )
}

/// General software-engineering & knowledge concept clusters for semantic recall.
pub fn expand_concepts(token: &str) -> &'static [&'static str] {
    match token {
        "db" | "database" | "sql" | "sqlite" | "postgres" | "postgresql" | "storage" => {
            &["database", "storage", "sqlite", "postgres", "transaction"]
        }
        "fast" | "faster" | "speed" | "performance" | "latency" | "throughput" | "optimize" => {
            &["performance", "latency", "throughput", "batch", "cache"]
        }
        "write" | "writes" | "insert" | "inserts" | "bulk" | "batch" | "transaction" => {
            &["transaction", "insert", "batch", "wal", "database"]
        }
        "throttle" | "throttling" | "limit" | "limiter" | "quota" | "burst" | "bursty" | "rate" => {
            &["rate", "limit", "throttle", "bucket", "quota"]
        }
        "retry" | "retries" | "backoff" | "failing" | "fail" | "failure" | "transient"
        | "timeout" => &["retry", "backoff", "network", "timeout", "failure"],
        "network" | "http" | "rpc" | "request" | "fetch" | "client" => {
            &["network", "http", "request", "retry", "timeout"]
        }
        "cache" | "caching" | "memoize" | "redo" | "redoing" | "recompute" | "incremental" => {
            &["cache", "build", "incremental", "memoize", "artifact"]
        }
        "auth" | "authentication" | "login" | "oauth" | "jwt" | "session" | "token" => {
            &["auth", "token", "session", "credential", "security"]
        }
        "deploy" | "deployment" | "release" | "rollout" | "ci" | "cd" | "pipeline" => {
            &["deploy", "release", "pipeline", "rollback", "production"]
        }
        "event" | "events" | "queue" | "stream" | "kafka" | "replay" | "ordering" => {
            &["event", "stream", "replay", "order", "log"]
        }
        "rust" | "cargo" | "crate" => &["rust", "cargo", "crate", "systems"],
        "python" | "pytest" | "pip" => &["python", "script", "tooling"],
        "typescript" | "javascript" | "node" | "react" => &["typescript", "javascript", "frontend"],
        "preference" | "prefer" | "prefers" | "favorite" | "like" => {
            &["preference", "style", "setting"]
        }
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hybrid_embedder_is_deterministic_and_normalized() {
        let embedder = LocalHybridEmbedder::new();
        let a = embedder.embed("SQLite WAL bulk insert transaction");
        let b = embedder.embed("SQLite WAL bulk insert transaction");
        assert_eq!(a.len(), EMBED_DIM);
        assert_eq!(a, b);
        let norm: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-4, "norm={norm}");
    }

    #[test]
    fn semantic_similarity_beats_unrelated_text() {
        let embedder = LocalHybridEmbedder::new();
        let q = embedder.embed("throttle bursty API callers");
        let rel = embedder.embed("Token bucket rate limiter protects backend from request bursts");
        let unrel = embedder.embed("Chocolate cake baking temperature in Celsius");
        let s_rel = cosine_similarity(&q, &rel);
        let s_unrel = cosine_similarity(&q, &unrel);
        assert!(
            s_rel > s_unrel + 0.15,
            "expected related ({s_rel}) >> unrelated ({s_unrel})"
        );
    }

    #[test]
    fn int8_quantization_preserves_cosine_similarity() {
        let embedder = LocalHybridEmbedder::new();
        let orig = embedder.embed("runBulkInsert wraps SQLite statements in one transaction");
        let blob = quantize_i8(&orig);
        assert_eq!(blob.len(), 1 + 4 + EMBED_DIM);
        let decoded = decode_embedding(&blob);
        let sim = cosine_similarity(&orig, &decoded);
        assert!(sim > 0.995, "quantization drift too large: sim={sim}");
    }
}
