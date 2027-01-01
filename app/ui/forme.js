// Le forme di Ultron, una per voce. Partono tutte dallo stesso profilo: per ogni angolo da dove a dove arriva la
// luce e quanto è forte. Le usano la capsula e la finestra della prima accensione. Il foglio è largo 56, con lo
// zero al centro.
const FORME = (() => {
  const GIRO = Math.PI * 2;
  const media = (v) => v.reduce((a, b) => a + b, 0) / v.length;
  const TRATTI = {
    // Una raggiera.
    enzo({ ctx, n, da, a, forza, giro, spesso, luce }) {
      ctx.lineWidth = spesso;
      for (let i = 0; i < n; i++) {
        const g = i / n * GIRO + giro, x = Math.cos(g), y = Math.sin(g);
        ctx.globalAlpha = forza[i] * luce;
        ctx.beginPath();
        ctx.moveTo(x * da[i], y * da[i]);
        ctx.lineTo(x * a[i], y * a[i]);
        ctx.stroke();
      }
    },
    // Onde morbide, una dentro l'altra.
    stefano({ ctx, n, da, a, forza, giro, spesso, luce, fase }) {
      const quante = spesso > 1 ? 3 : 5, piena = media(forza);
      ctx.lineWidth = spesso * (quante > 3 ? 1.5 : 1);
      for (let k = 0; k < quante; k++) {
        const quota = k / (quante - 1), gira = giro + fase * (k % 2 ? -.5 : .5) + k * .5;
        const punto = (i) => { const j = (i + n) % n, r = da[j] + (a[j] - da[j]) * quota, g = i / n * GIRO + gira; return [Math.cos(g) * r, Math.sin(g) * r]; };
        ctx.globalAlpha = piena * luce * (1 - quota * .55);
        ctx.beginPath();
        for (let i = 0; i <= n; i++) {
          const [x, y] = punto(i), [u, v] = punto(i + 1);
          if (!i) ctx.moveTo((x + u) / 2, (y + v) / 2); else ctx.quadraticCurveTo(x, y, (x + u) / 2, (y + v) / 2);
        }
        ctx.stroke();
      }
    },
    // Punti, più piccoli verso fuori.
    marco({ ctx, n, da, a, forza, giro, spesso, luce }) {
      const file = spesso > 1 ? 3 : 5, raggi = spesso > 2 ? 9 : spesso > 1 ? 14 : n / 2, grande = spesso > 2 ? 2 : spesso > 1 ? 1.5 : .85;
      for (let b = 0; b < raggi; b++) {
        const i = Math.round(b / raggi * n) % n, g = b / raggi * GIRO + giro, x = Math.cos(g), y = Math.sin(g);
        for (let k = 0; k < file; k++) {
          const r = da[i] + (a[i] - da[i]) * k / (file - 1);
          ctx.globalAlpha = forza[i] * luce * (1 - k / file * .5);
          ctx.beginPath();
          ctx.arc(x * r, y * r, grande * (1 - k / file * .6), 0, GIRO);
          ctx.fill();
        }
      }
    },
    // Lame che si avvitano.
    darko({ ctx, n, da, a, forza, giro, spesso, luce }) {
      const salto = spesso > 1 ? 2 : 1;
      ctx.lineWidth = spesso * (salto > 1 ? 1 : 1.15);
      for (let i = 0; i < n; i += salto) {
        const g = i / n * GIRO + giro, lungo = a[i] - da[i], piega = .35 + lungo * .055;
        ctx.globalAlpha = forza[i] * luce;
        ctx.beginPath();
        ctx.moveTo(Math.cos(g) * da[i], Math.sin(g) * da[i]);
        ctx.quadraticCurveTo(Math.cos(g + piega * .2) * (da[i] + lungo * .7), Math.sin(g + piega * .2) * (da[i] + lungo * .7), Math.cos(g + piega) * a[i], Math.sin(g + piega) * a[i]);
        ctx.stroke();
      }
    },
    // Archi che girano uno contro l'altro.
    lorenzo({ ctx, n, da, a, forza, giro, spesso, luce, fase }) {
      const giri = spesso > 1 ? [[2, 1.1], [3, -1.7]] : [[2, 1.1], [3, -1.7], [5, .8], [4, -2.3]];
      const piena = media(forza), base = media(da);
      ctx.lineWidth = spesso * (spesso > 1 ? 1.5 : 2.2);
      giri.forEach(([quanti, corre], k) => {
        for (let i = 0; i < quanti; i++) {
          const g = i / quanti * GIRO + giro + fase * corre + k, lungo = GIRO / quanti * (.5 + .22 * Math.sin(k * 2 + i));
          const vicino = Math.round(((i / quanti) * n + k * 7)) % n;
          ctx.globalAlpha = piena * luce * (1 - k * .15);
          ctx.beginPath();
          ctx.arc(0, 0, base + (a[vicino] - base) * (k + .15) / (giri.length - .5), g, g + lungo);
          ctx.stroke();
        }
      });
    },
    // Poche barre larghe.
    roberto({ ctx, n, da, a, forza, giro, spesso, luce }) {
      const barre = spesso > 1 ? 10 : 20, passo = n / barre, base = media(da);
      ctx.lineWidth = GIRO * base / barre * .56;
      ctx.lineCap = 'butt';
      for (let b = 0; b < barre; b++) {
        const i = Math.round(b * passo) % n, g = b / barre * GIRO + giro, x = Math.cos(g), y = Math.sin(g);
        ctx.globalAlpha = forza[i] * luce;
        ctx.beginPath();
        ctx.moveTo(x * da[i], y * da[i]);
        ctx.lineTo(x * a[i], y * a[i]);
        ctx.stroke();
      }
    },
    // Il filo di una registrazione, chiuso in cerchio.
    registrata({ ctx, n, da, a, forza, giro, spesso, luce }) {
      const punti = spesso > 1 ? n : n * 2;
      ctx.lineWidth = spesso * (spesso > 1 ? .8 : 1.1);
      ctx.lineJoin = 'round';
      ctx.globalAlpha = media(forza) * luce;
      ctx.beginPath();
      for (let p = 0; p < punti; p++) {
        const i = Math.floor(p / punti * n), g = p / punti * GIRO + giro, mezzo = (da[i] + a[i]) / 2;
        const ampia = (a[i] - da[i]) / 2 * (.3 + .7 * Math.abs(Math.sin(p * .41) * Math.cos(p * .13))), r = mezzo + (p % 2 ? ampia : -ampia);
        ctx[p ? 'lineTo' : 'moveTo'](Math.cos(g) * r, Math.sin(g) * r);
      }
      ctx.closePath();
      ctx.stroke();
    },
  };

  /// Chi disegna tiene il segno della forma che c'era: quando cambia, una si stringe mentre l'altra si apre.
  function pittore() {
    const luci = new Map();
    let fase = 0;
    return (quale, dati, dt, corsa) => {
      const voluta = Object.hasOwn(TRATTI, quale) ? quale : 'enzo';
      if (!luci.size) luci.set(voluta, 1);
      if (!luci.has(voluta)) luci.set(voluta, 0);
      fase += dt * corsa;
      const { ctx } = dati;
      for (const [nome, c_era] of luci) {
        const luce = nome === voluta ? Math.min(1, c_era + (1.02 - c_era) * Math.min(1, dt * 9)) : c_era - c_era * Math.min(1, dt * 12);
        if (luce < .02 && nome !== voluta) { luci.delete(nome); continue; }
        luci.set(nome, luce);
        ctx.save();
        ctx.scale(.7 + .3 * luce, .7 + .3 * luce);
        ctx.lineCap = 'round';
        TRATTI[nome]({ ...dati, luce, fase });
        ctx.restore();
      }
      return luci.size === 1 && luci.get(voluta) === 1;
    };
  }
  return { nomi: Object.keys(TRATTI), pittore };
})();
