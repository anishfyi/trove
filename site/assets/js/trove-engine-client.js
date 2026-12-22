/**
 * The Studio's engine for sample data: a full memory store that lives in the browser.
 * Search uses real BM25, trigram similarity, links and freshness, joined by rank, and
 * packs the answer to a limit. `trove-sources.js` puts it, or a running Trove, behind one set of calls.
 */

const STORAGE_KEY = 'trove_hq_studio_state_v1';

/** How alike two texts must be spelled to count as related when they share no word. */
const CLOSE = 0.16;

export function tokenize(text) {
  return String(text || '')
    .toLowerCase()
    .replace(/[^a-z0-9_/-]+/g, ' ')
    .split(/\s+/)
    .filter((t) => t.length >= 2);
}

export function charTrigrams(text) {
  const clean = `  ${String(text || '').toLowerCase().replace(/\s+/g, ' ').trim()}  `;
  const vec = new Map();
  for (let i = 0; i <= clean.length - 3; i++) {
    const g = clean.slice(i, i + 3);
    vec.set(g, (vec.get(g) || 0) + 1);
  }
  return vec;
}

export function trigramCosine(textA, textB) {
  const a = charTrigrams(textA);
  const b = charTrigrams(textB);
  if (!a.size || !b.size) return 0;
  let dot = 0;
  let normA = 0;
  let normB = 0;
  for (const [k, va] of a) {
    normA += va * va;
    const vb = b.get(k);
    if (vb) dot += va * vb;
  }
  for (const vb of b.values()) normB += vb * vb;
  const denom = Math.sqrt(normA) * Math.sqrt(normB);
  return denom > 0 ? dot / denom : 0;
}

export function bm25Score(queryTokens, docTokens, docFreqs, totalDocs, avgDocLen) {
  if (!queryTokens.length || !docTokens.length) return 0;
  const k1 = 1.45;
  const b = 0.72;
  const tfMap = new Map();
  for (const tok of docTokens) tfMap.set(tok, (tfMap.get(tok) || 0) + 1);

  let score = 0;
  const dl = docTokens.length;
  for (const q of queryTokens) {
    const tf = tfMap.get(q) || 0;
    if (!tf) continue;
    const df = docFreqs.get(q) || 0;
    const idf = Math.log(1 + (totalDocs - df + 0.5) / (df + 0.5));
    const num = tf * (k1 + 1);
    const den = tf + k1 * (1 - b + (b * dl) / Math.max(1, avgDocLen));
    score += idf * (num / den);
  }
  return score;
}

export function rrfFuse(rankMaps, k = 36) {
  const totals = new Map();
  for (const { ranks, weight = 1 } of rankMaps) {
    for (const [id, rank] of ranks) {
      const prev = totals.get(id) || 0;
      totals.set(id, prev + weight / (k + rank));
    }
  }
  return totals;
}

/** Words that carry no meaning in a question. */
const FILLER = new Set('a an and are as at be but by did do does for from had has have how in is it its of on or our so that the their this to use was we were what when where which who why will with you your'.split(' '));

/** `text` cut between words to about `max` characters. */
export function shorten(text, max) {
  if (text.length <= max) return text;
  const cut = text.slice(0, max + 1);
  return `${cut.slice(0, Math.max(cut.lastIndexOf(' '), max * 0.6)).replace(/[\s,.;:(]+$/, '')}…`;
}

const NAMED = { decision: 'decision', fact: 'fact', convention: 'convention', rule: 'convention', preference: 'preference', gotcha: 'gotcha', warning: 'gotcha', episode: 'episode', event: 'episode', reference: 'reference' };
const KIND_FIRST = new RegExp(`^[-*•>\\d.)\\s]*(${Object.keys(NAMED).join('|')})\\s*:`, 'i');
const NEXT_NOTE = new RegExp(`\\n+|(?<=[.!?])\\s+(?=(?:${Object.keys(NAMED).join('|')})\\s*:)`, 'i');
const SOUNDS_LIKE = [
  ['gotcha', /\b(gotcha|bug|pitfall|caveat|careful|watch out|fails when|breaks|broken)\b/],
  ['decision', /\b(decided|decision|chose|migrated|switched|moved to|adopt(ed)?)\b/],
  ['preference', /\b(prefer|like to|rather than|style|tone)\b/],
  ['convention', /\b(convention|naming|standard|must|always|never|rule|enforce)\b/],
  ['episode', /\b(today|yesterday|sprint|incident|deployed|shipped|released|meeting)\b/],
];

