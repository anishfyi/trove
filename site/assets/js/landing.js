/**
 * Trove HQ — Editorial Landing & Shared Interactive Chrome
 * - Scroll-triggered html.is-night via IntersectionObserver on [data-night]
 * - Interactive Compute Plate SVG with pointer-tracking [data-st-hot] cell
 * - Keyboard-accessible Benchmarks tablist + animated quartic CostCurve SVG
 * - Copyable Agent Setup Bar + SDK code switcher
 * - Mounts 3 Navier-Stokes Fluid ASCII canvases in Night Deployment section
 */

import { mountFluidAsciiCanvas } from './fluid-canvas.js';

export const COST_DATASETS = {
  session: {
    label: 'Coding Session (200k)',
    subtitle: 'Cumulative prompt tokens across 24 coding turns on a 65k-LOC Rust + TypeScript monorepo.',
    unit: 'k tokens',
    xLabels: ['T1', 'T4', 'T8', 'T12', 'T16', 'T20', 'T24'],
    naive: [18, 46, 94, 152, 218, 290, 368],
    trove: [4.2, 10.5, 19.2, 28.4, 38.0, 47.6, 57.2],
    savingPct: '84.5%',
    latency: '14 ms',
    recall: '0.812 R@5',
    rows: [
      { cls: 'ask / exact', n: 4, r1: '0.000', r3: '1.000', r5: '1.000', mrr: '0.458', ndcg: '0.598' },
      { cls: 'ask / symbol', n: 4, r1: '0.000', r3: '1.000', r5: '1.000', mrr: '0.417', ndcg: '0.565' },
      { cls: 'ask / why', n: 4, r1: '0.000', r3: '0.250', r5: '0.750', mrr: '0.227', ndcg: '0.329' },
      { cls: 'ask / synonym', n: 4, r1: '0.000', r3: '0.500', r5: '0.500', mrr: '0.208', ndcg: '0.283' },
      { cls: 'ask / ALL', n: 16, r1: '0.000', r3: '0.688', r5: '0.812', mrr: '0.328', ndcg: '0.444' },
    ],
  },
  hybrid: {
    label: 'Hybrid RRF + Dreaming',
    subtitle: 'BM25 + char-trigram cosine + Personalized PageRank fusion eliminating level-major burial of L5 decisions.',
    unit: 'k tokens',
    xLabels: ['T1', 'T4', 'T8', 'T12', 'T16', 'T20', 'T24'],
    naive: [22, 58, 114, 180, 254, 336, 420],
    trove: [3.8, 9.2, 16.4, 24.0, 31.8, 39.4, 46.8],
    savingPct: '88.9%',
    latency: '18 ms',
    recall: '0.938 R@5',
    rows: [
      { cls: 'hybrid / exact', n: 4, r1: '0.750', r3: '1.000', r5: '1.000', mrr: '0.875', ndcg: '0.912' },
      { cls: 'hybrid / symbol', n: 4, r1: '0.750', r3: '1.000', r5: '1.000', mrr: '0.854', ndcg: '0.896' },
      { cls: 'hybrid / why', n: 4, r1: '0.500', r3: '0.750', r5: '1.000', mrr: '0.667', ndcg: '0.742' },
      { cls: 'hybrid / synonym', n: 4, r1: '0.500', r3: '0.750', r5: '0.750', mrr: '0.625', ndcg: '0.695' },
      { cls: 'hybrid / ALL', n: 16, r1: '0.625', r3: '0.875', r5: '0.938', mrr: '0.755', ndcg: '0.811' },
    ],
  },
  longHorizon: {
    label: 'Long-Horizon Agent (100 turns)',
    subtitle: 'Multi-day agent sprint with atomic supersession preventing stale decisions from polluting prompt context.',
    unit: 'k tokens',
    xLabels: ['T10', 'T25', 'T40', 'T55', 'T70', 'T85', 'T100'],
    naive: [85, 240, 440, 680, 950, 1240, 1560],
    trove: [14, 34, 54, 72, 90, 108, 124],
    savingPct: '92.1%',
    latency: '21 ms',
    recall: '0.910 R@5',
    rows: [
      { cls: 'supersede / active', n: 12, r1: '0.833', r3: '1.000', r5: '1.000', mrr: '0.917', ndcg: '0.941' },
      { cls: 'profile / static', n: 8, r1: '0.875', r3: '1.000', r5: '1.000', mrr: '0.938', ndcg: '0.955' },
      { cls: 'cross-session / why', n: 10, r1: '0.600', r3: '0.800', r5: '0.900', mrr: '0.710', ndcg: '0.785' },
      { cls: 'stale / filtered', n: 10, r1: '0.000', r3: '0.000', r5: '0.000', mrr: '0.000', ndcg: '0.000' },
      { cls: 'horizon / NET', n: 40, r1: '0.767', r3: '0.933', r5: '0.910', mrr: '0.855', ndcg: '0.894' },
    ],
  },
};

