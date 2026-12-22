/**
 * Trove Studio (/app/): a project's memories as a map, a list, a search and a profile.
 * Uses Trove on this computer when it is running (same origin or 127.0.0.1:7370),
 * and otherwise a full engine in the browser, with sample data and no account.
 */

import {
  buildMemoryGraph,
  EDGE_TYPES,
  MEMORY_CLASSES,
  MemoryGraphCanvas,
} from './memory-graph.js';
import { TroveHQClient } from './trove-engine-client.js';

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

const KIND_NAMES = {
  fact: 'Fact', decision: 'Decision', preference: 'Preference', convention: 'Convention',
  gotcha: 'Gotcha', episode: 'Episode', reference: 'Document',
};
const kindName = (item) => (item.kind === 'document' ? 'Document' : KIND_NAMES[item.memoryClass] || item.memoryClass);
const plural = (n, one, many = `${one}s`) => `${n.toLocaleString()} ${n === 1 ? one : many}`;

function showToast(message) {
  let toast = document.getElementById('studio-toast');
  if (!toast) {
    toast = document.createElement('div');
    toast.id = 'studio-toast';
    toast.className = 'toast';
    toast.setAttribute('role', 'status');
    document.body.appendChild(toast);
  }
  toast.textContent = message;
  toast.classList.add('is-show');
  clearTimeout(toast._timer);
  toast._timer = setTimeout(() => toast.classList.remove('is-show'), 2600);
}

/** Light or dark: the saved choice, or the system's. The map redraws when `is-night` changes. */
function initTheme() {
  const root = document.documentElement;
  const system = window.matchMedia('(prefers-color-scheme: dark)');
  const button = document.querySelector('.theme');
  const isDark = () => (root.dataset.theme ? root.dataset.theme === 'dark' : system.matches);
  const apply = () => {
    root.classList.toggle('is-night', isDark());
    button?.setAttribute('aria-label', isDark() ? 'Use the light theme' : 'Use the dark theme');
  };
  button?.addEventListener('click', () => {
    root.dataset.theme = isDark() ? 'light' : 'dark';
    try { localStorage.setItem('theme', root.dataset.theme); } catch { /* private window */ }
    apply();
  });
  system.addEventListener('change', apply);
  apply();
}

/** An on or off choice, shown and announced. */
function setPressed(btn, on) {
  btn.classList.toggle('is-on', on);
  btn.setAttribute('aria-pressed', String(on));
}