/**
 * Splits notes into separate memories. A line that opens with its kind ("Decision: ...") is
 * one memory, filed as that. In other lines each sentence is one, and its wording decides.
 */
export function extractFactsFromText(text, namespace = 'core') {
  return String(text || '')
    .split(NEXT_NOTE)
    .flatMap((line) => (KIND_FIRST.test(line) ? line : line.split(/(?<=[.!?])\s+/)))
    .map((line) => line.replace(/^[-*•>\d.)\s]+/, '').trim())
    .filter((line) => line.length >= 12)
    .slice(0, 40)
    .map((line, i) => {
      const [, word] = /^([a-z]+)\s*:\s*\S/i.exec(line) || [];
      const named = NAMED[word?.toLowerCase()];
      const said = named ? line.slice(line.indexOf(':') + 1).trim() : line;
      const content = said.charAt(0).toUpperCase() + said.slice(1);
      return {
        memoryClass: named || SOUNDS_LIKE.find(([, re]) => re.test(line.toLowerCase()))?.[0] || 'fact',
        title: shorten(content.replace(/\.$/, ''), 80),
        content,
        namespace,
        confidence: Number((0.82 + ((i * 7) % 15) / 100).toFixed(2)),
        tags: Array.from(new Set(tokenize(content).filter((w) => w.length >= 5 && !FILLER.has(w)))).slice(0, 4),
      };
    });
}