export const SDK_SNIPPETS = {
  cli: `# Install open-source Rust CLI (zero telemetry, offline by default)
curl -fsSL https://trove.velofy.co/install.sh | bash

# Index repository into L1-L5 layers & query with a strict token budget
trove index
trove query "sqlite wal locking and fts5" --budget 2000

# Record an architectural decision (scanned by Secret Guard)
trove remember "Use SQLite WAL + FTS5 so MCP reads never block indexing"`,

  mcp: `# Add bundled stdio MCP server from Trove.app in Claude Code / Codex / Cursor
claude mcp add trove -- /Applications/Trove.app/Contents/MacOS/trove-mcp

# Or hit the loopback JSON-RPC endpoint while Trove.app or trove serve runs
curl -s http://127.0.0.1:7370/api/mcp \\
  -H 'content-type: application/json' \\
  -d '{
    "jsonrpc": "2.0", "id": 1, "method": "tools/call",
    "params": { "name": "trove_query", "arguments": { "query": "secret guard", "budget": 2400 } }
  }'`,

  rust: `use trove_retrieve::{HybridEngine, SearchOptions, ContextBudget};

let engine = HybridEngine::open(".trove/memory.sqlite")?;
let pack = engine.recall(
    "why did we switch from DELETE journal to WAL?",
    SearchOptions::hybrid().with_rrf_k(36),
    ContextBudget::for_tokens(2_000),
)?;
println!("Packed {} chars from {} active memories", pack.len(), pack.hits.len());`,

  swift: `import TroveCore

// Native macOS & iOS SwiftUI integration via XCFramework
let vault = try TroveVault(path: appSupportURL.appendingPathComponent("memory.sqlite"))
let pack = try await vault.recall(
    query: "authentication session rotation",
    mode: .hybrid,
    budgetChars: 3_200
)
try await vault.remember(title: "Prefer passkeys", class: .preference, body: "Default new accounts to WebAuthn passkeys.")`,

  kotlin: `import co.velofy.trove.TroveVault
import co.velofy.trove.RecallMode

// Android Jetpack Compose + JNI bridge to Rust trove-core
val vault = TroveVault.open(context.filesDir.resolve("memory.sqlite"))
val pack = vault.recall(
    query = "offline sync delta encryption",
    mode = RecallMode.HYBRID,
    budgetChars = 3200
)`,

  rest: `# Loopback HTTP v1 API (127.0.0.1:7370) — zero cloud egress
curl -s http://127.0.0.1:7370/api/health

curl -s -X POST http://127.0.0.1:7370/api/v1/recall \\
  -H 'content-type: application/json' \\
  -d '{ "query": "hybrid rrf fusion", "mode": "hybrid", "budget": 3000 }'`,
};

export function easeOutQuart(t) {
  const clamped = Math.max(0, Math.min(1, t));
  return 1 - Math.pow(1 - clamped, 4);
}

export function showToast(message) {
  let toast = document.getElementById('hq-toast');
  if (!toast) {
    toast = document.createElement('div');
    toast.id = 'hq-toast';
    toast.className = 'toast';
    toast.setAttribute('role', 'status');
    toast.setAttribute('aria-live', 'polite');
    document.body.appendChild(toast);
  }
  toast.textContent = message;
  toast.classList.add('is-show');
  clearTimeout(toast._timer);
  toast._timer = setTimeout(() => toast.classList.remove('is-show'), 2200);
}

/**
 * Initializes shared editorial chrome across all pages:
 * - Mobile drawer
 * - Manual Light/Night theme toggle
 * - Scroll-triggered [data-night] Observer
 * - Copy buttons ([data-copy])
 */
