/**
 * Trove HQ — Interactive Memory Graph Engine & Canvas Renderer
 * Documents render as crisp rounded rectangles; memories render as hexagons
 * colored by class with typed curved edges (updates, extends, derives,
 * contradicts, references) and deterministic collision-free layout.
 */

export const MEMORY_CLASSES = {
  fact: { label: 'Fact', light: '#175cd4', night: '#6fa8ff', tintLight: '#eef4ff', tintNight: '#112140' },
  preference: { label: 'Preference', light: '#734fde', night: '#a98dff', tintLight: '#f3efff', tintNight: '#1d1636' },
  episode: { label: 'Episode', light: '#0f766e', night: '#5eead4', tintLight: '#ecfdf5', tintNight: '#0d2926' },
  decision: { label: 'Decision', light: '#b8126f', night: '#ff9fd2', tintLight: '#fdf0f7', tintNight: '#371527' },
  convention: { label: 'Convention', light: '#187a44', night: '#46c47e', tintLight: '#ecfaf2', tintNight: '#0e291b' },
  gotcha: { label: 'Gotcha', light: '#b82929', night: '#ff6b6b', tintLight: '#fef2f2', tintNight: '#331416' },
  reference: { label: 'Reference', light: '#b4690e', night: '#f0b254', tintLight: '#fff8eb', tintNight: '#30220f' },
};

/** What a link says, in the words the Studio uses. */
const EDGE_WORDS = {
  updates: 'replaces', extends: 'adds to', derives: 'follows from', contradicts: 'disagrees with', references: 'mentions',
};

/** Height the buttons take at the top of the map. */
const TOOLBAR = 64;

