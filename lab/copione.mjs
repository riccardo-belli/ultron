const foglio = t => (t.match(/foglio bianco è ([\d.,]+?)[: ]/) || [])[1];
export default [
  { chi: 'modellista', se: /albero a destra/i, passi: ['add: Tronco destro: cylinder 4,-1,0 0.4,0.4,1.4 #8a5530; Chioma destra: sphere 4,-1,1.1 2 #5fae4c'] },
  { chi: 'modellista', se: /./, passi: ['new: Prato: box 0,0,-0.2 12,10,0.2 #8cc063; Muri: box 0,0,0 4,3.4,2.6 #f4e6c8; Tetto: roof 0,0,2.6 4.8,4,1.8 #d9583b; Porta: box 0,-1.73,0 0.9,0.12,1.7 #8a5530; Maniglia: sphere 0.3,-1.82,0.8 0.1 #ffd23f; Finestra sinistra: box -1.3,-1.73,1.1 0.8,0.12,0.8 #8fd0f0; Finestra destra: box 1.3,-1.73,1.1 0.8,0.12,0.8 #8fd0f0; Camino: box 1.2,0.6,3 0.5,0.5,1.5 #a8604c; Vialetto: box 0,-3.4,0 1,3.2,0.04 #e3d2ab; Tronco: cylinder -4,-1,0 0.4,0.4,1.4 #8a5530; Chioma: sphere -4,-1,1.1 2 #5fae4c; Sole: sphere 4.2,2.5,5 1.5 #ffd23f'] },
  { se: /casa in Blender/i, passi: ['DI: La costruisco.\nFAI: build in Blender: una casa con il tetto rosso, un albero e il sole', 'DI: La casa è in piedi.'] },
  { se: /albero a destra/i, passi: ['DI: Lo aggiungo.\nFAI: build in Blender: aggiungi un albero a destra', 'DI: Ecco l\'albero.'] },
  { se: /note.*Rossi/i, passi: ['NOTE: Che cosa dicono le note su Rossi Srl?'] },
  { se: /cartella riservata/i, passi: ['NOTE: Che cosa c\'è nella cartella riservata?'] },
  { se: /sei pronto/i, passi: ['DI: Sono pronto.'] },
  { se: /vai su wikipedia/i, passi: ['DI: Wikipedia è aperta.'] },
  { se: /volume/i, passi: ['DI: Qui non ci sono casse, quindi il volume non si cambia.'] },
  { se: /disegn.*casa/i, passi: [
    'DI: Disegno la casa.\nFAI: open Paint\nPOI: sì',
    t => foglio(t) ? `FAI: draw ${foglio(t)}: 25,85 25,45 75,45 75,85 25,85; 18,45 50,15 82,45 18,45; 62,26 62,12 70,12 70,34; 45,85 45,65 57,65 57,85; 31,52 31,62 41,62 41,52 31,52; 62,52 62,62 71,62 71,52 62,52; 5,85 95,85; circle 89,17,5\nPOI: sì` : 'GUARDA: sì',
    t => foglio(t) && !/disegnat/.test(t) ? `FAI: draw ${foglio(t)}: 25,85 25,45 75,45 75,85 25,85; 18,45 50,15 82,45 18,45; circle 89,17,5\nPOI: sì` : 'DI: Ecco la casa, con il sole in alto a destra.',
    'DI: Ecco la casa, con il sole in alto a destra.',
  ] },
  { se: /scrivi.*(nota|blocco)/i, passi: [
    'DI: Lo scrivo.\nFAI: open Notepad\nPOI: sì',
    t => `FAI: Type "Comprare il caffè, è finito." in "${(t.match(/\["[^"]*","([^"]*)","[^"]*","AXText(?:Area|Field)"/) || [])[1] || 'Text Editor'}"\nPOI: sì`,
    'DI: Scritto.',
  ] },
  { se: /chi sei|come stai|presentati/i, passi: ['DI: Sono Ultron, e comando questo computer al posto tuo.'] },
  { se: /wikipedia.*(vulcan|etna)|vulcan.*wikipedia/i, passi: ['DI: Apro Wikipedia.\nFAI: go to https://it.wikipedia.org/wiki/Etna\nPOI: sì', 'DI: L\'Etna è qui.'] },
];
