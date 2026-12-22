/**
 * The Studio's map: turns documents, memories and links into a layout, and draws it on a canvas.
 * Documents are rectangles. Memories are hexagons in the colour of their kind.
 */

export const MEMORY_CLASSES = {
  fact: { label: 'Fact', light: '#175cd4', night: '#6fa8ff', tintLight: '#eef4ff', tintNight: '#112140' },
  preference: { label: 'Preference', light: '#734fde', night: '#a98dff', tintLight: '#f3efff', tintNight: '#1d1636' },
  episode: { label: 'Episode', light: '#0f766e', night: '#5eead4', tintLight: '#ecfdf5', tintNight: '#0d2926' },
  decision: { label: 'Decision', light: '#b8126f', night: '#ff9fd2', tintLight: '#fdf0f7', tintNight: '#371527' },
  convention: { label: 'Convention', light: '#187a44', night: '#46c47e', tintLight: '#ecfaf2', tintNight: '#0e291b' },
  gotcha: { label: 'Gotcha', light: '#a8460b', night: '#ff9d5c', tintLight: '#fff1e6', tintNight: '#351c0c' },
  reference: { label: 'Reference', light: '#6f6410', night: '#ddcf62', tintLight: '#faf6da', tintNight: '#29260c' },
};

/** What a link says, in the words the Studio uses. */
const EDGE_WORDS = {
  updates: 'replaces', extends: 'adds to', derives: 'follows from', contradicts: 'disagrees with', references: 'mentions',
};

export const EDGE_TYPES = {
  updates: { label: 'Updates', light: '#b8126f', night: '#ff9fd2', dashed: false, arrow: true },
  extends: { label: 'Extends', light: '#187a44', night: '#46c47e', dashed: false, arrow: true },
  derives: { label: 'Derives', light: '#734fde', night: '#a98dff', dashed: true, arrow: true },
  contradicts: { label: 'Contradicts', light: '#a8460b', night: '#ff9d5c', dashed: true, arrow: true },
  references: { label: 'References', light: '#5a665f', night: '#9aa8a0', dashed: false, arrow: false },
};

function hashString(str) {
  let h = 2166136261;
  for (let i = 0; i < str.length; i++) {
    h ^= str.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0) / 4294967295;
}

/**
 * Normalizes documents, memories, and edges into a graph model.
 * Documents -> kind: 'document', shape: 'rect'
 * Memories  -> kind: 'memory',   shape: 'hex'
 */
export function buildMemoryGraph(data = {}, options = {}) {
  const {
    edgeTypes = null,
    classes = null,
    showSuperseded = true,
    showForgotten = false,
    namespace = 'all',
  } = options;

  const docs = Array.isArray(data.documents) ? data.documents : [];
  const memories = Array.isArray(data.memories) ? data.memories : [];
  const rawEdges = Array.isArray(data.edges) ? data.edges : [];

  const supersededTargets = new Set(
    rawEdges.filter((e) => e.type === 'updates').map((e) => e.target)
  );

  const nodes = [];
  const nodeMap = new Map();

  for (const doc of docs) {
    if (namespace !== 'all' && doc.namespace && doc.namespace !== namespace) continue;
    const node = {
      id: doc.id,
      kind: 'document',
      shape: 'rect',
      memoryClass: 'reference',
      title: doc.title || doc.id,
      content: doc.content || doc.summary || '',
      summary: doc.summary || '',
      namespace: doc.namespace || 'core',
      sourceType: doc.sourceType || 'markdown',
      status: doc.status || 'active',
      superseded: false,
      forgotten: Boolean(doc.forgotten),
      createdAt: doc.createdAt || '',
      radius: 50,
      width: 100,
      height: 66,
      raw: doc,
    };
    if (node.forgotten && !showForgotten) continue;
    nodes.push(node);
    nodeMap.set(node.id, node);
  }

  for (const mem of memories) {
    if (namespace !== 'all' && mem.namespace && mem.namespace !== namespace) continue;
    const cls = MEMORY_CLASSES[mem.memoryClass] ? mem.memoryClass : 'fact';
    if (classes && !classes.includes(cls)) continue;
    const isSuperseded = mem.status === 'superseded' || supersededTargets.has(mem.id);
    const isForgotten = mem.status === 'forgotten' || Boolean(mem.forgotten);
    if (isSuperseded && !showSuperseded) continue;
    if (isForgotten && !showForgotten) continue;

    const node = {
      id: mem.id,
      kind: 'memory',
      shape: 'hex',
      memoryClass: cls,
      title: mem.title || (mem.content || '').slice(0, 44),
      content: mem.content || '',
      namespace: mem.namespace || 'core',
      status: isForgotten ? 'forgotten' : isSuperseded ? 'superseded' : (mem.status || 'active'),
      superseded: isSuperseded,
      forgotten: isForgotten,
      confidence: mem.confidence ?? 0.9,
      version: mem.version ?? 1,
      createdAt: mem.createdAt || '',
      tags: mem.tags || [],
      radius: 50,
      raw: mem,
    };
    nodes.push(node);
    nodeMap.set(node.id, node);
  }

  const edges = [];
  for (const e of rawEdges) {
    const type = EDGE_TYPES[e.type] ? e.type : 'references';
    if (edgeTypes && !edgeTypes.includes(type)) continue;
    if (!nodeMap.has(e.source) || !nodeMap.has(e.target)) continue;
    edges.push({
      id: e.id || `${e.source}->${e.target}:${type}`,
      source: e.source,
      target: e.target,
      type,
      label: e.label || EDGE_TYPES[type].label,
      weight: e.weight ?? 1,
    });
  }

  // One group for each project area
  const clusterMap = new Map();
  for (const n of nodes) {
    const key = n.namespace || 'core';
    if (!clusterMap.has(key)) clusterMap.set(key, []);
    clusterMap.get(key).push(n.id);
  }

  return {
    nodes,
    edges,
    nodeMap,
    clusters: Array.from(clusterMap.entries()).map(([id, memberIds]) => ({ id, memberIds })),
  };
}

