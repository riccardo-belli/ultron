const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const radice = document.documentElement;
const calmo = matchMedia('(prefers-reduced-motion: reduce)');

let decisione = '', stato = 'avvio', livello = 0, ascolto = false, sparisce = 0, aperto = false;
let sopra = false, uscita = 0, ultima = performance.now();

function invito() {
  $('campo').placeholder = stato === 'avvio' ? 'Mi sto avviando' : ascolto ? 'Ti ascolto' : 'Parla o scrivi';
}

// ---- La forma: chiusa nella telecamera, capsula intera, oppure la sola iride mentre ascolta.
function forma() {
  const scrive = document.activeElement === $('campo') || $('campo').value !== '';
  const parla = !$('testo').hidden || !$('domanda').hidden;
  const calda = performance.now() - ultima < 5000;
  let f = 'chiusa';
  if (aperto || sopra || scrive || parla || ['pensa', 'agisce', 'parla', 'chiede', 'avvio'].includes(stato)) f = 'intera';
  else if (stato === 'ascolta') f = calda ? 'intera' : 'piccola';
  if (radice.dataset.forma !== f) radice.dataset.forma = f;
  $('stop').hidden = !['pensa', 'agisce', 'parla'].includes(stato);
  $('microfono').hidden = !$('stop').hidden;
  if (aperto) $('controllo').style.top = `${$('ombra').offsetTop + $('capsula').offsetHeight + 8}px`;
  zone();
}

// Fuori da queste zone la finestra lascia passare il mouse a quello che c'è sotto.
let dette = '';
function zone() {
  const r = (e) => { const { offsetLeft: x, offsetTop: y, offsetWidth: w, offsetHeight: h } = e; return [x, y, w, h]; };
  const z = [];
  const [ox, oy, ow, oh] = r($('occhio'));
  const larga = parseFloat(getComputedStyle(radice).getPropertyValue('--tacca')) || 0;
  z.push([ox, oy, Math.max(ow, ow - 12 + larga), oh]);
  if (radice.dataset.forma !== 'chiusa') {
    const [x, y, w] = r($('ombra')), h = $('capsula').offsetHeight;
    // Fra la telecamera e la capsula non si perde il mouse.
    z.push(radice.dataset.forma === 'piccola' ? [x + 172, y - 8, w - 344, h + 8] : [x, y - 8, w, h + 8]);
  }
  if (aperto) { const [x, y, w, h] = r($('controllo')); z.push([x, y - 8, w, h + 8]); }
  const scritte = JSON.stringify(z);
  if (scritte !== dette) { dette = scritte; invoke('zone', { valore: z }); }
}
new ResizeObserver(forma).observe($('capsula'));
new ResizeObserver(zone).observe($('controllo'));
setInterval(forma, 1000);

function centro(si) {
  if (aperto === si) return;
  aperto = si;
  radice.dataset.centro = si ? 'aperto' : 'chiuso';
  $('controllo').inert = !si;
  for (const b of ['apri', 'occhio']) $(b).setAttribute('aria-expanded', String(si));
  if (si) riempi();
  forma();
}

function scritta(testo, tipo) {
  clearTimeout(sparisce);
  ultima = performance.now();
  $('testo').textContent = testo;
  $('testo').className = tipo;
  $('testo').hidden = !testo;
  $('modulo').hidden = !!testo;
  forma();
}

function nota(testo) {
  $('nota').textContent = testo;
  $('nota').hidden = !testo;
}

function torna(ms) {
  clearTimeout(sparisce);
  sparisce = setTimeout(() => { if (['riposo', 'ascolta'].includes(stato) && !sopra) { scritta('', ''); nota(''); } else torna(1500); }, ms);
}

function tassello(id, acceso, testo) {
  $(id).setAttribute('aria-pressed', String(acceso));
  $(id).querySelector('span').textContent = testo;
}

