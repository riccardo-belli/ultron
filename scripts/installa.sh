#!/bin/zsh
# Prepara Ultron da zero: controlla che cosa manca, scarica il modello che capisce la voce, crea «.env» e compila.
# Si può rilanciare quando vuoi: quello che c'è già non si scarica due volte e «.env» non si tocca.
emulate -L zsh
setopt no_unset pipe_fail
repo="${0:A:h:h}"
cd "$repo" || exit 1
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:/opt/homebrew/bin:/opt/homebrew/opt/rustup/bin:/usr/local/bin:$PATH"
voce="$HOME/Library/Application Support/Ultron/voce"
manca=0

no() { print "✗ $1"; print "  $2"; manca=1 }
si() { print "✓ $1" }

print "Controllo che cosa c'è\n"
if [[ $(uname -m) == arm64 ]]; then si "Mac con Apple Silicon"; else no "Serve un Mac con Apple Silicon (M1 o successivo)" "Su Intel Ultron non funziona."; fi
versione="$(sw_vers -productVersion)"
if (( ${versione%%.*} >= 14 )); then si "macOS $versione"; else no "Serve macOS 14 o successivo, qui c'è $versione" "Si aggiorna da Impostazioni di Sistema, Generali."; fi
if xcode-select -p >/dev/null 2>&1; then si "Strumenti da riga di comando di Apple"; else no "Mancano gli strumenti da riga di comando di Apple" "Si mettono con: xcode-select --install"; fi
if command -v rustup >/dev/null; then si "Rust"; else no "Manca Rust" "Si installa da https://rustup.rs oppure con: brew install rustup"; fi
if command -v claude >/dev/null; then
  if env -u ANTHROPIC_API_KEY -u ANTHROPIC_AUTH_TOKEN claude auth status >/dev/null 2>&1; then si "Claude Code, con l'accesso fatto"; else no "Claude Code c'è ma non hai fatto l'accesso" "Si fa con: claude auth login"; fi
else
  no "Manca Claude Code" "Si installa da https://code.claude.com/docs/en/quickstart, poi: claude auth login"
fi
if (( manca )); then
  print "\nSistema le voci con la ✗ e rilancia scripts/installa.sh"
  exit 1
fi

# nome, impronta sha256, indirizzo. Un file con un'impronta diversa si butta.
prendi() {
  local nome=$1 impronta=$2 indirizzo=$3
  [[ -f $nome && $(shasum -a 256 "$nome" | cut -d' ' -f1) == $impronta ]] && return 0
  # Una copia intera rimasta a metà strada non si riscarica.
  if [[ ! -f $nome.parte || $(shasum -a 256 "$nome.parte" | cut -d' ' -f1) != $impronta ]]; then
    print "Scarico $nome"
    curl -fL --retry 3 -C - --progress-bar -o "$nome.parte" "$indirizzo" || { print "✗ Lo scaricamento di $nome si è fermato. Rilancia scripts/installa.sh: riparte da dove era arrivato."; exit 1 }
  fi
  if [[ $(shasum -a 256 "$nome.parte" | cut -d' ' -f1) != $impronta ]]; then
    rm -f "$nome.parte"
    print "✗ $nome non è quello giusto: l'impronta non torna. L'ho buttato: rilancia scripts/installa.sh."
    exit 1
  fi
  mv -f "$nome.parte" "$nome"
}

# Toglie da un pacchetto Python solo le librerie, già con il nome che cerca Ultron.
estrai() {
  local pacchetto=$1 dentro=$2 nome=$3
  unzip -p "$pacchetto" "$dentro" > "$nome.parte" && [[ -s $nome.parte ]] && mv -f "$nome.parte" "$nome" && return 0
  print "✗ In $pacchetto non trovo $dentro"
  exit 1
}

print "\nPreparo il riconoscimento della voce (circa 1,4 GB, solo la prima volta)\n"
mkdir -p "$voce" && cd "$voce" || exit 1
prendi cohere-transcribe-2.0-Q4_K_M.gguf 27ce7f9d9a69bf00353e8d69a17a4a79f070fad993a3e836ab76514589da8890 \
  https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/c5ee570b152bafdede71a08da15a10526d889209/cohere-transcribe-2.0-Q4_K_M.gguf
prendi silero_vad.onnx f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31 \
  https://raw.githubusercontent.com/snakers4/silero-vad/v6.3/src/silero_vad/data/silero_vad.onnx
if [[ ! -f libtranscribe.dylib || ! -f libggml.dylib || ! -f libggml-base.dylib || ! -f libggml-cpu.dylib || ! -f libggml-metal.dylib ]]; then
  prendi transcribe.whl cd55e62b8f164acb44d2a097c1b45ae919d37d819f2b6d86150b08bef44595f8 \
    https://files.pythonhosted.org/packages/83/61/045b4540cae41707f09c71b584cf2dfcca9662b874f48fe8ce8a082fba6d/transcribe_cpp_native-0.6.0-py3-none-macosx_11_0_arm64.whl
  for l in libggml-base libggml-cpu libggml-metal libggml libtranscribe; do estrai transcribe.whl "*/$l.dylib" $l.dylib; done
  rm -f transcribe.whl
fi
if [[ ! -f libonnxruntime.dylib ]]; then
  prendi onnxruntime.whl d52510bbbcc880c13b826f7d75cdf33ac5cf0bb864d960000fc29ce73f0cb83e \
    https://files.pythonhosted.org/packages/6f/a4/480cd367bc135dd9951c89d461cc6af6be9302cd2ce91e231f6cb0e7ee1b/onnxruntime-1.32.0-cp312-cp312-macosx_14_0_arm64.whl
  estrai onnxruntime.whl '*/libonnxruntime.1.32.0.dylib' libonnxruntime.dylib
  rm -f onnxruntime.whl
fi
si "Modello e librerie della voce"

cd "$repo" || exit 1
if [[ ! -f .env ]]; then
  cp .env.example .env && chmod 600 .env || exit 1
  si "Creato .env, da riempire con le tue chiavi"
fi

print "\nCompilo Ultron. La prima volta ci vuole qualche minuto.\n"
zsh scripts/compila.sh || { print "✗ La compilazione si è fermata. Il motivo è qui sopra."; exit 1 }
print
si "Ultron è pronto"
chiave="$(sed -n 's/^FISH_AUDIO_API_KEY=//p' .env | tail -1 | tr -d "\"'\r ")"
if [[ -z $chiave ]]; then
  print "\nApro la finestra per accenderlo la prima volta: voce, chiavi e permessi."
  print "Se la chiudi la riapri con «Prepara Ultron.command»."
  # Sempre dal Terminale, anche quando l'installazione la fa un altro programma: è lui che riceve i permessi di macOS.
  open "Prepara Ultron.command"
else
  print "\nFai doppio clic su «Avvia Ultron.command»."
fi
print "Alla prima accensione macOS chiede i permessi per il Terminale: sono spiegati nel README."
