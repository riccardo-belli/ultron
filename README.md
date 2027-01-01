# Ultron

Un assistente vocale in italiano per Mac e Windows. Premi `\` due volte e parli: Ultron apre app e siti, clicca, scrive, legge quello che c'è sullo schermo e ti risponde a voce. Disegna in Paint, costruisce modelli in Blender, cerca su internet, legge le tue mail e il calendario, si ricorda quello che gli dici e impara i compiti che ripeti.

Un compito a più passi va avanti da solo: dopo ogni ordine rilegge lo schermo e decide il successivo. Se un ordine non riesce prova un'altra strada due volte, poi lo dice.

Il codice è tutto qui ed è gratis, con licenza MIT.

<img src="app/centro-di-controllo.png" width="476" alt="La capsula di Ultron sotto la telecamera e il centro di controllo aperto: microfono, voce, mail e agenda, Decision 2, ultime richieste e ricordi">

> [!WARNING]
> **Ultron fa quello che dici senza chiedere conferma**, anche quando si tratta di comprare, mandare un messaggio, pubblicare o eliminare.
>
> Questi passi li riconosce dal nome del pulsante: paga, invia, elimina, pubblica, consenti, installa e simili, più Invio nelle chat e i comandi nel Terminale. Prima di farne uno Claude guarda le tue ultime tre richieste e, se non l'hai chiesto tu, Ultron si ferma. È un controllo fatto da un modello e può sbagliare. Un pulsante con un nome insolito può sfuggire.
>
> Se preferisci dire «sì» ogni volta, accendi «Chiedi prima dei passi delicati» nella finestra della prima accensione, oppure scrivi `ULTRON_CHIEDE=1` nel file `.env`. Ti consiglio di cominciare così.
>
> Finché il microfono è acceso Ultron ascolta chiunque parli lì vicino, anche la voce di un video. Spegnilo quando non ti serve.

## Che cosa serve

| | |
|---|---|
| Mac | Apple Silicon (M1 o successivo), macOS 14 o successivo |
| oppure Windows | Windows 11 o Windows 10 dalla versione 2004, a 64 bit. Su ARM serve Windows 11: Ultron gira in emulazione ed è più lento a capire la voce |
| Spazio | circa 5 GB: 1,4 per il modello che capisce la voce, il resto per Rust e la compilazione. Su Windows altri 7 per gli strumenti di Microsoft |
| [Claude Code](https://code.claude.com/docs/en/quickstart) | con l'accesso fatto. Ultron usa il tuo account e consuma i suoi limiti d'uso, oppure il credito se sei entrato con la Console. Una `ANTHROPIC_API_KEY` che hai nell'ambiente viene ignorata |
| [Fish Audio](https://fish.audio) | una chiave API con del credito. È la voce di Ultron |
| [Rust](https://rustup.rs) | per compilare. La versione giusta la scarica da solo |
| Su Mac | gli strumenti di Apple: `xcode-select --install` |
| Su Windows | gli [strumenti C++ di Microsoft](https://visualstudio.microsoft.com/visual-cpp-build-tools/) con la voce «Sviluppo di applicazioni desktop con C++» e il [Visual C++ Redistributable x64](https://aka.ms/vc14/vc_redist.x64.exe). [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) su Windows 11 c'è già |

Facoltativi:

- una chiave di [Google AI Studio](https://aistudio.google.com/apikey) con credito: i controlli da premere li sceglie Decision 2, più in fretta. Senza, li sceglie Claude;
- [Firecrawl](https://docs.firecrawl.dev/sdks/cli) da riga di comando, con l'accesso fatto: Ultron cerca su internet senza aprire il browser. Senza, le domande veloci aprono una ricerca di Google e quelle lunghe usano la ricerca di Claude;
- Gmail o Zoho Mail e Google Calendar collegati al tuo account su [claude.ai](https://claude.ai/settings/connectors), per le mail e gli impegni;
- Blender per i modelli. Per i disegni Paintbrush su Mac e Paint su Windows.

## Installazione

Apri [Claude Code](https://code.claude.com/docs/en/quickstart), incolla il link di questa repo e scrivi «installamelo». Alla fine si apre da sola la finestra di Ultron: metti la chiave di Fish Audio, scegli la voce, controlli i permessi e lo accendi.

Se preferisci farlo a mano vai a [Mac](#a-mano-su-mac) o [Windows](#a-mano-su-windows).

### Per l'agente che installa

1. Clona la repo nella cartella utente, in `~/ultron`. Su Windows fuori da OneDrive. Se la cartella c'è già non cancellarla: chiedi.
2. Lancia `scripts/installa.sh`, su Windows `powershell -ExecutionPolicy Bypass -File scripts\installa.ps1`. Scarica 1,4 GB e compila, quindi fallo girare in sottofondo e controlla ogni tanto a che punto è.
3. Se manca qualcosa lo script si ferma e dice che cosa. Spiegalo all'utente in una riga, chiedi l'ok e installalo. Le licenze e gli accessi, come `claude auth login`, li fa l'utente. Poi rilancia lo stesso script: riparte da dove era arrivato.
4. Le chiavi le chiede la finestra «Prepara Ultron», che lo script apre quando ha finito. Non chiederle in chat, non leggere `.env` e non scriverci chiavi. Se la finestra non c'è, aprila con `open "Prepara Ultron.command"`, su Windows con un doppio clic su `Prepara Ultron.cmd`.
5. Chiudi dicendo all'utente di continuare nella finestra. Ricordagli che Ultron fa quello che sente senza chiedere conferma e che nell'ultimo passo può accendere «Chiedi prima dei passi delicati».

### La finestra della prima accensione

| Passo | Che cosa fai |
|---|---|
| Voce | incolli la chiave di Fish Audio. Ultron la prova dicendo una parola, la salva in `.env` solo se Fish Audio la riconosce e ti saluta |
| Timbro | ascolti le voci e ne scegli una. Ogni voce dà a Ultron una forma diversa |
| Riflessi | lasci fare a Claude oppure aggiungi la chiave di Gemini, che accende Decision 2 |
| Permessi | su Mac dai al **Terminale** Microfono, Registrazione schermo, Accessibilità e Monitoraggio input. Le spunte si accendono mentre li dai. Su Windows serve solo il microfono |
| Accensione | decidi se deve chiedere prima dei passi delicati e lo accendi |

La riapri quando vuoi con un doppio clic su `Prepara Ultron`.

I permessi macOS li dà al Terminale perché è lui che accende Ultron. Restano al Terminale anche per gli altri programmi che lanci da lì: se smetti di usare Ultron toglili da Impostazioni di Sistema, Privacy e sicurezza. La prima volta che comandi un browser macOS può chiedere anche di poterlo controllare: è il permesso Automazione.

### A mano su Mac

```
git clone https://github.com/riccardo-belli/ultron.git
cd ultron
scripts/installa.sh
```

Lo script controlla che cosa manca e ti dice come metterlo. Poi scarica il modello della voce verificando l'impronta di ogni file, crea il file `.env`, compila e apre la finestra. Si può rilanciare quando vuoi, anche con un doppio clic su `Installa Ultron.command`.

Da lì in poi Ultron si accende con un doppio clic su `Avvia Ultron.command`. In alto, sotto la telecamera, compare un piccolo cerchio.

### A mano su Windows

Apri il Terminale: parte dalla tua cartella utente. Scarica Ultron:

```
git clone https://github.com/riccardo-belli/ultron.git
```

Senza Git: su GitHub Code, Download ZIP. Estrai tutto nella tua cartella utente, fuori da OneDrive, che proverebbe a caricare anche i file della compilazione. Al primo doppio clic può comparire «Windows ha protetto il PC», perché i file arrivano da internet e non hanno una firma. Se ti fidi di questa repo: Ulteriori informazioni, poi Esegui comunque. Per non vederlo più, prima di estrarre lo ZIP apri le sue Proprietà e spunta Annulla blocco.

Poi:

1. Doppio clic su `Installa Ultron.cmd`. Controlla che cosa manca e ti dice da dove prenderlo. Quello che manca lo installi tu, così le licenze le leggi e le accetti tu. Poi rilancia lo stesso file.
2. Quando c'è tutto, scarica il modello della voce verificando l'impronta di ogni file, compila e apre la finestra. Si può rilanciare quando vuoi.
3. Da lì in poi Ultron si accende con un doppio clic su `Avvia Ultron.cmd`. In alto, al centro dello schermo, compare un piccolo cerchio.
4. Se Ultron non ti sente: Impostazioni, Privacy e sicurezza, Microfono. Devono essere accesi l'accesso al microfono e «Consenti alle app desktop di accedere al microfono». Altri permessi non servono.

Che cosa cambia rispetto al Mac:

- i programmi aperti come amministratore restano fuori: Windows non lascia che Ultron li comandi. Mentre sono davanti non sente nemmeno il doppio `\`;
- la capsula non si vede nelle registrazioni e nelle condivisioni dello schermo. Con `Avvia per il video.cmd` si vede;
- al posto di Finder, Note e Paintbrush ci sono Esplora file, Blocco note e Paint.

## Uso

Premi `\` due volte e parla. Altre due volte per spegnere il microfono, che si spegne comunque da solo dopo un minuto di silenzio. Sulla tastiera italiana `\` è il primo tasto in alto a sinistra. Dove vuole Opzione o AltGr, come su quella tedesca o francese, accendi il microfono dal centro di controllo.

Si può anche scrivere: passa il mouse in alto al centro, dove sul Mac c'è la telecamera. Compare la capsula. Un clic sul cerchio apre il centro di controllo, con microfono, voce, mail e agenda, Decision 2, le ultime richieste, i compiti imparati e i ricordi.

| Per | Di' |
|---|---|
| aprire | «apri Chrome», «vai su YouTube», «apri le note», «apri i download» |
| cercare | «cerca voli per Lisbona», «cerca su YouTube Fish Audio». Con Instagram, LinkedIn, X, TikTok o Facebook davanti «cerca Mario Rossi» cerca lì dentro |
| muoversi | «scorri giù», «vai in fondo», «torna indietro», «chiudi la scheda», «riapri la scheda» |
| scegliere | «apri il terzo video», «clicca su Iscriviti» |
| video di YouTube | «metti in pausa», «riprendi il video», «vai sui commenti e leggimi i primi tre» |
| commenti di YouTube | «prepara una risposta per Marco senza mandarla», «rispondi al secondo commento dicendo grazie», «mandala» |
| chiedere | «di cosa parla questa pagina?», «che ore sono a Tokyo?» |
| finestre e file | «chiudi tutte le finestre del Terminale», «aprimi l'ultimo file scaricato» |
| internet | «quanto costa adesso un iPhone 18 Pro?» |
| ricerche lunghe | «fammi una ricerca sui concorrenti di…»: continui a parlargli e ti avvisa quando ha finito |
| mail e calendario | «che cosa mi ha scritto Anna?», «che impegni ho lunedì?» |
| note | «che cosa avevamo deciso su…?» |
| disegni | «disegnami una casa», «disegnami come sei fatto» |
| Blender | «costruiscimi un castello in Blender», poi «fai il tetto blu», «aggiungi un albero a destra», «togli l'albero». Mentre costruisce risponde a «che ore sono?» e «fammi ridere» senza fermarsi |
| memoria | «ricordati che i voli li prendo solo di mattina», «dimentica la cosa dei voli» |
| storia | «che cosa abbiamo fatto stamattina?», «rifammi il disegno dell'altro giorno», «cancella la storia» |
| compiti | dopo averli fatti una volta: «ricordati queste ultime due cose come giro del mattino», poi «fammi il giro del mattino» |
| voce | «abbassa la voce», «parla più forte», «usa la mia voce», «torna alla tua voce», «usa la voce di Enzo» |
| fermare | «fermati», oppure Esc due volte |
| togliere di mezzo la capsula | «chiuditi»: ferma il lavoro e spegne il microfono, l'app resta accesa |
| spegnere tutto | Esci nel centro di controllo |

Se muovi il mouse mentre lavora si mette in pausa: di' «continua».

«Rispondi a Marco…» scrive la risposta e la pubblica. «Prepara una risposta…» la scrive e basta. Se il nome che hai detto non c'è e ce n'è solo uno simile, la scrive senza mandarla e te lo dice.

## Impostazioni

Stanno nel file `.env`. Dopo una modifica si esce da Ultron e si riaccende.

| Nome | Che cosa fa |
|---|---|
| `FISH_AUDIO_API_KEY` | la voce. Questa e la prossima si mettono da `Prepara Ultron` |
| `GEMINI_API_KEY` | accende Decision 2, se sul conto di Google c'è credito |
| `ULTRON_RIFLESSI=claude` | sceglie Claude dove cliccare anche se c'è la chiave di Google, a cui così non va niente |
| `ULTRON_CHIEDE=1` | chiede «sì o no» prima di comprare, mandare, pubblicare, eliminare, installare o dare un permesso |
| `ULTRON_NOTE` | la cartella dei tuoi appunti in Markdown, per esempio un vault di Obsidian. Senza, le note sono spente |
| `ULTRON_POSTA` | `gmail` (di partenza) oppure `zoho` |
| `ULTRON_CALENDARIO` | quale calendario di Google leggere. Vuoto vuol dire quello principale |
| `ULTRON_SENZA_POSTA=1` | non collega né posta né calendario |

Da qui in poi i file da aprire con un doppio clic finiscono in `.command` su Mac e in `.cmd` su Windows.

Per cambiare voce: doppio clic su `Scegli la voce`. Si ascoltano e si scelgono con un pulsante, oppure si incolla il link di qualsiasi voce di Fish Audio. Il primo ascolto di ogni voce usa un po' del tuo credito, quelli dopo no. Nella finestra della prima accensione le prove si preparano tutte insieme: sono sei frasi, circa due centesimi di dollaro.

Dalla stessa pagina Ultron può parlare con la tua voce. Servono una registrazione pulita da 10 a 30 secondi senza musica e le parole esatte che si sentono. Usa la tua voce oppure quella di chi ti ha dato il permesso. Poi passi da una all'altra parlando: «usa la mia voce», «torna alla tua voce».

Per registrare lo schermo: doppio clic su `Avvia per il video`. Usa le note inventate di `examples/note-video`, non collega mail e calendario e tiene ricordi e compiti in un file a parte. I siti restano quelli del tuo browser, con i tuoi accessi.

## Che cosa esce dal computer

L'audio del microfono resta sul computer: lo trascrive un modello locale.

| A chi | Che cosa |
|---|---|
| Claude | la richiesta, l'ora e i titoli delle finestre aperte. Quando serve, il testo e un'immagine della finestra davanti, dello schermo intero o del pezzo intorno al mouse. Le mail, gli impegni e le note che servono per rispondere |
| Fish Audio | le frasi che Ultron dice ad alta voce, comprese quelle che riassumono una mail o una nota. Alla prima accensione anche le sue frasi fisse, che poi restano sul computer. Se hai creato una voce da una registrazione, anche quella, insieme a ogni frase |
| Google, solo con Decision 2 acceso | la richiesta, il titolo della finestra davanti, i nomi e le posizioni dei suoi controlli e il testo che ci si legge. Nessuna immagine |
| Firecrawl, se c'è | le parole cercate e gli indirizzi delle pagine da leggere |
| YouTube | le parole cercate, anche senza passare dal browser quando chiedi un video per nome |

Le finestre private del browser restano fuori. Se nella finestra davanti c'è un campo password, una chiave o un altro dato che riconosce come riservato, non parte nessuna immagine. Il controllo guarda la finestra davanti, non quelle dietro. Come ogni servizio tratta i dati dipende dalle sue condizioni e dal tuo account.

**Posta e calendario** sono in sola lettura: una sessione di Claude a parte usa i collegamenti del tuo account claude.ai e può chiamare solo strumenti di lettura. All'accensione fa una prova per vedere se rispondono. Se chiedi di rispondere a una mail Ultron lo fa dal browser, come faresti tu. Dopo aver letto la posta, Ultron non apre da solo indirizzi con dati in coda che non hai detto tu: serve a non farsi guidare dal testo di una mail.

**Le note** le legge un'altra sessione, che non vede lo schermo e non comanda niente. Legge solo dentro la cartella che hai scelto. Anche lì restano chiuse le cartelle `riservato`, `secrets` e `credentials`, quelle con «privat» nel nome, `.git`, i file `.env` e le chiavi.

**Sul computer** resta tutto in una cartella, `~/Library/Application Support/Ultron` su Mac e `%LOCALAPPDATA%\Ultron` su Windows: i ricordi e i compiti (`ricordi.json`), le ultime duemila richieste con la risposta (`ricordi.storia.jsonl`), le ricerche, le voci create da una registrazione, il registro dell'ultima accensione e le azioni del motore. Le risposte date dopo aver letto la posta non vengono tenute, né le richieste che nominano password, pin, iban o codici della carta. «Cancella la storia», a voce o dal centro di controllo, svuota anche i registri e lascia ricordi, compiti e ricerche.

## Come è fatto

| Parte | Dove | Che cosa fa |
|---|---|---|
| Motore | `src-rust` | Hover di Mark Kashef: legge lo schermo, sceglie il controllo, clicca e verifica |
| Ascolto e voce | `voce` | trascrizione italiana sul computer, voce di Fish Audio, filtro contro l'eco |
| App | `app` | regia, capsula e centro di controllo, comandi italiani |

I comandi di tutti i giorni non passano da nessun modello. Per il resto c'è Claude attraverso Claude Code, in sessioni già aperte: Haiku per i passi sullo schermo, Sonnet per i modelli in 3D. Dentro `app/src`: `regia.rs` tiene il ciclo, `cervello.rs` le istruzioni date a Claude, `italiano.rs` i comandi riconosciuti senza modello, `mano.rs` i disegni, `numeri.rs` i numeri da leggere ad alta voce, `lavori.rs` le ricerche in sottofondo, `rete.rs` Firecrawl, `ricordi.rs` la memoria e i compiti imparati, `storia.rs` quello che avete fatto insieme, `voci.rs` la finestra della prima accensione e la pagina per scegliere la voce. Quello che cambia fra Mac e Windows sta in `sistema`, `finestre` e `tasto`.

**Blender.** Ultron dice in una frase che cosa costruire. Una sessione di Claude scrive i pezzi: forma, posizione, misure, colore. `mano.rs` li controlla mentre arrivano e `app/blender/costruisci.py` li mette in scena uno alla volta. Il codice Python che gira in Blender è sempre quello: il modello linguistico manda solo numeri, colori e nomi. Blender deve avere le scorciatoie di fabbrica.

### Sviluppo

```
scripts/compila.sh
cargo test --release -p ultron
cargo test --release -p reflexdesk --lib
```

Su Windows si compila con `powershell -ExecutionPolicy Bypass -File scripts\compila.ps1`. Ultron scrive nel suo registro: con `ULTRON_TERMINALE=1` scrive nel terminale da cui lo lanci.

`ULTRON_PROVA=passi.json ULTRON_PROVA_ESITI=esiti.json` fa partire l'app con una lista di richieste scritte, per le prove dal vivo. Il campo `poi` di un passo è un comando che viene eseguito: usa solo file tuoi.

Che cosa cambia nel motore rispetto all'originale: `src-rust/MODIFICHE.md`.

## Se qualcosa non va

- **«Manca il permesso…» nella capsula.** Su Mac dai il permesso al Terminale, su Windows accendi il microfono per le app desktop. Poi esci da Ultron e riaccendilo.
- **Non parla.** Apri `Prepara Ultron` e rimetti la chiave di Fish Audio: dice se non va o se il conto è vuoto.
- **Non risponde o dice che Claude non c'è.** Nel Terminale o in PowerShell: `claude auth status`. Se l'accesso è scaduto: `claude auth login`.
- **Non legge le mail.** Controlla che Gmail o Zoho risultino collegati nelle impostazioni dei connettori di claude.ai.
- **Su Windows la compilazione si ferma o Ultron non si apre.** Controllo intelligente delle app può bloccare i programmi compilati sul tuo PC, che non hanno una firma. Lo trovi in Sicurezza di Windows, Controllo delle app e del browser. È una protezione: se spegnerlo lo decidi tu.
- **Altro.** L'ultimo registro è `ultron.log`, in `~/Library/Application Support/Ultron` su Mac e in `%LOCALAPPDATA%\Ultron` su Windows. Contiene le tue richieste: rileggilo prima di mandarlo a qualcuno.

## Crediti

Ultron esiste perché altri hanno aperto il loro codice:

- [Hover](https://github.com/promptadvisers/hover) di Mark Kashef, il motore che legge lo schermo e clicca;
- [BUADive](https://github.com/AliSharjeell/BUADive) di Ali Sharjeel, da cui vengono l'ascolto e la voce;
- [transcribe.cpp e ggml](https://pypi.org/project/transcribe-cpp-native/), Cohere Transcribe 2, [Silero VAD](https://github.com/snakers4/silero-vad) e [ONNX Runtime](https://github.com/microsoft/onnxruntime), che capiscono la voce sul computer.

Le licenze sono in `LICENZE.md`. Ultron è un progetto indipendente, senza legami con Marvel, Anthropic, Google o gli altri nomi citati qui.