function microfono(acceso) {
  ascolto = acceso;
  ultima = performance.now();
  $('microfono').setAttribute('aria-pressed', String(acceso));
  tassello('t-microfono', acceso, acceso ? 'Ti ascolto' : 'Spento');
  if (!acceso) livello = 0;
  invito();
  forma();
}

function cambia(nuovo) {
  stato = nuovo;
  ultima = performance.now();
  radice.dataset.stato = nuovo;
  invito();
  if (nuovo === 'riposo' || nuovo === 'ascolta') torna(4500);
  forma();
}

function chiede(si) {
  $('domanda').hidden = !si;
  forma();
}

// ---- Il centro di controllo.
const DISEGNI = { rifai: 'M6 4.5v9l7-4.5z', togli: 'M5 5l8 8M13 5l-8 8' };
function pulsante(disegno, etichetta, fa) {
  const b = document.createElement('button');
  b.type = 'button';
  b.title = etichetta;
  b.setAttribute('aria-label', etichetta);
  b.innerHTML = `<svg viewBox="0 0 18 18"><path d="${DISEGNI[disegno]}"/></svg>`;
  b.addEventListener('click', fa);
  return b;
}

function gruppo(titolo, voci, pulsanti) {
  if (!voci.length) return;
  if (titolo) {
    const h = document.createElement('h2');
    h.textContent = titolo;
    $('elenchi').append(h);
  }
  for (const v of voci) {
    const riga = document.createElement('div'), p = document.createElement('p');
    riga.className = titolo ? 'voce' : 'voce conto';
    p.textContent = v;
    p.title = v;
    riga.append(p, ...pulsanti(v));
    $('elenchi').append(riga);
  }
}

async function riempi() {
  const c = await invoke('centro');
  tassello('t-voce', !c.muta, c.muta ? 'Muta, scrive e basta' : c.voce || 'Accesa');
  const { posta, calendario } = c.collegati;
  tassello('t-posta', posta || calendario, posta && calendario ? 'Collegate, sola lettura' : posta ? 'Solo le mail' : calendario ? 'Solo l’agenda' : c.mancata ? 'Non si collega' : c.posta ? 'Si collega' : 'Non collegate');
  decisione = c.decisione;
  tassello('t-decisione', c.decisione === 'acceso', { acceso: 'Acceso', credito: 'Manca il credito', chiave: 'Manca la chiave', prova: 'Controllo', scelta: 'Spento, sceglie Claude' }[c.decisione] ?? 'Non risponde');
  $('elenchi').replaceChildren();
  const di = (testo) => { centro(false); invoke('invia', { testo }); };
  const togli = (nome) => invoke('dimentica', { nome }).then(riempi);
  gruppo('Ultime richieste', c.richieste, (v) => [pulsante('rifai', 'Chiedilo di nuovo', () => di(v))]);
  // Cancellare la storia non si annulla: il primo tocco chiede, il secondo cancella.
  gruppo('', c.storia ? [c.storia] : [], () => [pulsante('togli', 'Cancella la storia', (e) => {
    const b = e.currentTarget, p = b.previousElementSibling;
    if (b.dataset.sicuro) { invoke('via_la_storia').then(riempi); return; }
    b.dataset.sicuro = 'si';
    p.textContent = 'Premi ancora per cancellare tutto';
    setTimeout(() => { if (b.isConnected) { delete b.dataset.sicuro; p.textContent = c.storia; } }, 4000);
  })]);
  gruppo('Compiti imparati', c.compiti, (v) => [pulsante('rifai', 'Fallo adesso', () => di(`Rifai ${v}`)), pulsante('togli', 'Dimentica', () => togli(v))]);
  gruppo('Ricordi', c.fatti, (v) => [pulsante('togli', 'Dimentica', () => togli(v))]);
  if (!c.compiti.length && !c.fatti.length) {
    const p = document.createElement('p');
    p.className = 'vuota';
    p.textContent = 'Di’ «ricordati che…» oppure «impara come si fa»: quello che gli insegni compare qui.';
    $('elenchi').append(p);
  }
  forma();
}

