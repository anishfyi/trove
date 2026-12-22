/**
 * Where the Studio's memories come from. Both sources answer the same calls:
 * SampleTrove is the engine in this browser, LiveTrove is `trove serve`.
 */

import { TroveHQClient } from './trove-engine-client.js';

const GROUPS = { preferences: 'Preferences', decisions: 'Decisions', conventions: 'Conventions', gotchas: 'Gotchas', facts: 'Facts and references', goals: 'Goals and conclusions', projects: 'Projects' };

/** The profile as the Studio shows it: every memory once, under the first heading it belongs to. */
function onceEach(always, now, buckets) {
  const seen = new Set();
  const fresh = (items) => items.filter((m) => !seen.has(m.id) && seen.add(m.id));
  return {
    always: fresh(always),
    now: fresh(now),
    groups: Object.entries(buckets).map(([key, items]) => ({ name: GROUPS[key] || key, items: fresh(items) })).filter((g) => g.items.length),
  };
}

export class SampleTrove {
  constructor(client = new TroveHQClient()) {
    this.client = client;
    this.live = false;
  }

  async load() {}

  snapshot() { return this.client.getSnapshot(); }

  areas() { return this.client.getNamespaces(); }

  history(id) { return this.client.getRevisionHistory(id); }

  async add({ title, area, text }) {
    return this.client.ingestAndDream({ title, namespace: area, content: text, sourceType: 'notes' }).memories;
  }

  async replace(id, change) { return this.client.supersedeMemory(id, change).current; }

  async forget(id) { this.client.forgetMemory(id); }

  async keep(id) { this.client.approveDerivation(id); }

  async drop(id) { this.client.declineDerivation(id); }

  async recall({ query, area, scope, budget }) {
    const r = this.client.search({ query, namespace: area, mode: scope, budget });
    return { hits: r.hits, text: r.packedText, used: r.usedChars, budget: r.budget };
  }

  async profile(area) {
    const p = this.client.getProfile(area);
    return onceEach(p.staticFacts, p.dynamicContext, p.buckets);
  }
}

/** An answer from the server that was not a yes. `status` is 0 when there was no answer at all. */
export class TroveError extends Error {
  constructor(message, status = 0) {
    super(message);
    this.status = status;
  }
}

/** The server's refusals are written for programs. Say the common one in plain words. */
function plainly(error) {
  const text = String(error?.message || 'Trove said no, without a reason.');
  if (error?.code !== 'possible_secret') return text.charAt(0).toUpperCase() + text.slice(1);
  const [, line, what] = /line (\d+) \((.+?)\)/.exec(text) || [];
  return `Not saved. ${what ? `Line ${line} looks like it holds a secret (${what})` : 'This looks like it holds a secret'}. Take it out and try again.`;
}

const statusOf = (n) => (n.is_forgotten ? 'forgotten' : n.status === 'superseded' || !n.is_latest ? 'superseded' : 'active');

function fromNode(n) {
  return {
    id: n.id, title: n.title.charAt(0).toUpperCase() + n.title.slice(1), content: n.content || n.statement, memoryClass: n.class, namespace: n.namespace,
    status: statusOf(n), version: n.version, confidence: n.confidence, createdAt: n.created_at, tags: n.tags || [],
    reason: n.reason, sourceTitle: n.source_title,
  };
}

export class LiveTrove extends SampleTrove {
  /** @param {string} base such as http://127.0.0.1:7370 */
  constructor(base, { token = '', fetchImpl = (...args) => globalThis.fetch(...args) } = {}) {
    // No storage: what comes from the server is never written into this browser.
    super(new TroveHQClient({ storage: null, seedData: { documents: [], memories: [], edges: [], pendingDerivations: [] } }));
    this.live = true;
    this.base = base;
    this.token = token;
    this.fetch = fetchImpl;
  }

