#!/bin/zsh
# Accende Ultron per registrare lo schermo: note inventate, niente mail né calendario, ricordi e compiti a parte.
cd "${0:A:h}" || exit 1
dati="$HOME/Library/Application Support/Ultron"
if lsof -t "$dati/aperto" >/dev/null 2>&1; then
  print "Ultron è già acceso, con le tue note e la tua posta. Apri il centro di controllo, premi Esci e rilancia questo file."
  exit 1
fi
export ULTRON_NOTE="$PWD/examples/note-video"
export ULTRON_SENZA_POSTA=1
export ULTRON_RICORDI="$dati/ricordi-video.json"
export ULTRON_AVVIO="Avvia per il video.command"
exec zsh "Avvia Ultron.command"