export const DEFAULT_SEED_DATA = {
  documents: [
    {
      id: 'doc-adr-sqlite',
      title: 'ADR-014: SQLite WAL + FTS5 Storage',
      namespace: 'engine',
      sourceType: 'markdown',
      createdAt: '2026-09-12T10:15:00Z',
      summary: 'Why Trove stores memories and hierarchical code layers in a single local SQLite WAL file with FTS5 + trigram vectors.',
      content: 'Trove persists its entire memory graph in a single local SQLite database configured with journal_mode=WAL, synchronous=NORMAL, and FTS5 porter stemming. Zero daemon processes or cloud accounts are required; loopback HTTP on 127.0.0.1:7370 exposes live queries to editors and MCP clients.',
    },
    {
      id: 'doc-eval-baseline',
      title: 'Retrieval Eval Baseline (S4)',
      namespace: 'research',
      sourceType: 'report',
      createdAt: '2026-10-23T14:40:00Z',
      summary: '16-query benchmark comparing BM25 ask vs level-major query across exact, synonym, symbol, and why classes.',
      content: 'Measured via cargo test -p trove-retrieve --test eval. Pure lexical BM25 achieves 0.812 Recall@5 across 46 docs in 14ms, while synonym and why-queries halve recall without hybrid char-trigram embeddings and RRF fusion.',
    },
    {
      id: 'doc-mcp-spec',
      title: 'MCP Server & Secret Guard Contract',
      namespace: 'security',
      sourceType: 'spec',
      createdAt: '2026-10-05T09:00:00Z',
      summary: 'Five stdio & HTTP JSON-RPC tools gated by Secret Guard redaction before any disk write or model call.',
      content: 'trove-mcp exposes trove_query, trove_node, trove_stats (read-only) and trove_remember, trove_supersede (write). Secret Guard scans every payload for API keys, PEM blocks, JWTs, and high-entropy credentials before storage or provider dispatch.',
    },
    {
      id: 'doc-sync-rfc',
      title: 'RFC-022: Encrypted Peer Sync Mesh',
      namespace: 'platform',
      sourceType: 'rfc',
      createdAt: '2026-11-02T17:20:00Z',
      summary: 'End-to-end encrypted causal delta log syncing macOS, iOS, Android, Linux, and Windows vaults without plaintext cloud indexing.',
      content: 'Devices exchange signed HLC-ordered CRDT deltas encrypted with XChaCha20-Poly1305. Conflict resolution preserves both branches as a contradicts edge until dreaming or user approval resolves supersession.',
    },
  ],
  memories: [
    {
      id: 'mem-sqlite-v1',
      title: 'SQLite single-writer journal mode',
      memoryClass: 'decision',
      namespace: 'engine',
      status: 'superseded',
      version: 1,
      confidence: 0.88,
      createdAt: '2026-08-18T11:00:00Z',
      tags: ['sqlite', 'storage', 'journal'],
      content: 'Initial prototype used SQLite rollback journal mode (DELETE) which blocked concurrent MCP readers during background indexing.',
    },
    {
      id: 'mem-sqlite-v2',
      title: 'SQLite WAL + FTS5 concurrent reads',
      memoryClass: 'decision',
      namespace: 'engine',
      status: 'active',
      version: 2,
      confidence: 0.98,
      createdAt: '2026-09-12T10:30:00Z',
      tags: ['sqlite', 'wal', 'fts5', 'concurrency'],
      content: 'Switched local vault to SQLite WAL mode with FTS5 and mmap_size=268435456 so MCP reads run lock-free alongside background indexing.',
    },
    {
      id: 'mem-rrf-fusion',
      title: 'Hybrid RRF fuses BM25 + Trigram + PPR',
      memoryClass: 'fact',
      namespace: 'research',
      status: 'active',
      version: 1,
      confidence: 0.96,
      createdAt: '2026-10-24T08:15:00Z',
      tags: ['rrf', 'bm25', 'trigram', 'ppr', 'retrieval'],
      content: 'Reciprocal Rank Fusion (k=36) merges FTS5 BM25 lexical ranks, char-trigram vector cosine similarity, and Personalized PageRank graph centrality to lift synonym and why-query recall.',
    },
    {
      id: 'mem-budget-pack',
      title: 'Progressive token-budget packing',
      memoryClass: 'convention',
      namespace: 'engine',
      status: 'active',
      version: 1,
      confidence: 0.95,
      createdAt: '2026-09-20T16:10:00Z',
      tags: ['budget', 'tokens', 'packing', 'layers'],
      content: 'Always pack architecture summaries first and drill into symbols only until --budget is reached; never dump full files blindly into an agent prompt.',
    },
    {
      id: 'mem-secret-guard',
      title: 'Secret Guard blocks credential writes',
      memoryClass: 'convention',
      namespace: 'security',
      status: 'active',
      version: 1,
      confidence: 0.99,
      createdAt: '2026-10-05T09:15:00Z',
      tags: ['security', 'redaction', 'secrets', 'mcp'],
      content: 'Every trove_remember and trove_supersede mutation passes through Secret Guard regex + entropy scanning; secrets are redacted or rejected prior to SQLite commit.',
    },
    {
      id: 'mem-gotcha-level-major',
      title: 'Gotcha: level-major sorting buries L5 history',
      memoryClass: 'gotcha',
      namespace: 'research',
      status: 'active',
      version: 1,
      confidence: 0.94,
      createdAt: '2026-10-23T15:05:00Z',
      tags: ['gotcha', 'eval', 'ranking', 'history'],
      content: 'Strict L0->L5 level-major ordering places Historical memories at ranks 12-15 even when exact terms match; hybrid interleave is required for why-questions.',
    },
    {
      id: 'mem-pref-offline',
      title: 'Zero-account offline-first default',
      memoryClass: 'preference',
      namespace: 'platform',
      status: 'active',
      version: 1,
      confidence: 0.97,
      createdAt: '2026-09-01T12:00:00Z',
      tags: ['offline', 'local-first', 'privacy', 'provider'],
      content: 'Prefer --provider none by default so indexing, search, and MCP recall work with zero network traffic, zero sign-in, and zero telemetry.',
    },
    {
      id: 'mem-pref-editorial',
      title: 'Keep the site plain and self-hosted',
      memoryClass: 'preference',
      namespace: 'platform',
      status: 'active',
      version: 1,
      confidence: 0.91,
      createdAt: '2026-11-10T19:00:00Z',
      tags: ['design', 'ui', 'editorial', 'zero-build'],
      content: 'The site is static files with no build step, so trove serve can carry it. Fonts come from our own address, never from a font company.',
    },
    {
      id: 'mem-derive-dream',
      title: 'Recall can stay small without losing decisions',
      memoryClass: 'fact',
      namespace: 'research',
      status: 'active',
      version: 1,
      confidence: 0.92,
      createdAt: '2026-10-28T11:45:00Z',
      tags: ['derived', 'tokens', 'cost', 'dreaming'],
      content: 'Budget packing keeps the context small, and hybrid ranking puts the right decision first, so the two work best together.',
    },
    {
      id: 'mem-episode-release',
      title: 'Shipped macOS Apple Silicon binary + MCP bundle',
      memoryClass: 'episode',
      namespace: 'platform',
      status: 'active',
      version: 1,
      confidence: 0.93,
      createdAt: '2026-11-18T18:30:00Z',
      tags: ['macos', 'swiftui', 'release', 'mcp'],
      content: 'Published Trove-macOS-arm64.zip with bundled stdio trove-mcp binary, loopback :7370 API, and deterministic SHA256 verification.',
    },
    {
      id: 'mem-contra-cloud',
      title: 'Contested: Cloud-only vector index proposal',
      memoryClass: 'decision',
      namespace: 'security',
      status: 'active',
      version: 1,
      confidence: 0.61,
      createdAt: '2026-10-12T13:20:00Z',
      tags: ['cloud', 'vector', 'air-gapped'],
      content: 'An external proposal suggested offloading vector indexing to a hosted SaaS cluster, which conflicts with Trove air-gapped VPC and zero-egress guarantees.',
    },
    {
      id: 'mem-ref-ffi',
      title: 'Unified Rust core FFI for Swift & Kotlin',
      memoryClass: 'reference',
      namespace: 'platform',
      status: 'active',
      version: 1,
      confidence: 0.95,
      createdAt: '2026-11-04T10:00:00Z',
      tags: ['rust', 'ffi', 'swift', 'kotlin', 'jni'],
      content: 'trove-core compiles via C-ABI / UniFFI into XCFramework for macOS & iOS and JNI .so libraries for Android Kotlin Compose with identical ranking math.',
    },
  ],
  edges: [
    { id: 'e-1', source: 'mem-sqlite-v2', target: 'mem-sqlite-v1', type: 'updates', label: 'Supersedes v1' },
    { id: 'e-2', source: 'doc-adr-sqlite', target: 'mem-sqlite-v2', type: 'references' },
    { id: 'e-3', source: 'doc-adr-sqlite', target: 'mem-budget-pack', type: 'references' },
    { id: 'e-4', source: 'doc-eval-baseline', target: 'mem-gotcha-level-major', type: 'references' },
    { id: 'e-5', source: 'mem-rrf-fusion', target: 'mem-gotcha-level-major', type: 'extends' },
    { id: 'e-6', source: 'mem-rrf-fusion', target: 'mem-derive-dream', type: 'derives' },
    { id: 'e-7', source: 'mem-budget-pack', target: 'mem-derive-dream', type: 'derives' },
    { id: 'e-8', source: 'doc-mcp-spec', target: 'mem-secret-guard', type: 'references' },
    { id: 'e-9', source: 'mem-pref-offline', target: 'mem-contra-cloud', type: 'contradicts' },
    { id: 'e-10', source: 'doc-sync-rfc', target: 'mem-ref-ffi', type: 'references' },
    { id: 'e-11', source: 'mem-ref-ffi', target: 'mem-episode-release', type: 'extends' },
    { id: 'e-12', source: 'mem-secret-guard', target: 'mem-episode-release', type: 'extends' },
    { id: 'e-13', source: 'doc-sync-rfc', target: 'mem-pref-offline', type: 'extends' },
  ],
  pendingDerivations: [
    {
      id: 'drv-1',
      title: 'Refresh the summaries after every merge',
      memoryClass: 'decision',
      namespace: 'engine',
      rationale: 'Indexing is cheap and summaries go into every answer, so running both after a merge keeps them true without slowing anyone down.',
      sourceIds: ['mem-sqlite-v2', 'mem-budget-pack'],
      confidence: 0.89,
    },
    {
      id: 'drv-2',
      title: 'Mix the layers when someone asks why',
      memoryClass: 'convention',
      namespace: 'research',
      rationale: 'Sorting by layer pushed old decisions to rank 12 and below. Mixing the layers brings them back when the question starts with why.',
      sourceIds: ['mem-gotcha-level-major', 'mem-rrf-fusion'],
      confidence: 0.93,
    },
  ],
};

