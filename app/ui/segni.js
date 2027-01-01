// Il foglio trasparente: quattro angoli intorno a quello che Ultron sta per cliccare.
const { listen } = window.__TAURI__.event;
const foglio = document.getElementById('foglio');
const NS = 'http://www.w3.org/2000/svg';

function angoli({ x, y, w, h }) {
  const m = 5, l = Math.min(12, w / 2 + m, h / 2 + m), a = x - m, b = y - m, c = x + w + m, d = y + h + m;
  return `M${a} ${b + l}V${b}H${a + l}M${c - l} ${b}H${c}V${b + l}M${c} ${d - l}V${d}H${c - l}M${a + l} ${d}H${a}V${d - l}`;
}

function disegna(rect) {
  const g = document.createElementNS(NS, 'g');
  g.setAttribute('class', 'bersaglio');
  for (const classe of ['alone', 'tratto']) {
    const p = document.createElementNS(NS, 'path');
    p.setAttribute('class', classe);
    p.setAttribute('d', angoli(rect));
    g.append(p);
  }
  foglio.append(g);
}

function togli() {
  foglio.querySelectorAll('.bersaglio:not(.va)').forEach((g) => { g.classList.add('va'); setTimeout(() => g.remove(), 200); });
}

listen('ultron', ({ payload: v }) => {
  togli();
  if (v.tipo === 'bersaglio' && v.rect && v.rect.w < innerWidth * .8) disegna(v.rect);
});