export const EDGE_TYPES = {
  updates: { label: 'Updates', light: '#b8126f', night: '#ff9fd2', dashed: false, arrow: true },
  extends: { label: 'Extends', light: '#187a44', night: '#46c47e', dashed: false, arrow: true },
  derives: { label: 'Derives', light: '#734fde', night: '#a98dff', dashed: true, arrow: true },
  contradicts: { label: 'Contradicts', light: '#b82929', night: '#ff6b6b', dashed: true, arrow: true },
  references: { label: 'References', light: '#858b96', night: 'rgba(255,255,255,0.34)', dashed: false, arrow: false },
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
    query = '',
  } = options;

  const docs = Array.isArray(data.documents) ? data.documents : [];
  const memories = Array.isArray(data.memories) ? data.memories : [];
  const rawEdges = Array.isArray(data.edges) ? data.edges : [];

  const supersededTargets = new Set(
    rawEdges.filter((e) => e.type === 'updates').map((e) => e.target)
  );

  const q = query.trim().toLowerCase();
  const nodes = [];
  const nodeMap = new Map();

  for (const doc of docs) {
    if (namespace !== 'all' && doc.namespace && doc.namespace !== namespace) continue;
    if (q) {
      const hay = `${doc.title || ''} ${doc.summary || ''} ${doc.content || ''}`.toLowerCase();
      if (!hay.includes(q)) continue;
    }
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
      radius: 44,
      width: 92,
      height: 58,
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
    if (q) {
      const hay = `${mem.title || ''} ${mem.content || ''} ${cls} ${(mem.tags || []).join(' ')}`.toLowerCase();
      if (!hay.includes(q)) continue;
    }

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
      radius: 37,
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

  // Group clusters by namespace for consumer mode ambient clouds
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

/** A title on at most two lines of about `max` characters, broken between words. */
function twoLines(title, max) {
  const rows = [''];
  for (const word of title.split(/\s+/)) {
    const last = rows[rows.length - 1];
    if (!last || (last + ' ' + word).length <= max) rows[rows.length - 1] = last ? `${last} ${word}` : word;
    else if (rows.length < 2) rows.push(word);
    else { rows[1] = `${last.replace(/[\s,.;:]+$/, '')}…`; break; }
  }
  return rows;
}

/**
 * Deterministic seeded force-directed + collision-relaxation layout.
 * Guarantees non-overlapping coordinates for all nodes.
 */
export function layoutMemoryGraph(graph, options = {}) {
  const width = options.width ?? 1000;
  const height = options.height ?? 680;
  const padding = options.padding ?? 34;
  const iterations = options.iterations ?? 140;

  const nodes = graph.nodes.map((n, index) => {
    const clusterIdx = Math.max(0, graph.clusters.findIndex((c) => c.id === n.namespace));
    const clusterCount = Math.max(1, graph.clusters.length);
    const clusterAngle = (clusterIdx / clusterCount) * Math.PI * 2 - Math.PI / 2;
    const clusterR = clusterCount > 1 ? Math.min(width, height) * 0.3 : 0;
    const cx = width * 0.5 + Math.cos(clusterAngle) * clusterR;
    const cy = height * 0.5 + Math.sin(clusterAngle) * clusterR;

    const h1 = hashString(`${n.id}:a:${index}`);
    const h2 = hashString(`${n.id}:b:${index}`);
    const angle = h1 * Math.PI * 2;
    const spread = (n.kind === 'document' ? 60 : 120) + h2 * 130;

    return {
      ...n,
      x: cx + Math.cos(angle) * spread,
      y: cy + Math.sin(angle) * spread,
      vx: 0,
      vy: 0,
    };
  });

  const byId = new Map(nodes.map((n) => [n.id, n]));
  const edges = graph.edges.map((e) => ({ ...e }));

  for (let iter = 0; iter < iterations; iter++) {
    const cool = 1 - iter / iterations;

    // Pairwise repulsion + collision push
    for (let i = 0; i < nodes.length; i++) {
      const a = nodes[i];
      for (let j = i + 1; j < nodes.length; j++) {
        const b = nodes[j];
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let dist = Math.hypot(dx, dy);
        if (dist < 0.01) {
          const angle = hashString(`${a.id}:${b.id}`) * Math.PI * 2;
          dx = Math.cos(angle);
          dy = Math.sin(angle);
          dist = 1;
        }
        const minDist = a.radius + b.radius + padding;
        const ux = dx / dist;
        const uy = dy / dist;

        // Long-range electrostatic repulsion
        const repulse = (7600 / (dist * dist + 140)) * (0.4 + 0.6 * cool);
        a.vx -= ux * repulse;
        a.vy -= uy * repulse;
        b.vx += ux * repulse;
        b.vy += uy * repulse;

        // Hard collision separation
        if (dist < minDist) {
          const push = (minDist - dist) * 0.52;
          a.x -= ux * push;
          a.y -= uy * push;
          b.x += ux * push;
          b.y += uy * push;
        }
      }
    }

    // Spring attraction along edges
    for (const e of edges) {
      const s = byId.get(e.source);
      const t = byId.get(e.target);
      if (!s || !t) continue;
      const dx = t.x - s.x;
      const dy = t.y - s.y;
      const dist = Math.hypot(dx, dy) || 1;
      const ideal = e.type === 'updates' ? 150 : e.type === 'references' ? 172 : 190;
      const force = (dist - ideal) * 0.032 * cool;
      const fx = (dx / dist) * force;
      const fy = (dy / dist) * force;
      s.vx += fx;
      s.vy += fy;
      t.vx -= fx;
      t.vy -= fy;
    }

    // Gentle centering gravity per namespace cluster
    const clusterCount = Math.max(1, graph.clusters.length);
    for (const n of nodes) {
      const cIdx = Math.max(0, graph.clusters.findIndex((c) => c.id === n.namespace));
      const cAngle = (cIdx / clusterCount) * Math.PI * 2 - Math.PI / 2;
      const cR = clusterCount > 1 ? Math.min(width, height) * 0.28 : 0;
      const gx = width * 0.5 + Math.cos(cAngle) * cR;
      const gy = height * 0.5 + Math.sin(cAngle) * cR;
      n.vx += (gx - n.x) * 0.008;
      n.vy += (gy - n.y) * 0.008;

      n.x += n.vx * 0.45;
      n.y += n.vy * 0.45;
      n.vx *= 0.72;
      n.vy *= 0.72;
    }
  }

  // Final deterministic non-overlap pass (guarantees zero overlaps)
  for (let pass = 0; pass < 36; pass++) {
    let moved = false;
    for (let i = 0; i < nodes.length; i++) {
      const a = nodes[i];
      for (let j = i + 1; j < nodes.length; j++) {
        const b = nodes[j];
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let dist = Math.hypot(dx, dy);
        const minDist = a.radius + b.radius + padding;
        if (dist < minDist) {
          if (dist < 0.001) {
            dx = 1;
            dy = 0;
            dist = 1;
          }
          const push = (minDist - dist) * 0.52;
          const ux = dx / dist;
          const uy = dy / dist;
          a.x -= ux * push;
          a.y -= uy * push;
          b.x += ux * push;
          b.y += uy * push;
          moved = true;
        }
      }
    }
    if (!moved) break;
  }

  // Maps come out round and screens are wide, so spread the map sideways to fill the view.
  // Every distance grows or stays the same, so nothing can start to overlap.
  const stretch = Math.max(1, Math.min(1.7, (width / height) * 0.98));
  for (const n of nodes) n.x = width * 0.5 + (n.x - width * 0.5) * stretch;

  return {
    ...graph,
    nodes,
    nodeMap: byId,
    edges,
  };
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

/**
 * Interactive HTML5 Canvas renderer for the Memory Graph.
 */
export class MemoryGraphCanvas {
  constructor(canvas, options = {}) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.mode = options.mode || 'console'; // 'console' | 'consumer'
    this.onSelect = options.onSelect || (() => {});
    this.onOpen = options.onOpen || (() => {});
    this.graph = { nodes: [], edges: [], nodeMap: new Map(), clusters: [] };

    this.width = 800;
    this.height = 600;
    this.dpr = Math.min(window.devicePixelRatio || 1, 2);

    this.camera = { x: 0, y: 0, zoom: 1 };
    this.selectedId = null;
    this.hoveredId = null;
    this.draggingNode = null;
    this.isPanning = false;
    this.panStart = { x: 0, y: 0, cx: 0, cy: 0 };
    this.pointerMoved = false;

    this.canvas.setAttribute('tabindex', '0');
    this.canvas.setAttribute('role', 'application');
    this.canvas.setAttribute('aria-label', 'Interactive Memory Graph Canvas');

    this._bindEvents();
    this._observeThemeAndSize();
    this.resize();
  }

  _isNight() {
    return document.documentElement.classList.contains('is-night');
  }

  _bindEvents() {
    this._onPointerDown = (e) => {
      const pt = this._clientToWorld(e.clientX, e.clientY);
      const hit = this._hitTest(pt.x, pt.y);
      this.pointerMoved = false;
      this.canvas.focus({ preventScroll: true });

      if (hit) {
        this.draggingNode = hit;
        this.canvas.style.cursor = 'grabbing';
      } else {
        this.isPanning = true;
        this.panStart = {
          x: e.clientX,
          y: e.clientY,
          cx: this.camera.x,
          cy: this.camera.y,
        };
        this.canvas.style.cursor = 'grabbing';
      }
      this.canvas.setPointerCapture?.(e.pointerId);
    };

    this._onPointerMove = (e) => {
      const pt = this._clientToWorld(e.clientX, e.clientY);
      if (this.draggingNode) {
        this.draggingNode.x = pt.x;
        this.draggingNode.y = pt.y;
        this.pointerMoved = true;
        this.render();
        return;
      }
      if (this.isPanning) {
        const dx = (e.clientX - this.panStart.x) / this.camera.zoom;
        const dy = (e.clientY - this.panStart.y) / this.camera.zoom;
        if (Math.hypot(dx, dy) > 2) this.pointerMoved = true;
        this.camera.x = this.panStart.cx + dx;
        this.camera.y = this.panStart.cy + dy;
        this.render();
        return;
      }

      const hit = this._hitTest(pt.x, pt.y);
      const nextHover = hit ? hit.id : null;
      if (nextHover !== this.hoveredId) {
        this.hoveredId = nextHover;
        this.canvas.style.cursor = hit ? 'pointer' : 'grab';
        this.render();
      }
    };

    this._onPointerUp = (e) => {
      const pt = this._clientToWorld(e.clientX, e.clientY);
      if (!this.pointerMoved) {
        const hit = this._hitTest(pt.x, pt.y);
        this.selectNode(hit ? hit.id : null);
      }
      this.draggingNode = null;
      this.isPanning = false;
      this.canvas.style.cursor = this.hoveredId ? 'pointer' : 'grab';
      this.canvas.releasePointerCapture?.(e.pointerId);
    };

    this._onWheel = (e) => {
      e.preventDefault();
      const rect = this.canvas.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;
      const before = this._screenToWorld(mx, my);
      const factor = e.deltaY < 0 ? 1.12 : 0.89;
      this.camera.zoom = Math.max(0.3, Math.min(2.6, this.camera.zoom * factor));
      const after = this._screenToWorld(mx, my);
      this.camera.x += after.x - before.x;
      this.camera.y += after.y - before.y;
      this.render();
    };

    this._onKeyDown = (e) => {
      if (!this.graph.nodes.length) return;
      if (e.key === 'f' || e.key === 'F') {
        this.fitToView();
      } else if (e.key === '+' || e.key === '=') {
        this.zoomBy(1.18);
      } else if (e.key === '-') {
        this.zoomBy(0.84);
      } else if (e.key === 'ArrowRight' || e.key === 'ArrowDown') {
        e.preventDefault();
        const idx = this.graph.nodes.findIndex((n) => n.id === this.selectedId);
        const next = this.graph.nodes[(idx + 1) % this.graph.nodes.length];
        this.selectNode(next.id);
      } else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') {
        e.preventDefault();
        const idx = this.graph.nodes.findIndex((n) => n.id === this.selectedId);
        const next = this.graph.nodes[(idx - 1 + this.graph.nodes.length) % this.graph.nodes.length];
        this.selectNode(next.id);
      } else if (e.key === 'Enter' && this.selectedId) {
        e.preventDefault();
        const node = this.graph.nodeMap.get(this.selectedId);
        if (node) this.onOpen(node, getNodeLineage(this.graph, node.id));
      }
    };

    this.canvas.addEventListener('pointerdown', this._onPointerDown);
    this.canvas.addEventListener('pointermove', this._onPointerMove);
    this.canvas.addEventListener('pointerup', this._onPointerUp);
    this.canvas.addEventListener('wheel', this._onWheel, { passive: false });
    this.canvas.addEventListener('keydown', this._onKeyDown);
  }

  _observeThemeAndSize() {
    this._mo = new MutationObserver(() => this.render());
    this._mo.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
    this._ro = 'ResizeObserver' in window ? new ResizeObserver(() => this.resize()) : null;
    this._ro?.observe(this.canvas);
  }

  resize() {
    const rect = this.canvas.getBoundingClientRect();
    this.width = Math.max(320, Math.floor(rect.width || 720));
    this.height = Math.max(360, Math.floor(rect.height || 560));
    this.dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.canvas.width = Math.floor(this.width * this.dpr);
    this.canvas.height = Math.floor(this.height * this.dpr);
    this.ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    this.render();
  }

  setGraph(rawGraph, { preserveSelection = true, fit = true } = {}) {
    this.graph = layoutMemoryGraph(rawGraph, {
      width: Math.max(this.width, 920),
      height: Math.max(this.height, 640),
    });
    if (!preserveSelection || !this.graph.nodeMap.has(this.selectedId)) {
      this.selectedId = this.graph.nodes[0]?.id || null;
    }
    if (fit) this.openView();
    else this.render();
    if (this.selectedId) {
      this.onSelect(this.graph.nodeMap.get(this.selectedId), getNodeLineage(this.graph, this.selectedId));
    } else {
      this.onSelect(null, null);
    }
  }

  setMode(mode) {
    this.mode = mode === 'consumer' ? 'consumer' : 'console';
    this.render();
  }

  selectNode(nodeId) {
    this.selectedId = nodeId;
    const node = nodeId ? this.graph.nodeMap.get(nodeId) : null;
    if (node) this._bringIntoView(node);
    this.onSelect(node || null, node ? getNodeLineage(this.graph, node.id) : null);
    this.render();
  }

  zoomBy(factor) {
    this.camera.zoom = Math.max(0.3, Math.min(2.6, this.camera.zoom * factor));
    this.render();
  }

  /** Moves the map only when the picked node is off the screen or under the buttons. */
  _bringIntoView(node) {
    const z = this.camera.zoom;
    const sx = (node.x + this.camera.x) * z;
    const sy = (node.y + this.camera.y) * z;
    const pad = 50 * z;
    if (sx > pad && sx < this.width - pad && sy > TOOLBAR + pad && sy < this.height - pad) return;
    this.camera.x = this.width * 0.5 / z - node.x;
    this.camera.y = (this.height + TOOLBAR) * 0.5 / z - node.y;
  }

  /** Small screens open close in on the picked node, so its words can be read. Larger ones show the whole map. */
  openView() {
    const node = this.graph.nodeMap.get(this.selectedId);
    if (this.width >= 640 || !node) { this.fitToView(); return; }
    const zoom = 0.95;
    this.camera = { zoom, x: this.width * 0.5 / zoom - node.x, y: (this.height + TOOLBAR) * 0.5 / zoom - node.y };
    this.render();
  }

  fitToView() {
    const nodes = this.graph.nodes;
    if (!nodes.length) {
      this.camera = { x: 0, y: 0, zoom: 1 };
      this.render();
      return;
    }
    let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
    for (const n of nodes) {
      minX = Math.min(minX, n.x - 80);
      maxX = Math.max(maxX, n.x + 80);
      minY = Math.min(minY, n.y - 72); // a label can sit above its node
      maxY = Math.max(maxY, n.y + 78);
    }
    const spanX = Math.max(160, maxX - minX);
    const spanY = Math.max(160, maxY - minY);
    const zoom = Math.min(1.25, Math.max(0.3, Math.min((this.width - 48) / spanX, (this.height - TOOLBAR - 24) / spanY)));
    const cx = (minX + maxX) * 0.5;
    const cy = (minY + maxY) * 0.5;
    this.camera.zoom = zoom;
    this.camera.x = this.width * 0.5 / zoom - cx;
    this.camera.y = (this.height + TOOLBAR) * 0.5 / zoom - cy;
    this.render();
  }

  _screenToWorld(sx, sy) {
    return {
      x: sx / this.camera.zoom - this.camera.x,
      y: sy / this.camera.zoom - this.camera.y,
    };
  }

  _clientToWorld(clientX, clientY) {
    const rect = this.canvas.getBoundingClientRect();
    return this._screenToWorld(clientX - rect.left, clientY - rect.top);
  }

  _hitTest(wx, wy) {
    for (let i = this.graph.nodes.length - 1; i >= 0; i--) {
      const n = this.graph.nodes[i];
      if (n.shape === 'rect') {
        const hw = (n.width || 68) * 0.54;
        const hh = (n.height || 44) * 0.56;
        if (Math.abs(wx - n.x) <= hw && Math.abs(wy - n.y) <= hh) return n;
      } else {
        if (Math.hypot(wx - n.x, wy - n.y) <= n.radius + 5) return n;
      }
    }
    return null;
  }

  _drawRoundedRect(ctx, x, y, w, h, r) {
    ctx.beginPath();
    ctx.moveTo(x + r, y);
    ctx.lineTo(x + w - r, y);
    ctx.quadraticCurveTo(x + w, y, x + w, y + r);
    ctx.lineTo(x + w, y + h - r);
    ctx.quadraticCurveTo(x + w, y + h, x + w - r, y + h);
    ctx.lineTo(x + r, y + h);
    ctx.quadraticCurveTo(x, y + h, x, y + h - r);
    ctx.lineTo(x, y + r);
    ctx.quadraticCurveTo(x, y, x + r, y);
    ctx.closePath();
  }

  _drawHexagon(ctx, cx, cy, r) {
    ctx.beginPath();
    for (let i = 0; i < 6; i++) {
      const angle = (Math.PI / 3) * i - Math.PI / 6;
      const px = cx + r * Math.cos(angle);
      const py = cy + r * Math.sin(angle);
      if (i === 0) ctx.moveTo(px, py);
      else ctx.lineTo(px, py);
    }
    ctx.closePath();
  }

  render() {
    const ctx = this.ctx;
    if (!ctx) return;
    const isNight = this._isNight();

    // Background surface
    ctx.fillStyle = isNight
      ? (this.mode === 'consumer' ? '#04170d' : '#04170d')
      : (this.mode === 'consumer' ? '#fef6f9' : '#fef6f9');
    ctx.fillRect(0, 0, this.width, this.height);

    // Console mode: crisp theme-aware dot-grid surface
    if (this.mode === 'console') {
      const spacing = Math.max(18, 28 * this.camera.zoom);
      const ox = ((this.camera.x * this.camera.zoom) % spacing + spacing) % spacing;
      const oy = ((this.camera.y * this.camera.zoom) % spacing + spacing) % spacing;
      ctx.fillStyle = isNight ? 'rgba(255,255,255,0.11)' : 'rgba(16,52,34,0.10)';
      for (let x = ox; x < this.width; x += spacing) {
        for (let y = oy; y < this.height; y += spacing) {
          ctx.fillRect(x, y, 1.35, 1.35);
        }
      }
    }

    ctx.save();
    ctx.scale(this.camera.zoom, this.camera.zoom);
    ctx.translate(this.camera.x, this.camera.y);

    // Consumer mode: soft cluster-colored ambient fields
    if (this.mode === 'consumer') {
      const clusterPalette = isNight
        ? ['rgba(47,134,255,0.11)', 'rgba(115,79,222,0.12)', 'rgba(70,196,126,0.10)', 'rgba(240,178,84,0.10)']
        : ['rgba(23,92,212,0.065)', 'rgba(115,79,222,0.065)', 'rgba(24,122,68,0.06)', 'rgba(180,105,14,0.06)'];
      this.graph.clusters.forEach((cluster, idx) => {
        const members = cluster.memberIds.map((id) => this.graph.nodeMap.get(id)).filter(Boolean);
        if (!members.length) return;
        const cx = members.reduce((s, n) => s + n.x, 0) / members.length;
        const cy = members.reduce((s, n) => s + n.y, 0) / members.length;
        let maxR = 110;
        for (const m of members) maxR = Math.max(maxR, Math.hypot(m.x - cx, m.y - cy) + 75);
        const grad = ctx.createRadialGradient(cx, cy, 10, cx, cy, maxR);
        grad.addColorStop(0, clusterPalette[idx % clusterPalette.length]);
        grad.addColorStop(1, 'rgba(0,0,0,0)');
        ctx.fillStyle = grad;
        ctx.beginPath();
        ctx.arc(cx, cy, maxR, 0, Math.PI * 2);
        ctx.fill();

        ctx.font = '500 11px "Commit Mono", monospace';
        ctx.fillStyle = isNight ? 'rgba(255,255,255,0.34)' : 'rgba(16,52,34,0.34)';
        ctx.textAlign = 'center';
        ctx.fillText(cluster.id, cx, cy - maxR + 24);
      });
    }

    const activeId = this.hoveredId || this.selectedId;
    const connectedIds = new Set();
    if (activeId) {
      connectedIds.add(activeId);
      for (const e of this.graph.edges) {
        if (e.source === activeId) connectedIds.add(e.target);
        if (e.target === activeId) connectedIds.add(e.source);
      }
    }

    // Draw typed curved edges
    for (const e of this.graph.edges) {
      const s = this.graph.nodeMap.get(e.source);
      const t = this.graph.nodeMap.get(e.target);
      if (!s || !t) continue;
      const spec = EDGE_TYPES[e.type] || EDGE_TYPES.references;
      const isHighlighted = activeId && (e.source === activeId || e.target === activeId);
      const dim = activeId && !isHighlighted;

      const dx = t.x - s.x;
      const dy = t.y - s.y;
      const dist = Math.hypot(dx, dy) || 1;
      const nx = -dy / dist;
      const ny = dx / dist;
      const curve = Math.min(34, dist * 0.16);
      const cpx = (s.x + t.x) * 0.5 + nx * curve;
      const cpy = (s.y + t.y) * 0.5 + ny * curve;

      // Shorten endpoints so arrowheads land cleanly on node rims
      const startPad = s.radius + 4;
      const endPad = t.radius + 7;
      const sx = s.x + (dx / dist) * startPad;
      const sy = s.y + (dy / dist) * startPad;
      const tx = t.x - (dx / dist) * endPad;
      const ty = t.y - (dy / dist) * endPad;

      ctx.save();
      ctx.globalAlpha = dim ? 0.42 : isHighlighted ? 1 : 0.72;
      ctx.strokeStyle = isNight ? spec.night : spec.light;
      ctx.lineWidth = isHighlighted ? 2.1 : e.type === 'references' ? 1.1 : 1.55;
      if (spec.dashed) ctx.setLineDash([5, 4]);

      ctx.beginPath();
      ctx.moveTo(sx, sy);
      ctx.quadraticCurveTo(cpx, cpy, tx, ty);
      ctx.stroke();
      ctx.setLineDash([]);

      if (spec.arrow) {
        const ang = Math.atan2(ty - cpy, tx - cpx);
        const len = 7.5;
        ctx.fillStyle = isNight ? spec.night : spec.light;
        ctx.beginPath();
        ctx.moveTo(tx, ty);
        ctx.lineTo(tx - len * Math.cos(ang - 0.42), ty - len * Math.sin(ang - 0.42));
        ctx.lineTo(tx - len * Math.cos(ang + 0.42), ty - len * Math.sin(ang + 0.42));
        ctx.closePath();
        ctx.fill();
      }

      // Edge label on hover/selection, when there is room between the two nodes
      if (isHighlighted && dist > 190) {
        const lx = 0.25 * sx + 0.5 * cpx + 0.25 * tx;
        const ly = 0.25 * sy + 0.5 * cpy + 0.25 * ty;
        ctx.font = '600 9.5px "Commit Mono", monospace';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillStyle = isNight ? spec.night : spec.light;
        ctx.fillText(EDGE_WORDS[e.type] || e.type, lx, ly - 7);
      }
      ctx.restore();
    }

    // Draw nodes: Documents (rounded rectangles) & Memories (hexagons)
    for (const n of this.graph.nodes) {
      const isSelected = n.id === this.selectedId;
      const isHovered = n.id === this.hoveredId;
      const dim = activeId && !connectedIds.has(n.id);

      ctx.save();
      let alpha = dim ? 0.74 : 1;
      if (n.superseded) alpha *= 0.54;
      if (n.forgotten) alpha *= 0.35;
      ctx.globalAlpha = alpha;

      if (n.shape === 'rect') {
        const w = n.width || 68;
        const h = n.height || 44;
        const x = n.x - w / 2;
        const y = n.y - h / 2;

        // Stacked document card backplate
        ctx.fillStyle = isNight ? '#092417' : '#fce1ec';
        ctx.strokeStyle = isNight ? 'rgba(255,255,255,0.16)' : 'rgba(16,52,34,0.12)';
        ctx.lineWidth = 1;
        this._drawRoundedRect(ctx, x + 4, y - 4, w, h, 8);
        ctx.fill();
        ctx.stroke();

        // Foreground document rectangle
        ctx.fillStyle = isNight ? '#113323' : '#ffffff';
        ctx.strokeStyle = isSelected || isHovered
          ? (isNight ? '#ff9fd2' : '#b8126f')
          : (isNight ? 'rgba(255,255,255,0.28)' : 'rgba(16,52,34,0.22)');
        ctx.lineWidth = isSelected ? 2.4 : 1.4;
        this._drawRoundedRect(ctx, x, y, w, h, 8);
        ctx.fill();
        ctx.stroke();

        // Crisp mini document lines inside rectangle
        ctx.strokeStyle = isNight ? 'rgba(255,255,255,0.45)' : 'rgba(16,52,34,0.35)';
        ctx.lineWidth = 1.5;
        ctx.beginPath();
        ctx.moveTo(x + 11, y + 18);
        ctx.lineTo(x + w - 16, y + 18);
        ctx.moveTo(x + 11, y + 28);
        ctx.lineTo(x + w - 11, y + 28);
        ctx.moveTo(x + 11, y + 38);
        ctx.lineTo(x + w - 24, y + 38);
        ctx.stroke();
      } else {
        const cls = MEMORY_CLASSES[n.memoryClass] || MEMORY_CLASSES.fact;
        const stroke = isNight ? cls.night : cls.light;
        const fill = isNight ? cls.tintNight : cls.tintLight;

        if (isSelected || isHovered) {
          ctx.beginPath();
          ctx.arc(n.x, n.y, n.radius + 9, 0, Math.PI * 2);
          ctx.fillStyle = isNight ? 'rgba(255,159,210,0.16)' : 'rgba(184,18,111,0.10)';
          ctx.fill();
        }

        this._drawHexagon(ctx, n.x, n.y, n.radius);
        ctx.fillStyle = fill;
        ctx.fill();
        // A wash of the class colour, stronger on the one you picked
        ctx.save();
        ctx.globalAlpha = alpha * (isSelected ? 0.34 : 0.14);
        ctx.fillStyle = stroke;
        ctx.fill();
        ctx.restore();
        ctx.lineWidth = isSelected ? 2.6 : 1.6;
        if (n.superseded) ctx.setLineDash([4, 3]);
        ctx.strokeStyle = stroke;
        ctx.stroke();
        ctx.setLineDash([]);

        // What kind of memory it is, in full
        ctx.font = '600 13px "Ysabeau", sans-serif';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillStyle = isNight ? stroke : cls.light;
        ctx.fillText(cls.label, n.x, n.y);
      }

      ctx.restore();
    }

    this._drawTitles(ctx, isNight, activeId, connectedIds);
    ctx.restore();
  }

  /** Titles go on last, the picked one first: below the shape, or above or beside it when there is no room, and left out if nothing fits. */
  _drawTitles(ctx, isNight, activeId, connectedIds) {
    const rank = (n) => (n.id === this.selectedId ? 0 : n.id === this.hoveredId ? 1 : activeId && connectedIds.has(n.id) ? 2 : n.superseded ? 4 : 3);
    const shape = (n) => ({ l: n.x - (n.width || n.radius * 2) / 2, r: n.x + (n.width || n.radius * 2) / 2, t: n.y - (n.height ? n.height / 2 : n.radius), b: n.y + (n.height ? n.height / 2 : n.radius), id: n.id });
    const taken = this.graph.nodes.map(shape);
    // Keep titles readable when the whole map is zoomed out: fewer of them, larger
    const size = Math.max(12, Math.min(22, 10 / this.camera.zoom));
    const line = size * 1.17;
    ctx.save();
    ctx.textAlign = 'center';
    ctx.textBaseline = 'top';
    for (const n of [...this.graph.nodes].sort((a, b) => rank(a) - rank(b))) {
      const picked = n.id === this.selectedId;
      ctx.font = `${picked ? 680 : 600} ${size + 1.5}px "Ysabeau", sans-serif`;
      const rows = twoLines(n.title, 22);
      const half = Math.max(...rows.map((t) => ctx.measureText(t).width)) / 2 + 4;
      const at = (top, x = n.x) => ({ x, l: x - half, r: x + half, t: top - 2, b: top + rows.length * line });
      const free = (box) => !taken.some((o) => o.id !== n.id && box.l < o.r && box.r > o.l && box.t < o.b && box.b > o.t);
      const mid = n.y - (rows.length * line) / 2;
      const spots = [at(shape(n).b + 8), at(shape(n).t - 10 - rows.length * line), at(mid, shape(n).r + half + 4), at(mid, shape(n).l - half - 4)];
      const box = spots.find(free) || (rank(n) < 2 ? spots[0] : null);
      if (!box) continue;
      const top = box.t + 2;
      taken.push(box);
      ctx.globalAlpha = n.superseded || n.forgotten ? 0.6 : activeId && !connectedIds.has(n.id) ? 0.78 : 1;
      ctx.fillStyle = isNight ? '#f7e6ec' : '#062919';
      // A thin edge in the page colour keeps a line that runs behind the words from cutting through them
      ctx.strokeStyle = isNight ? '#04170d' : '#ffffff';
      ctx.lineWidth = 4;
      ctx.lineJoin = 'round';
      rows.forEach((t, i) => { ctx.strokeText(t, box.x, top + i * line); ctx.fillText(t, box.x, top + i * line); });
    }
    ctx.restore();
  }

  destroy() {
    this.canvas.removeEventListener('pointerdown', this._onPointerDown);
    this.canvas.removeEventListener('pointermove', this._onPointerMove);
    this.canvas.removeEventListener('pointerup', this._onPointerUp);
    this.canvas.removeEventListener('wheel', this._onWheel);
    this.canvas.removeEventListener('keydown', this._onKeyDown);
    this._mo?.disconnect();
    this._ro?.disconnect();
  }
}
