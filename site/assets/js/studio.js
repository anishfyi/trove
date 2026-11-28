/**
 * Trove HQ Studio (/app/) — Deep Interactive Memory Workspace
 * Connects automatically to local trove-server (127.0.0.1:7370 / same-origin)
 * or runs the full in-browser hybrid memory engine with zero sign-in.
 */

import {
  buildMemoryGraph,
  EDGE_TYPES,
  MEMORY_CLASSES,
  MemoryGraphCanvas,
} from './memory-graph.js';
import { TroveHQClient } from './trove-engine-client.js';
import { initEditorialChrome, showToast } from './landing.js';

const DREAM_SAMPLES = {
  incident: `Decision: Switched the auth refresh token store from Redis volatile-lru to SQLite WAL with monotonic generation counters.
Gotcha: Watch out for clock skew on mobile clients causing premature refresh token invalidation when offline for >12 hours.
Convention: Always log token family revocation IDs without raw JWT payloads so Secret Guard passes every audit.
Preference: Prefer deterministic error codes (ERR_TOKEN_REUSED) over generic HTTP 401 strings in SDK clients.`,

  research: `Decision: Adopted Reciprocal Rank Fusion (k=36) blending FTS5 BM25, char-trigram cosine vectors, and Personalized PageRank.
Fact: In 16-query S4 evals, hybrid RRF lifts why-question Recall@5 from 0.750 to 1.000 while keeping median latency under 18ms.
Convention: Pack architectural L0/L1 summaries before drilling into symbol bodies whenever --budget is below 4000 tokens.
Gotcha: Strict level-major ordering buries L5 historical decisions past rank 12 unless hybrid interleave is enabled.`,
};

