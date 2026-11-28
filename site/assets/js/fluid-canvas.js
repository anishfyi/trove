/**
 * Trove HQ — 48x48 2D Navier-Stokes Fluid ASCII Canvas Engine
 * Implements velocity advection, vorticity confinement, pressure projection,
 * pointer splatting, and Geist Mono ASCII luminance mapping with offscreen pause
 * and automatic html.is-night palette resampling.
 */

export const ASCII_RAMP = ' .,:;_<>/*+=O#SF';

function clamp(v, min, max) {
  if (!Number.isFinite(v)) return min;
  return v < min ? min : v > max ? max : v;
}

/**
 * Real 2D incompressible Navier-Stokes grid solver (default 48x48).
 */
export class FluidField {
  constructor(size = 48, options = {}) {
    this.size = Math.max(8, Math.floor(size));
    this.n = this.size * this.size;
    this.viscosity = options.viscosity ?? 0.00018;
    this.diffusion = options.diffusion ?? 0.00025;
    this.dissipation = options.dissipation ?? 0.985;
    this.velocityDissipation = options.velocityDissipation ?? 0.992;
    this.vorticityStrength = options.vorticityStrength ?? 1.8;
    this.pressureIterations = options.pressureIterations ?? 12;

    this.u = new Float32Array(this.n);
    this.v = new Float32Array(this.n);
    this.uPrev = new Float32Array(this.n);
    this.vPrev = new Float32Array(this.n);
    this.density = new Float32Array(this.n);
    this.densityPrev = new Float32Array(this.n);
    this.curl = new Float32Array(this.n);
    this.div = new Float32Array(this.n);
    this.p = new Float32Array(this.n);
  }

  idx(x, y) {
    const N = this.size;
    const cx = x < 0 ? 0 : x >= N ? N - 1 : x;
    const cy = y < 0 ? 0 : y >= N ? N - 1 : y;
    return cy * N + cx;
  }

  addVelocity(x, y, vx, vy) {
    const i = this.idx(x, y);
    this.u[i] = clamp(this.u[i] + vx, -40, 40);
    this.v[i] = clamp(this.v[i] + vy, -40, 40);
  }

  addDensity(x, y, amount) {
    const i = this.idx(x, y);
    this.density[i] = clamp(this.density[i] + amount, 0, 5);
  }

  /**
   * Injects a smooth Gaussian velocity & density splat at normalized coords [0, 1].
   */
  splat(nx, ny, dx, dy, amount = 1.0, radius = 3.2) {
    const N = this.size;
    const cx = clamp(nx, 0, 1) * (N - 1);
    const cy = clamp(ny, 0, 1) * (N - 1);
    const r = Math.max(1, radius);
    const r2 = r * r;
    const minX = Math.max(1, Math.floor(cx - r * 2));
    const maxX = Math.min(N - 2, Math.ceil(cx + r * 2));
    const minY = Math.max(1, Math.floor(cy - r * 2));
    const maxY = Math.min(N - 2, Math.ceil(cy + r * 2));

    for (let y = minY; y <= maxY; y++) {
      for (let x = minX; x <= maxX; x++) {
        const d2 = (x - cx) * (x - cx) + (y - cy) * (y - cy);
        const w = Math.exp(-d2 / (2 * r2));
        if (w < 0.004) continue;
        const i = y * N + x;
        this.u[i] = clamp(this.u[i] + dx * w, -40, 40);
        this.v[i] = clamp(this.v[i] + dy * w, -40, 40);
        this.density[i] = clamp(this.density[i] + amount * w, 0, 5);
      }
    }
  }

  setBoundary(b, x) {
    const N = this.size;
    for (let i = 1; i < N - 1; i++) {
      x[i] = b === 2 ? -x[N + i] : x[N + i];
      x[(N - 1) * N + i] = b === 2 ? -x[(N - 2) * N + i] : x[(N - 2) * N + i];
      x[i * N] = b === 1 ? -x[i * N + 1] : x[i * N + 1];
      x[i * N + (N - 1)] = b === 1 ? -x[i * N + (N - 2)] : x[i * N + (N - 2)];
    }
    x[0] = 0.5 * (x[1] + x[N]);
    x[N - 1] = 0.5 * (x[N - 2] + x[2 * N - 1]);
    x[(N - 1) * N] = 0.5 * (x[(N - 2) * N] + x[(N - 1) * N + 1]);
    x[N * N - 1] = 0.5 * (x[N * N - 2] + x[(N - 1) * N - 1]);
  }