const arrivi = {
  tutto(v) {
    if (v.tacca) arrivi.tacca(v);
    arrivi.aspetto(v);
    microfono(v.ascolto); cambia(v.stato);
    if (v.chiave === false) scritta('Manca la chiave di Fish Audio', 'detto');
    if (v.manca?.length) { scritta(`Manca il permesso: ${v.manca.join(' e ')}`, 'detto'); nota(v.dove); }
  },
  tacca({ tacca }) {
    radice.dataset.tacca = tacca.larga > 0 ? 'si' : 'no';
    radice.style.setProperty('--tacca', `${tacca.larga}px`);
    radice.style.setProperty('--alta', `${tacca.alta}px`);
    forma();
  },
  aspetto(v) { aspetto = v.aspetto || aspetto; },
  stato: (v) => cambia(v.valore),
  ascolto: (v) => microfono(v.acceso),
  livello(v) { livello = Math.min(1, Math.sqrt(v.valore) * 3.2); },
  sento: (v) => { if (!['agisce', 'chiede'].includes(stato)) { nota(''); scritta(v.testo, 'detto'); } },
  detto(v) { nota(''); scritta(v.testo, 'detto'); if (aperto) riempi(); },
  risposta: (v) => { if ($('domanda').hidden) scritta(v.testo, 'risposta'); },
  consulta: (v) => nota(`Leggo ${v.nome}`),
  fonte: (v) => nota(`Dalla nota ${v.nome}`),
  avviso(v) { scritta(v.testo, 'detto'); torna(6000); },
  conferma(v) { scritta(v.etichetta, 'risposta'); nota('Serve il tuo sì'); chiede(true); },
  conferma_chiusa() { chiede(false); nota(''); },
  chiudi() { centro(false); scritta('', ''); nota(''); sopra = false; $('campo').blur(); forma(); },
  // Il mouse sopra la telecamera o la capsula: si apre dopo un attimo, si richiude con calma.
  sopra(v) {
    clearTimeout(uscita);
    if (v.zona >= 0) uscita = setTimeout(() => { sopra = true; forma(); }, radice.dataset.forma === 'chiusa' ? 160 : 0);
    else uscita = setTimeout(() => { sopra = false; forma(); }, 700);
  },
};

listen('ultron', ({ payload }) => arrivi[payload.tipo]?.(payload));
invoke('foto').then((v) => arrivi.tutto(v));

$('modulo').addEventListener('submit', (e) => {
  e.preventDefault();
  const testo = $('campo').value.trim();
  // La richiesta può riguardare la finestra in cui si stava lavorando: la tastiera torna lì prima.
  if (testo) { $('campo').value = ''; $('campo').blur(); centro(false); invoke('restituisci').then(() => invoke('invia', { testo })); }
});
$('testo').addEventListener('click', () => { scritta('', ''); nota(''); $('campo').focus(); });
$('microfono').addEventListener('click', () => invoke('microfono'));
$('t-microfono').addEventListener('click', () => invoke('microfono'));
$('t-voce').addEventListener('click', () => invoke('muta').then(riempi));
$('t-posta').addEventListener('click', () => { invoke('ricollega'); setTimeout(riempi, 400); setTimeout(riempi, 9000); });
$('t-decisione').addEventListener('click', () => { if ($('t-decisione').getAttribute('aria-pressed') === 'false') { centro(false); invoke(['chiave', 'scelta'].includes(decisione) ? 'prepara_ultron' : 'credito'); } });
$('cambia-voce').addEventListener('click', () => { centro(false); invoke('scegli_voce'); });
$('esci').addEventListener('click', () => invoke('esci'));
$('stop').addEventListener('click', () => invoke('ferma'));
$('apri').addEventListener('click', () => centro(!aperto));
$('occhio').addEventListener('click', () => centro(!aperto));
$('si').addEventListener('click', () => invoke('conferma', { si: true }));
$('no').addEventListener('click', () => invoke('conferma', { si: false }));
// Un pulsante della capsula non tiene la tastiera per sé.
$('capsula').addEventListener('click', (e) => { if (e.target.closest('button') && !aperto) invoke('restituisci'); });
$('campo').addEventListener('focus', forma);
$('campo').addEventListener('blur', forma);
addEventListener('keydown', (e) => { if (e.key !== 'Escape') return; if (aperto) centro(false); else { $('campo').blur(); invoke('ferma'); } });
addEventListener('blur', () => { centro(false); if (!$('campo').value) $('campo').blur(); });