/** A title on at most two lines, broken between words. `fits` says whether a line has room. */
function twoLines(title, fits) {
  const rows = [''];
  for (const word of title.split(/\s+/)) {
    const last = rows[rows.length - 1];
    if (!last || fits(`${last} ${word}`)) rows[rows.length - 1] = last ? `${last} ${word}` : word;
    else if (rows.length < 2) rows.push(word);
    else {
      const words = last.split(' ');
      while (words.length > 1 && !fits(`${words.join(' ')}…`)) words.pop();
      rows[1] = `${words.join(' ').replace(/[\s,.;:]+$/, '')}…`;
      break;
    }
  }
  return rows;
}

/** Room each item gets on the map: its shape, and two lines of title below it. */
const CELL = { w: 178, h: 158 };
/** Space inside an area's edge, and above its first row for its name. */
const INSET = { x: 22, top: 50, bottom: 16 };
/** Space between two areas. */
const GAP = 18;

/** Honeycomb places for `count` items in `cols` columns. Every second row moves half a step right. */
function honeycomb(count, cols) {
  const rows = Math.ceil(count / cols);
  const shift = rows > 1 && cols > 1 ? CELL.w / 2 : 0;
  const cells = [];
  for (let row = 0; row < rows; row++) {
    for (let col = 0; col < cols; col++) cells.push({ x: (col + 0.5) * CELL.w + (row % 2 ? shift : 0), y: (row + 0.5) * CELL.h });
  }
  return { cells, w: cols * CELL.w + shift, h: rows * CELL.h };
}

/** Linked items first and next to each other, so the swaps below start from something sensible. */
function byLinks(nodes, near) {
  const inArea = new Set(nodes.map((n) => n.id));
  const order = [];
  const seen = new Set();
  const starts = [...nodes].sort((a, b) => near.get(b.id).length - near.get(a.id).length || hashString(a.id) - hashString(b.id));
  for (const start of starts) {
    const queue = [start.id];
    while (queue.length) {
      const id = queue.shift();
      if (seen.has(id) || !inArea.has(id)) continue;
      seen.add(id);
      order.push(id);
      queue.push(...near.get(id));
    }
  }
  return order;
}

/**
 * Lays the map out: one box for each area, and a honeycomb inside it, with linked items close together.
 * The same memories always give the same map, and no two items or titles overlap.
 */
