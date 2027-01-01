const foglio = t => (t.match(/foglio bianco è ([\d.,]+?)[: ]/) || [])[1];
export default [
  { se: /disegn.*casa/i, passi: [
    'DI: Disegno la casa.\nFAI: open Paint\nPOI: sì',
    t => foglio(t) ? `FAI: draw ${foglio(t)}: 25,85 25,45 75,45 75,85 25,85; 18,45 50,15 82,45 18,45; 62,26 62,12 70,12 70,34; 45,85 45,65 57,65 57,85; 31,52 31,62 41,62 41,52 31,52; 62,52 62,62 71,62 71,52 62,52; 5,85 95,85; circle 89,17,5\nPOI: sì` : 'GUARDA: sì',
    t => foglio(t) && !/disegnat/.test(t) ? `FAI: draw ${foglio(t)}: 25,85 25,45 75,45 75,85 25,85; 18,45 50,15 82,45 18,45; circle 89,17,5\nPOI: sì` : 'DI: Ecco la casa, con il sole in alto a destra.',
    'DI: Ecco la casa, con il sole in alto a destra.',
  ] },
  { se: /scrivi.*(nota|blocco)/i, passi: [
    'DI: Lo scrivo.\nFAI: open Notepad\nPOI: sì',
    t => { const m = t.match(/"label":"([^"]*)"[^}]*"role":"AXTextArea"|AXTextArea[^\n]*?"([^"]+)"/); return `FAI: Type "Comprare il caffè, è finito." in "${(m && (m[1] || m[2])) || 'Editor di testo'}"\nPOI: sì`; },
    'DI: Scritto.',
  ] },
  { se: /chi sei|come stai|presentati/i, passi: ['DI: Sono Ultron, e comando questo computer al posto tuo.'] },
  { se: /wikipedia.*(vulcan|etna)|vulcan.*wikipedia/i, passi: ['DI: Apro Wikipedia.\nFAI: go to https://it.wikipedia.org/wiki/Etna\nPOI: sì', 'DI: L\'Etna è qui.'] },
];
