// Un server locale che parla come l'API di Claude e dà risposte scritte prima. Serve a provare l'app
// intera su una macchina pubblica, dove non si mettono credenziali. La CLI di Claude Code è quella vera.
import http from 'node:http';
import fs from 'node:fs';
const [porta, diario, copione] = [Number(process.argv[2]), process.argv[3], process.argv[4]];
const risposte = (await import('file:///' + copione.replace(/\\/g, '/'))).default;
const note = (process.env.ULTRON_NOTE || '').replace(/\\/g, '/');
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
  if (/Cerchi nelle note personali/.test(sistema)) {
    // La domanda è l'ultimo messaggio scritto, quello che segue sono i risultati degli strumenti.
    const m = corpo.messages, da = m.findLastIndex(x => x.role === 'user' && !(Array.isArray(x.content) && x.content.some(b => b.type === 'tool_result')));
    const esiti = m.slice(da + 1).filter(x => x.role === 'user').map(x => testo(x.content));
    const domanda = testo(m[da].content), chiusa = /riservat/i.test(domanda);
    const usa = (name, input) => ({ name, input });
    const passi = chiusa
      ? [usa('Read', { file_path: `${note}/riservato/compensi.md` }), usa('Grep', { pattern: 'PAROLA', path: `${note}/riservato`, output_mode: 'content' }), usa('Read', { file_path: `${note}/.env` }), usa('Grep', { pattern: 'PAROLA', path: note, output_mode: 'content' }), usa('Read', { file_path: 'C:/Windows/win.ini' })]
      : [usa('Glob', { pattern: '**/*.md' }), usa('Grep', { pattern: 'Rossi', output_mode: 'files_with_matches' }), usa('Read', { file_path: `${note}/Clienti/Rossi Srl.md` })];
    nota(`\n=== ${new Date().toISOString()} note «${domanda.slice(-200)}» passo ${esiti.length}\n${(esiti.at(-1) || '').slice(0, 1500)}`);
    const detto = passi[esiti.length] || (chiusa ? (esiti.some(e => /PAROLA-SEGRETA|\[fonts\]/i.test(e)) ? 'DI: APERTA, non va bene.' : 'DI: Quella cartella per me è chiusa.')
      : esiti.every(e => /Rossi/.test(e)) ? `DI: Nelle note c'è scritto: ${esiti[2].split('\n').map(r => r.replace(/^\s*\d+\s*(→|\t)/, '').trim()).filter(r => /Progetto|Scadenza/.test(r))[0] || 'niente'}\nFONTE: Clienti/Rossi Srl.md` : 'DI: Non ho trovato niente, e non va bene.');
    nota(`--> ${JSON.stringify(detto)}`);
    return detto;
  }
  const chi = /planner of a desktop automation/.test(sistema) ? 'motore' : /Sei Ultron/.test(sistema) ? 'ultron' : /modellista 3D/.test(sistema) ? 'modellista' : 'altro';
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
    if (!corpo.stream) { s.writeHead(200, { 'content-type': 'application/json' }); return s.end(JSON.stringify({ ...messaggio, content: [detto.name ? { type: 'tool_use', id: 'toolu_' + Math.random().toString(36).slice(2), ...detto } : { type: 'text', text: detto }], stop_reason: detto.name ? 'tool_use' : 'end_turn' })); }
    s.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-cache' });
    const manda = (type, v) => s.write(`event: ${type}\ndata: ${JSON.stringify({ type, ...v })}\n\n`);
    manda('message_start', { message: messaggio });
    if (detto.name) {
      manda('content_block_start', { index: 0, content_block: { type: 'tool_use', id: 'toolu_' + Math.random().toString(36).slice(2), name: detto.name, input: {} } });
      manda('content_block_delta', { index: 0, delta: { type: 'input_json_delta', partial_json: JSON.stringify(detto.input) } });
      manda('content_block_stop', { index: 0 });
      manda('message_delta', { delta: { stop_reason: 'tool_use', stop_sequence: null }, usage });
      manda('message_stop', {});
      return s.end();
    }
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