export function layoutMemoryGraph(graph, options = {}) {
  const width = options.width ?? 1000;
  const height = options.height ?? 680;
  const maxWidth = options.maxWidth ?? Infinity;

  const near = new Map(graph.nodes.map((n) => [n.id, []]));
  for (const e of graph.edges) {
    near.get(e.source)?.push(e.target);
    near.get(e.target)?.push(e.source);
  }

  // Try several shapes for the areas and keep the one that fills the screen best
  const areas = [...graph.clusters].sort((a, b) => b.memberIds.length - a.memberIds.length || (a.id < b.id ? -1 : 1));
  const total = areas.reduce((sum, a) => sum + a.memberIds.length, 0);
  const place = (wide, perRow) => {
    const shelves = [];
    let shelf = null;
    for (const area of areas) {
      const n = area.memberIds.length;
      const most = Math.max(1, Math.floor((Math.min(maxWidth, 1e6) - INSET.x * 2) / CELL.w - 0.5));
      const cols = Math.max(1, Math.min(n, most, Math.round(Math.sqrt(n * wide))));
      const comb = honeycomb(n, cols);
      const box = { id: area.id, area, comb, w: comb.w + INSET.x * 2, h: comb.h + INSET.top + INSET.bottom };
      if (!shelf || shelf.w + GAP + box.w > perRow) shelves.push((shelf = { boxes: [], w: -GAP, h: 0 }));
      shelf.boxes.push(box);
      shelf.w += GAP + box.w;
      shelf.h = Math.max(shelf.h, box.h);
    }
    const w = Math.max(0, ...shelves.map((s) => s.w));
    const h = shelves.reduce((sum, s) => sum + s.h + GAP, -GAP);
    return { shelves, w, h, zoom: w > maxWidth ? 0 : Math.min(width / w, height / h) };
  };
  let best = null;
  const side = Math.sqrt(Math.max(1, total) * CELL.w * CELL.h * 1.5 * (width / height));
  for (const wide of [0.4, 0.7, 1, 1.5, 2.2, 3.2, 5, 9]) {
    for (const k of [0.5, 0.65, 0.8, 0.95, 1.1, 1.3, 1.6, 2]) {
      const perRow = Math.min(maxWidth, side * k);
      const tried = place(wide, perRow);
      if (!best || tried.zoom > best.zoom + 1e-6) best = tried;
    }
  }
  if (!best.zoom) best = place(0.01, maxWidth);

  const spots = new Map();
  const clusters = [];
  let top = 0;
  for (const shelf of best.shelves) {
    // Every row of areas is stretched to the same width, so the map has straight edges
    const extra = (best.w - shelf.w) / shelf.boxes.length;
    let left = 0;
    for (const box of shelf.boxes) {
      const w = box.w + extra;
      const members = box.area.memberIds;
      clusters.push({ id: box.id, memberIds: members, x: left, y: top, w, h: shelf.h });
      const dx = left + (w - box.comb.w) / 2;
      const dy = top + INSET.top;
      box.cells = box.comb.cells.map((c) => ({ x: c.x + dx, y: c.y + dy }));
      byLinks(members.map((id) => graph.nodeMap.get(id)), near).forEach((id, i) => spots.set(id, box.cells[i]));
      left += w + GAP;
    }
    top += shelf.h + GAP;
  }

  // Swap items inside an area while that makes the links shorter. Large areas only look at places close by.
  const cost = (id, spot, skip) => near.get(id).reduce((sum, other) => {
    const o = other === skip ? null : spots.get(other);
    return o ? sum + Math.hypot(o.x - spot.x, (o.y - spot.y) * 1.15) : sum;
  }, 0);
  for (const shelf of best.shelves) {
    for (const box of shelf.boxes) {
      const { cells } = box;
      const who = cells.map((c) => box.area.memberIds.find((id) => spots.get(id) === c) ?? null);
      const reach = cells.length > 120 ? 24 : cells.length;
      for (let pass = 0; pass < (cells.length > 400 ? 2 : 10); pass++) {
        let moved = false;
        for (let i = 0; i < cells.length; i++) {
          for (let j = i + 1; j < Math.min(cells.length, i + reach); j++) {
            const [a, b] = [who[i], who[j]];
            if (!a && !b) continue;
            const now = (a ? cost(a, cells[i], b) : 0) + (b ? cost(b, cells[j], a) : 0);
            const then = (a ? cost(a, cells[j], b) : 0) + (b ? cost(b, cells[i], a) : 0);
            if (then < now - 0.5) {
              who[i] = b;
              who[j] = a;
              if (a) spots.set(a, cells[j]);
              if (b) spots.set(b, cells[i]);
              moved = true;
            }
          }
        }
        if (!moved) break;
      }
    }
  }

  const nodes = graph.nodes.map((n) => ({ ...n, x: spots.get(n.id).x, y: spots.get(n.id).y - 22 }));
  return { ...graph, nodes, nodeMap: new Map(nodes.map((n) => [n.id, n])), edges: graph.edges.map((e) => ({ ...e })), clusters, width: best.w, height: Math.max(0, top - GAP) };
}

/**
 * Computes parents, children, siblings, and supersession revision chain for a node.
 */
export function getNodeLineage(graph, nodeId) {
  const node = graph.nodeMap?.get(nodeId) || graph.nodes.find((n) => n.id === nodeId) || null;
  if (!node) {
    return {
      node: null,
      parents: [],
      children: [],
      siblings: [],
      incomingEdges: [],
      outgoingEdges: [],
      revisionChain: [],
    };
  }

  const incomingEdges = graph.edges.filter((e) => e.target === nodeId);
  const outgoingEdges = graph.edges.filter((e) => e.source === nodeId);

  const parentIds = new Set(incomingEdges.map((e) => e.source));
  const childIds = new Set(outgoingEdges.map((e) => e.target));

  // Siblings share a common parent (e.g., extracted from the same document or parent memory)
  const siblingIds = new Set();
  for (const pid of parentIds) {
    for (const e of graph.edges) {
      if (e.source === pid && e.target !== nodeId && !parentIds.has(e.target) && !childIds.has(e.target)) {
        siblingIds.add(e.target);
      }
    }
  }

  // Revision chain via 'updates' edges (newest -> oldest)
  const revisionChain = [];
  const visited = new Set();
  // Walk upward to newest version
  let head = nodeId;
  while (true) {
    const newer = graph.edges.find((e) => e.type === 'updates' && e.target === head);
    if (!newer || visited.has(newer.source)) break;
    visited.add(head);
    head = newer.source;
  }
  visited.clear();
  let cur = head;
  while (cur && !visited.has(cur)) {
    visited.add(cur);
    const n = graph.nodeMap.get(cur);
    if (n) revisionChain.push(n);
    const older = graph.edges.find((e) => e.type === 'updates' && e.source === cur);
    cur = older ? older.target : null;
  }

  return {
    node,
    parents: Array.from(parentIds).map((id) => graph.nodeMap.get(id)).filter(Boolean),
    children: Array.from(childIds).map((id) => graph.nodeMap.get(id)).filter(Boolean),
    siblings: Array.from(siblingIds).map((id) => graph.nodeMap.get(id)).filter(Boolean),
    incomingEdges,
    outgoingEdges,
    revisionChain,
  };
}

const MIN_ZOOM = 0.03;
const MAX_ZOOM = 2.6;
/** The smallest zoom at which titles can be read. The map opens at this or closer. */
const READABLE = 0.78;
/** With more items than this, the map opens as an overview. */
const MANY = 60;
const clampZoom = (z) => Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, z));