function clone(obj) {
  return JSON.parse(JSON.stringify(obj));
}

export class TroveHQClient {
  constructor(options = {}) {
    this.storage = 'storage' in options ? options.storage : (typeof globalThis !== 'undefined' && 'localStorage' in globalThis ? globalThis.localStorage : null);
    this.state = this._loadInitialState(options.seedData || DEFAULT_SEED_DATA);
  }

  _loadInitialState(seedData) {
    if (this.storage) {
      try {
        const raw = this.storage.getItem(STORAGE_KEY);
        if (raw) {
          const parsed = JSON.parse(raw);
          if (Array.isArray(parsed.documents) && Array.isArray(parsed.memories)) {
            return {
              documents: parsed.documents,
              memories: parsed.memories,
              edges: Array.isArray(parsed.edges) ? parsed.edges : [],
              pendingDerivations: Array.isArray(parsed.pendingDerivations) ? parsed.pendingDerivations : [],
              profileRebuiltAt: parsed.profileRebuiltAt || new Date().toISOString(),
            };
          }
        }
      } catch {
        // Fallback to seed on malformed storage
      }
    }
    return {
      ...clone(seedData),
      profileRebuiltAt: new Date().toISOString(),
    };
  }

  _persist() {
    if (!this.storage) return;
    try {
      this.storage.setItem(STORAGE_KEY, JSON.stringify(this.state));
    } catch {
      // Ignore storage quota issues
    }
  }

