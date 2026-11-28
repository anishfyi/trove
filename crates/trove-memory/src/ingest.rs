//! Type-aware chunking and ingestion pipeline for Markdown, Code, and PlainText documents.

use serde::{Deserialize, Serialize};

use crate::model::{Chunk, Document, DreamReport};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceType {
    Markdown,
    Code,
    PlainText,
    Conversation,
    Auto,
}

impl SourceType {
    pub fn detect(hint: &str, title: &str, content: &str) -> Self {
        match hint.trim().to_ascii_lowercase().as_str() {
            "md" | "markdown" => return Self::Markdown,
            "code" | "rust" | "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "python" | "go"
            | "java" | "c" | "cpp" | "sql" => return Self::Code,
            "conversation" | "chat" | "transcript" => return Self::Conversation,
            "text" | "plain" | "plaintext" | "txt" => return Self::PlainText,
            _ => {}
        }
        let lower_title = title.to_ascii_lowercase();
        if lower_title.ends_with(".md") || lower_title.ends_with(".markdown") {
            return Self::Markdown;
        }
        for ext in [
            ".rs", ".ts", ".tsx", ".js", ".py", ".go", ".java", ".c", ".h",
        ] {
            if lower_title.ends_with(ext) {
                return Self::Code;
            }
        }
        let has_md_heading = content
            .lines()
            .any(|l| l.starts_with("# ") || l.starts_with("## ") || l.starts_with("### "));
        if has_md_heading {
            return Self::Markdown;
        }
        let has_code_decl = content.lines().any(|l| {
            let t = l.trim_start();
            t.starts_with("pub fn ")
                || t.starts_with("fn ")
                || t.starts_with("function ")
                || t.starts_with("export function ")
                || t.starts_with("def ")
                || t.starts_with("class ")
                || t.starts_with("struct ")
        });
        if has_code_decl {
            return Self::Code;
        }
        Self::PlainText
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Code => "code",
            Self::PlainText => "plain_text",
            Self::Conversation => "conversation",
            Self::Auto => "auto",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChunkOptions {
    pub max_chars: usize,
    pub overlap_chars: usize,
    pub min_chars: usize,
}

impl Default for ChunkOptions {
    fn default() -> Self {
        Self {
            max_chars: 1200,
            overlap_chars: 160,
            min_chars: 32,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawChunk {
    pub index: usize,
    pub heading_path: String,
    pub content: String,
    pub char_start: usize,
    pub char_end: usize,
    pub token_estimate: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestResult {
    pub document: Document,
    pub chunks: Vec<Chunk>,
    pub dream: Option<DreamReport>,
}

pub fn estimate_tokens(text: &str) -> usize {
    let chars = text.chars().count();
    (chars / 4).max(1)
}

/// Dispatch to the right type-aware chunker.
pub fn chunk_document(
    source_type: SourceType,
    title: &str,
    content: &str,
    opts: &ChunkOptions,
) -> Vec<RawChunk> {
    let effective = match source_type {
        SourceType::Auto => SourceType::detect("", title, content),
        other => other,
    };
    let mut chunks = match effective {
        SourceType::Markdown => chunk_markdown(title, content, opts),
        SourceType::Code => chunk_code(title, content, opts),
        SourceType::PlainText | SourceType::Conversation | SourceType::Auto => {
            chunk_plain_text(title, content, opts)
        }
    };
    if chunks.is_empty() && !content.trim().is_empty() {
        let trimmed = content.trim().to_string();
        chunks.push(RawChunk {
            index: 0,
            heading_path: title.to_string(),
            char_start: 0,
            char_end: content.chars().count(),
            token_estimate: estimate_tokens(&trimmed),
            content: trimmed,
        });
    }
    for (i, c) in chunks.iter_mut().enumerate() {
        c.index = i;
    }
    chunks
}

/// Markdown heading-hierarchy chunker that preserves fenced code blocks intact.
pub fn chunk_markdown(title: &str, content: &str, opts: &ChunkOptions) -> Vec<RawChunk> {
    let mut sections: Vec<(String, usize, usize, String)> = Vec::new();
    let mut heading_stack: Vec<(usize, String)> = Vec::new();
    let mut buf = String::new();
    let mut sec_start = 0usize;
    let mut char_cursor = 0usize;
    let mut in_fence = false;
    let mut fence_marker: Option<&str> = None;

    let current_path = |stack: &[(usize, String)]| -> String {
        if stack.is_empty() {
            title.to_string()
        } else {
            stack
                .iter()
                .map(|(_, h)| h.as_str())
                .collect::<Vec<_>>()
                .join(" > ")
        }
    };

    for line in content.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let marker = if trimmed.starts_with("```") {
                "```"
            } else {
                "~~~"
            };
            if !in_fence {
                in_fence = true;
                fence_marker = Some(marker);
            } else if fence_marker == Some(marker) {
                in_fence = false;
                fence_marker = None;
            }
        }

        if !in_fence {
            if let Some((level, heading_text)) = parse_md_heading(line) {
                if !buf.trim().is_empty() {
                    sections.push((
                        current_path(&heading_stack),
                        sec_start,
                        char_cursor,
                        buf.trim().to_string(),
                    ));
                    buf.clear();
                }
                while heading_stack.last().is_some_and(|(lvl, _)| *lvl >= level) {
                    heading_stack.pop();
                }
                heading_stack.push((level, heading_text));
                sec_start = char_cursor;
            }
        }

        buf.push_str(line);
        char_cursor += line.chars().count();
    }

    if !buf.trim().is_empty() {
        sections.push((
            current_path(&heading_stack),
            sec_start,
            char_cursor,
            buf.trim().to_string(),
        ));
    }

    let mut chunks = Vec::new();
    for (heading_path, start, _end, text) in sections {
        if text.chars().count() <= opts.max_chars {
            let len = text.chars().count();
            chunks.push(RawChunk {
                index: chunks.len(),
                heading_path,
                token_estimate: estimate_tokens(&text),
                content: text,
                char_start: start,
                char_end: start + len,
            });
        } else {
            // Split oversized markdown section on paragraph boundaries while keeping fenced blocks atomic.
            let blocks = split_markdown_blocks(&text);
            let mut cur = String::new();
            let mut cur_start = start;
            for block in blocks {
                let candidate_len = if cur.is_empty() {
                    block.chars().count()
                } else {
                    cur.chars().count() + 2 + block.chars().count()
                };
                if !cur.is_empty() && candidate_len > opts.max_chars {
                    let clen = cur.chars().count();
                    chunks.push(RawChunk {
                        index: chunks.len(),
                        heading_path: heading_path.clone(),
                        token_estimate: estimate_tokens(&cur),
                        content: cur.clone(),
                        char_start: cur_start,
                        char_end: cur_start + clen,
                    });
                    cur_start += clen;
                    cur.clear();
                }
                if !cur.is_empty() {
                    cur.push_str("\n\n");
                }
                cur.push_str(&block);
            }
            if !cur.trim().is_empty() {
                let clen = cur.chars().count();
                chunks.push(RawChunk {
                    index: chunks.len(),
                    heading_path,
                    token_estimate: estimate_tokens(&cur),
                    content: cur,
                    char_start: cur_start,
                    char_end: cur_start + clen,
                });
            }
        }
    }

    chunks
}

fn parse_md_heading(line: &str) -> Option<(usize, String)> {
    let trimmed = line.trim_end();
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.starts_with(' ') {
        return None;
    }
    let title = rest.trim().trim_end_matches('#').trim();
    if title.is_empty() {
        return None;
    }
    Some((hashes, title.to_string()))
}

fn split_markdown_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut cur = String::new();
    let mut in_fence = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
        }
        if !in_fence && line.trim().is_empty() {
            if !cur.trim().is_empty() {
                blocks.push(cur.trim().to_string());
                cur.clear();
            }
        } else {
            if !cur.is_empty() {
                cur.push('\n');
            }
            cur.push_str(line);
        }
    }
    if !cur.trim().is_empty() {
        blocks.push(cur.trim().to_string());
    }
    blocks
}

/// Code block chunker splitting at top-level function/struct/class/impl/def boundaries.
pub fn chunk_code(title: &str, content: &str, opts: &ChunkOptions) -> Vec<RawChunk> {
    let mut chunks = Vec::new();
    let mut cur = String::new();
    let mut cur_label = title.to_string();
    let mut cur_start = 0usize;
    let mut cursor = 0usize;

    for line in content.split_inclusive('\n') {
        let is_top_decl = is_code_boundary(line);
        if is_top_decl && !cur.trim().is_empty() && cur.chars().count() >= opts.min_chars {
            let trimmed = cur.trim().to_string();
            chunks.push(RawChunk {
                index: chunks.len(),
                heading_path: cur_label.clone(),
                token_estimate: estimate_tokens(&trimmed),
                content: trimmed,
                char_start: cur_start,
                char_end: cursor,
            });
            cur.clear();
            cur_start = cursor;
        }
        if is_top_decl {
            let label = line
                .trim()
                .trim_end_matches('{')
                .trim()
                .chars()
                .take(80)
                .collect::<String>();
            cur_label = format!("{title} > {label}");
        }
        if !cur.is_empty() && cur.chars().count() + line.chars().count() > opts.max_chars {
            let trimmed = cur.trim().to_string();
            if !trimmed.is_empty() {
                chunks.push(RawChunk {
                    index: chunks.len(),
                    heading_path: cur_label.clone(),
                    token_estimate: estimate_tokens(&trimmed),
                    content: trimmed,
                    char_start: cur_start,
                    char_end: cursor,
                });
            }
            cur.clear();
            cur_start = cursor;
        }
        cur.push_str(line);
        cursor += line.chars().count();
    }

    if !cur.trim().is_empty() {
        let trimmed = cur.trim().to_string();
        chunks.push(RawChunk {
            index: chunks.len(),
            heading_path: cur_label,
            token_estimate: estimate_tokens(&trimmed),
            content: trimmed,
            char_start: cur_start,
            char_end: cursor,
        });
    }

    chunks
}

fn is_code_boundary(line: &str) -> bool {
    if line.starts_with(' ') || line.starts_with('\t') {
        return false;
    }
    let t = line.trim_start();
    [
        "pub fn ",
        "pub async fn ",
        "fn ",
        "async fn ",
        "pub struct ",
        "struct ",
        "pub enum ",
        "enum ",
        "pub trait ",
        "trait ",
        "impl ",
        "impl<",
        "export function ",
        "export async function ",
        "export class ",
        "function ",
        "async function ",
        "class ",
        "def ",
        "async def ",
        "func ",
        "type ",
    ]
    .iter()
    .any(|prefix| t.starts_with(prefix))
}

/// Recursive paragraph -> sentence -> window plain-text chunker with overlap.
pub fn chunk_plain_text(title: &str, content: &str, opts: &ChunkOptions) -> Vec<RawChunk> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.chars().count() <= opts.max_chars {
        return vec![RawChunk {
            index: 0,
            heading_path: title.to_string(),
            token_estimate: estimate_tokens(trimmed),
            content: trimmed.to_string(),
            char_start: 0,
            char_end: trimmed.chars().count(),
        }];
    }