  linearSolve(b, x, x0, a, c, iterations = 8) {
    const N = this.size;
    const invC = 1 / c;
    for (let k = 0; k < iterations; k++) {
      for (let y = 1; y < N - 1; y++) {
        const row = y * N;
        for (let xPos = 1; xPos < N - 1; xPos++) {
          const i = row + xPos;
          x[i] = (x0[i] + a * (x[i - 1] + x[i + 1] + x[i - N] + x[i + N])) * invC;
        }
      }
      this.setBoundary(b, x);
    }
  }

  diffuse(b, x, x0, diff, dt) {
    const N = this.size;
    const a = dt * diff * (N - 2) * (N - 2);
    if (a <= 1e-8) {
      x.set(x0);
      this.setBoundary(b, x);
      return;
    }
    this.linearSolve(b, x, x0, a, 1 + 4 * a, 6);
  }

  /**
   * Vorticity confinement adds crisp swirling filaments back into numerical dissipation.
   */
  vorticityConfinement(dt) {
    const N = this.size;
    const eps = this.vorticityStrength;
    const u = this.u;
    const v = this.v;
    const curl = this.curl;
    curl.fill(0);

    for (let y = 1; y < N - 1; y++) {
      const row = y * N;
      for (let x = 1; x < N - 1; x++) {
        const i = row + x;
        const dvdx = 0.5 * (v[i + 1] - v[i - 1]);
        const dudy = 0.5 * (u[i + N] - u[i - N]);
        curl[i] = dvdx - dudy;
      }
    }

    for (let y = 2; y < N - 2; y++) {
      const row = y * N;
      for (let x = 2; x < N - 2; x++) {
        const i = row + x;
        const gx = 0.5 * (Math.abs(curl[i + 1]) - Math.abs(curl[i - 1]));
        const gy = 0.5 * (Math.abs(curl[i + N]) - Math.abs(curl[i - N]));
        const len = Math.hypot(gx, gy) + 1e-5;
        const nx = gx / len;
        const ny = gy / len;
        const c = curl[i];
        u[i] = clamp(u[i] + eps * dt * (ny * c), -40, 40);
        v[i] = clamp(v[i] - eps * dt * (nx * c), -40, 40);
      }
    }
  }

  /**
   * Helmholtz-Hodge pressure projection enforces divergence-free velocity field.
   */
  project(u, v, p, div) {
    const N = this.size;
    const h = 1 / (N - 2);
    for (let y = 1; y < N - 1; y++) {
      const row = y * N;
      for (let x = 1; x < N - 1; x++) {
        const i = row + x;
        div[i] = -0.5 * h * (u[i + 1] - u[i - 1] + v[i + N] - v[i - N]);
        p[i] = 0;
      }
    }
    this.setBoundary(0, div);
    this.setBoundary(0, p);
    this.linearSolve(0, p, div, 1, 4, this.pressureIterations);

    for (let y = 1; y < N - 1; y++) {
      const row = y * N;
      for (let x = 1; x < N - 1; x++) {
        const i = row + x;
        u[i] = clamp(u[i] - 0.5 * (p[i + 1] - p[i - 1]) / h, -40, 40);
        v[i] = clamp(v[i] - 0.5 * (p[i + N] - p[i - N]) / h, -40, 40);
      }
    }
    this.setBoundary(1, u);
    this.setBoundary(2, v);
  }

  /**
   * Semi-Lagrangian bilinear velocity/scalar advection.
   */
  advect(b, d, d0, u, v, dt) {
    const N = this.size;
    const dt0 = dt * (N - 2);
    const maxCoord = N - 1.5;

    for (let y = 1; y < N - 1; y++) {
      const row = y * N;
      for (let x = 1; x < N - 1; x++) {
        const i = row + x;
        let px = x - dt0 * u[i];
        let py = y - dt0 * v[i];
        px = clamp(px, 0.5, maxCoord);
        py = clamp(py, 0.5, maxCoord);

        const i0 = Math.floor(px);
        const i1 = i0 + 1;
        const j0 = Math.floor(py);
        const j1 = j0 + 1;

        const s1 = px - i0;
        const s0 = 1 - s1;
        const t1 = py - j0;
        const t0 = 1 - t1;

        d[i] =
          s0 * (t0 * d0[j0 * N + i0] + t1 * d0[j1 * N + i0]) +
          s1 * (t0 * d0[j0 * N + i1] + t1 * d0[j1 * N + i1]);
      }
    }
    this.setBoundary(b, d);
  }

