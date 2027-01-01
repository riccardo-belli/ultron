#!/bin/zsh
# Accende Ultron. Parte dal Terminale perché macOS dà a lui i permessi per schermo, mouse e microfono.
cd "${0:A:h}" || exit 1
app=target/release/ultron
dati="$HOME/Library/Application Support/Ultron"
if [[ ! -x $app ]]; then
  print "Manca la versione compilata. Lancia prima scripts/installa.sh"
  exit 1
fi
export HF_HUB_DISABLE_TELEMETRY=1 DO_NOT_TRACK=1
# Le impostazioni stanno in .env e vincono su quelle ereditate dal Terminale. «Avvia per il video» fissa le sue.
for nome in FISH_AUDIO_API_KEY GEMINI_API_KEY ULTRON_NOTE ULTRON_POSTA ULTRON_CALENDARIO ULTRON_SENZA_POSTA ULTRON_CHIEDE ULTRON_RIFLESSI; do
  [[ $ULTRON_AVVIO == *video* && $nome == (ULTRON_NOTE|ULTRON_SENZA_POSTA|ULTRON_CALENDARIO) ]] && continue
  # Spazi in coda e virgolette intorno non fanno parte del valore.
  valore="$(sed -n "s/^$nome=//p" .env 2>/dev/null | tail -1 | tr -d '\r' | sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//; s/^"(.*)"$/\1/; s/^'\''(.*)'\''$/\1/')"
  [[ -n $valore ]] && export "$nome=$valore"
done
[[ $ULTRON_NOTE == '~/'* ]] && ULTRON_NOTE="$HOME/${ULTRON_NOTE#\~/}"
case ${ULTRON_SENZA_POSTA:l} in (''|0|no|false|off) unset ULTRON_SENZA_POSTA ;; esac
mkdir -p "$dati"
# La voce scelta nella pagina «Scegli la voce». Senza, vale quella scritta nell'app.
if [[ -z $ULTRON_VOCE && -r "$dati/voce-scelta" ]]; then
  # La voce e poi il modello. Nel nome di una voce ci possono essere spazi: il modello è l'ultima parola.
  read -r scelta < "$dati/voce-scelta"
  export ULTRON_VOCE="${scelta% *}" ULTRON_VOCE_MODELLO="${scelta##* }"
fi
if lsof -t "$dati/aperto" >/dev/null 2>&1; then
  print "Ultron è già acceso: sta in alto, sotto la telecamera. Premi \\ due volte e parla."
  exit 0
fi
# La pagina della voce riaccende Ultron nello stesso modo.
print -r -- "${ULTRON_AVVIO:-Avvia Ultron.command}" > "$dati/avvio"
if [[ -z $FISH_AUDIO_API_KEY ]]; then
  print "Manca la chiave di Fish Audio, senza cui Ultron non parla."
  exec zsh "Prepara Ultron.command"
fi
# In coda, così «cancella la storia» può svuotare il registro anche mentre Ultron ci scrive.
: > "$dati/ultron.log"
nohup "$app" >> "$dati/ultron.log" 2>&1 &!
sleep 2
if lsof -t "$dati/aperto" >/dev/null 2>&1; then
  print "Ultron è acceso. Premi \\ due volte e parla. Questa finestra si può chiudere."
else
  print "Ultron non è partito. Il motivo è qui:"
  tail -5 "$dati/ultron.log"
fi
