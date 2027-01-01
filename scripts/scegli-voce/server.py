"""La pagina per scegliere la voce. Gira solo su questo Mac: scrive la scelta e riavvia Ultron.

Il primo ascolto di una voce la fa leggere a Fish Audio con la tua chiave, poi la registrazione resta sul Mac.
"""
import http.server, json, os, pathlib, re, signal, subprocess, sys, threading, time, urllib.error, urllib.request

PORTA = 8794
# Dopo mezz'ora senza richieste il server si chiude da solo.
FERMO = 30 * 60
AVVII = ("Avvia Ultron.command", "Avvia per il video.command")
QUI = pathlib.Path(__file__).resolve().parent
REPO = QUI.parent.parent
DATI = pathlib.Path.home() / "Library/Application Support/Ultron"
SCELTA = DATI / "voce-scelta"
CAMPIONI = DATI / "campioni"
FRASE = "Mmh... allora, il video l'ho aperto. Marco però dice che sul codice l'intelligenza artificiale sbaglia ancora spesso. Eh, un po' ha ragione. Gli ho preparato due righe: vuoi sentirle, prima che le mandi?"
VOCI = [
    ("Stefano", "Adulta, morbida e rilassata", "stefano", "c2733ece161747cc97af3c90e3c84673"),
    ("Enzo", "Adulta, calda e profonda", "enzo", "9ef642777cf34d59b4ba1c4a74fe43e4"),
    ("Marco", "Giovane e pulita", "marco", "f6cbad8b89254774a495c088aeb7822e"),
    ("Darko", "Adulta, con il tono più vario", "darko", "17fa9d7008b04b05ae7e6abb0688001d"),
    ("Lorenzo", "Giovane e svelta", "lorenzo", "59ac2b0ad66641b5ab4666d3ed89e5d4"),
    ("Roberto", "Matura e autorevole", "roberto", "89f9b766ac6a4332ad26bb4e8be45d27"),
]
MODELLI = ("s3-pro", "drama-3")
NOMI = {}
ultima = time.monotonic()
riavvio = threading.Lock()
lettura = threading.Lock()
ELENCO = [{"nome": nome, "tipo": tipo, "prove": {m: f"/audio/{file}-{m}.mp3" for m in MODELLI}} for nome, tipo, file, _ in VOCI]


def chiave():
    """La chiave di Fish Audio, letta dove la legge «Avvia Ultron.command»."""
    file = REPO / ".env"
    righe = [r.split("=", 1)[1].strip().strip("\"'") for r in file.read_text().splitlines() if r.startswith("FISH_AUDIO_API_KEY=")] if file.is_file() else []
    return righe[-1] if righe else ""


def campione(nome):
    """La registrazione di una voce. Se manca la fa Fish Audio, una alla volta."""
    file = CAMPIONI / nome
    with lettura:
        if not file.is_file():
            voce, modello = next((v[3], m) for v in VOCI for m in MODELLI if f"{v[2]}-{m}.mp3" == nome)
            corpo = json.dumps({"text": FRASE, "format": "mp3", "latency": "normal", "reference_id": voce}).encode()
            testate = {"Authorization": f"Bearer {chiave()}", "Content-Type": "application/json", "model": modello}
            with urllib.request.urlopen(urllib.request.Request("https://api.fish.audio/v1/tts", corpo, testate), timeout=60) as r:
                suono = r.read()
            CAMPIONI.mkdir(parents=True, exist_ok=True)
            mezzo = file.with_suffix(".parte")
            mezzo.write_bytes(suono)
            mezzo.replace(file)
    return file.read_bytes()


def in_uso():
    """La voce e il modello scelti. Senza scelta valgono quelli scritti nell'app: Enzo con S3 Pro."""
    voce, _, modello = (SCELTA.read_text().strip() if SCELTA.exists() else "").partition(" ")
    return voce or VOCI[1][3], modello if modello in MODELLI else MODELLI[0]


def su_fish(voce):
    """Nome e lingue di una voce di Fish Audio. Vuoto quando non esiste o non si può usare."""
    richiesta = urllib.request.Request(f"https://api.fish.audio/model/{voce}", headers={"Authorization": f"Bearer {chiave()}"})
    try:
        with urllib.request.urlopen(richiesta, timeout=10) as r:
            d = json.load(r)
    except urllib.error.HTTPError as e:
        if e.code in (400, 404, 422):
            return None
        raise
    return {"nome": d.get("title") or "Senza nome", "italiana": "it" in (d.get("languages") or [])} if d.get("type") == "tts" and d.get("state") == "trained" else None


def quale():
    """La voce in uso, con il nome quando non è fra quelle della pagina."""
    voce, modello = in_uso()
    numero = next((i for i, v in enumerate(VOCI) if v[3] == voce), None)
    nome = VOCI[numero][0] if numero is not None else NOMI.get(voce)
    if nome is None:
        try:
            nome = NOMI[voce] = (su_fish(voce) or {}).get("nome", "Senza nome")
        except OSError:
            nome = "Una voce di Fish Audio"
    return {"in_uso": numero, "nome": nome, "modello": modello}