  getSnapshot() {
    return clone(this.state);
  }

  getNamespaces() {
    const set = new Set();
    for (const item of [...this.state.documents, ...this.state.memories]) set.add(item.namespace || 'core');
    return Array.from(set).sort();
  }

  /**
   * Real Hybrid BM25 + Char-Trigram Vector + Graph Centrality + Recency RRF Search
   * with budgeted context packing.
   */
  search({ query = '', mode = 'hybrid', budget = 4000, namespace = 'all', includeSuperseded = false } = {}) {
    const q = String(query || '').trim();
    const words = tokenize(q);
    const meant = words.filter((w) => !FILLER.has(w));
    const qTokens = meant.length ? meant : words;

    // Build searchable items based on mode
    const items = [];
    if (mode === 'hybrid' || mode === 'memories') {
      for (const m of this.state.memories) {
        if (m.status === 'forgotten') continue;
        if (!includeSuperseded && m.status === 'superseded') continue;
        if (namespace !== 'all' && m.namespace !== namespace) continue;
        items.push({
          id: m.id,
          kind: 'memory',
          memoryClass: m.memoryClass,
          namespace: m.namespace || 'core',
          title: m.title,
          content: m.content,
          createdAt: m.createdAt,
          tags: m.tags || [],
          status: m.status,
          confidence: m.confidence ?? 0.9,
          text: `${m.title} ${m.content} ${(m.tags || []).join(' ')} ${m.memoryClass}`,
        });
      }
    }
    if (mode === 'hybrid' || mode === 'chunks') {
      for (const d of this.state.documents) {
        if (namespace !== 'all' && d.namespace !== namespace) continue;
        items.push({
          id: d.id,
          kind: 'document',
          memoryClass: 'reference',
          namespace: d.namespace || 'core',
          title: d.title,
          content: d.content || d.summary || '',
          createdAt: d.createdAt,
          tags: [d.sourceType || 'doc'],
          status: 'active',
          confidence: 0.95,
          text: `${d.title} ${d.summary || ''} ${d.content || ''}`,
        });
      }
    }

    if (!items.length) {
      return { query: q, mode, budget, hits: [], packedText: '', usedChars: 0, droppedCount: 0 };
    }

    // Tokenize corpus and compute document frequencies for BM25
    const docFreqs = new Map();
    const tokenized = new Map();
    let totalLen = 0;
    for (const it of items) {
      const toks = tokenize(it.text);
      tokenized.set(it.id, toks);
      totalLen += toks.length;
      for (const uniq of new Set(toks)) {
        docFreqs.set(uniq, (docFreqs.get(uniq) || 0) + 1);
      }
    }
    const avgDocLen = totalLen / Math.max(1, items.length);

    // Graph degree centrality (lightweight PPR proxy)
    const degree = new Map();
    for (const e of this.state.edges) {
      degree.set(e.source, (degree.get(e.source) || 0) + 1);
      degree.set(e.target, (degree.get(e.target) || 0) + 1);
    }
    const maxDeg = Math.max(1, ...degree.values());

    // Recency normalization
    const times = items.map((it) => Date.parse(it.createdAt || '2026-01-01T00:00:00Z') || 0);
    const minT = Math.min(...times);
    const maxT = Math.max(...times);
    const spanT = Math.max(1, maxT - minT);

    const scored = items.map((it, idx) => {
      const bm25 = qTokens.length
        ? bm25Score(qTokens, tokenized.get(it.id), docFreqs, items.length, avgDocLen)
        : 0.25;
      const vector = q ? trigramCosine(qTokens.join(' '), it.text) : 0.25;
      const graph = (degree.get(it.id) || 0) / maxDeg;
      const recency = (times[idx] - minT) / spanT;
      return { item: it, bm25, vector, graph, recency };
    });

    // Without a shared word or a close spelling, an item isn't an answer
    const rawScores = q ? scored.filter((s) => s.bm25 > 0 || s.vector >= CLOSE) : scored;
    if (!rawScores.length) return { query: q, mode, budget, hits: [], packedText: '', usedChars: 0, droppedCount: 0 };

    const maxBm25 = Math.max(0.0001, ...rawScores.map((s) => s.bm25));
    const maxVec = Math.max(0.0001, ...rawScores.map((s) => s.vector));

    // Build rank lists for Reciprocal Rank Fusion
    const makeRankMap = (key) => {
      const sorted = [...rawScores].sort((a, b) => b[key] - a[key]);
      const m = new Map();
      sorted.forEach((entry, idx) => m.set(entry.item.id, idx + 1));
      return m;
    };

    const rrfTotals = rrfFuse([
      { ranks: makeRankMap('bm25'), weight: 1.35 },
      { ranks: makeRankMap('vector'), weight: 1.15 },
      { ranks: makeRankMap('graph'), weight: 0.55 },
      { ranks: makeRankMap('recency'), weight: 0.35 },
    ]);

    const maxRrf = Math.max(0.0001, ...rrfTotals.values());

    const ranked = rawScores
      .map((s) => {
        const rrf = rrfTotals.get(s.item.id) || 0;
        const citations = this.state.edges
          .filter((e) => e.source === s.item.id || e.target === s.item.id)
          .slice(0, 3)
          .map((e) => ({
            edgeType: e.type,
            otherId: e.source === s.item.id ? e.target : e.source,
          }));
        return {
          ...s.item,
          scores: {
            bm25: Number((s.bm25 / maxBm25).toFixed(3)),
            vector: Number((s.vector / maxVec).toFixed(3)),
            graph: Number(s.graph.toFixed(3)),
            recency: Number(s.recency.toFixed(3)),
            rrf: Number((rrf / maxRrf).toFixed(3)),
          },
          citations,
        };
      })
      .sort((a, b) => b.scores.rrf - a.scores.rrf);

    // Budgeted context packing
    const packedBlocks = [];
    let usedChars = 0;
    let droppedCount = 0;
    const charBudget = Math.max(256, Number(budget) || 4000);

    for (const hit of ranked) {
      // The same layout `trove serve` gives an agent
      const block = `[${hit.kind === 'document' ? 'document' : hit.memoryClass}] ${hit.title} (${hit.id})\n${hit.content}`;
      if (usedChars + block.length + 2 <= charBudget) {
        packedBlocks.push(block);
        usedChars += block.length + 2;
        hit.packed = true;
      } else {
        hit.packed = false;
        droppedCount++;
      }
    }

    return {
      query: q,
      mode,
      budget: charBudget,
      hits: ranked,
      packedText: packedBlocks.join('\n\n'),
      usedChars,
      droppedCount,
    };
  }