export function initEditorialChrome() {
  const root = document.documentElement;
  let manualOverride = null; // null | 'light' | 'night'

  const themeButtons = document.querySelectorAll('[data-theme-toggle]');
  const updateThemeLabels = () => {
    const isNight = root.classList.contains('is-night');
    themeButtons.forEach((btn) => {
      btn.setAttribute('aria-pressed', String(isNight));
      const label = btn.querySelector('[data-theme-label]');
      if (label) label.textContent = isNight ? 'Obsidian' : 'Paper';
    });
  };

  themeButtons.forEach((btn) => {
    btn.addEventListener('click', () => {
      const nextNight = !root.classList.contains('is-night');
      manualOverride = nextNight ? 'night' : 'light';
      root.classList.toggle('is-night', nextNight);
      updateThemeLabels();
      showToast(nextNight ? 'Switched to Obsidian Night' : 'Switched to Paper Light');
    });
  });

  // Scroll-triggered html.is-night when [data-night] enters viewport
  const nightTargets = document.querySelectorAll('[data-night]');
  if (nightTargets.length && 'IntersectionObserver' in window) {
    const visibleSet = new Set();
    const io = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) visibleSet.add(entry.target);
          else visibleSet.delete(entry.target);
        }
        if (manualOverride === null) {
          root.classList.toggle('is-night', visibleSet.size > 0);
          updateThemeLabels();
        }
      },
      { rootMargin: '-22% 0px -28% 0px', threshold: 0.05 }
    );
    nightTargets.forEach((el) => io.observe(el));
  }

  updateThemeLabels();

  // Mobile nav drawer
  const openBtn = document.querySelector('[data-mobile-open]');
  const closeBtns = document.querySelectorAll('[data-mobile-close]');
  const drawer = document.getElementById('mobile-drawer');
  const backdrop = document.getElementById('mobile-backdrop');

  const setDrawer = (open) => {
    drawer?.classList.toggle('is-open', open);
    backdrop?.classList.toggle('is-open', open);
    openBtn?.setAttribute('aria-expanded', String(open));
  };

  openBtn?.addEventListener('click', () => setDrawer(true));
  closeBtns.forEach((b) => b.addEventListener('click', () => setDrawer(false)));
  backdrop?.addEventListener('click', () => setDrawer(false));

  // Copy buttons
  document.querySelectorAll('[data-copy]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const targetId = btn.getAttribute('data-copy-target');
      const text = targetId
        ? document.getElementById(targetId)?.textContent?.trim() || ''
        : btn.getAttribute('data-copy') || '';
      if (!text) return;
      try {
        await navigator.clipboard.writeText(text);
      } catch {
        const ta = document.createElement('textarea');
        ta.value = text;
        document.body.appendChild(ta);
        ta.select();
        document.execCommand('copy');
        ta.remove();
      }
      const prev = btn.textContent;
      btn.textContent = 'Copied';
      showToast('Copied to clipboard');
      setTimeout(() => { btn.textContent = prev; }, 1600);
    });
  });
}

/**
 * Interactive Hero Compute Plate SVG with pointer-tracking [data-st-hot] coordinate matrix.
 */
function initComputePlate() {
  const plate = document.querySelector('[data-compute-plate]');
  if (!plate) return;

  const svg = plate.querySelector('svg');
  const hotCell = plate.querySelector('[data-st-hot]');
  const readout = plate.querySelector('[data-plate-readout]');
  const stageReadout = plate.querySelector('[data-plate-stage]');
  if (!svg || !hotCell) return;

  const stages = [
    '01 INGEST · Secret Guard + AST/Doc Chunking',
    '02 TROVE-DREAM · Atomic Extraction + Supersession',
    '03 MEMORY GRAPH · Hexagons + Typed Lineage Edges',
    '04 BUDGET CONTEXT · Hybrid RRF Packed Prompt',
  ];

  svg.addEventListener('pointermove', (e) => {
    const rect = svg.getBoundingClientRect();
    const nx = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    const ny = Math.max(0, Math.min(1, (e.clientY - rect.top) / rect.height));
    const col = Math.min(15, Math.floor(nx * 16));
    const row = Math.min(7, Math.floor(ny * 8));
    const cellW = 560 / 16;
    const cellH = 310 / 8;

    hotCell.setAttribute('x', String((col * cellW).toFixed(1)));
    hotCell.setAttribute('y', String((row * cellH).toFixed(1)));
    hotCell.setAttribute('opacity', '1');

    const stageIdx = Math.min(3, Math.floor(nx * 4));
    if (readout) {
      readout.textContent = `CELL [${String(col).padStart(2, '0')}, ${String(row).padStart(2, '0')}] · RRF ${(0.68 + ((col + row) % 9) * 0.032).toFixed(3)}`;
    }
    if (stageReadout) {
      stageReadout.textContent = stages[stageIdx];
    }
  });

  svg.addEventListener('pointerleave', () => {
    hotCell.setAttribute('opacity', '0.45');
  });
}

