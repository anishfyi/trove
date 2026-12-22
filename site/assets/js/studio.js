/**
 * Trove Studio (/app/): a project's memories as a map, a list, a search and a profile.
 * Opens on sample data in this browser. It can also open the Trove on this computer,
 * and then everything shown is read from it, and every change is saved to it.
 */

import { buildMemoryGraph, EDGE_TYPES, MemoryGraphCanvas } from './memory-graph.js';
import { shorten } from './trove-engine-client.js';
import { LiveTrove, SampleTrove } from './trove-sources.js';

const HOME = 'http://127.0.0.1:7370';
const REMEMBER = 'trove-live-address';
const PAGE = 60;

const SAMPLES = {
  incident: {
    title: 'Moving the auth token counter',
    text: `Decision: Switched the auth refresh token store from Redis to SQLite, with a counter that only goes up.
Gotcha: Watch out for clock skew on phones. It ends a refresh token early after 12 hours offline.
Convention: Always log the token family ID, never the token itself.
Preference: Prefer named error codes such as ERR_TOKEN_REUSED over a bare 401.`,
  },
  research: {
    title: 'Notes on retrieval tests',
    text: `Decision: Rank by words, meaning and links together, and join the three lists by position.
Convention: Always pack the summaries first when the limit is below 4000 characters.
Gotcha: Sorting by layer first hides old decisions below rank 12.
Fact: The test set has 16 questions, four of each kind.`,
  },
};

const KINDS = { fact: 'Fact', decision: 'Decision', preference: 'Preference', convention: 'Convention', gotcha: 'Gotcha', episode: 'Episode', reference: 'Reference' };
const kindName = (item) => (item.kind === 'document' ? 'Document' : KINDS[item.memoryClass] || 'Memory');
const STATUS = { superseded: 'Replaced', forgotten: 'Forgotten' };
/** Links, in the order the Studio lists them: [type, does this item start it, heading]. */
const LINKS = [
  ['derives', false, 'Follows from'], ['derives', true, 'Led to'], ['extends', true, 'Adds to'], ['extends', false, 'Extended by'],
  ['contradicts', null, 'Disagrees with'], ['references', false, 'Mentioned in'], ['references', true, 'Mentions'],
];
const VIEWS = { graph: 'Map', memories: 'Memories', recall: 'Recall', profile: 'Profile', dream: 'Add notes' };

const $ = (id) => document.getElementById(id);
const plural = (n, one, many = `${one}s`) => `${n.toLocaleString('en')} ${n === 1 ? one : many}`;
const memories = (n) => plural(n, 'memory', 'memories');
const newestFirst = (a, b) => (a.createdAt < b.createdAt ? 1 : a.createdAt > b.createdAt ? -1 : 0);
const narrow = window.matchMedia('(max-width: 1020px)');

function esc(str) {
  return String(str ?? '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
}

/** A title made from the first sentence, without the "Decision:" in front of it. */
function titleFrom(text) {
  const first = text.trim().split(/(?<=[.!?])\s|\n/)[0].replace(/^[a-z]+:\s+/i, '').replace(/[.!?]$/, '');
  return shorten(first.charAt(0).toUpperCase() + first.slice(1), 80);
}

function day(iso) {
  const date = new Date(iso || NaN);
  return Number.isNaN(date.getTime()) ? '' : date.toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' });
}

function say(message) {
  const toast = $('studio-toast');
  toast.textContent = message;
  toast.classList.add('is-show');
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => toast.classList.remove('is-show'), Math.max(2600, message.length * 70));
}

/** Asks before something that can't be taken back. Resolves to true on yes. */
function sure({ title, text, yes }) {
  const box = $('ask-modal');
  $('ask-title').textContent = title;
  $('ask-text').textContent = text;
  $('ask-yes').textContent = yes;
  box.returnValue = '';
  box.showModal();
  return new Promise((done) => box.addEventListener('close', () => done(box.returnValue === 'yes'), { once: true }));
}

