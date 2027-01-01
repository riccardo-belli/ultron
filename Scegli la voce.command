#!/bin/zsh
# Apre la pagina per scegliere la voce di Ultron.
cd "${0:A:h}" || exit 1
lsof -nP -iTCP:8794 -sTCP:LISTEN >/dev/null 2>&1 || { nohup python3 -I scripts/scegli-voce/server.py >/dev/null 2>&1 &!; }
for _ in {1..40}; do curl -s -o /dev/null http://127.0.0.1:8794/ && break; sleep .25; done
# Il collegamento va dato al Chrome vero: «open» può finire in una copia invisibile.
chrome="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
if [[ -x $chrome ]]; then "$chrome" http://127.0.0.1:8794/ >/dev/null 2>&1 &!; else open http://127.0.0.1:8794/; fi