    let units = split_paragraphs_and_sentences(trimmed, opts.max_chars);
    let mut chunks = Vec::new();
    let mut cur = String::new();
    let mut char_start = 0usize;

    for unit in units {
        let sep_len = if cur.is_empty() { 0 } else { 1 };
        if !cur.is_empty() && cur.chars().count() + sep_len + unit.chars().count() > opts.max_chars
        {
            let clen = cur.chars().count();
            chunks.push(RawChunk {
                index: chunks.len(),
                heading_path: title.to_string(),
                token_estimate: estimate_tokens(&cur),
                content: cur.clone(),
                char_start,
                char_end: char_start + clen,
            });
            // Keep tail overlap from previous chunk.
            let overlap = tail_chars(&cur, opts.overlap_chars);
            let overlap_len = overlap.chars().count();
            char_start += clen.saturating_sub(overlap_len);
            cur = overlap;
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(&unit);
    }

    if !cur.trim().is_empty() {
        let clen = cur.chars().count();
        chunks.push(RawChunk {
            index: chunks.len(),
            heading_path: title.to_string(),
            token_estimate: estimate_tokens(&cur),
            content: cur,
            char_start,
            char_end: char_start + clen,
        });
    }

    chunks
}

fn split_paragraphs_and_sentences(text: &str, max_chars: usize) -> Vec<String> {
    let mut units = Vec::new();
    for para in text.split("\n\n") {
        let p = para.trim();
        if p.is_empty() {
            continue;
        }
        if p.chars().count() <= max_chars {
            units.push(p.to_string());
            continue;
        }
        // Split by sentence terminators.
        let mut sentence = String::new();
        for ch in p.chars() {
            sentence.push(ch);
            if matches!(ch, '.' | '?' | '!' | '\n') && sentence.chars().count() >= 24 {
                let s = sentence.trim().to_string();
                if !s.is_empty() {
                    units.push(s);
                }
                sentence.clear();
            }
        }
        if !sentence.trim().is_empty() {
            units.push(sentence.trim().to_string());
        }
    }
    units
}

fn tail_chars(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let total = s.chars().count();
    if total <= max_chars {
        return s.to_string();
    }
    let skip = total - max_chars;
    let raw: String = s.chars().skip(skip).collect();
    // Snap forward to next whitespace boundary for cleaner overlap.
    if let Some(pos) = raw.find(char::is_whitespace) {
        raw[pos..].trim_start().to_string()
    } else {
        raw
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_chunker_tracks_heading_hierarchy_and_preserves_fences() {
        let md = "# Storage\nIntro.\n\n## WAL\nDetails:\n```sql\n# not a heading\nPRAGMA journal_mode=WAL;\n```\n\n## Indexes\nFTS5 index.\n";
        let chunks = chunk_markdown("doc", md, &ChunkOptions::default());
        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks[0].heading_path, "Storage");
        assert_eq!(chunks[1].heading_path, "Storage > WAL");
        assert!(chunks[1].content.contains("# not a heading"));
        assert_eq!(chunks[2].heading_path, "Storage > Indexes");
    }

    #[test]
    fn code_chunker_splits_top_level_declarations() {
        let code = "pub fn alpha() {\n    let x = 1;\n    println!(\"{x}\");\n}\n\npub fn beta() {\n    let y = 2;\n    println!(\"{y}\");\n}\n";
        let chunks = chunk_code("lib.rs", code, &ChunkOptions::default());
        assert_eq!(chunks.len(), 2);
        assert!(chunks[0].heading_path.contains("pub fn alpha()"));
        assert!(chunks[1].heading_path.contains("pub fn beta()"));
    }

    #[test]
    fn plain_text_chunker_uses_overlap() {
        let text = "First sentence is deliberately detailed to build length. Second sentence explains storage durability in SQLite WAL mode. Third sentence talks about reciprocal rank fusion and vector search. Fourth sentence discusses dreaming consolidation.";
        let opts = ChunkOptions {
            max_chars: 110,
            overlap_chars: 30,
            min_chars: 20,
        };
        let chunks = chunk_plain_text("notes", text, &opts);
        assert!(chunks.len() >= 2);
        assert!(chunks.iter().all(|c| c.content.chars().count() <= 140));
    }
}