// ---- L'iride: si apre quando ascolta, segue la voce, si stringe e gira quando lavora.
function meta(i, n, t) {
  const a = i / n * Math.PI * 2;
  switch (stato) {
    case 'ascolta': return [10, 14 + liscio * 11 * (.55 + .45 * Math.sin(a * 5 + t * 5)), .55 + liscio * .45];
    case 'pensa': { const onda = (Math.cos(a - t * 4.5) + 1) / 2; return [10, 13 + onda * 6, .2 + onda * .8]; }
    case 'agisce': { const passo = i % 6 < 4 ? 1 : 0; return [7, 11 + passo * 9, .25 + passo * .75]; }
    case 'parla': return [9 - 2 * Math.sin(t * 6), 16 + 4 * Math.sin(a * 3 + t * 9) + 3 * Math.sin(a * 7 - t * 13), .95];
    case 'chiede': return [12, 20, i % 2 ? .3 : 1];
    default: return [12, 17, .55];
  }
}

// La forma dell'iride segue la voce.
let aspetto = 'enzo', giro = 0, liscio = 0, prima = performance.now();
function iride(tela, raggi) {
  const ctx = tela.getContext('2d'), lato = tela.width, scala = lato / 56;
  const dentro = new Float32Array(raggi).fill(12), fuori = new Float32Array(raggi).fill(17), forza = new Float32Array(raggi).fill(.5);
  const dipingi = FORME.pittore();
  return (dt, t, colore) => {
    const passo = Math.min(1, dt * 12);
    ctx.setTransform(scala, 0, 0, scala, lato / 2, lato / 2);
    ctx.clearRect(-28, -28, 56, 56);
    ctx.strokeStyle = ctx.fillStyle = colore;
    for (let i = 0; i < raggi; i++) {
      const [d, f, o] = meta(i, raggi, t);
      dentro[i] += (d - dentro[i]) * passo;
      fuori[i] += (f - fuori[i]) * passo;
      forza[i] += (o - forza[i]) * passo;
    }
    const fermo = calmo.matches || ['riposo', 'avvio', 'chiede'].includes(stato);
    const uguale = dipingi(aspetto, { ctx, n: raggi, da: dentro, a: fuori, forza, giro: giro - Math.PI / 2, spesso: raggi > 24 ? 1.7 : 3 }, dt, fermo ? 0 : stato === 'parla' ? 2 : 1);
    return uguale && Math.abs(fuori[0] - 17) < .05;
  };
}
const grande = iride($('iride'), 40), piccola = iride($('iride-piccola'), 16);

function disegna(ora) {
  const dt = Math.min(.05, (ora - prima) / 1000), t = calmo.matches ? 0 : ora / 1000;
  prima = ora;
  liscio += (livello - liscio) * Math.min(1, dt * 14);
  if (stato === 'agisce' && !calmo.matches) giro += dt * 1.5;
  const colore = ['riposo', 'avvio'].includes(stato) ? '#a3a6ad' : getComputedStyle(radice).getPropertyValue('--accento').trim();
  piccola(dt, t, colore);
  const ferma = grande(dt, t, colore);
  // A riposo non c'è niente da animare: pochi fotogrammi al secondo bastano.
  if (stato === 'riposo' && ferma) setTimeout(() => requestAnimationFrame(disegna), 250);
  else requestAnimationFrame(disegna);
}
requestAnimationFrame(disegna);
