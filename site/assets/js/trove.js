import { trunk, outline, radius, ring } from './trunk.js';
const el = id => document.getElementById(id), still = matchMedia('(prefers-reduced-motion: reduce)');

// The same question, asked of `trove serve` for each week of a year. Recorded answers, one ring each.
const past = JSON.parse(el('weeks').textContent), day = el('day'), hero = document.querySelector('.hero'), cv = el('trunk'), box = document.querySelector('.ringbox'), g = cv.getContext('2d');
const W = past.weeks.length, cuts = past.facts.map((_, i) => past.weeks.findIndex(w => w[1] === i)), names = ['30 days', '12 hours', '7 days'];
let geo, wait = 0, grown = still.matches ? 1 : 0;
function measure() {
  const o = hero.getBoundingClientRect(), b = box.getBoundingClientRect(), d = Math.min(3, devicePixelRatio || 1);
  cv.width = Math.round(o.width * d); cv.height = Math.round(o.height * d);
  geo = { d, w: o.width, h: o.height, x: b.left - o.left + b.width / 2, y: b.top - o.top + b.height / 2, R: b.width / 2 };
}
function paint() {
  wait = 0; const s = getComputedStyle(hero), v = n => s.getPropertyValue(n), { d, x, y, R } = geo, now = +day.value;
  g.setTransform(d, 0, 0, d, 0, 0); g.clearRect(0, 0, geo.w, geo.h); g.save();
  if (grown < 1) { outline(g, x, y, R * 1.01, Math.max(.02, grown)); g.clip() }
  trunk(g, x, y, R, { weeks: W, cuts, now, on: past.weeks[now][1], ink: v('--ring'), hot: v('--hot'), wood: v('--wood'), w: Math.max(.45, R / 560) });
  g.restore();
  if (grown < 1) return;
  // Each decision is named on its own band of rings.
  g.font = `600 ${R > 300 ? 19 : 15}px Ysabeau, sans-serif`; g.textAlign = 'center'; g.textBaseline = 'middle'; g.lineJoin = 'round';
  cuts.forEach((c, i) => {
    if (c > now) return;
    const mid = ring(((cuts[i + 1] ?? W) + c) / 2, W), th = 3.62, r = radius(mid, th) * R, tx = x + Math.cos(th) * r, ty = y + Math.sin(th) * r;
    g.lineWidth = 9; g.strokeStyle = v('--wood'); g.strokeText(names[i], tx, ty); g.fillStyle = i === past.weeks[now][1] ? v('--hot-text') : v('--gink'); g.fillText(names[i], tx, ty);
  });
}
const draw = () => { wait ||= requestAnimationFrame(paint) };
function ask() {
  const [d, i] = past.weeks[+day.value], f = past.facts[i];
  el('d').textContent = d; el('at').textContent = f ? f.t : 'Nothing decided yet';
  el('aw').textContent = f ? `Why: ${f.w}` : 'Trove returns nothing for this day, because no decision had been made.';
  el('as').textContent = f ? f.s : '';
  day.style.setProperty('--at', day.value / (W - 1)); day.setAttribute('aria-valuetext', `${d}: ${el('at').textContent}`); if (geo) draw();
}
day.addEventListener('input', ask); ask();
// Point at a ring, or tap one, to go to its week.
const weekAt = e => { const o = hero.getBoundingClientRect(), dx = e.clientX - o.left - geo.x, dy = e.clientY - o.top - geo.y, th = (Math.atan2(dy, dx) + Math.PI * 2) % (Math.PI * 2), r = Math.hypot(dx, dy) / geo.R; for (let w = 0; w < W; w++) if (r <= radius(ring(w + 1, W), th)) return w; return -1 };
const go = e => { if (!geo || e.target !== cv) return; const w = weekAt(e); if (w >= 0 && w !== +day.value) { day.value = w; ask() } };
hero.addEventListener('pointermove', e => { if (e.pointerType === 'mouse') go(e) }); hero.addEventListener('click', go);
await Promise.race([Promise.all(['600 19px Ysabeau', '640 90px Ysabeau'].map(f => document.fonts.load(f))).catch(() => {}), new Promise(r => setTimeout(r, 1200))]);
measure();
if (grown < 1) { const t0 = performance.now(); (function tick(t) { const p = Math.min(1, Math.max(0, t - t0) / 1700); grown = 1 - Math.pow(1 - p, 3.2); if (p >= 1) grown = 1; paint(); if (p < 1) requestAnimationFrame(tick) })(t0) } else paint();
const watch = new ResizeObserver(() => { measure(); draw() }); watch.observe(hero); watch.observe(box);
new MutationObserver(draw).observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] }); matchMedia('(prefers-color-scheme: dark)').addEventListener('change', draw);

// What `trove query` returned over Trove's own repository at each limit. Recorded runs, not a simulation.
const data = JSON.parse(el('runs').textContent), budget = el('budget'), bands = el('bands');
let q = Object.keys(data)[0];
const kinds = { l4_architecture: 'Whole design', l3_subsystem: 'Subsystems', l2_module: 'Files', l1_active_symbols: 'Code' };
const esc = s => s.replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const lay = () => { bands.innerHTML = Object.entries(kinds).map(([k, name]) => { const items = data[q].items.map((x, i) => ({ ...x, i })).filter(x => x.level === k); return items.length ? `<div class="band"><h3>${name}</h3><ul>${items.map(x => `<li><button type="button" data-i="${x.i}">${esc(x.name)}</button></li>`).join('')}</ul></div>` : '' }).join('') };
function limit() {
  const [b, used, got] = data[q].runs[+budget.value], on = new Set(got);
  el('b').textContent = b.toLocaleString('en'); el('used').textContent = used.toLocaleString('en'); el('n').textContent = `${got.length} pieces`;
  budget.style.setProperty('--at', budget.value / budget.max); budget.setAttribute('aria-valuetext', `${b} tokens allowed, ${used} used`);
  document.querySelector('.scale i').style.setProperty('--used', used / 536000);
  for (const c of bands.querySelectorAll('button')) { const y = on.has(+c.dataset.i); c.classList.toggle('on', y); c.disabled = !y }
}
function tell(i) { const x = data[q].items[i]; el('src').textContent = x.where; el('txt').textContent = x.text; for (const c of bands.querySelectorAll('button')) c.classList.toggle('open', +c.dataset.i === i) }
for (const ev of ['click', 'pointerover', 'focusin']) bands.addEventListener(ev, e => { const b = e.target.closest('button.on'); if (b) tell(+b.dataset.i) });
budget.addEventListener('input', limit);
document.querySelector('.pick').addEventListener('pick', e => { q = e.target.dataset.q; lay(); limit(); tell(data[q].runs[0][2][0]) });
lay(); limit(); tell(data[q].runs[0][2][0]);
