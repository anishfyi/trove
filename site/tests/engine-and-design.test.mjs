import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { extractFactsFromText, shorten, TroveHQClient } from '../assets/js/trove-engine-client.js';
import { LiveTrove, SampleTrove } from '../assets/js/trove-sources.js';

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

const PAGES = ['index.html', 'app/index.html', 'architecture/index.html', 'benchmarks/index.html', 'apps/index.html', 'docs/index.html', 'mac/index.html', '404.html'];

test('Every page loads only our own files, and they exist', () => {
  for (const page of PAGES) {
    const html = fs.readFileSync(path.join(SITE_ROOT, page), 'utf8');
    // The Studio has its own self-contained stylesheet; every other page shares one.
    const sheet = page === 'app/index.html' ? 'studio.css' : 'site.css';
    assert.ok(html.includes(`/assets/css/${sheet}`), `${page} must use ${sheet}`);
    const loaded = [...html.matchAll(/<(?:script|img|link)\b[^>]*?\b(?:src|href)="([^"]+)"[^>]*>/g)]
      .filter((m) => !m[0].includes('rel="canonical"'))
      .map((m) => m[1]);
    for (const url of loaded) {
      assert.ok(url.startsWith('/'), `${page} loads ${url} from another address`);
      assert.ok(fs.existsSync(path.join(SITE_ROOT, url)), `${page} needs ${url}, which is missing`);
    }
  }
  for (const css of ['site.css', 'studio.css']) {
    const text = fs.readFileSync(path.join(SITE_ROOT, 'assets/css', css), 'utf8');
    assert.ok(!/url\(['"]?https?:/.test(text), `${css} must not load anything from another address`);
    assert.ok(text.includes('prefers-reduced-motion'), `${css} must respect reduced motion`);
  }
});

test('trove serve carries everything the home page and the Studio load', () => {
  const rust = fs.readFileSync(path.join(SITE_ROOT, '../crates/trove-server/src/assets.rs'), 'utf8');
  const carried = new Set([...rust.matchAll(/include_bytes!\("\.\.\/\.\.\/\.\.\/site\/([^"]+)"\)/g)].map((m) => `/${m[1]}`));
  const read = (url) => fs.readFileSync(path.join(SITE_ROOT, url), 'utf8');
  for (const page of ['/index.html', '/app/index.html']) {
    const queue = [...read(page).matchAll(/<(?:script|img|source|link)\b[^>]*?\b(?:src|srcset|href)="(\/[^"]+)"[^>]*>/g)]
      .map((m) => m[1]).filter((url) => !url.endsWith('apple-touch-icon.png'));
    for (const url of queue) {
      assert.ok(carried.has(url), `${page} loads ${url}, which trove serve does not carry`);
      if (url.endsWith('.js')) for (const [, from] of read(url).matchAll(/^import[^;]*?from '\.\/([^']+)'/gm)) queue.push(`/assets/js/${from}`);
      if (url.endsWith('.css')) for (const [, font] of read(url).matchAll(/url\('(\/[^']+)'\)/g)) queue.push(font);
    }
  }
});

test('Links between pages lead somewhere', () => {
  for (const page of PAGES) {
    const html = fs.readFileSync(path.join(SITE_ROOT, page), 'utf8');
    for (const [, url] of html.matchAll(/<a\b[^>]*?\bhref="(\/[^"]*)"/g)) {
      const [file, id] = url.split('#');
      const target = path.join(SITE_ROOT, file.endsWith('/') ? `${file}index.html` : file);
      assert.ok(fs.existsSync(target), `${page} links to ${url}, which is missing`);
      if (id) assert.ok(fs.readFileSync(target, 'utf8').includes(`id="${id}"`), `${page} links to ${url}, which has no such section`);
    }
  }
});

test('The budget demo carries recorded runs that stay within their limits', () => {
  const html = fs.readFileSync(path.join(SITE_ROOT, 'index.html'), 'utf8');
  const runs = JSON.parse(html.match(/<script type="application\/json" id="runs">([\s\S]*?)<\/script>/)[1]);
  assert.equal(Object.keys(runs).length, 3);
  for (const [question, { items, runs: steps }] of Object.entries(runs)) {
    for (const [budget, used, picked] of steps) {
      assert.ok(used <= budget, `${question}: ${used} tokens used of ${budget}`);
      assert.ok(picked.every((i) => items[i]), `${question}: unknown item at ${budget}`);
    }
  }
});

test('Published files and addresses are all still here', () => {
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

test('The project area list holds only areas that have something in them', () => {
  const client = new TroveHQClient({ storage: null });
  const used = (snap) => new Set([...snap.documents, ...snap.memories].map((x) => x.namespace || 'core'));
  assert.deepEqual(new Set(client.getNamespaces()), used(client.getSnapshot()));
  assert.ok(!client.getNamespaces().includes('core'), 'the sample data has nothing in core');

  client.ingestAndDream({ title: 'Note', content: 'Decision: we keep backups for thirty days.', namespace: 'ops' });
  assert.ok(client.getNamespaces().includes('ops'), 'an area appears with its first note');
});

/** Answers like a running Trove, from the shapes `trove serve` really sends. */
function pretendServer(calls, over = {}) {
  const node = (id, more = {}) => ({ id, namespace: 'ops', class: 'decision', title: `title of ${id}`, content: `content of ${id}`, statement: '', reason: '', status: 'active', is_latest: true, is_inferred: false, is_forgotten: false, confidence: 0.9, tags: [], source_title: '', version: 1, created_at: '2026-12-01T00:00:00Z', ...more });
  const routes = {
    '/api/health': { status: 'ok', counts: { memories: 5 } },
    '/api/v1/namespaces': { namespaces: [{ id: 'ops' }, { id: 'default' }] },
    '/api/v1/ns/default/graph': { nodes: [], edges: [] },
    '/api/v1/ns/default/sync?since_seq=0': { entries: [] },
    '/api/v1/ns/ops/graph': {
      nodes: [node('new', { source_title: 'Kickoff', version: 1 }), node('old', { status: 'superseded', is_latest: false, version: 2 }), node('gone', { is_forgotten: true, is_latest: false }), node('guess', { is_inferred: true, status: 'proposed' }), node('kept', { is_inferred: true, status: 'accepted' }), node('from-two')],
      edges: [{ id: 'e1', from_id: 'new', to_id: 'old', kind: 'updates' }, { id: 'e2', from_id: 'from-two', to_id: 'new', kind: 'derives' }, { id: 'e3', from_id: 'guess', to_id: 'new', kind: 'derives' }],
    },
    '/api/v1/ns/ops/sync?since_seq=0': { entries: [{ entity_type: 'memory', entity_id: 'new', payload_json: {} }, { entity_type: 'document', entity_id: 'd1', payload_json: { id: 'd1', namespace: 'ops', title: 'Kickoff', content: 'text', source_type: 'notes', created_at: '2026-12-01T00:00:00Z' } }] },
    ...over,
  };
  return async (url, init = {}) => {
    const path = url.replace('http://127.0.0.1:7370', '');
    calls.push({ path, method: init.method, headers: init.headers, body: init.body && JSON.parse(init.body) });
    const found = routes[path];
    const status = found?.status_code ?? (found ? 200 : 404);
    return { ok: status < 300, status, json: async () => found ?? { error: { code: 'not_found', message: 'not found' } } };
  };
}

test('A running Trove is shown as it is, and nothing of it is kept in the browser', async () => {
  const calls = [];
  const trove = await new LiveTrove('http://127.0.0.1:7370', { token: 'abc', fetchImpl: pretendServer(calls) }).connect();
  const { memories, documents, edges, pendingDerivations } = trove.snapshot();
  assert.ok(calls.every((c) => c.method === 'GET' && c.headers.Authorization === 'Bearer abc'), 'opening it only reads');
  assert.deepEqual(Object.fromEntries(memories.map((m) => [m.id, m.status])), { new: 'active', old: 'superseded', gone: 'forgotten', kept: 'active', 'from-two': 'active' });
  assert.deepEqual(pendingDerivations.map((d) => d.id), ['guess'], 'a conclusion nobody has kept yet waits for a yes');
  assert.deepEqual(documents.map((d) => d.title), ['Kickoff']);
  const link = (type) => edges.filter((e) => e.type === type).map((e) => `${e.source} > ${e.target}`);
  assert.deepEqual(link('updates'), ['new > old']);
  assert.deepEqual(link('derives'), ['new > from-two'], 'the arrow goes from the source to what follows from it');
  assert.deepEqual(link('references'), ['d1 > new'], 'a memory is linked to the notes it came from');
  assert.equal(memories.find((m) => m.id === 'new').title, 'Title of new');
  assert.deepEqual(trove.areas(), ['ops'], 'an empty area is left off the list');
  assert.deepEqual(trove.history('old').map((m) => m.id), ['new', 'old']);
  assert.equal(trove.client.storage, null);
});

test('Changes go to the running Trove, and its refusals come back in plain words', async () => {
  const calls = [];
  const secret = { status_code: 400, error: { code: 'possible_secret', message: 'possible secret found in content, line 3 (GitHub access token); remove it' } };
  const trove = await new LiveTrove('http://127.0.0.1:7370', { fetchImpl: pretendServer(calls, {
    '/api/v1/ns/ops/memories/new/supersede': { replacement: { id: 'newer', title: 'x', content: 'y', namespace: 'ops', is_latest: true } },
    '/api/v1/ns/ops/memories/new/forget': {},
    '/api/v1/ns/ops/memories/guess/review': {},
    '/api/v1/ns/ops/documents': secret,
  }) }).connect();
  const sent = () => calls.filter((c) => c.method === 'POST').at(-1);
  await trove.replace('new', { title: 'T', content: 'C', reason: 'R' });
  assert.deepEqual(sent().body, { expected_version: 1, replacement: { title: 'T', content: 'C', reason: 'R', class: 'decision', tags: [] } });
  await trove.forget('new');
  assert.equal(sent().path, '/api/v1/ns/ops/memories/new/forget');
  await trove.drop('guess');
  assert.deepEqual(sent().body, { action: 'decline' });
  await assert.rejects(trove.add({ title: 'T', area: 'ops', text: 'secret' }), { message: 'Not saved. Line 3 looks like it holds a secret (GitHub access token). Take it out and try again.' });
  const gone = new LiveTrove('http://127.0.0.1:7370', { fetchImpl: async () => { throw new TypeError('fetch failed'); } });
  await assert.rejects(gone.connect(), { status: 0, message: 'Trove didn’t answer. Is it still running?' });
  const other = new LiveTrove('http://127.0.0.1:7370', { fetchImpl: async () => ({ ok: true, status: 200, json: async () => ({ hello: 1 }) }) });
  await assert.rejects(other.connect(), { status: 404 });
});

test('The profile shows each memory once', async () => {
  const p = await new SampleTrove(new TroveHQClient({ storage: makeMemoryStorage() })).profile('all');
  const ids = [...p.always, ...p.now, ...p.groups.flatMap((g) => g.items)].map((m) => m.id);
  assert.equal(new Set(ids).size, ids.length);
  assert.equal(ids.length, 11, 'and leaves none of the 11 in use out');
});

test('A question with no answer gets nothing, and notes are split line by line', () => {
  const client = new TroveHQClient({ storage: makeMemoryStorage() });
  assert.equal(client.search({ query: 'pizza recipe' }).hits.length, 0);
  assert.equal(client.search({ query: 'why did we choose sqlite' }).hits[0].id, 'mem-sqlite-v2');
  const facts = extractFactsFromText('Decision: we moved the store to SQLite.\nGotcha: phones with a wrong clock get signed out.');
  assert.deepEqual(facts.map((f) => [f.memoryClass, f.title]), [['decision', 'We moved the store to SQLite'], ['gotcha', 'Phones with a wrong clock get signed out']]);
  assert.equal(extractFactsFromText('Gotcha: phones with a wrong clock get signed out. It takes 12 hours.\nWe always log it. Prefer short codes over long ones.').length, 3, 'a line that names its kind stays whole');
  assert.equal(shorten('one two three four', 11), 'one two…');
});

test('Only an address on this computer is ever contacted, and only when asked', () => {
  const studio = fs.readFileSync(path.join(SITE_ROOT, 'assets/js/studio.js'), 'utf8');
  const engine = fs.readFileSync(path.join(SITE_ROOT, 'assets/js/trove-engine-client.js'), 'utf8');
  assert.ok(!engine.includes('fetch('), 'the sample engine never goes online');
  assert.match(studio, /own && location\.origin, last/, 'without being asked, only its own server or the one opened last time');
});
