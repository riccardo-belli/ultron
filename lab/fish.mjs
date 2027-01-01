// Al posto di Fish Audio: risponde con un WAV fatto come il suo, con le misure non ancora note e la sua parte in più.
import http from 'node:http';
import fs from 'node:fs';
const [porta, diario, voci] = [Number(process.argv[2]), process.argv[3], process.argv[4]];
const nota = r => fs.appendFileSync(diario, r + '\n');
const quale = t => /Sono Ultron/.test(t) ? 'detto-chi' : /calcolatrice/i.test(t) ? 'detto-calcolatrice' : 'detto-altro';
http.createServer((q, s) => {
  const pezzi = [];
  q.on('data', d => pezzi.push(d)).on('end', () => {
    const corpo = Buffer.concat(pezzi), tipo = q.headers['content-type'];
    const testo = tipo === 'application/json' ? JSON.parse(corpo).text : corpo.toString('latin1');
    nota(`${new Date().toISOString()} ${q.method} ${q.url} ${tipo} ${q.headers.model} ${corpo.length} byte chiave ${!!q.headers.authorization}: ${tipo === 'application/json' ? corpo : '(campione)'}`);
    const suono = fs.readFileSync(`${voci}/${quale(testo)}.wav`), dati = suono.subarray(suono.indexOf('data') + 8);
    const testa = Buffer.concat([Buffer.from('RIFF'), Buffer.from([0x8a, 0xff, 0xff, 0xff]), Buffer.from('WAVEfmt '), Buffer.from([16, 0, 0, 0, 1, 0, 1, 0, 0x44, 0xac, 0, 0, 0x88, 0x58, 1, 0, 2, 0, 16, 0]), Buffer.from('fshw'), Buffer.from([4, 0, 0, 0, 1, 2, 3, 4]), Buffer.from('data'), Buffer.from([0x66, 0xff, 0xff, 0xff])]);
    s.writeHead(200, { 'content-type': 'audio/wav', 'transfer-encoding': 'chunked' });
    setTimeout(() => s.write(testa), 180);
    setTimeout(() => s.end(dati), 260);
  });
}).listen(porta, '127.0.0.1', () => nota(`pronto su ${porta}`));
