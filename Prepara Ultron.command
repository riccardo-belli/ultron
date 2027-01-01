#!/bin/zsh
# Apre la finestra che accompagna la prima accensione: chiavi, voce, permessi.
cd "${0:A:h}" || exit 1
app=target/release/ultron
if [[ ! -x $app ]]; then
  print "Manca la versione compilata. Fai prima doppio clic su «Installa Ultron.command»."
  exit 1
fi
nohup "$app" --prepara >/dev/null 2>&1 &!
print "Si apre la finestra di Ultron. Questa si può chiudere."