/** Light or dark: the saved choice, or the system's. The map redraws when `is-night` changes. */
function initTheme() {
  const root = document.documentElement;
  const system = window.matchMedia('(prefers-color-scheme: dark)');
  const button = document.querySelector('.theme');
  const isDark = () => (root.dataset.theme ? root.dataset.theme === 'dark' : system.matches);
  const apply = () => {
    root.classList.toggle('is-night', isDark());
    button.setAttribute('aria-label', isDark() ? 'Use the light theme' : 'Use the dark theme');
  };
  button.addEventListener('click', () => {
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

/** A row of buttons where one is on. */
function choices(attr, onPick) {
  const buttons = [...document.querySelectorAll(`[${attr}]`)];
  for (const btn of buttons) {
    setPressed(btn, btn.classList.contains('is-on'));
    btn.addEventListener('click', () => {
      buttons.forEach((b) => setPressed(b, b === btn));
      onPick(btn.getAttribute(attr));
    });
  }
}

/** Menus close the way a list does: a press elsewhere, or Escape. */
function initMenus() {
  const menus = [...document.querySelectorAll('details.menu')];
  document.addEventListener('pointerdown', (e) => menus.forEach((m) => { if (m.open && !m.contains(e.target)) m.open = false; }));
  for (const menu of menus) {
    menu.addEventListener('focusout', (e) => { if (menu.open && e.relatedTarget && !menu.contains(e.relatedTarget)) menu.open = false; });
    menu.addEventListener('keydown', (e) => {
      if (e.key !== 'Escape' || !menu.open) return;
      e.stopPropagation();
      menu.open = false;
      menu.querySelector('summary').focus();
    });
  }
}

/** Runs something that may take a moment, with its button switched off until it is done. */
async function busy(btn, label, run) {
  const before = btn.textContent;
  btn.disabled = true;
  btn.textContent = label;
  try { return await run(); } finally { btn.disabled = false; btn.textContent = before; }
}

class TroveStudioApp {
  constructor() {
    this.sample = new SampleTrove();
    this.trove = this.sample;
    this.view = null;
    this.map = { area: 'all', links: new Set(Object.keys(EDGE_TYPES)), replaced: true, forgotten: false, query: '', at: -1 };
    this.list = { area: 'all', kind: 'all', status: 'active', query: '', layout: 'list', id: null, shown: PAGE };
    this.ask = { query: 'Why did we choose SQLite?', scope: 'hybrid', budget: 2000, area: 'all', turn: 0 };
    this.profileArea = 'all';
    this.noteArea = null;
  }

  async init() {
    initTheme();
    initMenus();
    this.bindShell();
    this.bindMap();
    this.bindMemories();
    this.bindRecall();
    this.bindProfile();
    this.bindNotes();
    this.bindReplace();
    this.canvas = new MemoryGraphCanvas($('studio-graph-canvas'), {
      onSelect: (node) => this.showOnMap(node),
      onOpen: () => $('graph-inspector-body').querySelector('button')?.focus(),
    });
    new ResizeObserver(() => this.fitTools()).observe(document.querySelector('.tools'));
    this.fitTools();
    await this.openLast();
    this.go(location.hash.slice(1));
  }

  /* Where the memories come from */

  /** The Trove this page came from, or the one opened last time. Otherwise the sample. */
  async openLast() {
    const own = ['127.0.0.1', 'localhost', '[::1]'].includes(location.hostname);
    let last = null;
    try { last = localStorage.getItem(REMEMBER); } catch { /* private window */ }
    for (const address of new Set([own && location.origin, last].filter(Boolean))) {
      try {
        this.use(await new LiveTrove(address).connect(1500));
        return;
      } catch (err) {
        if (err.status === 401) { this.use(this.sample); this.askForTrove(address, 'This Trove asks for its token.'); return; }
        if (address === last) say(`Trove isn’t running at ${address.replace(/^https?:\/\//, '')}. This is the sample.`);
      }
    }
    this.use(this.sample);
  }

  use(source) {
    const live = source.live;
    this.trove = source;
    this.map.area = this.list.area = this.ask.area = this.profileArea = 'all';
    this.noteArea = null;
    this.list.id = null;
    this.canvas.selectNode(null, { quiet: true });
    document.body.classList.toggle('is-live', live);
    try {
      if (live) localStorage.setItem(REMEMBER, source.base);
      else if (this.wasLive) localStorage.removeItem(REMEMBER);
    } catch { /* private window */ }
    this.wasLive = live;
    if (live) this.ask.query = '';
    else if (!this.ask.query) this.ask.query = 'Why did we choose SQLite?';
    $('recall-query-input').value = this.ask.query;
    $('dream-last-output').innerHTML = '';
    this.renderAll();
  }

  renderSource() {
    const { live } = this.trove;
    const own = !live && this.changed();
    $('source-name').textContent = live ? this.trove.where : own ? 'Your notes' : 'Sample data';
    $('source-text').textContent = live
      ? 'You’re looking at the Trove on this computer. What you change here is saved there.'
      : own ? 'Your notes are kept in this browser, and nowhere else.' : 'These memories are a sample, kept in this browser. Change anything you like.';
    for (const el of document.querySelectorAll('[data-when]')) el.hidden = el.dataset.when !== (live ? 'live' : 'sample');
    $('vault-reset-btn').hidden = live || !own;
  }

  /** Has anything been added or changed since the sample was opened? */
  changed() {
    const { memories: list, documents, pendingDerivations } = this.sample.snapshot();
    return !(list.length === 12 && documents.length === 4 && pendingDerivations.length === 2 && list.every((m) => m.id === 'mem-sqlite-v1' || m.status === 'active'));
  }

  askForTrove(address = HOME, problem = '') {
    $('connect-address').value = address;
    $('connect-token-row').hidden = !problem;
    this.connectSays(problem);
    if (!$('connect-modal').open) $('connect-modal').showModal();
    (problem ? $('connect-token') : $('connect-address')).focus();
  }

  connectSays(problem) {
    $('connect-problem').textContent = problem;
    $('connect-problem').hidden = !problem;
  }

  async connect() {
    let address;
    try {
      const url = new URL($('connect-address').value.trim().replace(/^(?!https?:)/, 'http://'));
      if (!['127.0.0.1', 'localhost', '[::1]'].includes(url.hostname)) { this.connectSays('The Studio only opens a Trove on this computer, so the address starts with 127.0.0.1.'); return; }
      address = url.origin;
    } catch { this.connectSays('That doesn’t look like an address. Try 127.0.0.1:7370.'); return; }
    try {
      // The browser may ask first whether this page can reach the computer, so leave time to read that
      const source = await new LiveTrove(address, { token: $('connect-token').value.trim() }).connect(90000);
      $('connect-token').value = '';
      $('connect-modal').close();
      this.use(source);
      say(`Opened ${source.where}`);
    } catch (err) {
      if (err.status === 401) {
        $('connect-token-row').hidden = false;
        this.connectSays($('connect-token').value ? 'That token isn’t right.' : 'This Trove asks for its token.');
        $('connect-token').focus();
      } else this.connectSays(err.status === 404 ? 'Something else is running at that address.' : err.status ? err.message : 'Nothing answered. Start Trove with the command above, then try again. If your browser asks to reach this computer, allow it.');
    }
  }

  /** Does something to the source, shows the result everywhere, and says what went wrong if it didn't work. */
  async change(run, done) {
    try {
      const result = await run();
      this.renderAll();
      if (done) say(done);
      return result ?? true;
    } catch (err) {
      say(err.message);
      return null;
    }
  }

  /* The frame */

  bindShell() {
    document.querySelectorAll('[data-studio-view]').forEach((btn) => btn.addEventListener('click', () => { location.hash = btn.dataset.studioView; }));
    window.addEventListener('hashchange', () => this.go(location.hash.slice(1)));
    narrow.addEventListener('change', () => this.renderMemories());

    const menu = $('source-menu');
    menu.addEventListener('click', (e) => { if (e.target.closest('button')) menu.open = false; });
    $('source-connect').addEventListener('click', () => this.askForTrove());
    $('source-refresh').addEventListener('click', () => this.change(() => this.trove.load(), 'Up to date'));
    $('source-leave').addEventListener('click', () => this.use(this.sample));
    $('connect-form').addEventListener('submit', (e) => {
      e.preventDefault();
      busy($('connect-yes'), 'Looking', () => this.connect());
    });
    document.querySelectorAll('dialog [data-close]').forEach((btn) => btn.addEventListener('click', () => btn.closest('dialog').close()));

    $('vault-export-btn').addEventListener('click', () => {
      const link = document.createElement('a');
      link.href = URL.createObjectURL(new Blob([this.trove.client.exportSnapshot()], { type: 'application/json' }));
      link.download = `trove-${new Date().toISOString().slice(0, 10)}.json`;
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 1000);
      say(`Saved ${link.download}`);
    });
    const file = $('vault-import-file');
    $('vault-import-btn').addEventListener('click', () => file.click());
    file.addEventListener('change', async () => {
      const picked = file.files[0];
      if (!picked) return;
      const text = await picked.text();
      file.value = '';
      if (this.changed() && !(await sure({ title: 'Open this copy?', text: 'It takes the place of the notes in this browser. Save a copy of those first if you want to keep them.', yes: 'Open it' }))) return;
      try {
        this.sample.client.importSnapshot(text);
        this.use(this.sample);
        say(`Opened ${picked.name}`);
      } catch (err) {
        say(`${picked.name} couldn’t be opened. ${err instanceof SyntaxError ? 'It isn’t a copy saved from the Studio.' : err.message}`);
      }
    });
    $('vault-reset-btn').addEventListener('click', async () => {
      if (!(await sure({ title: 'Go back to the sample?', text: 'This removes the notes and changes you made in this browser. Save a copy first if you want to keep them.', yes: 'Remove my notes' }))) return;
      this.sample.client.reset();
      this.use(this.sample);
      say('Back to the sample');
    });
  }

  go(name) {
    const view = VIEWS[name] ? name : 'graph';
    this.view = view;
    document.title = view === 'graph' ? 'Trove Studio: see what your project remembers' : `${VIEWS[view]} in Trove Studio`;
    document.querySelectorAll('[data-studio-view]').forEach((btn) => {
      if (btn.dataset.studioView !== view) { btn.removeAttribute('aria-current'); return; }
      btn.setAttribute('aria-current', 'page');
      btn.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    });
    document.querySelectorAll('.view').forEach((sec) => sec.classList.toggle('is-active', sec.id === `view-${view}`));
    if (view === 'graph') this.canvas.resize();
  }

  renderAll() {
    const areas = this.trove.areas();
    const every = '<option value="all">Every area</option>';
    const options = areas.map((a) => `<option value="${esc(a)}">${esc(a)}</option>`).join('');
    // Agents work in one area at a time, so with a real Trove there is no recall or profile of every area
    const one = this.trove.live;
    for (const [id, state, key, all] of [['graph-ns-select', this.map, 'area', true], ['mem-ns-select', this.list, 'area', true], ['recall-ns-select', this.ask, 'area', !one], ['profile-ns-select', this, 'profileArea', !one]]) {
      if (!areas.includes(state[key])) state[key] = all ? 'all' : this.mainArea() || 'all';
      $(id).innerHTML = (all ? every : '') + options;
      $(id).value = state[key];
      $(id).hidden = !areas.length;
    }
    const list = areas.length ? areas : ['general'];
    if (this.noteArea === null || (this.noteArea && !areas.includes(this.noteArea))) this.noteArea = areas.length ? this.mainArea() : 'general';
    $('dream-ns-select').innerHTML = `${list.map((a) => `<option value="${esc(a)}">${esc(a)}</option>`).join('')}<option value="">New area</option>`;
    $('dream-ns-select').value = this.noteArea;
    $('dream-ns-new').hidden = this.noteArea !== '';

    this.renderSource();
    this.renderMap();
    this.renderMemories();
    this.renderRecall();
    this.renderProfile();
    this.renderOffers();
  }

  /** The area with the most in it. */
  mainArea() {
    const count = new Map();
    for (const m of this.trove.snapshot().memories) count.set(m.namespace, (count.get(m.namespace) || 0) + (m.status === 'active' ? 1 : 0));
    return [...count].sort((a, b) => b[1] - a[1])[0]?.[0] || this.trove.areas()[0] || '';
  }

  /** Every memory and document, as the screens show them. */
  items() {
    const snap = this.trove.snapshot();
    return [
      ...snap.memories.map((m) => ({ ...m, kind: 'memory', status: STATUS[m.status] ? m.status : 'active' })),
      ...snap.documents.map((d) => ({ ...d, kind: 'document', memoryClass: 'document', status: 'active', content: d.content || d.summary || '' })),
    ];
  }

  /** One memory or document in full: used beside the map and beside the list. */
  itemHtml(item, where) {
    const snap = this.trove.snapshot();
    const byId = new Map(this.items().map((x) => [x.id, x]));
    const history = item.kind === 'memory' ? this.trove.history(item.id) : [];
    const number = (id) => history.length - history.findIndex((h) => h.id === id);
    const before = history[history.findIndex((h) => h.id === item.id) + 1];
    const reason = item.supersedeReason || item.reason;
    const row = (x, note = '') => `<li><button type="button" data-open="${esc(x.id)}">${esc(x.title)}${note ? `<span>${esc(note)}</span>` : ''}</button></li>`;
    const part = (title, rows) => (rows ? `<div class="rel"><h4>${title}</h4><ul>${rows}</ul></div>` : '');
    const links = LINKS.map(([type, starts, title]) => {
      const found = new Map();
      for (const e of snap.edges) {
        if (e.type !== type) continue;
        if (starts !== false && e.source === item.id) found.set(e.target, byId.get(e.target));
        if (starts !== true && e.target === item.id) found.set(e.source, byId.get(e.source));
      }
      return part(title, [...found.values()].filter(Boolean).map((x) => row(x)).join(''));
    }).join('');
    const now = item.kind === 'memory' && item.status === 'active';
    const actions = [
      now && '<button type="button" class="btn main" data-do="replace">Replace</button>',
      now && '<button type="button" class="btn" data-do="forget">Forget</button>',
      where === 'list' && '<button type="button" class="btn" data-do="map">Show on the map</button>',
    ].filter(Boolean).join('');
    return `<p class="kind"><b>${esc(kindName(item))}</b> in ${esc(item.namespace)}${STATUS[item.status] ? `, ${STATUS[item.status].toLowerCase()}` : ''}</p>
      <h3>${esc(item.title)}</h3>
      <p class="text">${esc(item.content)}</p>
      <p class="fine">${[day(item.createdAt) && `Saved ${day(item.createdAt)}`, history.length > 1 && `version ${number(item.id)}`].filter(Boolean).join(', ')}</p>
      ${(item.tags || []).length ? `<p class="fine">Tagged ${item.tags.map(esc).join(', ')}</p>` : ''}
      ${actions ? `<div class="row">${actions}</div>` : ''}
      ${before ? `<div class="rel"><h4>Before this</h4><p class="text">${esc(before.content)}</p>${reason ? `<h4>Why it changed</h4><p class="text">${esc(reason)}</p>` : ''}</div>` : ''}
      ${history.length > 1 ? part('Versions', history.map((h, i) => row(h, `${number(h.id)}${h.id === item.id ? ', this one' : i === 0 ? ', in use' : ''}`)).join('')) : ''}
      ${links}`;
  }

  bindItem(el, item, where) {
    el.querySelectorAll('[data-open]').forEach((btn) => btn.addEventListener('click', () => this.open(btn.dataset.open, where)));
    el.querySelector('[data-do=replace]')?.addEventListener('click', () => this.openReplace(item));
    el.querySelector('[data-do=map]')?.addEventListener('click', () => this.open(item.id, 'map'));
    el.querySelector('[data-do=forget]')?.addEventListener('click', async () => {
      if (!(await sure({ title: 'Forget this memory?', text: `Agents won’t be given “${shorten(item.title, 80)}” any more. You can still find it here, under Forgotten.`, yes: 'Forget it' }))) return;
      this.change(() => this.trove.forget(item.id), 'Forgotten');
    });
  }

  /** Opens one item, on the map or in the list, and clears whatever filter was hiding it. */
  open(id, where) {
    const item = this.items().find((x) => x.id === id);
    if (!item) { location.hash = 'dream'; return; } // one of Trove's own conclusions, still waiting for a yes
    if (where === 'map') {
      if (this.map.area !== 'all' && this.map.area !== item.namespace) $('graph-ns-select').value = this.map.area = 'all';
      if (item.status === 'superseded' && !this.map.replaced) { this.map.replaced = true; setPressed($('toggle-superseded'), true); }
      if (item.status === 'forgotten' && !this.map.forgotten) { this.map.forgotten = true; setPressed($('toggle-forgotten'), true); }
      if (this.map.query) { $('graph-find').value = this.map.query = ''; }
      if (this.view !== 'graph') { location.hash = 'graph'; this.go('graph'); }
      this.renderMap();
      this.canvas.selectNode(id);
      return;
    }
    this.list.id = id;
    if (!this.listed().some((x) => x.id === id)) {
      Object.assign(this.list, { area: 'all', kind: 'all', query: '', status: item.status });
      $('mem-ns-select').value = 'all';
      $('mem-class-select').value = 'all';
      $('mem-status-select').value = item.status;
      $('mem-search-input').value = '';
    }
    this.list.shown = Math.max(this.list.shown, this.listed().findIndex((x) => x.id === id) + 1);
    if (this.view !== 'memories') { location.hash = 'memories'; this.go('memories'); }
    this.renderMemories();
    const row = document.querySelector('#memories-collection [aria-current], #memories-collection [aria-expanded=true]');
    row?.scrollIntoView({ block: narrow.matches ? 'start' : 'nearest' });
    row?.focus({ preventScroll: true });
  }

  /* Map */

  fitTools() {
    // On a phone the buttons sit above the map. On a wide screen they lie on it.
    const top = narrow.matches && window.innerWidth <= 640 ? 0 : document.querySelector('.tools').offsetHeight + 24;
    if (this.canvas.top === top) return;
    this.canvas.top = top;
    if (this.canvas.source) this.renderMap(true);
  }

  bindMap() {
    document.querySelectorAll('[data-edge-filter]').forEach((btn) => {
      setPressed(btn, true);
      btn.addEventListener('click', () => {
        const type = btn.dataset.edgeFilter;
        const on = !this.map.links.has(type);
        this.map.links[on ? 'add' : 'delete'](type);
        setPressed(btn, on);
        this.renderMap();
      });
    });
    for (const [id, key] of [['toggle-superseded', 'replaced'], ['toggle-forgotten', 'forgotten']]) {
      setPressed($(id), this.map[key]);
      $(id).addEventListener('click', () => {
        this.map[key] = !this.map[key];
        setPressed($(id), this.map[key]);
        this.renderMap();
      });
    }
    $('graph-ns-select').addEventListener('change', (e) => { this.map.area = e.target.value; this.renderMap(true); });
    const find = $('graph-find');
    find.addEventListener('input', () => { this.map.query = find.value; this.map.at = -1; this.find(); });
    find.addEventListener('keydown', (e) => {
      if (e.key !== 'Enter' || !this.found?.length) return;
      e.preventDefault();
      this.map.at = (this.map.at + (e.shiftKey ? -1 : 1) + this.found.length) % this.found.length;
      this.canvas.selectNode(this.found[this.map.at]);
      this.find();
    });
    $('graph-fit-btn').addEventListener('click', () => this.canvas.fitToView());
    $('graph-zoom-in').addEventListener('click', () => this.canvas.zoomBy(1.25));
    $('graph-zoom-out').addEventListener('click', () => this.canvas.zoomBy(0.8));
  }

  /** Marks what matches the words in the find box. */
  find() {
    const words = this.map.query.trim().toLowerCase().split(/\s+/).filter(Boolean);
    this.found = words.length
      ? this.canvas.graph.nodes.filter((n) => { const hay = `${n.title} ${n.content} ${kindName(n)} ${n.namespace} ${(n.tags || []).join(' ')}`.toLowerCase(); return words.every((w) => hay.includes(w)); }).sort((a, b) => a.y - b.y || a.x - b.x).map((n) => n.id)
      : null;
    const count = $('graph-found');
    count.hidden = !this.found;
    count.textContent = !this.found ? '' : !this.found.length ? 'Nothing found' : this.map.at < 0 ? `${this.found.length} found` : `${this.map.at + 1} of ${this.found.length}`;
    this.canvas.setFound(this.found && new Set(this.found));
  }

  renderMap(fit = false) {
    const { area, links, replaced, forgotten } = this.map;
    // The layout knows about everything in the area, so hiding something never moves the rest
    const graph = buildMemoryGraph(this.trove.snapshot(), { namespace: area, showSuperseded: true, showForgotten: forgotten });
    this.canvas.setGraph(graph, { fit, show: (x) => (x.shape ? replaced || !x.superseded || x.forgotten : links.has(x.type)) });
    const empty = !this.canvas.graph.nodes.length;
    $('graph-empty').hidden = !empty;
    document.querySelector('.graph').classList.toggle('is-empty', empty);
    this.find();
    this.showOnMap(this.canvas.graph.nodeMap.get(this.canvas.selectedId) || null, true);
  }

  showOnMap(node, quiet = false) {
    const panel = $('graph-inspector-body');
    const item = node && this.items().find((x) => x.id === node.id);
    if (!quiet) $('graph-said').textContent = item ? `${item.title}, ${kindName(item)}` : '';
    if (!item) {
      const all = this.items().filter((x) => x.status === 'active' && (this.map.area === 'all' || x.namespace === this.map.area));
      const mems = all.filter((x) => x.kind === 'memory');
      panel.innerHTML = all.length
        ? `<h3>${memories(mems.length)} in use</h3><p class="text">Choose one to see what it says, what it replaced and what it’s linked to.</p>
          <div class="rel"><h4>Newest</h4><ul>${mems.sort(newestFirst).slice(0, 6).map((m) => `<li><button type="button" data-open="${esc(m.id)}">${esc(m.title)}</button></li>`).join('')}</ul></div>`
        : '<h3>No memories yet</h3><p class="text">Paste some notes and Trove picks out what’s worth keeping.</p><div class="row"><a class="btn main" href="#dream">Add notes</a></div>';
      this.bindItem(panel, null, 'map');
      return;
    }
    panel.innerHTML = this.itemHtml(item, 'map');
    this.bindItem(panel, item, 'map');
    if (!quiet) for (const el of [panel.closest('.side'), $('view-graph')]) el.scrollTop = 0;
  }

  /* Memories */

  bindMemories() {
    choices('data-mem-layout', (layout) => { this.list.layout = layout; this.renderMemories(); });
    $('mem-search-input').addEventListener('input', (e) => { this.list.query = e.target.value; this.list.shown = PAGE; this.renderMemories(); });
    for (const [id, key] of [['mem-ns-select', 'area'], ['mem-class-select', 'kind'], ['mem-status-select', 'status']]) {
      $(id).addEventListener('change', (e) => { this.list[key] = e.target.value; this.list.shown = PAGE; this.renderMemories(); });
    }
    const pick = (el) => {
      const { pick: id } = el.dataset;
      // On a small screen the memory opens in place, and a second press closes it
      this.list.id = narrow.matches && this.list.id === id ? null : id;
      this.renderPicked();
    };
    $('memories-collection').addEventListener('click', (e) => {
      const el = e.target.closest('[data-pick]');
      if (el) pick(el);
      else if (e.target.closest('[data-more]')) { this.list.shown += PAGE * 3; this.renderMemories(); }
      else if (e.target.closest('[data-clear]')) {
        Object.assign(this.list, { area: 'all', kind: 'all', status: 'active', query: '' });
        $('mem-search-input').value = '';
        for (const [id, value] of [['mem-ns-select', 'all'], ['mem-class-select', 'all'], ['mem-status-select', 'active']]) $(id).value = value;
        this.renderMemories();
      }
    });
  }

  listed() {
    const { area, kind, status, query } = this.list;
    const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
    return this.items().filter((x) => {
      if (status !== 'all' && x.status !== status) return false;
      if (area !== 'all' && x.namespace !== area) return false;
      if (kind !== 'all' && x.memoryClass !== kind) return false;
      if (!words.length) return true;
      const hay = `${x.title} ${x.content} ${kindName(x)} ${(x.tags || []).join(' ')}`.toLowerCase();
      return words.every((w) => hay.includes(w));
    }).sort(newestFirst);
  }

  renderMemories() {
    const box = $('memories-collection');
    const all = this.items();
    const rows = this.listed();
    const used = all.filter((x) => x.kind === 'memory' && x.status === 'active').length;
    const docs = all.filter((x) => x.kind === 'document').length;
    $('memories-meta').textContent = all.length ? `${memories(used)} in use${docs ? `, ${plural(docs, 'document')}` : ''}` : 'Nothing saved yet';
    $('memories-tools').hidden = !all.length;
    if (!rows.some((r) => r.id === this.list.id)) this.list.id = narrow.matches ? null : rows[0]?.id || null;

    // On a small screen the open memory sits inside the list: take it out before the list is written again
    $('memories-split').append($('memories-side-peek'));
    const some = rows.slice(0, this.list.shown);
    const more = rows.length > some.length ? `<button type="button" class="btn" data-more>Show more of the ${rows.length.toLocaleString('en')}</button>` : '';
    if (!all.length) box.innerHTML = '<div class="none"><p>Decisions, conventions and gotchas show up here once there are some.</p><a class="btn main" href="#dream">Add notes</a></div>';
    else if (!rows.length) box.innerHTML = '<div class="none"><p>Nothing matches.</p><button type="button" class="btn" data-clear>Clear the filters</button></div>';
    else if (this.list.layout === 'table' && !narrow.matches) {
      box.innerHTML = `<div class="tbl"><table><thead><tr><th scope="col">Title</th><th scope="col">Kind</th><th scope="col">Area</th><th scope="col">Saved</th></tr></thead><tbody>${some
        .map((r) => `<tr data-pick="${esc(r.id)}"><td><button type="button">${esc(r.title)}</button></td><td>${esc(kindName(r))}</td><td>${esc(r.namespace)}</td><td>${day(r.createdAt)}</td></tr>`).join('')}</tbody></table></div>${more}`;
    } else {
      box.innerHTML = `<ul class="rows">${some
        .map((r) => `<li><button type="button" data-pick="${esc(r.id)}"><b>${esc(r.title)}</b><span class="what">${esc(kindName(r))} in ${esc(r.namespace)}${STATUS[r.status] ? `, ${STATUS[r.status].toLowerCase()}` : ''}</span><span class="peek">${esc(r.content)}</span></button></li>`).join('')}</ul>${more}`;
    }
    this.renderPicked();
  }

  /** Shows the picked memory: beside the list, or inside it on a small screen. */
  renderPicked() {
    const small = narrow.matches;
    const read = $('memories-side-peek');
    const item = this.items().find((x) => x.id === this.list.id);
    let home = null;
    for (const el of document.querySelectorAll('#memories-collection [data-pick]')) {
      const on = el.dataset.pick === this.list.id;
      const btn = el.matches('button') ? el : el.querySelector('button');
      el.classList.toggle('is-selected', on);
      btn.removeAttribute('aria-current');
      btn.removeAttribute('aria-expanded');
      if (small) btn.setAttribute('aria-expanded', String(on));
      else if (on) btn.setAttribute('aria-current', 'true');
      if (on) home = el;
    }
    read.hidden = !item;
    if (small && home) home.after(read);
    else $('memories-split').append(read);
    if (!item) return;
    read.innerHTML = this.itemHtml(item, 'list');
    this.bindItem(read, item, 'list');
    read.scrollTop = 0;
  }

  /* Recall */

  bindRecall() {
    const input = $('recall-query-input');
    const later = () => {
      clearTimeout(this.ask.timer);
      this.ask.timer = setTimeout(() => this.renderRecall(), this.trove.live ? 220 : 40);
    };
    input.addEventListener('input', () => { this.ask.query = input.value; later(); });
    document.querySelectorAll('[data-recall-preset]').forEach((btn) => btn.addEventListener('click', () => {
      input.value = this.ask.query = btn.dataset.recallPreset;
      this.renderRecall();
    }));
    choices('data-recall-mode', (scope) => { this.ask.scope = scope; this.renderRecall(); });
    $('recall-budget-slider').addEventListener('input', (e) => {
      this.ask.budget = Number(e.target.value);
      $('recall-budget-val').textContent = `${this.ask.budget.toLocaleString('en')} characters`;
      later();
    });
    $('recall-ns-select').addEventListener('change', (e) => { this.ask.area = e.target.value; this.renderRecall(); });
    $('pack-copy').addEventListener('click', () => this.copy($('recall-context-pack').textContent));
  }

  async copy(text) {
    try {
      await navigator.clipboard.writeText(text);
      say('Copied');
    } catch {
      say('Your browser blocked copying. Select the text instead.');
    }
  }

  async renderRecall() {
    const turn = ++this.ask.turn;
    const query = this.ask.query.trim();
    const list = $('recall-hits-list');
    const show = (html, pack = '', stats = '') => {
      list.innerHTML = html;
      $('recall-context-pack').textContent = pack;
      $('recall-pack-stats').textContent = stats;
      $('recall-pack').classList.toggle('is-empty', !pack);
      $('pack-copy').hidden = !pack;
    };
    if (!this.trove.areas().length) { show('<div class="none"><p>There’s nothing to recall yet.</p><a class="btn main" href="#dream">Add notes</a></div>', '', 'Nothing yet.'); return; }
    if (!query) { show('<p class="none">Ask a question to see what matches.</p>', '', 'What an agent would be given shows up here.'); return; }

    let res;
    try {
      res = await this.trove.recall({ query, area: this.ask.area, scope: this.ask.scope, budget: this.ask.budget });
    } catch (err) {
      if (turn === this.ask.turn) show(`<p class="none">${esc(err.message)}</p>`, '', 'Nothing came back.');
      return;
    }
    if (turn !== this.ask.turn) return; // a newer question is on its way
    if (!res.hits.length) { show('<p class="none">Nothing matches. Try other words, or another area.</p>', res.text, res.text ? 'No match, so the agent only gets the profile.' : 'Nothing matches, so the agent gets nothing.'); return; }

    const waiting = new Set(this.trove.snapshot().pendingDerivations.map((d) => d.id));
    const kept = res.hits.filter((h) => h.packed);
    const out = res.hits.filter((h) => !h.packed);
    const why = (s) => {
      if (!s) return '';
      const by = [['words', s.bm25], ['meaning', s.vector], ['links', s.graph]].filter(([, v]) => v >= 0.45).map(([name]) => name);
      return by.length ? `Matched on ${by.length > 1 ? `${by.slice(0, -1).join(', ')} and ${by.at(-1)}` : by[0]}` : 'A weaker match';
    };
    const row = (h) => `<li><button type="button" data-open="${esc(h.id)}"><b>${esc(h.title)}</b><span class="what">${waiting.has(h.id) ? 'Trove’s own conclusion, waiting for your yes' : `${esc(kindName(h))} in ${esc(h.namespace)}`}${h.scores ? `. ${why(h.scores)}.` : ''}</span><span class="peek">${esc(h.content)}</span></button></li>`;
    show(
      `${kept.length ? `<ul class="rows">${kept.map(row).join('')}</ul>` : ''}${out.length ? `<h3 class="over">Over the limit</h3><p class="fine">These match too, but the agent doesn’t get them. A higher limit lets them in.</p><ul class="rows">${out.slice(0, 12).map(row).join('')}</ul>` : ''}`,
      res.text || '',
      res.text ? `${plural(kept.length, 'item')}, ${res.used.toLocaleString('en')} of ${res.budget.toLocaleString('en')} characters` : 'Nothing fits this limit. Try a higher one.',
    );
    list.querySelectorAll('[data-open]').forEach((btn) => btn.addEventListener('click', () => this.open(btn.dataset.open, 'list')));
  }

  /* Profile */

  bindProfile() {
    $('profile-ns-select').addEventListener('change', (e) => { this.profileArea = e.target.value; this.renderProfile(); });
    $('profile-copy').addEventListener('click', () => this.copy(JSON.stringify(this.profile, null, 2)));
  }

  async renderProfile() {
    const box = $('profile-body');
    const turn = (this.profileTurn = (this.profileTurn || 0) + 1);
    const empty = '<div class="none"><p>A profile takes shape once there are a few memories.</p><a class="btn main" href="#dream">Add notes</a></div>';
    let p = null;
    if (this.trove.areas().length) {
      try { p = await this.trove.profile(this.profileArea); } catch (err) {
        if (turn === this.profileTurn) box.innerHTML = `<p class="none">${esc(err.message)}</p>`;
        return;
      }
    }
    if (turn !== this.profileTurn) return;
    const lists = p ? [['Always true here', p.always], ['On right now', p.now], ...p.groups.map((g) => [g.name, g.items])].filter(([, items]) => items.length) : [];
    this.profile = Object.fromEntries(lists.map(([name, items]) => [name, items.map((m) => m.content || m.title)]));
    $('profile-copy').hidden = !lists.length;
    box.innerHTML = lists.length
      ? lists.map(([name, items]) => `<section><h3>${esc(name)}</h3><ul class="rows">${items.map((m) => `<li>${this.has(m.id) ? `<button type="button" data-open="${esc(m.id)}">` : '<div>'}<b>${esc(m.title)}</b>${m.content && m.content !== m.title ? `<span class="peek">${esc(m.content)}</span>` : ''}${this.has(m.id) ? '</button>' : '</div>'}</li>`).join('')}</ul></section>`).join('')
      : empty;
    box.querySelectorAll('[data-open]').forEach((btn) => btn.addEventListener('click', () => this.open(btn.dataset.open, 'list')));
  }

  has(id) { return this.trove.snapshot().memories.some((m) => m.id === id); }

  /* Add notes */

  bindNotes() {
    const text = $('dream-content-input');
    const title = $('dream-title-input');
    const area = $('dream-ns-select');
    const fresh = $('dream-ns-new');
    area.addEventListener('change', () => {
      this.noteArea = area.value;
      fresh.hidden = area.value !== '';
      if (!fresh.hidden) $('dream-ns-input').focus();
    });
    document.querySelectorAll('[data-dream-sample]').forEach((btn) => btn.addEventListener('click', () => {
      const s = SAMPLES[btn.dataset.dreamSample];
      title.value = s.title;
      text.value = s.text;
      this.noteSays('');
      text.focus();
    }));
    text.addEventListener('input', () => this.noteSays(''));
    $('dream-form').addEventListener('submit', async (e) => {
      e.preventDefault();
      const notes = text.value.trim();
      const where = (area.value || $('dream-ns-input').value).trim().toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-|-$/g, '');
      if (!where) { this.noteSays('Give the new area a name.'); $('dream-ns-input').focus(); return; }
      if (!notes) { this.noteSays('Paste some notes first.'); text.focus(); return; }
      await busy($('dream-run-btn'), 'Adding', async () => {
        try {
          const added = await this.trove.add({ title: title.value.trim() || `Notes from ${day(new Date().toISOString())}`, area: where, text: notes });
          this.noteArea = where;
          $('dream-ns-input').value = title.value = text.value = '';
          this.renderAll();
          this.noteSays('');
          const out = $('dream-last-output');
          out.innerHTML = added.length
            ? `<h3>Added ${memories(added.length)} to ${esc(where)}</h3><ul class="rows">${added.map((m) => `<li><button type="button" data-open="${esc(m.id)}"><b>${esc(m.title)}</b><span class="what">${esc(kindName(m))}</span></button></li>`).join('')}</ul>`
            : `<h3>The notes are saved</h3><p class="text">Trove didn’t find a memory in them. Short, complete sentences work best.</p>`;
          out.querySelectorAll('[data-open]').forEach((btn) => btn.addEventListener('click', () => this.open(btn.dataset.open, 'list')));
          out.scrollIntoView({ block: 'nearest' });
        } catch (err) {
          this.noteSays(err.message);
        }
      });
    });
  }

  noteSays(problem) {
    $('dream-problem').textContent = problem;
    $('dream-problem').hidden = !problem;
  }

  renderOffers() {
    const box = $('dream-pending-list');
    const waiting = this.trove.snapshot().pendingDerivations;
    const byId = new Map(this.items().map((x) => [x.id, x]));
    $('count-dream').innerHTML = waiting.length ? `${waiting.length}<span class="vh"> waiting for your yes</span>` : '';
    box.innerHTML = waiting.length
      ? waiting.map((d) => {
        const from = (d.sourceIds || []).map((id) => byId.get(id)?.title).filter(Boolean);
        return `<li><b>${esc(d.title)}</b><p>${esc(d.rationale)}</p>${from.length ? `<p class="fine">From ${from.slice(0, 2).map((t) => `“${esc(t)}”`).join(' and ')}${from.length > 2 ? ` and ${from.length - 2} more` : ''}</p>` : ''}<div class="row"><button type="button" class="btn" data-keep="${esc(d.id)}">Keep it</button><button type="button" class="btn" data-drop="${esc(d.id)}">Drop it</button></div></li>`;
      }).join('')
      : '<li class="none">Nothing is waiting. When Trove draws its own conclusion from your notes, it shows up here for you to keep or drop.</li>';
    box.querySelectorAll('[data-keep]').forEach((btn) => btn.addEventListener('click', () => this.change(() => this.trove.keep(btn.dataset.keep), 'Kept')));
    box.querySelectorAll('[data-drop]').forEach((btn) => btn.addEventListener('click', () => this.change(() => this.trove.drop(btn.dataset.drop), 'Dropped')));
  }

  /* Replace */

  bindReplace() {
    // A title that came from the old words follows the new ones, until someone writes their own
    $('supersede-title-input').addEventListener('input', () => { this.ownTitle = true; });
    $('supersede-content-input').addEventListener('input', (e) => { if (!this.ownTitle) $('supersede-title-input').value = titleFrom(e.target.value) || this.replacing.title; });
    $('supersede-form').addEventListener('submit', async (e) => {
      e.preventDefault();
      const says = (text) => { $('supersede-problem').textContent = text; $('supersede-problem').hidden = !text; };
      const content = $('supersede-content-input').value.trim();
      if (!content) { says('Write what’s true now.'); $('supersede-content-input').focus(); return; }
      if (content === this.replacing.content.trim()) { says('This is what it already says. Change it, or cancel.'); $('supersede-content-input').focus(); return; }
      await busy($('supersede-confirm-btn'), 'Replacing', async () => {
        try {
          const now = await this.trove.replace(this.replacing.id, { title: $('supersede-title-input').value.trim() || this.replacing.title, content, reason: $('supersede-reason-input').value.trim() });
          $('supersede-modal').close();
          this.list.id = now.id;
          this.renderAll();
          if (this.view === 'graph') this.canvas.selectNode(now.id);
          say('Replaced');
        } catch (err) { says(err.message); }
      });
    });
  }

  openReplace(item) {
    this.replacing = item;
    this.ownTitle = titleFrom(item.content).slice(0, 24).toLowerCase() !== item.title.slice(0, 24).toLowerCase();
    $('supersede-title-input').value = item.title;
    $('supersede-content-input').value = item.content;
    $('supersede-reason-input').value = '';
    $('supersede-problem').hidden = true;
    $('supersede-modal').showModal();
    $('supersede-content-input').focus();
    $('supersede-content-input').select();
  }
}

new TroveStudioApp().init();
