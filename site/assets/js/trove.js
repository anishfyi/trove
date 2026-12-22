// What `trove query` returned over Trove's own repository at each budget. Recorded runs, not a simulation.
const data = JSON.parse(document.getElementById('runs').textContent);
const el = id => document.getElementById(id), budget = el('budget');
let q = Object.keys(data)[0];
const bands = {l4_architecture: 'Whole design', l3_subsystem: 'Subsystems', l2_module: 'Files', l1_active_symbols: 'Code'};
const esc = s => s.replace(/[&<>"]/g, c => ({'&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;'}[c]));
function lay() {
  el('bands').innerHTML = Object.entries(bands).map(([k, name]) => {
    const items = data[q].items.map((x, i) => ({...x, i})).filter(x => x.level === k);
    return items.length ? `<div class="band ${k.slice(0, 2)}"><h3>${name}</h3><ul>${items.map(x => `<li><button type="button" data-i="${x.i}">${esc(x.name)}</button></li>`).join('')}</ul></div>` : '';
  }).join('');
}
function draw() {
  const [b, used, got] = data[q].runs[+budget.value], on = new Set(got);
  el('b').textContent = b.toLocaleString('en'); el('used').textContent = used.toLocaleString('en');
  budget.setAttribute('aria-valuetext', `${b} tokens allowed, ${used} used`);
  for (const c of el('bands').querySelectorAll('button')) { const y = on.has(+c.dataset.i); c.classList.toggle('on', y); c.disabled = !y }
  el('n').textContent = `${got.length} pieces`;
}
el('bands').addEventListener('click', e => { const b = e.target.closest('button'); if (b) tell(+b.dataset.i) });
el('bands').addEventListener('pointerover', e => { const b = e.target.closest('button.on'); if (b) tell(+b.dataset.i) });
el('bands').addEventListener('focusin', e => { const b = e.target.closest('button'); if (b) tell(+b.dataset.i) });
function tell(i) { const x = data[q].items[i]; el('src').textContent = x.where; el('txt').textContent = x.text }
budget.addEventListener('input', draw);
document.querySelector('.pick').addEventListener('pick', e => { q = e.target.dataset.q; lay(); draw(); tell(data[q].runs[0][2][0]) });
lay(); draw(); tell(data[q].runs[0][2][0]);

// The same question, asked of `trove serve` for each week of a year. Recorded answers.
const past = JSON.parse(el('weeks').textContent), day = el('day'), spans = document.querySelectorAll('.span li');
function ask() {
  const [d, i] = past.weeks[+day.value], f = past.facts[i];
  el('d').textContent = d;
  el('at').textContent = f ? f.t : 'Nothing decided yet';
  el('aw').textContent = f ? `Why: ${f.w}` : '';
  el('ac').textContent = f ? f.c : 'Trove returns nothing for this day, because no decision had been made.';
  el('as').textContent = f ? f.s : '';
  spans.forEach((s, n) => s.classList.toggle('on', n === i));
  day.setAttribute('aria-valuetext', `${d}: ${el('at').textContent}`);
}
day.addEventListener('input', ask);
ask();
