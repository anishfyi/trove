import test from 'node:test';
import assert from 'node:assert/strict';

import {
  buildMemoryGraph,
  layoutMemoryGraph,
  getNodeLineage,
  MEMORY_CLASSES,
  EDGE_TYPES,
} from '../assets/js/memory-graph.js';
import { DEFAULT_SEED_DATA } from '../assets/js/trove-engine-client.js';

test('buildMemoryGraph classifies documents as rect and memories as hex', () => {
  const graph = buildMemoryGraph(DEFAULT_SEED_DATA, { showSuperseded: true });
  assert.ok(graph.nodes.length > 0, 'graph should contain nodes');

  const docs = graph.nodes.filter((n) => n.kind === 'document');
  const mems = graph.nodes.filter((n) => n.kind === 'memory');
  assert.equal(docs.length, DEFAULT_SEED_DATA.documents.length);
  assert.equal(mems.length, DEFAULT_SEED_DATA.memories.length);

  for (const d of docs) {
    assert.equal(d.shape, 'rect', `document ${d.id} must have shape rect`);
  }
  for (const m of mems) {
    assert.equal(m.shape, 'hex', `memory ${m.id} must have shape hex`);
    assert.ok(MEMORY_CLASSES[m.memoryClass], `memory class ${m.memoryClass} must be registered`);
  }

  const superseded = graph.nodeMap.get('mem-sqlite-v1');
  assert.equal(superseded.superseded, true, 'target of updates edge should be marked superseded');
});

test('buildMemoryGraph filters by edgeTypes and showSuperseded', () => {
  const noSup = buildMemoryGraph(DEFAULT_SEED_DATA, {
    showSuperseded: false,
    edgeTypes: ['extends', 'derives'],
  });
  assert.equal(noSup.nodeMap.has('mem-sqlite-v1'), false, 'superseded memory should be hidden');
  for (const e of noSup.edges) {
    assert.ok(['extends', 'derives'].includes(e.type), `unexpected edge type ${e.type}`);
    assert.ok(EDGE_TYPES[e.type]);
  }
});

test('layoutMemoryGraph is deterministic and guarantees non-overlapping nodes', () => {
  const base = buildMemoryGraph(DEFAULT_SEED_DATA, { showSuperseded: true });
  const a = layoutMemoryGraph(base, { width: 1000, height: 680, padding: 18 });
  const b = layoutMemoryGraph(base, { width: 1000, height: 680, padding: 18 });

  assert.equal(a.nodes.length, b.nodes.length);
  for (let i = 0; i < a.nodes.length; i++) {
    assert.equal(a.nodes[i].x, b.nodes[i].x, 'x coordinate must be deterministic');
    assert.equal(a.nodes[i].y, b.nodes[i].y, 'y coordinate must be deterministic');
    assert.ok(Number.isFinite(a.nodes[i].x) && Number.isFinite(a.nodes[i].y));
  }

  // Verify no pair of nodes overlaps (dist >= rA + rB)
  for (let i = 0; i < a.nodes.length; i++) {
    for (let j = i + 1; j < a.nodes.length; j++) {
      const n1 = a.nodes[i];
      const n2 = a.nodes[j];
      const dist = Math.hypot(n2.x - n1.x, n2.y - n1.y);
      const minNoOverlap = n1.radius + n2.radius;
      assert.ok(
        dist >= minNoOverlap - 0.5,
        `Nodes ${n1.id} and ${n2.id} overlapped: dist=${dist.toFixed(2)} < ${minNoOverlap}`
      );
    }
  }
});

test('getNodeLineage returns parents, children, siblings, and supersession revision chain', () => {
  const graph = buildMemoryGraph(DEFAULT_SEED_DATA, { showSuperseded: true });
  const lineage = getNodeLineage(graph, 'mem-sqlite-v2');

  assert.equal(lineage.node.id, 'mem-sqlite-v2');
  assert.ok(lineage.parents.some((p) => p.id === 'doc-adr-sqlite'), 'doc-adr-sqlite is a parent');
  assert.ok(lineage.children.some((c) => c.id === 'mem-sqlite-v1'), 'mem-sqlite-v1 is a child via updates');
  assert.ok(lineage.siblings.some((s) => s.id === 'mem-budget-pack'), 'mem-budget-pack shares parent doc-adr-sqlite');
  assert.deepEqual(
    lineage.revisionChain.map((n) => n.id),
    ['mem-sqlite-v2', 'mem-sqlite-v1'],
    'revision chain should order HEAD -> previous'
  );
});
