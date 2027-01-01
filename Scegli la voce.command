#!/bin/zsh
# Apre nel browser la pagina per scegliere la voce di Ultron. La pagina si spegne da sola.
cd "${0:A:h}" || exit 1
app=target/release/ultron
if [[ ! -x $app ]]; then
  print "Manca la versione compilata. Lancia prima scripts/installa.sh"
  exit 1
fi
nohup "$app" --voci >/dev/null 2>&1 &!
print "La pagina si apre nel browser. Questa finestra si può chiudere."