  /**
   * Ingests a document/transcript and runs local Dreaming extraction:
   * - Creates Document node
   * - Extracts atomic Memory hexagons
   * - Connects references/extends/updates edges against existing memories
   * - Queues a higher-order 'derives' insight proposal for human approval
   */
  ingestAndDream({ title = '', content = '', namespace = 'core', sourceType = 'transcript' } = {}) {
    const cleanContent = String(content || '').trim();
    if (!cleanContent) {
      throw new Error('Content is required for ingestion.');
    }
    const now = new Date().toISOString();
    const suffix = `${Date.now().toString(36)}-${Math.floor(Math.random() * 999)}`;
    const docId = `doc-${suffix}`;
    const doc = {
      id: docId,
      title: title.trim() || `Notes from ${now.slice(0, 10)}`,
      namespace,
      sourceType,
      createdAt: now,
      summary: cleanContent.slice(0, 160),
      content: cleanContent,
    };
    this.state.documents.unshift(doc);

    const candidates = extractFactsFromText(cleanContent, namespace);
    const createdMemories = [];
    const createdEdges = [];

    for (let i = 0; i < candidates.length; i++) {
      const c = candidates[i];
      const memId = `mem-${suffix}-${i + 1}`;
      const mem = {
        id: memId,
        title: c.title,
        memoryClass: c.memoryClass,
        namespace,
        status: 'active',
        version: 1,
        confidence: c.confidence,
        createdAt: now,
        tags: c.tags,
        content: c.content,
      };
      this.state.memories.unshift(mem);
      createdMemories.push(mem);

      const refEdge = {
        id: `e-ref-${memId}`,
        source: docId,
        target: memId,
        type: 'references',
      };
      this.state.edges.push(refEdge);
      createdEdges.push(refEdge);

      // Find closest existing memory for automatic Extends / Updates edge linking
      let bestMatch = null;
      let bestSim = 0;
      for (const existing of this.state.memories) {
        if (existing.id === memId || existing.status === 'forgotten') continue;
        if (createdMemories.some((cm) => cm.id === existing.id)) continue;
        const sim = trigramCosine(mem.content, existing.content);
        if (sim > bestSim) {
          bestSim = sim;
          bestMatch = existing;
        }
      }

      if (bestMatch && bestSim >= 0.34) {
        const edgeType = bestSim >= 0.62 ? 'updates' : 'extends';
        if (edgeType === 'updates') {
          bestMatch.status = 'superseded';
          mem.version = (bestMatch.version || 1) + 1;
        }
        const relEdge = {
          id: `e-rel-${memId}-${bestMatch.id}`,
          source: memId,
          target: bestMatch.id,
          type: edgeType,
          label: edgeType === 'updates' ? 'Auto-superseded by Dream' : 'Extends related memory',
        };
        this.state.edges.push(relEdge);
        createdEdges.push(relEdge);
      }
    }

    // Propose a higher-order derivation if >= 2 facts extracted
    let proposal = null;
    if (createdMemories.length >= 2) {
      proposal = {
        id: `drv-${suffix}`,
        title: `${shorten(doc.title, 48)}, in short`,
        memoryClass: 'reference',
        namespace,
        rationale: createdMemories.map((m) => m.content.replace(/[.!?]?$/, '.')).join(' '),
        sourceIds: createdMemories.map((m) => m.id),
        confidence: 0.91,
      };
      this.state.pendingDerivations.unshift(proposal);
    }

    this.state.profileRebuiltAt = now;
    this._persist();
    return { document: doc, memories: createdMemories, edges: createdEdges, proposal };
  }

