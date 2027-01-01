// Un server locale che parla come l'API di Claude e dà risposte scritte prima. Serve a provare l'app
// intera su una macchina pubblica, dove non si mettono credenziali. La CLI di Claude Code è quella vera.
import http from 'node:http';
import fs from 'node:fs';
const [porta, diario, copione] = [Number(process.argv[2]), process.argv[3], process.argv[4]];
const risposte = (await import('file:///' + copione.replace(/\\/g, '/'))).default;
const nota = r => fs.appendFileSync(diario, r + '\n');
const testo = c => typeof c === 'string' ? c : (c || []).map(b => b.type === 'text' ? b.text : b.type === 'image' ? '[immagine]' : b.type === 'tool_result' ? testo(b.content) : '').join('\n');
function rispondi(corpo) {
  const sistema = testo(corpo.system);
  const utenti = (corpo.messages || []).filter(m => m.role === 'user').map(m => testo(m.content));
  const ultimo = utenti.at(-1) || '';
  let richiesta = '';
  utenti.forEach((t, i) => { const m = [...t.matchAll(/Richiesta: (.*)/g)].at(-1); if (m) { richiesta = m[1]; } });
  // Ogni messaggio ripete la richiesta: il passo è quante volte di fila è arrivata la stessa.
  const quali = utenti.map(t => ([...t.matchAll(/Richiesta: (.*)/g)].at(-1) || [])[1]).filter(Boolean);
  let passo = -1;
  for (let i = quali.length - 1; i >= 0 && quali[i] === richiesta; i--) passo++;
  passo = Math.max(passo, 0);
  const chi = /planner of a desktop automation/.test(sistema) ? 'motore' : /Sei Ultron/.test(sistema) ? 'ultron' : 'altro';
  nota(`\n=== ${new Date().toISOString()} ${chi} ${corpo.model} «${richiesta}» passo ${passo}\n${ultimo.slice(-2500)}`);
  const trovata = risposte.find(r => (r.chi || 'ultron') === chi && r.se.test(chi === 'ultron' ? richiesta : ultimo));
  let detto = trovata ? trovata.passi[Math.min(passo, trovata.passi.length - 1)] : chi === 'ultron' ? 'DI: Questa non è nel copione.' : 'OK';
  if (typeof detto === 'function') detto = detto(ultimo, { richiesta, passo });
  nota(`--> ${detto}`);
  return detto;
}
http.createServer((q, s) => {
  let dati = '';
  q.on('data', d => dati += d).on('end', () => {
    if (!q.url.startsWith('/v1/messages')) { nota(`${q.method} ${q.url}`); s.writeHead(q.method === 'HEAD' ? 200 : 404, { 'content-type': 'application/json' }); return s.end('{}'); }
    const corpo = JSON.parse(dati || '{}');
    if (q.url.includes('count_tokens')) { s.writeHead(200, { 'content-type': 'application/json' }); return s.end('{"input_tokens":1000}'); }
    const detto = rispondi(corpo), usage = { input_tokens: 1000, output_tokens: 50, cache_creation_input_tokens: 0, cache_read_input_tokens: 0 };
    const messaggio = { id: 'msg_' + Math.random().toString(36).slice(2), type: 'message', role: 'assistant', model: corpo.model, content: [], stop_reason: null, stop_sequence: null, usage };
    if (!corpo.stream) { s.writeHead(200, { 'content-type': 'application/json' }); return s.end(JSON.stringify({ ...messaggio, content: [{ type: 'text', text: detto }], stop_reason: 'end_turn' })); }
    s.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-cache' });
    const manda = (type, v) => s.write(`event: ${type}\ndata: ${JSON.stringify({ type, ...v })}\n\n`);
    manda('message_start', { message: messaggio });
    manda('content_block_start', { index: 0, content_block: { type: 'text', text: '' } });
    const pezzi = detto.match(/[\s\S]{1,24}/g) || [''];
    const avanti = i => {
      if (i < pezzi.length) { manda('content_block_delta', { index: 0, delta: { type: 'text_delta', text: pezzi[i] } }); return setTimeout(avanti, 12, i + 1); }
      manda('content_block_stop', { index: 0 });
      manda('message_delta', { delta: { stop_reason: 'end_turn', stop_sequence: null }, usage });
      manda('message_stop', {});
      s.end();
    };
    setTimeout(avanti, 250, 0);
  });
}).listen(porta, '127.0.0.1', () => nota(`pronto su ${porta}`));