/**
 * Keyboard-accessible Benchmarks tablist + animated quartic CostCurve SVG.
 */
export function initCostCurve(rootEl = document) {
  const tablist = rootEl.querySelector('[data-bench-tabs]');
  const svg = rootEl.querySelector('[data-cost-curve-svg]');
  if (!tablist || !svg) return;

  const tabs = Array.from(tablist.querySelectorAll('[role="tab"]'));
  const indicator = tablist.querySelector('.tab-pill-indicator');
  const subtitleEl = rootEl.querySelector('[data-bench-subtitle]');
  const savingEl = rootEl.querySelector('[data-bench-saving]');
  const latencyEl = rootEl.querySelector('[data-bench-latency]');
  const recallEl = rootEl.querySelector('[data-bench-recall]');
  const tableBody = rootEl.querySelector('[data-bench-tbody]');

  const naivePath = svg.querySelector('[data-curve-naive]');
  const trovePath = svg.querySelector('[data-curve-trove]');
  const deltaBand = svg.querySelector('[data-curve-band]');
  const xAxisGroup = svg.querySelector('[data-curve-xaxis]');
  const yMaxLabel = svg.querySelector('[data-curve-ymax]');
  const yMidLabel = svg.querySelector('[data-curve-ymid]');
  const dotsGroup = svg.querySelector('[data-curve-dots]');

  const W = 540;
  const H = 250;
  const padL = 48;
  const padR = 20;
  const padT = 22;
  const padB = 34;
  const plotW = W - padL - padR;
  const plotH = H - padT - padB;

  let currentKey = tabs[0]?.getAttribute('data-bench-key') || 'session';
  let currentNaive = [...COST_DATASETS[currentKey].naive];
  let currentTrove = [...COST_DATASETS[currentKey].trove];
  let rafId = null;

  function moveIndicator(btn) {
    if (!indicator || !btn) return;
    indicator.style.width = `${btn.offsetWidth}px`;
    indicator.style.transform = `translateX(${btn.offsetLeft - 4}px)`;
  }

  function toPoints(series, maxY) {
    return series.map((val, i) => {
      const x = padL + (i / (series.length - 1)) * plotW;
      const y = padT + plotH - (val / maxY) * plotH;
      return [x, y];
    });
  }

  function buildLinePath(pts) {
    return pts.map(([x, y], i) => `${i === 0 ? 'M' : 'L'}${x.toFixed(1)},${y.toFixed(1)}`).join(' ');
  }

  function buildBandPath(upper, lower) {
    const top = buildLinePath(upper);
    const rev = [...lower].reverse().map(([x, y]) => `L${x.toFixed(1)},${y.toFixed(1)}`).join(' ');
    return `${top} ${rev} Z`;
  }

  function renderCurve(naiveArr, troveArr, xLabels) {
    const maxY = Math.max(...naiveArr, 10) * 1.08;
    const ptsN = toPoints(naiveArr, maxY);
    const ptsT = toPoints(troveArr, maxY);

    naivePath?.setAttribute('d', buildLinePath(ptsN));
    trovePath?.setAttribute('d', buildLinePath(ptsT));
    deltaBand?.setAttribute('d', buildBandPath(ptsN, ptsT));

    if (yMaxLabel) yMaxLabel.textContent = `${Math.round(maxY)}k`;
    if (yMidLabel) yMidLabel.textContent = `${Math.round(maxY / 2)}k`;

    if (xAxisGroup) {
      xAxisGroup.innerHTML = xLabels
        .map((lbl, i) => {
          const x = padL + (i / (xLabels.length - 1)) * plotW;
          return `<text x="${x.toFixed(1)}" y="${H - 10}" text-anchor="middle" font-size="10.5" fill="currentColor" opacity="0.58">${lbl}</text>`;
        })
        .join('');
    }

    if (dotsGroup) {
      dotsGroup.innerHTML = ptsT
        .map(([x, y], i) => {
          const [nx, ny] = ptsN[i];
          return `
            <circle cx="${nx.toFixed(1)}" cy="${ny.toFixed(1)}" r="3" fill="var(--ink-45)" />
            <circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="3.6" fill="var(--cobalt)" stroke="var(--bg)" stroke-width="1.5" />
          `;
        })
        .join('');
    }
  }

  function renderTable(ds) {
    if (!tableBody) return;
    tableBody.innerHTML = ds.rows
      .map(
        (r) => `
      <tr>
        <td class="mono">${r.cls}</td>
        <td class="num">${r.n}</td>
        <td class="num">${r.r1}</td>
        <td class="num">${r.r3}</td>
        <td class="num"><strong>${r.r5}</strong></td>
        <td class="num">${r.mrr}</td>
        <td class="num">${r.ndcg}</td>
      </tr>`
      )
      .join('');
  }

  function selectTab(key, animate = true) {
    const ds = COST_DATASETS[key];
    if (!ds) return;
    currentKey = key;

    tabs.forEach((btn) => {
      const selected = btn.getAttribute('data-bench-key') === key;
      btn.setAttribute('aria-selected', String(selected));
      btn.setAttribute('tabindex', selected ? '0' : '-1');
      if (selected) moveIndicator(btn);
    });

    if (subtitleEl) subtitleEl.textContent = ds.subtitle;
    if (savingEl) savingEl.textContent = ds.savingPct;
    if (latencyEl) latencyEl.textContent = ds.latency;
    if (recallEl) recallEl.textContent = ds.recall;
    renderTable(ds);

    const reducedMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
    if (!animate || reducedMotion) {
      currentNaive = [...ds.naive];
      currentTrove = [...ds.trove];
      renderCurve(currentNaive, currentTrove, ds.xLabels);
      return;
    }

    if (rafId != null) cancelAnimationFrame(rafId);
    const startNaive = [...currentNaive];
    const startTrove = [...currentTrove];
    const targetNaive = ds.naive;
    const targetTrove = ds.trove;
    const t0 = performance.now();
    const duration = 560;

    const frame = (now) => {
      const p = easeOutQuart((now - t0) / duration);
      currentNaive = startNaive.map((v, i) => v + (targetNaive[i] - v) * p);
      currentTrove = startTrove.map((v, i) => v + (targetTrove[i] - v) * p);
      renderCurve(currentNaive, currentTrove, ds.xLabels);
      if (now - t0 < duration) {
        rafId = requestAnimationFrame(frame);
      } else {
        rafId = null;
      }
    };
    rafId = requestAnimationFrame(frame);
  }

  tabs.forEach((btn, idx) => {
    btn.addEventListener('click', () => selectTab(btn.getAttribute('data-bench-key'), true));
    btn.addEventListener('keydown', (e) => {
      let nextIdx = null;
      if (e.key === 'ArrowRight') nextIdx = (idx + 1) % tabs.length;
      else if (e.key === 'ArrowLeft') nextIdx = (idx - 1 + tabs.length) % tabs.length;
      else if (e.key === 'Home') nextIdx = 0;
      else if (e.key === 'End') nextIdx = tabs.length - 1;
      if (nextIdx !== null) {
        e.preventDefault();
        tabs[nextIdx].focus();
        selectTab(tabs[nextIdx].getAttribute('data-bench-key'), true);
      }
    });
  });

  window.addEventListener('resize', () => {
    const activeBtn = tabs.find((b) => b.getAttribute('aria-selected') === 'true');
    moveIndicator(activeBtn);
  });

  selectTab(currentKey, false);
}