  step(rawDt = 0.016) {
    const dt = clamp(rawDt, 0.001, 0.05);

    this.vorticityConfinement(dt);

    this.uPrev.set(this.u);
    this.vPrev.set(this.v);
    this.diffuse(1, this.u, this.uPrev, this.viscosity, dt);
    this.diffuse(2, this.v, this.vPrev, this.viscosity, dt);
    this.project(this.u, this.v, this.p, this.div);

    this.uPrev.set(this.u);
    this.vPrev.set(this.v);
    this.advect(1, this.u, this.uPrev, this.uPrev, this.vPrev, dt);
    this.advect(2, this.v, this.vPrev, this.uPrev, this.vPrev, dt);
    this.project(this.u, this.v, this.p, this.div);

    this.densityPrev.set(this.density);
    this.diffuse(0, this.density, this.densityPrev, this.diffusion, dt);
    this.densityPrev.set(this.density);
    this.advect(0, this.density, this.densityPrev, this.u, this.v, dt);

    const vd = this.velocityDissipation;
    const dd = this.dissipation;
    for (let i = 0; i < this.n; i++) {
      this.u[i] = clamp(this.u[i] * vd, -40, 40);
      this.v[i] = clamp(this.v[i] * vd, -40, 40);
      this.density[i] = clamp(this.density[i] * dd, 0, 5);
    }
  }

  sample(nx, ny) {
    const N = this.size;
    const gx = clamp(nx, 0, 1) * (N - 1);
    const gy = clamp(ny, 0, 1) * (N - 1);
    const x0 = Math.floor(gx);
    const y0 = Math.floor(gy);
    const i = y0 * N + x0;
    const vx = this.u[i];
    const vy = this.v[i];
    return {
      u: vx,
      v: vy,
      speed: Math.hypot(vx, vy),
      density: this.density[i],
    };
  }
}

/**
 * Maps normalized luminance [0, 1] into the Geist Mono ASCII character ramp.
 */
export function intensityToAscii(value) {
  const t = clamp(value, 0, 1);
  const idx = Math.min(ASCII_RAMP.length - 1, Math.floor(t * ASCII_RAMP.length));
  return ASCII_RAMP[idx];
}

/**
 * Generates geometric cobalt pixel masks for the 3 Trove deployment topologies:
 *  - 'local-binary': Terminal/SQLite monolithic local vault glyph
 *  - 'sync-mesh':    Distributed CRDT/peer sync mesh constellation
 *  - 'air-gapped':   Fortified hexagonal shield / VPC boundary
 */