const LOOK = {
  light: { page: '#fef6f9', dot: 'rgba(16,52,34,0.10)', area: '#fbeaf2', name: '#4a5f54', ink: '#062919', pick: '#b8126f', halo: '#f5cfe1', card: '#ffffff', back: '#fce1ec', edge: 'rgba(16,52,34,0.34)', lines: 'rgba(16,52,34,0.35)' },
  night: { page: '#04170d', dot: 'rgba(255,255,255,0.10)', area: '#0e2017', name: '#b3bdb7', ink: '#f7e6ec', pick: '#ff9fd2', halo: '#43202f', card: '#113323', back: '#092417', edge: 'rgba(255,255,255,0.40)', lines: 'rgba(255,255,255,0.45)' },
};

/** Draws the map, and lets people move around it with a mouse, a finger or the keyboard. */
export class MemoryGraphCanvas {
  constructor(canvas, options = {}) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.onSelect = options.onSelect || (() => {});
    this.onOpen = options.onOpen || (() => {});
    this.graph = { nodes: [], edges: [], nodeMap: new Map(), clusters: [], width: 0, height: 0 };
    this.found = null; // ids that match the search box, or null when it is empty
    this.top = 0; // height the buttons take at the top of the map

    this.width = 800;
    this.height = 600;
    this.dpr = 1;
    this.camera = { x: 0, y: 0, zoom: 1 };
    this.selectedId = null;
    this.hoveredId = null;
    this.draggingNode = null;
    this.pointers = new Map();
    this.pointerMoved = false;