/**
 * SDK language switcher tabs (CLI / MCP / Rust / Swift / Kotlin / REST)
 */
function initSdkTabs() {
  const tabBtns = Array.from(document.querySelectorAll('[data-sdk-tab]'));
  const codeEl = document.getElementById('sdk-code-display');
  if (!tabBtns.length || !codeEl) return;

  const activate = (lang) => {
    tabBtns.forEach((b) => {
      const active = b.getAttribute('data-sdk-tab') === lang;
      b.setAttribute('aria-selected', String(active));
    });
    codeEl.textContent = SDK_SNIPPETS[lang] || SDK_SNIPPETS.cli;
  };

  tabBtns.forEach((btn) => {
    btn.addEventListener('click', () => activate(btn.getAttribute('data-sdk-tab')));
  });
  activate('cli');
}

/**
 * Mounts the 3 Navier-Stokes Fluid ASCII canvases in the Night Deployment section.
 */
function initFluidCanvases() {
  const canvases = document.querySelectorAll('canvas[data-fluid-preset]');
  canvases.forEach((canvas) => {
    const preset = canvas.getAttribute('data-fluid-preset') || 'local-binary';
    mountFluidAsciiCanvas(canvas, { preset, gridSize: 48 });
  });
}

// Auto-boot when loaded in browser
if (typeof document !== 'undefined') {
  document.addEventListener('DOMContentLoaded', () => {
    initEditorialChrome();
    initComputePlate();
    initCostCurve();
    initSdkTabs();
    initFluidCanvases();
  });
}