export function buildPresetMask(preset, cols = 42, rows = 20) {
  const mask = new Float32Array(cols * rows);
  for (let r = 0; r < rows; r++) {
    const ny = (r + 0.5) / rows;
    const cy = (ny - 0.5) * 2;
    for (let c = 0; c < cols; c++) {
      const nx = (c + 0.5) / cols;
      const cx = (nx - 0.5) * 2 * (cols / (rows * 1.9));
      let val = 0;

      if (preset === 'local-binary') {
        // Layered SQLite/Binary core: outer frame + inner stacked cylinders + prompt chevron
        const box = Math.max(Math.abs(cx * 0.9), Math.abs(cy * 1.15));
        if (box < 0.74 && box > 0.58) val = 0.85;
        // Inner terminal chevron ">" and database bands
        const chevron = Math.abs(Math.abs(cy) - (0.34 - (cx + 0.36) * 0.85));
        if (cx > -0.44 && cx < 0.02 && chevron < 0.1) val = Math.max(val, 0.98);
        if (cx > 0.08 && cx < 0.45 && (Math.abs(cy + 0.24) < 0.08 || Math.abs(cy) < 0.08 || Math.abs(cy - 0.24) < 0.08)) {
          val = Math.max(val, 0.92);
        }
      } else if (preset === 'sync-mesh') {
        // 5-node mesh constellation with connecting links
        const nodes = [
          [0, 0],
          [-0.62, -0.42],
          [0.62, -0.42],
          [-0.58, 0.46],
          [0.58, 0.46],
        ];
        for (const [px, py] of nodes) {
          const d = Math.hypot(cx - px, cy - py);
          if (d < 0.21) val = Math.max(val, 1 - d / 0.24);
        }
        // Spokes to center + outer ring
        const distCenter = Math.hypot(cx, cy);
        if (Math.abs(distCenter - 0.72) < 0.065) val = Math.max(val, 0.62);
        for (let k = 1; k < nodes.length; k++) {
          const [px, py] = nodes[k];
          const t = clamp((cx * px + cy * py) / (px * px + py * py), 0, 1);
          const lx = t * px;
          const ly = t * py;
          const ld = Math.hypot(cx - lx, cy - ly);
          if (ld < 0.06) val = Math.max(val, 0.75);
        }
      } else {
        // 'air-gapped': Hexagonal vault shield with inner lock core
        const ax = Math.abs(cx);
        const ay = Math.abs(cy);
        const hex = Math.max(ax * 0.866025 + ay * 0.5, ay);
        if (hex < 0.78 && hex > 0.60) val = 0.92;
        if (hex < 0.42 && hex > 0.28) val = Math.max(val, 0.72);
        if (Math.hypot(cx, cy) < 0.16) val = 1.0;
        // Cardinal lock pins
        if ((Math.abs(cx) < 0.06 && Math.abs(cy) > 0.4 && Math.abs(cy) < 0.85) ||
            (Math.abs(cy) < 0.06 && Math.abs(cx) > 0.45 && Math.abs(cx) < 0.92)) {
          val = Math.max(val, 0.65);
        }
      }

      // Subtle atmospheric aura
      const radial = Math.exp(-(cx * cx + cy * cy) * 1.4) * 0.22;
      mask[r * cols + c] = clamp(Math.max(val, radial), 0, 1);
    }
  }
  return mask;
}

/**
 * Mounts an interactive Navier-Stokes Fluid ASCII canvas inside a DOM <canvas>.
 * - Auto-pauses when offscreen via IntersectionObserver
 * - Auto-resamples palette when html.is-night toggles via MutationObserver
 * - Respects prefers-reduced-motion
 */