  approveDerivation(derivationId) {
    const idx = this.state.pendingDerivations.findIndex((d) => d.id === derivationId);
    if (idx === -1) return null;
    const drv = this.state.pendingDerivations.splice(idx, 1)[0];
    const now = new Date().toISOString();
    const memId = `mem-drv-${Date.now().toString(36)}`;
    const mem = {
      id: memId,
      title: drv.title,
      memoryClass: drv.memoryClass || 'fact',
      namespace: drv.namespace || 'core',
      status: 'active',
      version: 1,
      confidence: drv.confidence ?? 0.92,
      createdAt: now,
      tags: ['derived', 'dreaming'],
      content: drv.rationale,
    };
    this.state.memories.unshift(mem);
    for (const srcId of drv.sourceIds || []) {
      this.state.edges.push({
        id: `e-drv-${srcId}-${memId}`,
        source: srcId,
        target: memId,
        type: 'derives',
        label: 'Dream derivation',
      });
    }
    this.state.profileRebuiltAt = now;
    this._persist();
    return mem;
  }

  declineDerivation(derivationId) {
    const before = this.state.pendingDerivations.length;
    this.state.pendingDerivations = this.state.pendingDerivations.filter((d) => d.id !== derivationId);
    this._persist();
    return this.state.pendingDerivations.length < before;
  }

  /**
   * Atomically supersedes an existing memory with a new version and links an `updates` edge.
   */
  supersedeMemory(targetId, { title, content, reason = 'Manual supersession' } = {}) {
    const oldMem = this.state.memories.find((m) => m.id === targetId);
    if (!oldMem) throw new Error(`Memory not found: ${targetId}`);
    const nextContent = String(content || '').trim();
    if (!nextContent) throw new Error('Replacement content is required.');

    const now = new Date().toISOString();
    oldMem.status = 'superseded';

    const newMem = {
      id: `mem-v${(oldMem.version || 1) + 1}-${Date.now().toString(36)}`,
      title: (title && title.trim()) || oldMem.title,
      memoryClass: oldMem.memoryClass,
      namespace: oldMem.namespace,
      status: 'active',
      version: (oldMem.version || 1) + 1,
      confidence: 0.98,
      createdAt: now,
      tags: [...(oldMem.tags || [])],
      content: nextContent,
      supersedeReason: reason,
    };
    this.state.memories.unshift(newMem);

    const edge = {
      id: `e-upd-${newMem.id}-${oldMem.id}`,
      source: newMem.id,
      target: oldMem.id,
      type: 'updates',
      label: reason,
    };
    this.state.edges.push(edge);
    this.state.profileRebuiltAt = now;
    this._persist();
    return { previous: oldMem, current: newMem, edge };
  }