  get where() { return this.base.replace(/^https?:\/\//, ''); }

  async call(path, body, timeout = 20000) {
    const stop = new AbortController();
    const timer = setTimeout(() => stop.abort(), timeout);
    const headers = { Accept: 'application/json' };
    if (body) headers['Content-Type'] = 'application/json';
    if (this.token) headers.Authorization = `Bearer ${this.token}`;
    let res;
    let data = null;
    try {
      res = await this.fetch(this.base + path, { method: body ? 'POST' : 'GET', headers, body: body && JSON.stringify(body), signal: stop.signal });
      data = await res.json().catch(() => null);
    } catch {
      throw new TroveError('Trove didn’t answer. Is it still running?');
    } finally {
      clearTimeout(timer);
    }
    if (!res.ok) throw new TroveError(plainly(data?.error), res.status);
    return data;
  }

  /** Is this really Trove, and may we read it? Then load everything. */
  async connect(timeout) {
    const health = await this.call('/api/health', null, timeout);
    if (!health?.counts) throw new TroveError('Something else answers at that address.', 404);
    await this.load();
    return this;
  }

  async load() {
    const { namespaces } = await this.call('/api/v1/namespaces');
    const state = { documents: [], memories: [], edges: [], pendingDerivations: [], profileRebuiltAt: new Date().toISOString() };
    await Promise.all(namespaces.map(async ({ id }) => {
      const ns = `/api/v1/ns/${encodeURIComponent(id)}`;
      const [graph, log] = await Promise.all([this.call(`${ns}/graph`), this.call(`${ns}/sync?since_seq=0`)]);
      // The change log is the only place that lists documents. A later entry replaces an earlier one.
      const docs = new Map(log.entries.filter((e) => e.entity_type === 'document').map((e) => [e.entity_id, e.payload_json]));
      for (const d of docs.values()) {
        state.documents.push({ id: d.id, title: d.title, namespace: d.namespace, sourceType: d.source_type, createdAt: d.created_at, content: d.content });
      }
      const waiting = new Set(graph.nodes.filter((n) => n.is_inferred && n.status === 'proposed' && !n.is_forgotten).map((n) => n.id));
      for (const n of graph.nodes) {
        if (waiting.has(n.id)) state.pendingDerivations.push({ id: n.id, title: n.title, memoryClass: n.class, namespace: n.namespace, rationale: n.content || n.statement, sourceIds: [] });
        else state.memories.push(fromNode(n));
      }
      for (const e of graph.edges) {
        if (waiting.has(e.from_id) || waiting.has(e.to_id)) continue;
        // The server points from a conclusion back to its source. The Studio draws it the way it was reasoned.
        const [source, target] = e.kind === 'derives' ? [e.to_id, e.from_id] : [e.from_id, e.to_id];
        state.edges.push({ id: e.id, source, target, type: e.kind });
      }
    }));
    // A memory names the notes it was picked from, so link the two.
    const docs = new Map(state.documents.map((d) => [`${d.namespace}\n${d.title}`, d.id]));
    for (const m of state.memories) {
      const from = m.sourceTitle && docs.get(`${m.namespace}\n${m.sourceTitle}`);
      if (from) state.edges.push({ id: `from-${m.id}`, source: from, target: m.id, type: 'references' });
    }
    state.memories.sort((a, b) => (a.createdAt < b.createdAt ? 1 : -1));
    this.client.state = state;
  }

  async add({ title, area, text }) {
    const got = await this.call(`/api/v1/ns/${encodeURIComponent(area)}/documents`, { title, source_type: 'notes', content: text, run_dream: true });
    await this.load();
    const ids = new Set((got.dream?.extracted_memories || []).map((m) => m.id));
    return this.client.state.memories.filter((m) => ids.has(m.id));
  }

  /** The address of one memory. Its area is part of it. */
  at(id, verb) {
    const { memories, pendingDerivations } = this.client.state;
    const item = [...memories, ...pendingDerivations].find((m) => m.id === id);
    return `/api/v1/ns/${encodeURIComponent(item?.namespace || 'default')}/memories/${encodeURIComponent(id)}/${verb}`;
  }

  async replace(id, { title, content, reason = '' }) {
    const old = this.client.state.memories.find((m) => m.id === id);
    const got = await this.call(this.at(id, 'supersede'), {
      expected_version: old?.version,
      replacement: { title, content, reason, class: old?.memoryClass, tags: old?.tags || [] },
    });
    await this.load();
    return fromNode(got.replacement);
  }

  async forget(id) { await this.call(this.at(id, 'forget'), {}); await this.load(); }

  async keep(id) { await this.call(this.at(id, 'review'), { action: 'approve' }); await this.load(); }

  async drop(id) { await this.call(this.at(id, 'review'), { action: 'decline' }); await this.load(); }

  async recall({ query, area, budget }) {
    const r = await this.call(`/api/v1/ns/${encodeURIComponent(area)}/recall`, { query, max_chars: budget });
    const top = (key) => Math.max(1e-9, ...r.hits.map((h) => h[key]));
    const words = top('bm25_score');
    const links = Math.max(1, top('graph_score'));
    const share = (v) => Math.max(0, Math.min(1, v));
    const hits = r.hits.map((h) => ({
      ...fromNode(h.memory), kind: 'memory', packed: r.context.includes(h.memory.id),
      scores: { bm25: share(h.bm25_score / words), vector: share(h.vector_score), graph: share(h.graph_score / links), recency: share(h.recency_score) },
    }));
    const chunks = r.chunks.map((c) => ({
      id: c.chunk.document_id, kind: 'document', title: c.document_title, content: c.chunk.content, namespace: c.chunk.namespace, packed: r.context.includes(c.chunk.content.slice(0, 80)),
    }));
    return { hits: [...hits, ...chunks], text: r.context.trim(), used: r.used_chars, budget: r.max_chars };
  }

  async profile(area) {
    const p = await this.call(`/api/v1/ns/${encodeURIComponent(area)}/profile`);
    // The server sends sentences. Match each to its memory, so it can be opened.
    const known = this.client.state.memories.filter((m) => m.namespace === area);
    const find = (text) => known.find((m) => m.content === text && m.status === 'active') || known.find((m) => m.content === text) || { id: text, title: text, content: '' };
    const buckets = Object.fromEntries(Object.entries(p.buckets).map(([key, list]) => [key, list.map(find)]));
    return onceEach(p.static_facts.map(find), p.dynamic_context.map(find), buckets);
  }
}