def acceso():
    """I processi che tengono aperto il file di Ultron: di solito uno solo."""
    uscita = subprocess.run(["lsof", "-t", str(DATI / "aperto")], capture_output=True, text=True).stdout
    pid = [int(p) for p in uscita.split()]
    return [p for p in pid if "target/release/ultron" in subprocess.run(["ps", "-o", "command=", "-p", str(p)], capture_output=True, text=True).stdout]


def aspetta(fatto, secondi):
    fine = time.time() + secondi
    while time.time() < fine:
        if fatto():
            return True
        time.sleep(0.25)
    return False


def usa(voce, modello):
    DATI.mkdir(parents=True, exist_ok=True)
    SCELTA.write_text(f"{voce} {modello}\n")
    for pid in acceso():
        os.kill(pid, signal.SIGTERM)
    if not aspetta(lambda: not acceso(), 8):
        return False
    prima = time.time()
    # Senza aprire un'altra finestra: il server nasce già dal Terminale, che ha i permessi di macOS.
    # Si riaccende come era acceso prima. Il nostro ambiente può essere vecchio: le impostazioni si rileggono da .env.
    segnato = (DATI / "avvio").read_text().strip() if (DATI / "avvio").exists() else ""
    avvio = segnato if segnato in AVVII else AVVII[0]
    ambiente = {k: v for k, v in os.environ.items() if not k.startswith("ULTRON_") and k not in ("FISH_AUDIO_API_KEY", "GEMINI_API_KEY")}
    subprocess.run(["/bin/zsh", str(REPO / avvio)], env=ambiente, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
    registro = DATI / "ultron.log"
    return aspetta(lambda: registro.exists() and registro.stat().st_mtime > prima and "Pronto. Permessi" in registro.read_text(errors="ignore"), 60)


class Pagina(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def manda(self, codice, tipo, corpo):
        self.send_response(codice)
        self.send_header("Content-Type", tipo)
        self.send_header("Content-Length", str(len(corpo)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(corpo)

    def json(self, codice, cosa):
        self.manda(codice, "application/json", json.dumps(cosa).encode())

    def nostro(self):
        """Una richiesta della nostra pagina. Un altro sito non fa partire una lettura che si paga."""
        global ultima
        ultima = time.monotonic()
        return self.headers.get("Host") == f"127.0.0.1:{PORTA}" and self.headers.get("Sec-Fetch-Site") not in ("cross-site", "same-site")

    def do_GET(self):
        audio = {indirizzo for v in ELENCO for indirizzo in v["prove"].values()}
        if not self.nostro():
            self.json(403, {})
        elif self.path == "/":
            self.manda(200, "text/html; charset=utf-8", (QUI / "pagina.html").read_bytes())
        elif self.path == "/voci":
            self.json(200, {"voci": ELENCO, **quale()})
        elif self.path in audio:
            try:
                self.manda(200, "audio/mpeg", campione(self.path.rsplit("/", 1)[1]))
            except urllib.error.HTTPError as e:
                self.json(e.code if e.code in (401, 402, 429) else 502, {})
            except OSError:
                self.json(502, {})
        else:
            self.json(404, {})

    def do_POST(self):
        # Solo la nostra pagina può cambiare la voce, non un sito aperto in un'altra scheda.
        if not self.nostro() or self.headers.get("Origin") != f"http://127.0.0.1:{PORTA}" or self.path != "/usa":
            return self.json(403, {})
        # Il modello, poi il numero di una voce della pagina oppure il link di una voce di Fish Audio.
        scritto = self.rfile.read(min(int(self.headers.get("Content-Length") or 0), 500)).decode(errors="ignore").strip()
        modello, _, scritto = scritto.partition(" ")
        if modello not in MODELLI:
            return self.json(400, {})
        voce, italiana = None, True
        if scritto in map(str, range(len(VOCI))):
            voce = VOCI[int(scritto)][3]
        elif trovato := re.search(r"(?<![0-9a-f])[0-9a-f]{32}(?![0-9a-f])", scritto.lower()):
            try:
                scheda = su_fish(trovato[0])
            except (OSError, ValueError):
                return self.json(502, {})
            if scheda:
                voce, italiana = trovato[0], scheda["italiana"]
                NOMI[voce] = scheda["nome"]
        if voce is None:
            return self.json(400, {})
        if not riavvio.acquire(blocking=False):
            return self.json(409, {})
        try:
            self.json(200, {"acceso": usa(voce, modello), "italiana": italiana, **quale()})
        finally:
            riavvio.release()


try:
    server = http.server.ThreadingHTTPServer(("127.0.0.1", PORTA), Pagina)
except OSError:
    sys.exit(f"La porta {PORTA} è occupata: la pagina è già aperta su http://127.0.0.1:{PORTA}")


def chiudi_da_solo():
    while time.monotonic() - ultima < FERMO or riavvio.locked():
        time.sleep(20)
    server.shutdown()


threading.Thread(target=chiudi_da_solo, daemon=True).start()
server.serve_forever()