  forgetMemory(targetId) {
    const mem = this.state.memories.find((m) => m.id === targetId);
    if (!mem) return false;
    mem.status = 'forgotten';
    mem.forgotten = true;
    this.state.profileRebuiltAt = new Date().toISOString();
    this._persist();
    return true;
  }

  getRevisionHistory(memoryId) {
    const byId = new Map(this.state.memories.map((m) => [m.id, m]));
    if (!byId.has(memoryId)) return [];

    // Walk to newest
    let head = memoryId;
    const seen = new Set();
    while (true) {
      const newer = this.state.edges.find((e) => e.type === 'updates' && e.target === head);
      if (!newer || seen.has(newer.source)) break;
      seen.add(head);
      head = newer.source;
    }

    const chain = [];
    seen.clear();
    let cur = head;
    while (cur && !seen.has(cur)) {
      seen.add(cur);
      const m = byId.get(cur);
      if (m) chain.push(m);
      const older = this.state.edges.find((e) => e.type === 'updates' && e.source === cur);
      cur = older ? older.target : null;
    }
    return chain;
  }

  /**
   * Synthesizes Always-On Profile Brain: Static Facts, Dynamic Context, and Topical Buckets.
   */
  getProfile(namespace = 'all') {
    const active = this.state.memories.filter(
      (m) => m.status === 'active' && (namespace === 'all' || m.namespace === namespace)
    );
    const byDateDesc = [...active].sort((a, b) => Date.parse(b.createdAt || 0) - Date.parse(a.createdAt || 0));

    const staticFacts = active
      .filter((m) => m.memoryClass === 'fact' || m.memoryClass === 'reference' || (m.confidence ?? 0) >= 0.94)
      .slice(0, 6)
      .map((m) => ({ id: m.id, title: m.title, content: m.content, memoryClass: m.memoryClass, namespace: m.namespace }));

    const dynamicContext = byDateDesc
      .filter((m) => m.memoryClass === 'episode' || m.memoryClass === 'gotcha' || m.tags?.includes('derived'))
      .slice(0, 5)
      .map((m) => ({ id: m.id, title: m.title, content: m.content, memoryClass: m.memoryClass, createdAt: m.createdAt }));

    const buckets = {
      preferences: active.filter((m) => m.memoryClass === 'preference'),
      decisions: active.filter((m) => m.memoryClass === 'decision'),
      conventions: active.filter((m) => m.memoryClass === 'convention'),
      facts: active.filter((m) => m.memoryClass === 'fact' || m.memoryClass === 'reference'),
      goals: active.filter((m) => m.memoryClass === 'episode' || m.tags?.includes('derived') || m.memoryClass === 'gotcha'),
    };

    return {
      namespace,
      rebuiltAt: this.state.profileRebuiltAt,
      totals: {
        documents: this.state.documents.length,
        activeMemories: active.length,
        supersededMemories: this.state.memories.filter((m) => m.status === 'superseded').length,
        edges: this.state.edges.length,
        pendingDerivations: this.state.pendingDerivations.length,
      },
      staticFacts,
      dynamicContext,
      buckets,
    };
  }

  rebuildProfile(namespace = 'all') {
    this.state.profileRebuiltAt = new Date().toISOString();
    this._persist();
    return this.getProfile(namespace);
  }

  exportSnapshot() {
    return JSON.stringify(this.state, null, 2);
  }

  importSnapshot(jsonText) {
    const parsed = typeof jsonText === 'string' ? JSON.parse(jsonText) : jsonText;
    if (!parsed || !Array.isArray(parsed.documents) || !Array.isArray(parsed.memories)) {
      throw new Error('It isn’t a copy saved from the Studio.');
    }
    // Leave out anything that has no id: nothing could open it or link to it
    const whole = (list) => list.filter((x) => x && typeof x.id === 'string').map((x) => ({ ...x, title: String(x.title || x.content || x.id), content: String(x.content ?? x.summary ?? '') }));
    this.state = {
      documents: whole(parsed.documents),
      memories: whole(parsed.memories),
      edges: Array.isArray(parsed.edges) ? parsed.edges : [],
      pendingDerivations: Array.isArray(parsed.pendingDerivations) ? parsed.pendingDerivations : [],
      profileRebuiltAt: new Date().toISOString(),
    };
    this._persist();
    return this.getSnapshot();
  }

  reset() {
    this.state = {
      ...clone(DEFAULT_SEED_DATA),
      profileRebuiltAt: new Date().toISOString(),
    };
    this._persist();
    return this.getSnapshot();
  }
}