export function mountFluidAsciiCanvas(canvas, options = {}) {
  if (!canvas || typeof window === 'undefined') return { destroy() {} };

  const ctx = canvas.getContext('2d');
  if (!ctx) return { destroy() {} };

  const preset = options.preset || 'local-binary';
  const field = new FluidField(options.gridSize ?? 48);
  const reducedMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;

  let cols = 42;
  let rows = 18;
  let mask = buildPresetMask(preset, cols, rows);
  let width = 320;
  let height = 228;
  let dpr = Math.min(window.devicePixelRatio || 1, 2);
  let rafId = null;
  let isVisible = true;
  let t = Math.random() * 10;
  let lastPtr = null;

  const palette = {
    bg: '#ffffff',
    cobalt: '#0562EF',
    ice: '#6fa8ff',
    muted: 'rgba(9, 17, 32, 0.20)',
    isNight: false,
  };

  function resampleTheme() {
    const isNight = document.documentElement.classList.contains('is-night');
    palette.isNight = isNight;
    if (isNight) {
      palette.bg = '#050608';
      palette.cobalt = '#2f86ff';
      palette.ice = '#8ab4ff';
      palette.muted = 'rgba(255, 255, 255, 0.16)';
    } else {
      palette.bg = '#ffffff';
      palette.cobalt = '#0562EF';
      palette.ice = '#1148f7';
      palette.muted = 'rgba(9, 17, 32, 0.18)';
    }
  }

  function resize() {
    const rect = canvas.getBoundingClientRect();
    width = Math.max(200, Math.floor(rect.width || 340));
    height = Math.max(160, Math.floor(rect.height || 228));
    dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.floor(width * dpr);
    canvas.height = Math.floor(height * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    cols = Math.max(26, Math.floor(width / 9.2));
    rows = Math.max(12, Math.floor(height / 13.5));
    mask = buildPresetMask(preset, cols, rows);
    renderFrame(false);
  }

  function injectAmbientFlow() {
    const a = t * 0.72;
    const x1 = 0.5 + 0.28 * Math.cos(a);
    const y1 = 0.5 + 0.24 * Math.sin(a * 1.3);
    field.splat(x1, y1, -Math.sin(a) * 3.4, Math.cos(a * 1.3) * 3.2, 0.45, 3.0);

    const x2 = 0.5 + 0.22 * Math.sin(a * 0.8 + 1.4);
    const y2 = 0.5 + 0.26 * Math.cos(a * 0.9);
    field.splat(x2, y2, Math.cos(a * 0.8) * 2.4, -Math.sin(a * 0.9) * 2.4, 0.32, 2.5);
  }

  function renderFrame(advance = true) {
    if (advance && !reducedMotion) {
      t += 0.016;
      injectAmbientFlow();
      field.step(0.016);
    }

    ctx.fillStyle = palette.bg;
    ctx.fillRect(0, 0, width, height);

    const cellW = width / cols;
    const cellH = height / rows;
    ctx.font = `500 ${Math.max(10, Math.floor(cellH * 0.84))}px "Geist Mono", ui-monospace, monospace`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';

    for (let r = 0; r < rows; r++) {
      const ny = (r + 0.5) / rows;
      for (let c = 0; c < cols; c++) {
        const nx = (c + 0.5) / cols;
        const sample = field.sample(nx, ny);

        // Advect mask sampling coordinates by local Navier-Stokes velocity
        const warpedC = clamp(Math.round(c - sample.u * 0.65), 0, cols - 1);
        const warpedR = clamp(Math.round(r - sample.v * 0.45), 0, rows - 1);
        const baseMask = mask[warpedR * cols + warpedC];

        const energy = clamp(baseMask * 0.86 + sample.speed * 0.14 + sample.density * 0.18, 0, 1);
        const ch = intensityToAscii(energy);
        if (ch === ' ') continue;

        if (energy > 0.68) {
          ctx.fillStyle = palette.isNight ? palette.ice : palette.cobalt;
        } else if (energy > 0.34) {
          ctx.fillStyle = palette.cobalt;
        } else {
          ctx.fillStyle = palette.muted;
        }

        ctx.fillText(ch, (c + 0.5) * cellW, (r + 0.5) * cellH);
      }
    }
  }

  function loop() {
    if (!isVisible || reducedMotion) {
      rafId = null;
      return;
    }
    renderFrame(true);
    rafId = window.requestAnimationFrame(loop);
  }

  function start() {
    if (rafId == null && isVisible && !reducedMotion) {
      rafId = window.requestAnimationFrame(loop);
    }
  }

  function onPointerMove(e) {
    const rect = canvas.getBoundingClientRect();
    const nx = clamp((e.clientX - rect.left) / rect.width, 0, 1);
    const ny = clamp((e.clientY - rect.top) / rect.height, 0, 1);
    const dx = lastPtr ? (nx - lastPtr.nx) * 260 : 8;
    const dy = lastPtr ? (ny - lastPtr.ny) * 260 : -6;
    lastPtr = { nx, ny };
    field.splat(nx, ny, dx, dy, 1.35, 3.6);
    if (reducedMotion) renderFrame(false);
  }

  function onPointerLeave() {
    lastPtr = null;
  }

  canvas.addEventListener('pointermove', onPointerMove);
  canvas.addEventListener('pointerleave', onPointerLeave);

  const themeObserver = new MutationObserver(() => {
    resampleTheme();
    renderFrame(false);
  });
  themeObserver.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ['class'],
  });

  let io = null;
  if ('IntersectionObserver' in window) {
    io = new IntersectionObserver(
      (entries) => {
        isVisible = entries.some((entry) => entry.isIntersecting);
        if (isVisible) start();
      },
      { threshold: 0.05 }
    );
    io.observe(canvas);
  }

  const ro = 'ResizeObserver' in window ? new ResizeObserver(resize) : null;
  ro?.observe(canvas);

  resampleTheme();
  resize();
  // Seed initial fluid swirl so first frame is immediately alive
  field.splat(0.35, 0.45, 9, -5, 0.8, 4);
  field.splat(0.65, 0.55, -8, 6, 0.8, 4);
  field.step(0.016);
  renderFrame(false);
  start();

  return {
    field,
    resampleTheme,
    destroy() {
      if (rafId != null) window.cancelAnimationFrame(rafId);
      canvas.removeEventListener('pointermove', onPointerMove);
      canvas.removeEventListener('pointerleave', onPointerLeave);
      themeObserver.disconnect();
      io?.disconnect();
      ro?.disconnect();
    },
  };
}
