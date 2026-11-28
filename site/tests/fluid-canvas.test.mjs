import test from 'node:test';
import assert from 'node:assert/strict';

import {
  ASCII_RAMP,
  FluidField,
  buildPresetMask,
  intensityToAscii,
} from '../assets/js/fluid-canvas.js';

test('FluidField 48x48 Navier-Stokes simulation remains numerically stable without NaN or Infinity', () => {
  const field = new FluidField(48);
  assert.equal(field.size, 48);
  assert.equal(field.n, 48 * 48);

  // Inject multiple energetic splats including boundary impulses
  field.splat(0.5, 0.5, 32, -24, 2.5, 3.5);
  field.splat(0.15, 0.85, -40, 40, 3.0, 2.5);
  field.splat(0.95, 0.1, 100, -100, 4.0, 2.0);

  for (let step = 0; step < 80; step++) {
    if (step % 15 === 0) {
      field.splat(0.3 + (step % 3) * 0.2, 0.4, 14, -11, 1.2, 3.0);
    }
    field.step(0.016);
  }

  for (let i = 0; i < field.n; i++) {
    assert.ok(Number.isFinite(field.u[i]), `u[${i}] must be finite`);
    assert.ok(Number.isFinite(field.v[i]), `v[${i}] must be finite`);
    assert.ok(Number.isFinite(field.density[i]), `density[${i}] must be finite`);
    assert.ok(field.density[i] >= 0, `density[${i}] must be non-negative`);
  }
});

test('FluidField splat propagates velocity and density through advection', () => {
  const field = new FluidField(48);
  const before = field.sample(0.62, 0.5);
  assert.equal(before.density, 0);
  assert.equal(before.speed, 0);

  // Push rightward jet from center
  field.splat(0.48, 0.5, 22, 0, 2.5, 3.2);
  for (let i = 0; i < 10; i++) {
    field.step(0.02);
  }

  const downstream = field.sample(0.58, 0.5);
  assert.ok(downstream.density > 0.01, `expected density to advect downstream, got ${downstream.density}`);
  assert.ok(downstream.speed > 0.05, `expected velocity downstream, got ${downstream.speed}`);
});

test('intensityToAscii maps normalized luminance cleanly across ASCII_RAMP', () => {
  assert.equal(ASCII_RAMP, ' .,:;_<>/*+=O#SF');
  assert.equal(intensityToAscii(0), ' ');
  assert.equal(intensityToAscii(-5), ' ');
  assert.equal(intensityToAscii(1), 'F');
  assert.equal(intensityToAscii(99), 'F');
  assert.ok(ASCII_RAMP.includes(intensityToAscii(0.5)));
});

test('buildPresetMask generates non-empty normalized masks for all 3 deployment presets', () => {
  for (const preset of ['local-binary', 'sync-mesh', 'air-gapped']) {
    const mask = buildPresetMask(preset, 40, 18);
    assert.equal(mask.length, 40 * 18);
    let maxVal = 0;
    for (const v of mask) {
      assert.ok(v >= 0 && v <= 1, `mask value ${v} out of [0,1]`);
      if (v > maxVal) maxVal = v;
    }
    assert.ok(maxVal > 0.8, `preset ${preset} should have strong foreground mask luminance`);
  }
});