function formatDate(iso) {
  if (!iso) return '';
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
    initTheme();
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
          if (node) showToast(node.title);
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
    const res = await this.client.detectLiveServer();
    const isLive = res.mode === 'live';
    const where = isLive ? res.endpoint.replace(/^https?:\/\//, '') : '';

    if (badge) {
      badge.classList.toggle('live', isLive);
      badge.textContent = isLive ? `Connected to ${where}` : 'Sample data, in this browser';
    }
    if (notify) {
      showToast(isLive ? `Connected to ${where}` : 'Trove isn’t running on this computer');
    }
  }

  _bindNavigation() {
    document.querySelectorAll('[data-studio-view]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const view = btn.getAttribute('data-studio-view');
        this.switchView(view);
      });
    });

    document.getElementById('studio-conn-badge')?.addEventListener('click', () => {
      this.checkConnection(true);
    });
  }

  switchView(view) {
    this.activeView = view;
    window.history.replaceState(null, '', `#${view}`);

    document.querySelectorAll('[data-studio-view]').forEach((btn) => {
      const active = btn.getAttribute('data-studio-view') === view;
      if (active) btn.setAttribute('aria-current', 'page');
      else btn.removeAttribute('aria-current');
    });

    document.querySelectorAll('.view').forEach((sec) => {
      sec.classList.toggle('is-active', sec.id === `view-${view}`);
    });

    if (view === 'graph' && this.graphCanvas) {
      requestAnimationFrame(() => {
        this.graphCanvas.resize();
        this.graphCanvas.openView();
      });
    }
  }

  refreshNamespaceSelectors() {
    const namespaces = this.client.getNamespaces();
    const opts = ['<option value="all">Every area</option>']
      .concat(namespaces.map((ns) => `<option value="${escapeHtml(ns)}">${escapeHtml(ns)}</option>`))
      .join('');

    // An import or a reset can remove the chosen area: move the list and the filter behind it together.
    for (const [id, state, key] of [
      ['graph-ns-select', this.graphFilters, 'namespace'],
      ['mem-ns-select', this.memView, 'namespace'],
      ['recall-ns-select', this.recallState, 'namespace'],
      ['profile-ns-select', this, 'profileNamespace'],
    ]) {
      if (!namespaces.includes(state[key])) state[key] = 'all';
      const el = document.getElementById(id);
      if (el) {
        el.innerHTML = opts;
        el.value = state[key];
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
    if (elDream) elDream.textContent = snap.pendingDerivations.length ? String(snap.pendingDerivations.length) : '';
  }

  /* Map */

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
        setPressed(btn, idx < 0);
        this.renderGraph(false);
      });
    });

    document.getElementById('toggle-superseded')?.addEventListener('click', (e) => {
      this.graphFilters.showSuperseded = !this.graphFilters.showSuperseded;
      setPressed(e.currentTarget, this.graphFilters.showSuperseded);
      this.renderGraph(false);
    });

    document.getElementById('toggle-forgotten')?.addEventListener('click', (e) => {
      this.graphFilters.showForgotten = !this.graphFilters.showForgotten;
      setPressed(e.currentTarget, this.graphFilters.showForgotten);
      this.renderGraph(false);
    });

    // The Show menu closes the way a list does: a press elsewhere, or Escape.
    const menu = document.querySelector('.menu');
    menu?.querySelectorAll('button').forEach((btn) => setPressed(btn, btn.classList.contains('is-on')));
    document.addEventListener('pointerdown', (e) => {
      if (menu?.open && !menu.contains(e.target)) menu.open = false;
    });
    menu?.addEventListener('keydown', (e) => {
      if (e.key !== 'Escape' || !menu.open) return;
      menu.open = false;
      menu.querySelector('summary').focus();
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
    document.getElementById('graph-empty')?.toggleAttribute('hidden', raw.nodes.length > 0);
  }

  renderInspector(node, lineage) {
    const panel = document.getElementById('graph-inspector-body');
    if (!panel) return;
    this.selectedGraphNodeId = node?.id || null;

    if (!node) {
      panel.innerHTML = '<p class="kind">Choose a memory to see what it says, what it replaced, and what it connects to.</p>';
      return;
    }

    const rel = (title, items, note) =>
      items.length
        ? `<div class="rel"><h4>${title}</h4>${items
            .map(
              (n) => `<button type="button" data-jump-node="${escapeHtml(n.id)}">${escapeHtml(n.title)}<span>${escapeHtml(note(n))}</span></button>`
            )
            .join('')}</div>`
        : '';
    const chain = lineage?.revisionChain?.length > 1 ? lineage.revisionChain : [];
    const status = { superseded: ', replaced', forgotten: ', forgotten' }[node.status] || '';

    panel.innerHTML = `<div class="item">
      <p class="kind"><b>${escapeHtml(kindName(node))}</b> in ${escapeHtml(node.namespace)}${status}</p>
      <h3>${escapeHtml(node.title)}</h3>
      <p>${escapeHtml(node.content)}</p>
      <p class="fine">Saved ${formatDate(node.createdAt)}${node.version ? `, version ${node.version}` : ''}</p>
      ${
        node.kind === 'memory'
          ? '<div class="row"><button type="button" class="btn main" id="btn-open-supersede">Replace</button><button type="button" class="btn" id="btn-forget-node">Forget</button></div>'
          : ''
      }
      ${rel('Versions', chain, (r) => (r.superseded ? `version ${r.version || 1}` : 'current'))}
      ${rel('Comes from', lineage?.parents || [], kindName)}
      ${rel('Leads to', lineage?.children || [], kindName)}
      ${rel('Shares a source with', lineage?.siblings || [], kindName)}
    </div>`;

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
      showToast('Forgotten. You can still show it on the map.');
      this.renderAll();
    });
  }

  /* Memories */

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

    const picked = (r) => (r.id === this.memView.selectedId ? 'is-selected' : '');
    const area = (r) => escapeHtml(r.namespace || 'core');
    if (!rows.length) {
      container.innerHTML = '<p class="none">Nothing matches. Try fewer words, or another kind.</p>';
    } else if (this.memView.layout === 'table') {
      container.innerHTML = `<div class="tbl"><table><thead><tr><th>Title</th><th>Kind</th><th>Area</th><th>Status</th><th>Saved</th></tr></thead><tbody>${rows
        .map(
          (r) => `<tr class="${picked(r)}" data-pick-mem="${escapeHtml(r.id)}"><td><button type="button">${escapeHtml(r.title)}</button></td><td>${escapeHtml(kindName(r))}</td><td>${area(r)}</td><td>${r.status === 'superseded' ? 'Replaced' : 'In use'}</td><td>${formatDate(r.createdAt)}</td></tr>`
        )
        .join('')}</tbody></table></div>`;
    } else {
      container.innerHTML = `<div class="cards ${this.memView.layout === 'list' ? 'list' : ''}">${rows
        .map((r) => {
          const text = r.content || '';
          return `<button type="button" class="${picked(r)} ${r.status === 'superseded' ? 'is-superseded' : ''}" data-pick-mem="${escapeHtml(r.id)}"><b>${escapeHtml(r.title)}</b><span>${escapeHtml(kindName(r))} in ${area(r)}</span><span>${escapeHtml(text.slice(0, 128))}${text.length > 128 ? '…' : ''}</span></button>`;
        })
        .join('')}</div>`;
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
    peek.hidden = !item;
    if (!item) return;

    const revHistory = item.kind === 'memory' ? this.client.getRevisionHistory(item.id) : [];
    const change =
      revHistory.length > 1
        ? `<div class="rel"><h4>What changed</h4><div class="diff"><del>${escapeHtml(revHistory[1].content)}</del><ins>${escapeHtml(revHistory[0].content)}</ins></div></div>`
        : '';
    peek.innerHTML = `
      <p class="kind"><b>${escapeHtml(kindName(item))}</b> saved ${formatDate(item.createdAt)}</p>
      <h3>${escapeHtml(item.title)}</h3>
      <p>${escapeHtml(item.content)}</p>
      ${(item.tags || []).length ? `<p class="fine">Tagged ${item.tags.map(escapeHtml).join(', ')}</p>` : ''}
      ${change}
      <div class="row">${item.kind === 'memory' ? '<button type="button" class="btn main" id="peek-supersede-btn">Replace</button>' : ''}<button type="button" class="btn" id="peek-jump-graph-btn">Show on the map</button></div>`;

    peek.querySelector('#peek-supersede-btn')?.addEventListener('click', () => {
      this.openSupersedeModal(item.id);
    });
    peek.querySelector('#peek-jump-graph-btn')?.addEventListener('click', () => {
      this.switchView('graph');
      this.graphCanvas?.selectNode(item.id);
    });
  }

  /* Recall */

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
      if (budgetReadout) budgetReadout.textContent = `${this.recallState.budget.toLocaleString()} characters`;
      this.renderRecall();
    });

    document.getElementById('pack-copy')?.addEventListener('click', async () => {
      try {
        await navigator.clipboard.writeText(document.getElementById('recall-context-pack').textContent);
        showToast('Copied');
      } catch {
        showToast('Your browser blocked copying. Select the text instead.');
      }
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
      const kept = res.hits.filter((h) => h.packed).length;
      statsEl.textContent = `${plural(kept, 'item')}, ${res.usedChars.toLocaleString()} of ${res.budget.toLocaleString()} characters${res.droppedCount ? `. ${res.droppedCount} didn’t fit.` : '.'}`;
    }
    if (packEl) packEl.textContent = res.packedText || 'Nothing matches within this limit.';
    if (!hitsEl) return;

    const meter = (name, v) => `<span>${name}<i style="--v:${Math.round(v * 100)}%"></i></span>`;
    hitsEl.innerHTML =
      res.hits
        .slice(0, 8)
        .map(
          (h) => `<div class="hit ${h.packed ? '' : 'out'}"><b>${escapeHtml(h.title)}</b><p>${escapeHtml(h.content)}</p><div class="meters">${meter('Words', h.scores.bm25)}${meter('Meaning', h.scores.vector)}${meter('Links', h.scores.graph)}${meter('Freshness', h.scores.recency)}</div><p class="fine">${escapeHtml(kindName(h))}${h.packed ? '' : ', over the limit'}</p></div>`
        )
        .join('') || '<p class="none">Nothing matches. Try other words.</p>';
  }

  /* Profile */

  _bindProfileControls() {
    document.getElementById('profile-ns-select')?.addEventListener('change', (e) => {
      this.profileNamespace = e.target.value;
      this.renderProfile();
    });

    document.getElementById('profile-rebuild-btn')?.addEventListener('click', () => {
      this.client.rebuildProfile(this.profileNamespace);
      this.renderProfile();
      showToast('Profile rebuilt');
    });
  }

  renderProfile() {
    const prof = this.client.getProfile(this.profileNamespace);
    const meta = document.getElementById('profile-meta');
    if (meta) {
      meta.textContent = `Drawn from ${plural(prof.totals.activeMemories, 'memory', 'memories')} and ${plural(prof.totals.edges, 'link')}.`;
    }

    const renderList = (id, items) => {
      const el = document.getElementById(id);
      if (!el) return;
      el.innerHTML = items.length
        ? items.map((m) => `<li><b>${escapeHtml(m.title)}</b><p>${escapeHtml(m.content)}</p></li>`).join('')
        : '<li><p>Nothing here yet.</p></li>';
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

  /* Add notes */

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
              ? 'Moving the auth token counter'
              : 'Notes on retrieval tests';
        }
      });
    });

    document.getElementById('dream-run-btn')?.addEventListener('click', () => {
      const content = textEl?.value.trim() || '';
      if (!content) {
        showToast('Paste some notes first');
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
        out.innerHTML = `<div class="added"><p>Found ${plural(res.memories.length, 'memory', 'memories')} and ${plural(res.edges.length, 'link')}.</p><ul>${res.memories
          .map((m) => `<li>${escapeHtml(kindName(m))}: ${escapeHtml(m.title)}</li>`)
          .join('')}</ul></div>`;
      }
      if (textEl) textEl.value = '';
      if (titleEl) titleEl.value = '';
      this.renderAll();
      showToast(`Added ${plural(res.memories.length, 'memory', 'memories')}`);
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
      showToast('Exported');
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
        showToast(`Imported ${file.name}`);
      } catch (err) {
        showToast(`That file couldn’t be imported. ${err.message}`);
      }
      importFile.value = '';
    });

    document.getElementById('vault-reset-btn')?.addEventListener('click', () => {
      this.client.reset();
      this.renderAll();
      showToast('Back to the sample data');
    });
  }

  renderDreamPending() {
    const list = document.getElementById('dream-pending-list');
    if (!list) return;
    const pending = this.client.getSnapshot().pendingDerivations;
    list.innerHTML = pending.length
      ? pending
          .map(
            (d) => `<div class="offer"><b>${escapeHtml(d.title)}</b><p>${escapeHtml(d.rationale)}</p><div class="row"><button type="button" class="btn main" data-approve-drv="${escapeHtml(d.id)}">Keep it</button><button type="button" class="btn" data-decline-drv="${escapeHtml(d.id)}">Drop it</button></div></div>`
          )
          .join('')
      : '<p class="none">Nothing is waiting. When Trove draws its own conclusion from your notes, it asks here first.</p>';

    list.querySelectorAll('[data-approve-drv]').forEach((btn) => {
      btn.addEventListener('click', () => {
        this.client.approveDerivation(btn.getAttribute('data-approve-drv'));
        this.renderAll();
        showToast('Kept');
      });
    });

    list.querySelectorAll('[data-decline-drv]').forEach((btn) => {
      btn.addEventListener('click', () => {
        this.client.declineDerivation(btn.getAttribute('data-decline-drv'));
        this.renderAll();
        showToast('Dropped');
      });
    });
  }

  /* Replace */

  _bindSupersedeModal() {
    const dialog = document.getElementById('supersede-modal');
    document.getElementById('supersede-cancel-btn')?.addEventListener('click', () => {
      dialog?.close();
    });
    document.getElementById('supersede-confirm-btn')?.addEventListener('click', () => {
      if (!this.supersedeTargetId) return;
      const title = document.getElementById('supersede-title-input')?.value || '';
      const content = document.getElementById('supersede-content-input')?.value || '';
      const reason = document.getElementById('supersede-reason-input')?.value || 'Updated in Studio';
      try {
        const res = this.client.supersedeMemory(this.supersedeTargetId, { title, content, reason });
        dialog?.close();
        this.renderAll();
        this.graphCanvas?.selectNode(res.current.id);
        showToast(`Replaced. This is version ${res.current.version}.`);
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
    if (reasonEl) reasonEl.value = '';
    if (origEl) origEl.textContent = mem.content;
    document.getElementById('supersede-modal')?.showModal();
  }
}

if (typeof document !== 'undefined') {
  document.addEventListener('DOMContentLoaded', () => {
    const app = new TroveStudioApp();
    app.init();
  });
}