function escapeHtml(str) {
  return String(str ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function formatDate(iso) {
  if (!iso) return '—';
  return String(iso).slice(0, 10);
}

class TroveStudioApp {
  constructor() {
    this.client = new TroveHQClient();
    this.activeView = 'graph';
    this.graphCanvas = null;
    this.selectedGraphNodeId = null;

    this.graphFilters = {
      mode: 'console',
      edgeTypes: Object.keys(EDGE_TYPES),
      showSuperseded: true,
      showForgotten: false,
      namespace: 'all',
      query: '',
    };

    this.memView = {
      layout: 'grid', // 'grid' | 'list' | 'table'
      namespace: 'all',
      memoryClass: 'all',
      query: '',
      selectedId: null,
    };

    this.recallState = {
      query: 'sqlite wal fts5 hybrid rrf budget',
      mode: 'hybrid',
      budget: 3600,
      namespace: 'all',
    };

    this.profileNamespace = 'all';
    this.supersedeTargetId = null;
  }

  async init() {
    initEditorialChrome();
    this._bindNavigation();
    this._bindGraphControls();
    this._bindMemoriesControls();
    this._bindRecallControls();
    this._bindProfileControls();
    this._bindDreamControls();
    this._bindSupersedeModal();

    // Detect live trove-server (same-origin or 127.0.0.1:7370)
    await this.checkConnection(false);

    // Mount graph canvas
    const canvas = document.getElementById('studio-graph-canvas');
    if (canvas) {
      this.graphCanvas = new MemoryGraphCanvas(canvas, {
        mode: this.graphFilters.mode,
        onSelect: (node, lineage) => this.renderInspector(node, lineage),
        onOpen: (node) => {
          if (node) showToast(`Focused ${node.kind}: ${node.title}`);
        },
      });
    }

    this.refreshNamespaceSelectors();
    this.renderAll();

    const hash = window.location.hash.replace('#', '');
    if (['graph', 'memories', 'recall', 'profile', 'dream'].includes(hash)) {
      this.switchView(hash);
    } else {
      this.switchView('graph');
    }
  }

  async checkConnection(notify = true) {
    const badge = document.getElementById('studio-conn-badge');
    const railStatus = document.getElementById('studio-rail-status');
    const res = await this.client.detectLiveServer();
    const isLive = res.mode === 'live';

    if (badge) {
      badge.className = isLive ? 'badge badge-ok' : 'badge badge-blue';
      badge.innerHTML = `<span class="eyebrow-dot ${isLive ? 'ok' : ''}"></span> ${
        isLive ? `Connected to ${res.endpoint.replace(/^https?:\/\//, '')}` : 'In-Browser Engine'
      }`;
    }
    if (railStatus) {
      railStatus.innerHTML = `<span class="eyebrow-dot ${isLive ? 'ok' : ''}"></span> ${
        isLive ? 'Live Loopback Sync' : 'Local Browser Vault'
      }`;
    }
    if (notify) {
      showToast(isLive ? `Connected to ${res.endpoint}` : 'Running local in-browser memory engine');
    }
  }

  _bindNavigation() {
    document.querySelectorAll('[data-studio-view]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const view = btn.getAttribute('data-studio-view');
        this.switchView(view);
        document.getElementById('mobile-drawer')?.classList.remove('is-open');
        document.getElementById('mobile-backdrop')?.classList.remove('is-open');
      });
    });

    document.getElementById('studio-reconnect-btn')?.addEventListener('click', () => {
      this.checkConnection(true);
    });
  }

  switchView(view) {
    this.activeView = view;
    window.history.replaceState(null, '', `#${view}`);

    document.querySelectorAll('[data-studio-view]').forEach((btn) => {
      const active = btn.getAttribute('data-studio-view') === view;
      btn.classList.toggle('is-active', active);
      btn.setAttribute('aria-current', active ? 'page' : 'false');
    });

    document.querySelectorAll('.studio-view').forEach((sec) => {
      sec.classList.toggle('is-active', sec.id === `view-${view}`);
    });

    const crumb = document.getElementById('studio-view-crumb');
    const labels = {
      graph: 'Memory Graph',
      memories: 'Memories & Books',
      recall: 'Hybrid Recall Workbench',
      profile: 'Profile Brain',
      dream: 'Ingest & Dream Studio',
    };
    if (crumb) crumb.textContent = labels[view] || view;

    if (view === 'graph' && this.graphCanvas) {
      requestAnimationFrame(() => {
        this.graphCanvas.resize();
        this.graphCanvas.fitToView();
      });
    }
  }

  refreshNamespaceSelectors() {
    const namespaces = this.client.getNamespaces();
    const opts = ['<option value="all">All namespaces</option>']
      .concat(namespaces.map((ns) => `<option value="${escapeHtml(ns)}">ns/${escapeHtml(ns)}</option>`))
      .join('');

    for (const id of ['graph-ns-select', 'mem-ns-select', 'recall-ns-select', 'profile-ns-select']) {
      const el = document.getElementById(id);
      if (el) {
        const prev = el.value || 'all';
        el.innerHTML = opts;
        el.value = namespaces.includes(prev) ? prev : 'all';
      }
    }
  }

  renderAll() {
    this.refreshNamespaceSelectors();
    this.renderGraph(false);
    this.renderMemories();
    this.renderRecall();
    this.renderProfile();
    this.renderDreamPending();
    this.updateCounts();
  }

  updateCounts() {
    const snap = this.client.getSnapshot();
    const activeMems = snap.memories.filter((m) => m.status === 'active').length;
    const elGraph = document.getElementById('count-graph');
    const elMems = document.getElementById('count-memories');
    const elDream = document.getElementById('count-dream');
    if (elGraph) elGraph.textContent = String(snap.documents.length + snap.memories.length);
    if (elMems) elMems.textContent = String(activeMems);
    if (elDream) elDream.textContent = String(snap.pendingDerivations.length);
  }

  /* ======================== 1. MEMORY GRAPH ======================== */

  _bindGraphControls() {
    document.querySelectorAll('[data-graph-mode]').forEach((btn) => {
      btn.addEventListener('click', () => {
        this.graphFilters.mode = btn.getAttribute('data-graph-mode');
        document.querySelectorAll('[data-graph-mode]').forEach((b) => {
          b.classList.toggle('is-on', b.getAttribute('data-graph-mode') === this.graphFilters.mode);
        });
        this.graphCanvas?.setMode(this.graphFilters.mode);
      });
    });

    document.querySelectorAll('[data-edge-filter]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const edgeType = btn.getAttribute('data-edge-filter');
        const idx = this.graphFilters.edgeTypes.indexOf(edgeType);
        if (idx >= 0) this.graphFilters.edgeTypes.splice(idx, 1);
        else this.graphFilters.edgeTypes.push(edgeType);
        btn.classList.toggle('is-on', idx < 0);
        this.renderGraph(false);
      });
    });

    document.getElementById('toggle-superseded')?.addEventListener('click', (e) => {
      this.graphFilters.showSuperseded = !this.graphFilters.showSuperseded;
      e.currentTarget.classList.toggle('is-on', this.graphFilters.showSuperseded);
      this.renderGraph(false);
    });

    document.getElementById('toggle-forgotten')?.addEventListener('click', (e) => {
      this.graphFilters.showForgotten = !this.graphFilters.showForgotten;
      e.currentTarget.classList.toggle('is-on', this.graphFilters.showForgotten);
      this.renderGraph(false);
    });

    document.getElementById('graph-ns-select')?.addEventListener('change', (e) => {
      this.graphFilters.namespace = e.target.value;
      this.renderGraph(true);
    });

    document.getElementById('graph-fit-btn')?.addEventListener('click', () => this.graphCanvas?.fitToView());
    document.getElementById('graph-zoom-in')?.addEventListener('click', () => this.graphCanvas?.zoomBy(1.2));
    document.getElementById('graph-zoom-out')?.addEventListener('click', () => this.graphCanvas?.zoomBy(0.84));
  }

  renderGraph(fit = true) {
    if (!this.graphCanvas) return;
    const raw = buildMemoryGraph(this.client.getSnapshot(), this.graphFilters);
    this.graphCanvas.setGraph(raw, { preserveSelection: true, fit });
  }

  renderInspector(node, lineage) {
    const panel = document.getElementById('graph-inspector-body');
    if (!panel) return;
    this.selectedGraphNodeId = node?.id || null;

    if (!node) {
      panel.innerHTML = `
        <div class="eyebrow"><span class="eyebrow-dot"></span> Inspector</div>
        <p style="font-size:13.5px;color:var(--ink-68);margin:6px 0 0;">
          Click any rounded-rectangle document or hexagonal memory node to inspect lineage, revision history, and actions.
        </p>
      `;
      return;
    }

    const statusBadge =
      node.status === 'superseded'
        ? '<span class="badge badge-err">superseded</span>'
        : node.status === 'forgotten'
        ? '<span class="badge">forgotten</span>'
        : '<span class="badge badge-ok">active</span>';

    const shapeBadge =
      node.kind === 'document'
        ? '<span class="badge badge-blue">DOC · RECT</span>'
        : `<span class="badge badge-dreaming">HEX · ${escapeHtml(node.memoryClass)}</span>`;

    const renderRelList = (title, items) => {
      if (!items.length) return '';
      return `
        <div class="inspector-section">
          <div class="eyebrow">${title} (${items.length})</div>
          ${items
            .map(
              (n) => `
            <button type="button" class="lineage-item" data-jump-node="${escapeHtml(n.id)}">
              <span>${escapeHtml(n.title)}</span>
              <span class="mono" style="font-size:10.5px;color:var(--ink-45);">${n.kind === 'document' ? 'DOC' : escapeHtml(n.memoryClass)}</span>
            </button>`
            )
            .join('')}
        </div>`;
    };

    const revHtml =
      lineage?.revisionChain?.length > 1
        ? `
        <div class="inspector-section">
          <div class="eyebrow">Revision Timeline (${lineage.revisionChain.length})</div>
          ${lineage.revisionChain
            .map(
              (r) => `
            <button type="button" class="lineage-item" data-jump-node="${escapeHtml(r.id)}">
              <span><strong>v${r.version || 1}</strong> · ${escapeHtml(r.title)}</span>
              <span class="mono" style="font-size:10.5px;color:${r.superseded ? 'var(--err)' : 'var(--ok)'};">${r.superseded ? 'OLD' : 'HEAD'}</span>
            </button>`
            )
            .join('')}
        </div>`
        : '';

    const actionsHtml =
      node.kind === 'memory'
        ? `
        <div class="inspector-section">
          <div style="display:flex;gap:8px;flex-wrap:wrap;">
            <button type="button" class="btn btn-primary btn-sm" id="btn-open-supersede">Supersede Memory</button>
            <button type="button" class="btn btn-sm" id="btn-forget-node">Forget</button>
          </div>
        </div>`
        : '';

    panel.innerHTML = `
      <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
        ${shapeBadge}
        ${statusBadge}
        <span class="badge">ns/${escapeHtml(node.namespace)}</span>
      </div>
      <h3 class="serif" style="margin:6px 0 0;font-size:1.38rem;line-height:1.2;">${escapeHtml(node.title)}</h3>
      <div class="mono" style="font-size:11px;color:var(--ink-45);">
        id: ${escapeHtml(node.id)} · ${formatDate(node.createdAt)} ${node.version ? `· v${node.version}` : ''}
      </div>
      <p style="font-size:13.5px;line-height:1.6;color:var(--ink-86);margin:0;">${escapeHtml(node.content)}</p>
      ${actionsHtml}
      ${revHtml}
      ${renderRelList('Parents (Incoming)', lineage?.parents || [])}
      ${renderRelList('Children (Outgoing)', lineage?.children || [])}
      ${renderRelList('Siblings (Shared Origin)', lineage?.siblings || [])}
    `;

    panel.querySelectorAll('[data-jump-node]').forEach((btn) => {
      btn.addEventListener('click', () => {
        this.graphCanvas?.selectNode(btn.getAttribute('data-jump-node'));
      });
    });

    panel.querySelector('#btn-open-supersede')?.addEventListener('click', () => {
      this.openSupersedeModal(node.id);
    });

    panel.querySelector('#btn-forget-node')?.addEventListener('click', () => {
      this.client.forgetMemory(node.id);
      showToast(`Marked "${node.title}" as forgotten`);
      this.renderAll();
    });
  }

  /* ======================== 2. MEMORIES & BOOKS ======================== */

  _bindMemoriesControls() {
    document.querySelectorAll('[data-mem-layout]').forEach((btn) => {
      btn.addEventListener('click', () => {
        this.memView.layout = btn.getAttribute('data-mem-layout');
        document.querySelectorAll('[data-mem-layout]').forEach((b) => {
          b.classList.toggle('is-on', b.getAttribute('data-mem-layout') === this.memView.layout);
        });
        this.renderMemories();
      });
    });

    document.getElementById('mem-search-input')?.addEventListener('input', (e) => {
      this.memView.query = e.target.value;
      this.renderMemories();
    });

    document.getElementById('mem-ns-select')?.addEventListener('change', (e) => {
      this.memView.namespace = e.target.value;
      this.renderMemories();
    });

    document.getElementById('mem-class-select')?.addEventListener('change', (e) => {
      this.memView.memoryClass = e.target.value;
      this.renderMemories();
    });
  }

  renderMemories() {
    const container = document.getElementById('memories-collection');
    if (!container) return;
    const snap = this.client.getSnapshot();
    const q = this.memView.query.trim().toLowerCase();

    const rows = [
      ...snap.memories.map((m) => ({ ...m, kind: 'memory' })),
      ...snap.documents.map((d) => ({
        ...d,
        kind: 'document',
        memoryClass: 'reference',
        status: 'active',
        version: 1,
        tags: [d.sourceType || 'book'],
      })),
    ].filter((item) => {
      if (item.status === 'forgotten') return false;
      if (this.memView.namespace !== 'all' && item.namespace !== this.memView.namespace) return false;
      if (this.memView.memoryClass !== 'all' && item.memoryClass !== this.memView.memoryClass) return false;
      if (q) {
        const hay = `${item.title} ${item.content} ${item.memoryClass} ${(item.tags || []).join(' ')}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });

    if (!this.memView.selectedId || !rows.some((r) => r.id === this.memView.selectedId)) {
      this.memView.selectedId = rows[0]?.id || null;
    }

    if (this.memView.layout === 'table') {
      container.innerHTML = `
        <div style="border-radius:12px;border:1px solid var(--rule-2);background:var(--bg);overflow-x:auto;">
          <table class="data-table">
            <thead>
              <tr>
                <th>Title</th>
                <th>Type</th>
                <th>Namespace</th>
                <th>Status</th>
                <th>Date</th>
              </tr>
            </thead>
            <tbody>
              ${rows
                .map(
                  (r) => `
                <tr data-pick-mem="${escapeHtml(r.id)}" style="cursor:pointer;${
                    r.id === this.memView.selectedId ? 'background:var(--tint);' : ''
                  }">
                  <td><strong>${escapeHtml(r.title)}</strong></td>
                  <td class="mono">${r.kind === 'document' ? 'BOOK/DOC' : escapeHtml(r.memoryClass)}</td>
                  <td class="mono">ns/${escapeHtml(r.namespace || 'core')}</td>
                  <td class="mono">${escapeHtml(r.status)}</td>
                  <td class="mono">${formatDate(r.createdAt)}</td>
                </tr>`
                )
                .join('')}
            </tbody>
          </table>
        </div>`;
    } else {
      const clsName = this.memView.layout === 'list' ? 'mem-cards-list' : 'mem-cards-grid';
      container.innerHTML = `
        <div class="${clsName}">
          ${rows
            .map(
              (r) => `
            <button type="button" class="mem-card ${r.id === this.memView.selectedId ? 'is-selected' : ''} ${
                r.status === 'superseded' ? 'is-superseded' : ''
              }" data-pick-mem="${escapeHtml(r.id)}">
              <div style="display:flex;justify-content:space-between;gap:8px;align-items:center;">
                <span class="badge ${r.kind === 'document' ? 'badge-blue' : ''}">${
                r.kind === 'document' ? 'DOC' : escapeHtml(r.memoryClass)
              }</span>
                <span class="mono" style="font-size:10.5px;color:var(--ink-45);">ns/${escapeHtml(r.namespace || 'core')} · v${
                r.version || 1
              }</span>
              </div>
              <div style="font-weight:600;font-size:14px;color:var(--ink);">${escapeHtml(r.title)}</div>
              <div style="font-size:12.8px;color:var(--ink-68);line-height:1.5;">${escapeHtml(
                (r.content || '').slice(0, 128)
              )}${(r.content || '').length > 128 ? '…' : ''}</div>
            </button>`
            )
            .join('')}
        </div>`;
    }

    container.querySelectorAll('[data-pick-mem]').forEach((el) => {
      el.addEventListener('click', () => {
        this.memView.selectedId = el.getAttribute('data-pick-mem');
        this.renderMemories();
      });
    });

    this.renderSidePeek(rows.find((r) => r.id === this.memView.selectedId) || null);
  }

  renderSidePeek(item) {
    const peek = document.getElementById('memories-side-peek');
    if (!peek) return;
    if (!item) {
      peek.innerHTML = '<div class="eyebrow">Side-Peek Reader</div><p style="font-size:13px;color:var(--ink-60);">No items match the current filter.</p>';
      return;
    }

    const revHistory = item.kind === 'memory' ? this.client.getRevisionHistory(item.id) : [];
    let diffHtml = '';
    if (revHistory.length > 1) {
      const latest = revHistory[0];
      const previous = revHistory[1];
      diffHtml = `
        <div class="inspector-section">
          <div class="eyebrow">Revision Diff (v${previous.version || 1} → v${latest.version || 2})</div>
          <div class="diff-box">
            <div class="diff-del">- ${escapeHtml(previous.content)}</div>
            <div class="diff-add">+ ${escapeHtml(latest.content)}</div>
          </div>
        </div>`;
    }

    peek.innerHTML = `
      <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
        <span class="badge badge-blue">${item.kind === 'document' ? 'DOCUMENT / BOOK' : escapeHtml(item.memoryClass.toUpperCase())}</span>
        <span class="mono" style="font-size:11px;color:var(--ink-45);">${formatDate(item.createdAt)}</span>
      </div>
      <h3 class="serif" style="margin:0;font-size:1.45rem;line-height:1.18;">${escapeHtml(item.title)}</h3>
      <p style="margin:0;font-size:13.5px;line-height:1.65;color:var(--ink-86);">${escapeHtml(item.content)}</p>
      <div style="display:flex;gap:6px;flex-wrap:wrap;">
        ${(item.tags || []).map((t) => `<span class="badge">#${escapeHtml(t)}</span>`).join('')}
      </div>
      ${diffHtml}
      ${
        item.kind === 'memory'
          ? `<div style="display:flex;gap:8px;padding-top:6px;">
              <button type="button" class="btn btn-primary btn-sm" id="peek-supersede-btn">Supersede</button>
              <button type="button" class="btn btn-sm" id="peek-jump-graph-btn">Inspect in Graph</button>
            </div>`
          : `<div style="padding-top:6px;">
              <button type="button" class="btn btn-sm" id="peek-jump-graph-btn">Inspect in Graph</button>
            </div>`
      }
    `;

    peek.querySelector('#peek-supersede-btn')?.addEventListener('click', () => {
      this.openSupersedeModal(item.id);
    });
    peek.querySelector('#peek-jump-graph-btn')?.addEventListener('click', () => {
      this.switchView('graph');
      this.graphCanvas?.selectNode(item.id);
    });
  }

  /* ======================== 3. HYBRID RECALL WORKBENCH ======================== */

  _bindRecallControls() {
    const qInput = document.getElementById('recall-query-input');
    const budgetSlider = document.getElementById('recall-budget-slider');
    const budgetReadout = document.getElementById('recall-budget-val');

    if (qInput) {
      qInput.value = this.recallState.query;
      qInput.addEventListener('input', (e) => {
        this.recallState.query = e.target.value;
        this.renderRecall();
      });
    }

    document.querySelectorAll('[data-recall-preset]').forEach((btn) => {
      btn.addEventListener('click', () => {
        this.recallState.query = btn.getAttribute('data-recall-preset');
        if (qInput) qInput.value = this.recallState.query;
        this.renderRecall();
      });
    });

    document.querySelectorAll('[data-recall-mode]').forEach((btn) => {
      btn.addEventListener('click', () => {
        this.recallState.mode = btn.getAttribute('data-recall-mode');
        document.querySelectorAll('[data-recall-mode]').forEach((b) => {
          b.classList.toggle('is-on', b.getAttribute('data-recall-mode') === this.recallState.mode);
        });
        this.renderRecall();
      });
    });

    budgetSlider?.addEventListener('input', (e) => {
      this.recallState.budget = Number(e.target.value);
      if (budgetReadout) budgetReadout.textContent = `${this.recallState.budget.toLocaleString()} chars`;
      this.renderRecall();
    });

    document.getElementById('recall-ns-select')?.addEventListener('change', (e) => {
      this.recallState.namespace = e.target.value;
      this.renderRecall();
    });
  }

  renderRecall() {
    const res = this.client.search(this.recallState);
    const hitsEl = document.getElementById('recall-hits-list');
    const packEl = document.getElementById('recall-context-pack');
    const statsEl = document.getElementById('recall-pack-stats');

    if (statsEl) {
      statsEl.textContent = `${res.usedChars.toLocaleString()} / ${res.budget.toLocaleString()} chars packed · ${
        res.hits.filter((h) => h.packed).length
      } included · ${res.droppedCount} trimmed`;
    }
    if (packEl) {
      packEl.textContent = res.packedText || '// No matching context within budget';
    }

    if (!hitsEl) return;
    hitsEl.innerHTML = res.hits
      .slice(0, 8)
      .map(
        (h, idx) => `
      <div class="rrf-hit" style="${h.packed ? '' : 'opacity:0.55;border-style:dashed;'}">
        <div style="display:flex;justify-content:space-between;gap:10px;align-items:center;flex-wrap:wrap;">
          <div style="display:flex;gap:7px;align-items:center;">
            <span class="mono" style="font-size:11px;color:var(--blue);font-weight:600;">#${idx + 1}</span>
            <span class="badge ${h.packed ? 'badge-ok' : ''}">${h.packed ? 'PACKED' : 'OVER BUDGET'}</span>
            <span class="badge">${h.kind === 'document' ? 'DOC' : escapeHtml(h.memoryClass)}</span>
          </div>
          <span class="mono" style="font-size:11.5px;color:var(--ink);">RRF ${h.scores.rrf.toFixed(3)}</span>
        </div>
        <div style="font-weight:600;font-size:14px;">${escapeHtml(h.title)}</div>
        <div style="font-size:12.8px;color:var(--ink-68);line-height:1.5;">${escapeHtml(h.content)}</div>
        <div class="rrf-bars">
          <div class="rrf-bar-item">
            <span>BM25 ${Math.round(h.scores.bm25 * 100)}%</span>
            <div class="rrf-track"><div class="rrf-fill" style="width:${Math.round(h.scores.bm25 * 100)}%"></div></div>
          </div>
          <div class="rrf-bar-item">
            <span>VEC ${Math.round(h.scores.vector * 100)}%</span>
            <div class="rrf-track"><div class="rrf-fill vec" style="width:${Math.round(h.scores.vector * 100)}%"></div></div>
          </div>
          <div class="rrf-bar-item">
            <span>GRAPH ${Math.round(h.scores.graph * 100)}%</span>
            <div class="rrf-track"><div class="rrf-fill graph" style="width:${Math.round(h.scores.graph * 100)}%"></div></div>
          </div>
          <div class="rrf-bar-item">
            <span>REC ${Math.round(h.scores.recency * 100)}%</span>
            <div class="rrf-track"><div class="rrf-fill rec" style="width:${Math.round(h.scores.recency * 100)}%"></div></div>
          </div>
        </div>
        ${
          h.citations.length
            ? `<div class="mono" style="font-size:10.5px;color:var(--ink-45);">
                Citations: ${h.citations.map((c) => `${c.edgeType}→${escapeHtml(c.otherId)}`).join(' · ')}
               </div>`
            : ''
        }
      </div>`
      )
      .join('');
  }

  /* ======================== 4. PROFILE BRAIN ======================== */

  _bindProfileControls() {
    document.getElementById('profile-ns-select')?.addEventListener('change', (e) => {
      this.profileNamespace = e.target.value;
      this.renderProfile();
    });

    document.getElementById('profile-rebuild-btn')?.addEventListener('click', () => {
      this.client.rebuildProfile(this.profileNamespace);
      this.renderProfile();
      showToast('Rebuilt Always-On Profile Brain');
    });
  }

  renderProfile() {
    const prof = this.client.getProfile(this.profileNamespace);
    const meta = document.getElementById('profile-meta');
    if (meta) {
      meta.textContent = `${prof.totals.activeMemories} active memories · ${prof.totals.edges} typed edges · rebuilt ${prof.rebuiltAt.slice(11, 19)} UTC`;
    }

    const renderList = (id, items) => {
      const el = document.getElementById(id);
      if (!el) return;
      if (!items.length) {
        el.innerHTML = '<li style="color:var(--ink-45);">No entries in this bucket yet.</li>';
        return;
      }
      el.innerHTML = items
        .map(
          (m) => `
        <li>
          <div style="display:flex;justify-content:space-between;gap:8px;margin-bottom:3px;">
            <strong>${escapeHtml(m.title)}</strong>
            <span class="mono" style="font-size:10.5px;color:var(--blue);">${escapeHtml(m.memoryClass || 'fact')}</span>
          </div>
          <div style="color:var(--ink-68);font-size:12.5px;">${escapeHtml(m.content)}</div>
        </li>`
        )
        .join('');
    };

    renderList('profile-static-list', prof.staticFacts);
    renderList('profile-dynamic-list', prof.dynamicContext);
    renderList('bucket-preferences', prof.buckets.preferences);
    renderList('bucket-decisions', prof.buckets.decisions);
    renderList('bucket-conventions', prof.buckets.conventions);
    renderList('bucket-goals', prof.buckets.goals);

    const jsonPre = document.getElementById('profile-json-pre');
    if (jsonPre) jsonPre.textContent = JSON.stringify(prof, null, 2);
  }

  /* ======================== 5. INGEST & DREAM STUDIO ======================== */

  _bindDreamControls() {
    const titleEl = document.getElementById('dream-title-input');
    const nsEl = document.getElementById('dream-ns-input');
    const textEl = document.getElementById('dream-content-input');

    document.querySelectorAll('[data-dream-sample]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const key = btn.getAttribute('data-dream-sample');
        if (textEl) textEl.value = DREAM_SAMPLES[key] || '';
        if (titleEl) {
          titleEl.value =
            key === 'incident'
              ? 'Postmortem: Auth Token Generation Counter Migration'
              : 'Notes: Hybrid RRF Retrieval Evaluation';
        }
      });
    });

    document.getElementById('dream-run-btn')?.addEventListener('click', () => {
      const content = textEl?.value.trim() || '';
      if (!content) {
        showToast('Paste notes, markdown, or a conversation first');
        return;
      }
      const res = this.client.ingestAndDream({
        title: titleEl?.value || '',
        namespace: (nsEl?.value || 'core').trim().toLowerCase() || 'core',
        content,
        sourceType: 'dream-ingest',
      });
      const out = document.getElementById('dream-last-output');
      if (out) {
        out.innerHTML = `
          <div class="badge badge-ok" style="margin-bottom:10px;">Ingested 1 document · Extracted ${res.memories.length} memories · Linked ${res.edges.length} edges</div>
          <ul class="profile-list">
            ${res.memories
              .map(
                (m) => `
              <li>
                <strong>[${escapeHtml(m.memoryClass.toUpperCase())}]</strong> ${escapeHtml(m.title)}
              </li>`
              )
              .join('')}
          </ul>`;
      }
      if (textEl) textEl.value = '';
      if (titleEl) titleEl.value = '';
      this.renderAll();
      showToast(`Dreamed ${res.memories.length} new memories into the graph`);
    });

    // Export / Import / Reset
    document.getElementById('vault-export-btn')?.addEventListener('click', () => {
      const blob = new Blob([this.client.exportSnapshot()], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `trove-vault-${new Date().toISOString().slice(0, 10)}.json`;
      a.click();
      URL.revokeObjectURL(url);
      showToast('Exported vault JSON snapshot');
    });

    const importFile = document.getElementById('vault-import-file');
    document.getElementById('vault-import-btn')?.addEventListener('click', () => importFile?.click());
    importFile?.addEventListener('change', async (e) => {
      const file = e.target.files?.[0];
      if (!file) return;
      try {
        const text = await file.text();
        this.client.importSnapshot(text);
        this.renderAll();
        showToast(`Imported vault snapshot from ${file.name}`);
      } catch (err) {
        showToast(`Import failed: ${err.message}`);
      }
      importFile.value = '';
    });

    document.getElementById('vault-reset-btn')?.addEventListener('click', () => {
      this.client.reset();
      this.renderAll();
      showToast('Reset vault to flagship seed dataset');
    });
  }

  renderDreamPending() {
    const list = document.getElementById('dream-pending-list');
    if (!list) return;
    const pending = this.client.getSnapshot().pendingDerivations;
    if (!pending.length) {
      list.innerHTML = '<p style="font-size:13px;color:var(--ink-60);margin:0;">All inferred derivations reviewed. Ingest new notes to synthesize fresh cross-memory insights.</p>';
      return;
    }

    list.innerHTML = pending
      .map(
        (d) => `
      <div class="dream-proposal is-derives">
        <div style="display:flex;justify-content:space-between;gap:8px;align-items:center;">
          <span class="badge badge-dreaming">DERIVES · ${escapeHtml(d.memoryClass || 'decision')}</span>
          <span class="mono" style="font-size:11px;color:var(--dreaming);">conf ${Math.round((d.confidence ?? 0.9) * 100)}%</span>
        </div>
        <div style="font-weight:600;font-size:14px;">${escapeHtml(d.title)}</div>
        <div style="font-size:12.8px;color:var(--ink-68);line-height:1.5;">${escapeHtml(d.rationale)}</div>
        <div style="display:flex;gap:8px;">
          <button type="button" class="btn btn-primary btn-sm" data-approve-drv="${escapeHtml(d.id)}">Approve Derivation</button>
          <button type="button" class="btn btn-sm" data-decline-drv="${escapeHtml(d.id)}">Decline</button>
        </div>
      </div>`
      )
      .join('');

    list.querySelectorAll('[data-approve-drv]').forEach((btn) => {
      btn.addEventListener('click', () => {
        this.client.approveDerivation(btn.getAttribute('data-approve-drv'));
        this.renderAll();
        showToast('Approved derivation and linked derives edges');
      });
    });

    list.querySelectorAll('[data-decline-drv]').forEach((btn) => {
      btn.addEventListener('click', () => {
        this.client.declineDerivation(btn.getAttribute('data-decline-drv'));
        this.renderAll();
        showToast('Declined derivation proposal');
      });
    });
  }

  /* ======================== SUPERSEDE MODAL ======================== */

  _bindSupersedeModal() {
    const backdrop = document.getElementById('supersede-modal');
    document.getElementById('supersede-cancel-btn')?.addEventListener('click', () => {
      backdrop?.classList.remove('is-open');
    });
    document.getElementById('supersede-confirm-btn')?.addEventListener('click', () => {
      if (!this.supersedeTargetId) return;
      const title = document.getElementById('supersede-title-input')?.value || '';
      const content = document.getElementById('supersede-content-input')?.value || '';
      const reason = document.getElementById('supersede-reason-input')?.value || 'Updated in Studio';
      try {
        const res = this.client.supersedeMemory(this.supersedeTargetId, { title, content, reason });
        backdrop?.classList.remove('is-open');
        this.renderAll();
        this.graphCanvas?.selectNode(res.current.id);
        showToast(`Created v${res.current.version} and superseded previous memory`);
      } catch (err) {
        showToast(err.message);
      }
    });
  }

  openSupersedeModal(memoryId) {
    const snap = this.client.getSnapshot();
    const mem = snap.memories.find((m) => m.id === memoryId);
    if (!mem) return;
    this.supersedeTargetId = memoryId;
    const titleEl = document.getElementById('supersede-title-input');
    const contentEl = document.getElementById('supersede-content-input');
    const reasonEl = document.getElementById('supersede-reason-input');
    const origEl = document.getElementById('supersede-original-preview');
    if (titleEl) titleEl.value = mem.title;
    if (contentEl) contentEl.value = mem.content;
    if (reasonEl) reasonEl.value = 'Architectural revision';
    if (origEl) origEl.textContent = `Superseding v${mem.version || 1}: "${mem.content}"`;
    document.getElementById('supersede-modal')?.classList.add('is-open');
  }
}

if (typeof document !== 'undefined') {
  document.addEventListener('DOMContentLoaded', () => {
    const app = new TroveStudioApp();
    app.init();
  });
}
