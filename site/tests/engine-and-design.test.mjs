import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { TroveHQClient } from '../assets/js/trove-engine-client.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const SITE_ROOT = path.resolve(__dirname, '..');

function makeMemoryStorage() {
  const map = new Map();
  return {
    getItem: (k) => (map.has(k) ? map.get(k) : null),
    setItem: (k, v) => map.set(k, String(v)),
    removeItem: (k) => map.delete(k),
  };
}

test('TroveHQClient performs real hybrid BM25 + char-trigram vector RRF search and budgeted recall packing', () => {
  const client = new TroveHQClient({ storage: makeMemoryStorage() });
  const res = client.search({
    query: 'sqlite wal locking fts5 concurrent reads',
    mode: 'hybrid',
    budget: 900,
  });

  assert.ok(res.hits.length >= 3, 'should return ranked hits');
  assert.ok(res.usedChars > 0 && res.usedChars <= 900, `usedChars ${res.usedChars} must respect budget 900`);
  assert.ok(res.packedText.length > 0, 'packedText must be non-empty');
  assert.ok(res.droppedCount > 0, 'tight 900-char budget should trim excess items');

  // Top hit should match SQLite WAL decision or ADR
  const topIds = res.hits.slice(0, 2).map((h) => h.id);
  assert.ok(
    topIds.includes('mem-sqlite-v2') || topIds.includes('doc-adr-sqlite'),
    `expected sqlite WAL hit in top 2, got ${topIds.join(', ')}`
  );

  // Verify RRF score breakdown fields
  const top = res.hits[0];
  for (const key of ['bm25', 'vector', 'graph', 'recency', 'rrf']) {
    assert.ok(
      typeof top.scores[key] === 'number' && top.scores[key] >= 0 && top.scores[key] <= 1,
      `score ${key} must be normalized in [0,1]`
    );
  }
});

test('TroveHQClient dreaming extracts facts, links edges, and supports derivation approval', () => {
  const client = new TroveHQClient({ storage: makeMemoryStorage() });
  const beforeCount = client.getSnapshot().memories.length;

  const out = client.ingestAndDream({
    title: 'Zero-Copy Sync Notes',
    namespace: 'platform',
    content:
      'Decision: Adopted XChaCha20-Poly1305 encryption for peer sync deltas. Convention: Always sign HLC timestamps before transmitting over LAN relays. Gotcha: Watch out for clock drift when syncing offline mobile vaults.',
  });

  assert.ok(out.document.id.startsWith('doc-'));
  assert.ok(out.memories.length >= 3, 'should extract >= 3 atomic memories');
  assert.ok(out.edges.length >= 3, 'should create reference/relation edges');
  assert.ok(out.proposal, 'should enqueue a dreaming derivation proposal');

  const approved = client.approveDerivation(out.proposal.id);
  assert.ok(approved, 'approveDerivation should promote proposal into an active memory');
  assert.ok(client.getSnapshot().memories.length >= beforeCount + 4);
  assert.ok(
    client.getSnapshot().edges.some((e) => e.type === 'derives' && e.target === approved.id),
    'approved derivation must create derives edges'
  );
});

test('TroveHQClient supports atomic supersession with full revision history & profile brain synthesis', () => {
  const client = new TroveHQClient({ storage: makeMemoryStorage() });

  const sup = client.supersedeMemory('mem-sqlite-v2', {
    title: 'SQLite WAL + FTS5 + 512MB mmap',
    content: 'Increased mmap_size to 512MB for large monorepos while retaining SQLite WAL + FTS5.',
    reason: 'Benchmark tuning',
  });

  assert.equal(sup.previous.status, 'superseded');
  assert.equal(sup.current.status, 'active');
  assert.equal(sup.current.version, 3);
  assert.equal(sup.edge.type, 'updates');

  const history = client.getRevisionHistory(sup.current.id);
  assert.deepEqual(
    history.map((h) => h.version),
    [3, 2, 1],
    'revision history should walk v3 -> v2 -> v1'
  );

  const profile = client.getProfile('all');
  assert.ok(profile.staticFacts.length > 0, 'profile must synthesize staticFacts');
  assert.ok(profile.buckets.decisions.length > 0, 'profile must populate decisions bucket');
  assert.ok(profile.buckets.preferences.length > 0, 'profile must populate preferences bucket');
});

test('Design system tokens and HQ pages & assets are present', () => {
  const css = fs.readFileSync(path.join(SITE_ROOT, 'assets/css/supermemory-hq.css'), 'utf8');
  const indexHtml = fs.readFileSync(path.join(SITE_ROOT, 'index.html'), 'utf8');

  const requiredTokens = [
    '#ffffff',
    '#091120',
    '#175cd4',
    '#734fde',
    '#050608',
    'Newsreader',
    'Geist',
    'html.is-night',
    '.has-grain::after',
    'prefers-reduced-motion',
  ];
  for (const tok of requiredTokens) {
    assert.ok(css.includes(tok), `supermemory-hq.css must include token "${tok}"`);
  }

  for (const marker of ['data-night', 'data-st-hot', 'data-cost-curve-svg', 'data-fluid-preset', 'trove.velofy.co/agents.md']) {
    assert.ok(indexHtml.includes(marker), `site/index.html must include "${marker}"`);
  }

  // Verify required HTML pages & preserved deployment assets
  const requiredPaths = [
    'CNAME',
    '.nojekyll',
    'downloads/Trove-macOS-arm64.zip',
    'downloads/SHA256SUMS.txt',
    '.well-known/mcp/server-card.json',
    'favicon.svg',
    'apple-touch-icon.png',
    'og.png',
    'robots.txt',
    'sitemap.xml',
    'agents.md',
    'llms.txt',
    'install.sh',
    'index.html',
    'app/index.html',
    'architecture/index.html',
    'benchmarks/index.html',
    'apps/index.html',
    'docs/index.html',
    'mac/index.html',
    '404.html',
  ];

  for (const rel of requiredPaths) {
    assert.ok(fs.existsSync(path.join(SITE_ROOT, rel)), `missing required site artifact: ${rel}`);
  }
});
