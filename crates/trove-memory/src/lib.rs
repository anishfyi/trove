//! `trove-memory`: Deep SQLite WAL knowledge storage, temporal memory graph,
//! dreaming consolidation, hybrid RRF search, Lamport sync changelog, and
//! backward-compatible Trove Library engine.

pub mod dream;
pub mod embed;
pub mod error;
pub mod ingest;
pub mod model;
pub mod store;

pub use dream::{
    retention_score, synthesize_profile, DeterministicExtractor, DreamExtractor, ExtractedCandidate,
};
pub use embed::{
    cosine_similarity, decode_embedding, dequantize_i8, encode_f32, quantize_i8, Embedder,
    LocalHybridEmbedder, EMBED_DIM,
};
pub use error::{MemoryError, MemoryResult};
pub use ingest::{chunk_document, ChunkOptions, IngestResult, RawChunk, SourceType};
pub use model::*;
pub use store::{build_fts_query, serialize_recall_record, MemoryStore};