    this.canvas.setAttribute('tabindex', '0');
    this.canvas.setAttribute('role', 'application');
    this._bindEvents();
    this._mo = new MutationObserver(() => this.render());
    this._mo.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
    this._ro = new ResizeObserver(() => this.resize());
    this._ro.observe(this.canvas);
    document.fonts?.ready.then(() => this.render());
    this.resize();
  }

  _bindEvents() {
    const cursor = (name) => { this.canvas.style.cursor = name; };
    this._onPointerDown = (e) => {
      this.canvas.focus({ preventScroll: true });
      this.canvas.setPointerCapture?.(e.pointerId);
      this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (this.pointers.size === 1) {
        this.pointerMoved = false;
        this.start = { x: e.clientX, y: e.clientY };
        const pt = this._clientToWorld(e.clientX, e.clientY);
        // A finger moves the map. A mouse can also move one item.
        this.draggingNode = e.pointerType === 'touch' ? null : this._hitTest(pt.x, pt.y);
        cursor('grabbing');
      } else {
        this.draggingNode = null;
        this.pointerMoved = true;
      }
    };

    this._onPointerMove = (e) => {
      const last = this.pointers.get(e.pointerId);
      if (!last) {
        const pt = this._clientToWorld(e.clientX, e.clientY);
        const id = this._hitTest(pt.x, pt.y)?.id ?? null;
        if (id !== this.hoveredId) {
          this.hoveredId = id;
          cursor(id ? 'pointer' : 'grab');
          this.render();
        }
        return;
      }
      if (Math.hypot(e.clientX - this.start.x, e.clientY - this.start.y) > 4) this.pointerMoved = true;
      if (!this.pointerMoved) return;
      const dx = e.clientX - last.x;
      const dy = e.clientY - last.y;
      if (this.pointers.size === 2) {
        // Two fingers: zoom by how far apart they are, around the point between them
        const other = [...this.pointers].find(([id]) => id !== e.pointerId)[1];
        const before = Math.hypot(last.x - other.x, last.y - other.y) || 1;
        const after = Math.hypot(e.clientX - other.x, e.clientY - other.y) || 1;
        this._pan(dx / 2, dy / 2);
        this._zoomAt((e.clientX + other.x) / 2, (e.clientY + other.y) / 2, after / before);
      } else if (this.draggingNode) {
        this.draggingNode.x += dx / this.camera.zoom;
        this.draggingNode.y += dy / this.camera.zoom;
      } else {
        this._pan(dx, dy);
      }
      this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      this.render();
    };

    this._onPointerUp = (e) => {
      if (!this.pointers.delete(e.pointerId)) return;
      if (!this.pointerMoved && e.type === 'pointerup') {
        const pt = this._clientToWorld(e.clientX, e.clientY);
        this.selectNode(this._hitTest(pt.x, pt.y)?.id ?? null, { move: false });
      }
      if (!this.pointers.size) this.draggingNode = null;
      cursor(this.hoveredId ? 'pointer' : 'grab');
    };

    this._onPointerLeave = () => {
      if (!this.hoveredId || this.pointers.size) return;
      this.hoveredId = null;
      this.render();
    };

    this._onWheel = (e) => {
      e.preventDefault();
      // Lines or pages, from an ordinary wheel, are turned into pixels first
      const step = e.deltaY * (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 400 : 1);
      this._zoomAt(e.clientX, e.clientY, Math.exp(-Math.max(-120, Math.min(120, step)) * (e.ctrlKey ? 0.01 : 0.0022)));
      this.render();
    };

    const ARROWS = { ArrowRight: [1, 0], ArrowLeft: [-1, 0], ArrowDown: [0, 1], ArrowUp: [0, -1] };
    this._onKeyDown = (e) => {
      if (!this.graph.nodes.length || e.metaKey || e.ctrlKey || e.altKey) return;
      if (ARROWS[e.key]) this._step(...ARROWS[e.key]);
      else if (e.key === 'f' || e.key === 'F') this.fitToView();
      else if (e.key === '+' || e.key === '=') this.zoomBy(1.2);
      else if (e.key === '-') this.zoomBy(1 / 1.2);
      else if (e.key === 'Escape' && this.selectedId) this.selectNode(null);
      else if (e.key === 'Enter' && this.selectedId) this.onOpen(this.graph.nodeMap.get(this.selectedId));
      else return;
      e.preventDefault();
    };

    this._events = { pointerdown: this._onPointerDown, pointermove: this._onPointerMove, pointerup: this._onPointerUp, pointercancel: this._onPointerUp, pointerleave: this._onPointerLeave, wheel: this._onWheel, keydown: this._onKeyDown };
    for (const [name, run] of Object.entries(this._events)) this.canvas.addEventListener(name, run, { passive: false });
  }

  /** The closest item in the direction of an arrow key. */
  _step(dx, dy) {
    const from = this.graph.nodeMap.get(this.selectedId);
    if (!from) { this.selectNode(this.graph.nodes.reduce((a, b) => (b.y * 4 + b.x < a.y * 4 + a.x ? b : a)).id); return; }
    let best = null;
    let least = Infinity;
    for (const n of this.graph.nodes) {
      const along = (n.x - from.x) * dx + (n.y - from.y) * dy;
      const across = Math.abs((n.x - from.x) * dy) + Math.abs((n.y - from.y) * dx);
      if (along > 8 && along + across * 2 < least) { best = n; least = along + across * 2; }
    }
    if (best) this.selectNode(best.id);
  }

  resize() {
    const rect = this.canvas.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const first = !this.sized;
    const [w, h] = [this.width, this.height];
    this.width = Math.floor(rect.width);
    this.height = Math.floor(rect.height);
    this.dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.canvas.width = Math.floor(this.width * this.dpr);
    this.canvas.height = Math.floor(this.height * this.dpr);
    this.sized = true;
    // A new size gets a new layout, unless someone has already moved around and the width is the same
    if (this.source && (first || this.width !== w || (this.height !== h && !this.moved))) this.setGraph(this.source, { relayout: true, show: this.show });
    else this.render();
  }

  /** Shows a graph. Items keep their places unless items or links were added or removed. */
  setGraph(source, { fit = true, relayout = false, show = () => true } = {}) {
    this.source = source;
    this.show = show;
    const key = [...source.nodes.map((n) => n.id), '|', ...source.edges.map((e) => e.id)].join();
    if (relayout || key !== this.key) {
      // Up to MANY items the map is as wide as the screen at a readable size, so it only moves up and down. A larger one has the screen's shape.
      const maxWidth = source.nodes.length > MANY ? Infinity : (this.width - 20) / READABLE;
      this.laid = layoutMemoryGraph(source, { width: this.width - 24, height: Math.max(200, this.height - this.top - 24), maxWidth });
      this.key = key;
      fit = true;
    } else {
      // The same items: take their new details, keep where they are
      this.laid.nodes = source.nodes.map((n) => { const old = this.laid.nodeMap.get(n.id); return { ...n, x: old.x, y: old.y }; });
      this.laid.nodeMap = new Map(this.laid.nodes.map((n) => [n.id, n]));
      this.laid.edges = source.edges;
    }
    const nodes = this.laid.nodes.filter(show);
    const nodeMap = new Map(nodes.map((n) => [n.id, n]));
    this.graph = { ...this.laid, nodes, nodeMap, edges: this.laid.edges.filter((e) => nodeMap.has(e.source) && nodeMap.has(e.target) && show(e)) };
    if (!nodeMap.has(this.selectedId)) this.selectedId = null;
    if (!nodeMap.has(this.hoveredId)) this.hoveredId = null;
    if (fit) this.openView();
    else this.render();
  }

  /** Marks the items a search found. The others fade. If none of them is on the screen, the map goes to the first. */
  setFound(ids) {
    this.found = ids;
    const onScreen = (n) => { const x = (n.x + this.camera.x) * this.camera.zoom; const y = (n.y + this.camera.y) * this.camera.zoom; return x > 0 && x < this.width && y > this.top && y < this.height; };
    const nodes = ids ? [...ids].map((id) => this.graph.nodeMap.get(id)) : [];
    if (nodes.length && !nodes.some(onScreen)) this._bringIntoView(nodes[0]);
    this.render();
  }

  selectNode(id, { move = true, quiet = false } = {}) {
    const node = this.graph.nodeMap.get(id) || null;
    this.selectedId = node?.id ?? null;
    if (node) this.moved = true;
    if (node && move) this._bringIntoView(node);
    this.render();
    if (!quiet) this.onSelect(node);
  }

  _pan(dx, dy) {
    this.moved = true;
    this.camera.x += dx / this.camera.zoom;
    this.camera.y += dy / this.camera.zoom;
  }

  _zoomAt(clientX, clientY, factor) {
    this.moved = true;
    const before = this._clientToWorld(clientX, clientY);
    this.camera.zoom = clampZoom(this.camera.zoom * factor);
    const after = this._clientToWorld(clientX, clientY);
    this.camera.x += after.x - before.x;
    this.camera.y += after.y - before.y;
  }

  zoomBy(factor) {
    const rect = this.canvas.getBoundingClientRect();
    this._zoomAt(rect.left + this.width / 2, rect.top + (this.height + this.top) / 2, factor);
    this.render();
  }

  /** Moves the map only when the picked item is off the screen or under the buttons. */
  _bringIntoView(node) {
    if (this.camera.zoom < READABLE) this.camera.zoom = READABLE;
    const z = this.camera.zoom;
    const sx = (node.x + this.camera.x) * z;
    const sy = (node.y + this.camera.y) * z;
    const pad = 80 * z;
    if (sx < pad || sx > this.width - pad) this.camera.x = this.width / 2 / z - node.x;
    if (sy < this.top + pad || sy > this.height - pad - 20) this.camera.y = (this.height + this.top) / 2 / z - node.y;
  }

  /** The whole map when its titles can be read at that size, or when it is very large. Otherwise its top, as wide as the screen. */
  openView() {
    this.moved = false;
    if (this._fitZoom() >= READABLE || !this.graph.nodes.length || this.laid.nodes.length > MANY) { this.fitToView(); return; }
    const zoom = Math.max(READABLE, Math.min(1, (this.width - 20) / this.graph.width));
    this.camera = { zoom, x: Math.max(10 / zoom, (this.width / zoom - this.graph.width) / 2), y: (this.top + 10) / zoom };
    this.render();
  }

  _fitZoom() {
    return Math.min(1.3, (this.width - 24) / (this.graph.width || 1), (this.height - this.top - 24) / (this.graph.height || 1));
  }

  fitToView() {
    const zoom = this.graph.nodes.length ? clampZoom(this._fitZoom()) : 1;
    this.camera = { zoom, x: this.width / 2 / zoom - this.graph.width / 2, y: (this.height + this.top) / 2 / zoom - this.graph.height / 2 };
    this.render();
  }

  _clientToWorld(clientX, clientY) {
    const rect = this.canvas.getBoundingClientRect();
    return { x: (clientX - rect.left) / this.camera.zoom - this.camera.x, y: (clientY - rect.top) / this.camera.zoom - this.camera.y };
  }

  _hitTest(x, y) {
    const { nodes } = this.graph;
    for (let i = nodes.length - 1; i >= 0; i--) {
      const n = nodes[i];
      // The title counts as part of the item
      if (Math.abs(x - n.x) <= CELL.w / 2 - 6 && y > n.y + n.radius && y < n.y + n.radius + 46) return n;
      if (n.shape === 'rect' ? Math.abs(x - n.x) <= n.width / 2 + 4 && Math.abs(y - n.y) <= n.height / 2 + 6 : Math.hypot(x - n.x, y - n.y) <= n.radius + 4) return n;
    }
    return null;
  }

  _hexagon(ctx, cx, cy, r) {
    ctx.beginPath();
    for (let i = 0; i < 6; i++) {
      const a = (Math.PI / 3) * i - Math.PI / 6;
      ctx[i ? 'lineTo' : 'moveTo'](cx + r * Math.cos(a), cy + r * Math.sin(a));
    }
    ctx.closePath();
  }

  render() {
    const ctx = this.ctx;
    if (!ctx || !this.sized) return;
    const night = document.documentElement.classList.contains('is-night');
    const look = night ? LOOK.night : LOOK.light;
    const { zoom } = this.camera;
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    ctx.globalAlpha = 1;
    ctx.fillStyle = look.page;
    ctx.fillRect(0, 0, this.width, this.height);

    // A faint grid of dots, so moving the map can be seen
    const gap = 28 * zoom * 2 ** Math.ceil(Math.log2(18 / (28 * zoom)) > 0 ? Math.ceil(Math.log2(18 / (28 * zoom))) : 0);
    ctx.fillStyle = look.dot;
    for (let x = ((this.camera.x * zoom) % gap + gap) % gap; x < this.width; x += gap) {
      for (let y = ((this.camera.y * zoom) % gap + gap) % gap; y < this.height; y += gap) ctx.fillRect(x, y, 1.35, 1.35);
    }

    ctx.scale(zoom, zoom);
    ctx.translate(this.camera.x, this.camera.y);
    const seen = { l: -this.camera.x - CELL.w, t: -this.camera.y - CELL.h, r: this.width / zoom - this.camera.x + CELL.w, b: this.height / zoom - this.camera.y + CELL.h };
    const inView = (n) => n.x > seen.l && n.x < seen.r && n.y > seen.t && n.y < seen.b;
    /** Text keeps its size on the screen when the map gets smaller, up to the room it has. */
    const px = (size, most) => Math.min(most, Math.max(size, size / zoom));

    ctx.textBaseline = 'alphabetic';
    ctx.textAlign = 'left';
    for (const area of this.graph.clusters) {
      ctx.fillStyle = look.area;
      ctx.beginPath();
      ctx.roundRect(area.x, area.y, area.w, area.h, 20);
      ctx.fill();
      if (zoom < 0.45) continue; // from far away the names go on top, below
      ctx.fillStyle = look.name;
      ctx.font = `600 ${px(17, 36)}px "Ysabeau", sans-serif`;
      ctx.fillText(area.id, area.x + INSET.x, area.y + Math.max(31, px(17, 36) + 6), area.w - INSET.x * 2);
    }

    const active = this.hoveredId || this.selectedId;
    const near = new Set([active]);
    if (active) for (const e of this.graph.edges) { if (e.source === active) near.add(e.target); if (e.target === active) near.add(e.source); }
    const lit = (id) => (this.found ? this.found.has(id) || id === active : !active || near.has(id));

    const words = [];
    for (const e of [...this.graph.edges].sort((a, b) => (a.source === active || a.target === active) - (b.source === active || b.target === active))) {
      const s = this.graph.nodeMap.get(e.source);
      const t = this.graph.nodeMap.get(e.target);
      if (!inView(s) && !inView(t)) continue;
      const spec = EDGE_TYPES[e.type] || EDGE_TYPES.references;
      const strong = active && (e.source === active || e.target === active);
      const dx = t.x - s.x;
      const dy = t.y - s.y;
      const dist = Math.hypot(dx, dy) || 1;
      const bend = Math.min(38, dist * 0.14);
      let cx = (s.x + t.x) / 2 - (dy / dist) * bend;
      let cy = (s.y + t.y) / 2 + (dx / dist) * bend;
      if (Math.abs(dy) > 70 && Math.abs(dy) < CELL.h * 1.4 && Math.abs(dx) < CELL.w * 0.75) {
        // One sits right above the other, with its title in between: go around the title
        const [up, low] = dy > 0 ? [s, t] : [t, s];
        const across = low.x - up.x;
        [cx, cy] = Math.abs(across) < 20 ? [up.x + 172, (up.y + low.y) / 2] : [low.x + Math.sign(across) * 16, up.y + 10];
      }
      // Both ends stop at the edge of the shape, along the way the curve arrives
      const rim = (n, gapSize) => {
        const a = Math.atan2(cy - n.y, cx - n.x);
        const side = ((a + Math.PI / 6) % (Math.PI / 3) + Math.PI / 3) % (Math.PI / 3) - Math.PI / 6; // angle from the middle of the nearest side
        const r = n.shape === 'rect' ? Math.min(n.width / 2 / Math.max(0.01, Math.abs(Math.cos(a))), n.height / 2 / Math.max(0.01, Math.abs(Math.sin(a)))) : (n.radius * Math.cos(Math.PI / 6)) / Math.cos(side);
        return [n.x + Math.cos(a) * (r + gapSize), n.y + Math.sin(a) * (r + gapSize)];
      };
      const [sx, sy] = rim(s, 3);
      const [tx, ty] = rim(t, 6);
      const color = night ? spec.night : spec.light;
      ctx.globalAlpha = strong ? 1 : active || this.found ? 0.22 : 0.62;
      ctx.strokeStyle = color;
      ctx.lineWidth = strong ? 2.2 : 1.5;
      ctx.setLineDash(spec.dashed ? [6, 5] : []);
      ctx.beginPath();
      ctx.moveTo(sx, sy);
      ctx.quadraticCurveTo(cx, cy, tx, ty);
      ctx.stroke();
      ctx.setLineDash([]);
      if (spec.arrow) {
        const a = Math.atan2(ty - cy, tx - cx);
        ctx.fillStyle = color;
        ctx.beginPath();
        ctx.moveTo(tx, ty);
        ctx.lineTo(tx - 9 * Math.cos(a - 0.42), ty - 9 * Math.sin(a - 0.42));
        ctx.lineTo(tx - 9 * Math.cos(a + 0.42), ty - 9 * Math.sin(a + 0.42));
        ctx.fill();
      }
      if (strong && zoom > 0.5) words.push({ text: EDGE_WORDS[e.type], color, long: Math.hypot(tx - sx, ty - sy), at: (k) => [(1 - k) ** 2 * sx + 2 * k * (1 - k) * cx + k * k * tx, (1 - k) ** 2 * sy + 2 * k * (1 - k) * cy + k * k * ty] });
    }

    ctx.textAlign = 'center';
    for (const n of this.graph.nodes) {
      if (!inView(n)) continue;
      const picked = n.id === this.selectedId;
      const hover = n.id === this.hoveredId;
      const fade = (lit(n.id) ? 1 : 0.55) * (n.superseded || n.forgotten ? 0.72 : 1);
      ctx.globalAlpha = fade;
      const cls = MEMORY_CLASSES[n.memoryClass] || MEMORY_CLASSES.fact;
      if (picked || hover) {
        ctx.fillStyle = look.halo;
        ctx.beginPath();
        ctx.arc(n.x, n.y, n.radius + 12, 0, Math.PI * 2);
        ctx.fill();
      }
      if (n.shape === 'rect') {
        const x = n.x - n.width / 2;
        const y = n.y - n.height / 2;
        ctx.lineWidth = 1.4;
        ctx.strokeStyle = look.edge;
        ctx.fillStyle = look.back;
        ctx.beginPath(); ctx.roundRect(x + 5, y - 5, n.width, n.height, 9); ctx.fill(); ctx.stroke();
        ctx.fillStyle = look.card;
        ctx.strokeStyle = picked || hover ? look.pick : look.edge;
        ctx.lineWidth = picked ? 2.8 : 1.4;
        ctx.beginPath(); ctx.roundRect(x, y, n.width, n.height, 9); ctx.fill(); ctx.stroke();
        ctx.strokeStyle = look.lines;
        ctx.lineWidth = 1.8;
        ctx.beginPath();
        [20, 33, 46].forEach((at, i) => { ctx.moveTo(x + 14, y + at); ctx.lineTo(x + n.width - [20, 14, 34][i], y + at); });
        ctx.stroke();
      } else {
        const color = night ? cls.night : cls.light;
        this._hexagon(ctx, n.x, n.y, n.radius);
        if (zoom < 0.5) {
          // Too small for an outline and a word, so the colour of its kind fills it
          ctx.globalAlpha = lit(n.id) ? 0.85 : 0.2;
          ctx.fillStyle = color;
          ctx.fill();
          continue;
        }
        ctx.fillStyle = look.page;
        ctx.fill();
        ctx.fillStyle = night ? cls.tintNight : cls.tintLight;
        ctx.fill();
        ctx.lineWidth = picked ? 3.2 : 1.8;
        ctx.setLineDash(n.superseded || n.forgotten ? [5, 4] : []);
        ctx.strokeStyle = color;
        ctx.stroke();
        ctx.setLineDash([]);
        // What kind it is, in full, as long as it can be read
        if (zoom > 0.6) {
          ctx.font = `640 ${px(14.5, 16)}px "Ysabeau", sans-serif`;
          ctx.textBaseline = 'middle';
          ctx.fillStyle = color;
          ctx.fillText(cls.label, n.x, n.y, n.radius * 1.62);
        }
      }
    }

    if (zoom < 0.45) {
      ctx.textAlign = 'left';
      ctx.textBaseline = 'middle';
      for (const area of this.graph.clusters) {
        const size = Math.min(17 / zoom, area.w / Math.max(3, area.id.length) * 1.6);
        ctx.font = `640 ${size}px "Ysabeau", sans-serif`;
        const w = Math.min(area.w, ctx.measureText(area.id).width + size);
        ctx.globalAlpha = 1;
        ctx.fillStyle = look.page;
        ctx.beginPath(); ctx.roundRect(area.x + size * 0.3, area.y + size * 0.3, w, size * 1.5, size * 0.4); ctx.fill();
        ctx.fillStyle = look.ink;
        ctx.fillText(area.id, area.x + size * 0.8, area.y + size * 1.08, w - size);
      }
      ctx.textAlign = 'center';
    }

    // Titles. When the map is far away only the picked and found ones stay, and they get larger.
    const taken = [];
    const clear = (box) => !taken.some((o) => box.l < o.r && box.r > o.l && box.t < o.b && box.b > o.t);
    const far = zoom < 0.5;
    const order = far ? this.graph.nodes.filter((n) => n.id === active || this.found?.has(n.id)).sort((a, b) => (b.id === active) - (a.id === active)) : this.graph.nodes;
    ctx.textBaseline = 'top';
    for (const n of order) {
      if (!inView(n)) continue;
      const size = far ? 16 / zoom : px(16, 21);
      ctx.font = `${n.id === this.selectedId ? 700 : 600} ${size}px "Ysabeau", sans-serif`;
      const rows = twoLines(n.title, (text) => ctx.measureText(text).width <= (far ? size * 11 : CELL.w - 12));
      const rim = n.y + (n.height ? n.height / 2 : n.radius);
      const top = rim + (n.height ? 10 : 7);
      const line = size * 1.14;
      const half = Math.max(...rows.map((text) => ctx.measureText(text).width)) / 2 + 4;
      const box = { l: n.x - half, r: n.x + half, t: rim + 2, b: top + rows.length * line };
      if (far && !clear(box)) continue;
      taken.push(box);
      // A plate in the area's colour hides a line that runs behind the words
      ctx.globalAlpha = 1;
      ctx.fillStyle = look.area;
      rows.forEach((text, i) => { const w = ctx.measureText(text).width + 8; const y = i || n.id === active ? top + i * line - 2 : box.t; ctx.fillRect(n.x - w / 2, y, w, top + (i + 1) * line - y); });
      ctx.globalAlpha = lit(n.id) ? 1 : 0.62;
      ctx.fillStyle = look.ink;
      rows.forEach((text, i) => ctx.fillText(text, n.x, top + i * line));
    }

    // What the picked item's links say, where there is room for it
    ctx.globalAlpha = 1;
    ctx.textBaseline = 'middle';
    const size = px(15, 20);
    ctx.font = `640 ${size}px "Ysabeau", sans-serif`;
    for (const n of this.graph.nodes) taken.push({ l: n.x - n.radius, r: n.x + n.radius, t: n.y - (n.height ? n.height / 2 + 6 : n.radius), b: n.y + (n.height ? n.height / 2 : n.radius) });
    for (const word of words) {
      const half = ctx.measureText(word.text).width / 2 + 5;
      if (word.long < half * 2 + 40) continue; // the link itself has to stay visible
      for (const k of [0.5, 0.4, 0.6, 0.3, 0.7]) {
        const [x, y] = word.at(k);
        const box = { l: x - half, r: x + half, t: y - size * 0.7, b: y + size * 0.7 };
        if (!clear(box)) continue;
        taken.push(box);
        ctx.fillStyle = look.area;
        ctx.beginPath(); ctx.roundRect(box.l, box.t, half * 2, box.b - box.t, 6); ctx.fill();
        ctx.fillStyle = word.color;
        ctx.fillText(word.text, x, y);
        break;
      }
    }
  }

  destroy() {
    for (const [name, run] of Object.entries(this._events)) this.canvas.removeEventListener(name, run);
    this._mo.disconnect();
    this._ro.disconnect();
  }
}
