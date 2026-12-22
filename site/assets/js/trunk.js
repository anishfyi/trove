// A cut trunk. One ring for each week that Trove was asked; the fine grain between rings is drawing, not data.
const TAU = Math.PI * 2;
const rnd = s => () => { s = (s + 0x6d2b79f5) | 0; let t = Math.imul(s ^ s >>> 15, 1 | s); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296 };
const q0 = rnd(5), H = Array.from({ length: 7 }, (_, i) => ({ k: i + 1, a: (q0() * .6 + .4) / (i + 1.6), p: q0() * TAU, d: (q0() - .5) * 1.6 }));
const knots = [{ th: 2.35, r: .62, s: .11 }, { th: 5.2, r: .8, s: .085 }];
// How far out ring t (0 to 1) sits at an angle.
export function radius(t, th) {
  let w = 0; for (const h of H) w += h.a * Math.sin(h.k * th + h.p + h.d * t);
  let r = t * (1 + .055 * w * (.55 + t * .6));
  for (const k of knots) { const d = Math.atan2(Math.sin(th - k.th), Math.cos(th - k.th)); r += Math.exp(-(d * d) / (2 * k.s * k.s)) * .05 * Math.tanh((t - k.r) * 14) * Math.exp(-Math.pow((t - k.r) / .22, 2)) }
  return r + .0035 * Math.sin(th * 23 + t * 40) * t;
}
export const ring = (w, W) => .035 + .965 * w / W;
const N = 420, cache = new Map();
const unit = t => { let p = cache.get(t); if (!p) { p = new Float32Array(N * 2 + 2); for (let i = 0; i <= N; i++) { const th = i / N * TAU, r = radius(t, th); p[i * 2] = Math.cos(th) * r; p[i * 2 + 1] = Math.sin(th) * r } cache.set(t, p) } return p };
export function outline(g, cx, cy, R, t) { const p = unit(t); g.beginPath(); for (let i = 0; i <= N; i++) g[i ? 'lineTo' : 'moveTo'](cx + p[i * 2] * R, cy + p[i * 2 + 1] * R); g.closePath() }
export function trunk(g, cx, cy, R, o) {
  const q = rnd(21), W = o.weeks, grain = R > 330 ? 5 : 2, band = w => o.cuts.findLastIndex(c => w >= c);
  outline(g, cx, cy, R, 1); g.fillStyle = o.wood; g.fill();
  for (let w = 0; w < W; w++) {
    const on = band(w) === o.on, future = w > o.now;
    for (let s = 0; s < grain; s++) {
      const late = s === grain - 1, thin = .7 + q() * .7;
      outline(g, cx, cy, R, ring(w + (s + 1) / grain, W));
      g.strokeStyle = on && !future ? o.hot : o.ink; g.lineWidth = (late ? 2.3 : thin) * o.w;
      g.globalAlpha = future ? (late ? .16 : .07) : on ? (late ? 1 : .5) : (late ? .95 : .26); g.stroke();
    }
  }
  g.globalAlpha = 1; outline(g, cx, cy, R, 1); g.strokeStyle = o.ink; g.lineWidth = 5 * o.w; g.stroke();
}
