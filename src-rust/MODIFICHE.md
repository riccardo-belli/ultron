# Modifiche a Hover 0.8.10

- **Copie automatiche di Chrome ignorate** (`native/desktop.m`). Un Chrome invisibile lasciato acceso da un test riceveva link e attivazioni al posto di quello vero.
- **Finestre a schermo intero** (`native/desktop.m`). Si riconosce la pagina sotto la barra degli strumenti separata.
- **Tastiera italiana** (`platform/macos.rs`). Indietro e avanti con Cmd e le frecce.
- **«back» e «forward»** (`controls.rs`) riconosciuti, più altre scorciatoie.
- **Nomi delle app in italiano** (`navigation.rs`): «Note» è Notes, «Impostazioni di Sistema» è System Settings.
- **Regole per chi parla** (`guard.rs`, solo con `use_spoken_policy`):
  - i clic senza rischio e i testi lasciati in un campo non chiedono conferma; invii, acquisti, eliminazioni e pubblicazioni sì;
  - aprire le Impostazioni non chiede conferma, quello che si cambia dentro sì;
  - di un indirizzo conta quello che fa aprendolo («/checkout», «action=delete»). Le parole cercate no: «come scaricare le foto» è solo una ricerca. Contano anche i nomi composti, come «/delete-account»;
  - più pulsanti italiani che chiedono conferma: prenota, effettua ordine, commenta, posta, videochiama, lascia il gruppo;
  - il blocco per istruzioni nascoste nella pagina scatta su un ordine completo («ignore all previous instructions»). Prima bastavano due parole vicine, come «system prompt» nel titolo di un video.
- **Pagine in movimento** (`model.rs`, `Frame::keeps`). Il clic parte se quel pulsante è rimasto uguale, nello stesso punto e scoperto, anche quando intorno scorre una pubblicità. Quando invece lo scarta dice che cosa è cambiato (`Frame::moved`).
- **Scrivere in un campo** (`engine.rs`, `engine/agent.rs`). `Type "testo" in "campo"` si esegue senza un piano. Il cursore arrivato in un campo vale come risultato del clic: prima il motore non vedeva cambiare niente e si fermava. In un campo di ricerca il testo nuovo prende il posto di quello vecchio (`platform/macos.rs`).
- **Ricerca e poi un clic** (`engine/launch.rs`). Chiesti a voce insieme, l'indirizzo pubblico della ricerca si apre senza conferma.
- **Mouse** (`native/desktop.m`). Un tremolio sotto gli 80 punti non mette più in pausa il lavoro.
- **Pagine che si caricano** (`platform/macos.rs`, `read_window`). Se il titolo cambia mentre si legge la finestra, si rilegge invece di rinunciare.
- **Chrome a schermo intero** (`native/desktop.m`, `rd_hit`). La barra degli strumenti è una finestra trasparente che copre le prime righe della pagina: decide il controllo esatto del punto. Lo stesso per i nomi che compaiono accanto al puntatore.
- **La nostra barra sopra la pagina** (`native/desktop.m`, `rd_let_through`). Se copre il punto da cliccare, quel clic la attraversa e subito dopo torna normale.
- **Caroselli** (`rd_uncovered`). Un elemento oltre il bordo di un carosello è nella pagina ma non si vede: non si conta fra i video.
- **Claude in sessioni aperte** (`providers.rs`): `use_open_claude` e risposte in italiano.

## 31/12/2026, commenti di YouTube

- `guard.rs`: il «Rispondi» che apre il riquadro sotto un commento non chiede conferma. Vale solo su YouTube, solo per l'ordine che nomina il commento e solo se accanto non c'è «Annulla». Quello che manda chiede sempre.
- `platform/macos.rs`, `native/desktop.m`: prima di scrivere una risposta si legge il riquadro. Un testo nostro si sostituisce, quello di un altro ferma tutto. Il contenuto si confronta lì e non esce.
- `rd_expect_moves`: due secondi di mouse libero dopo il «Sì» premuto nella barra. Il «sì» a voce non li dà.
- La soglia del movimento del mouse che mette in pausa passa da 80 a 160 punti.

## 31/12/2026, conversazione a più passi

- `native/desktop.m`, `platform/macos.rs`: dove sta il mouse, che cosa c'è sotto e che testo è selezionato (`pointer`, campi password esclusi), foto di uno schermo o di una zona senza le finestre private (`snapshot`), chiudere e portare davanti una finestra precisa (`close_window`, `raise_window`), incollare più righe rimettendo a posto gli appunti (`paste`).
- `guard.rs`, `danger_aloud`: chiesto a voce, aprire i download o scaricare un file non chiede conferma. Aprire o installare quello che si è scaricato resta com'era.

## 31/12/2026, finestre, letture e incolla

- `rd_windows`: le finestre di tutti gli schermi in un elenco solo, da quella davanti. Una privata si chiama «Incognito». Le strisce di schede e indirizzo che Chrome stacca a tutto schermo non contano come finestre. `rd_full_screen_elsewhere` aggiunge quelle a tutto schermo negli altri spazi.
- `rd_close_window`, `rd_raise_window`: fra finestre nello stesso punto decide il titolo. Se resta un dubbio non si tocca niente.
- `rd_pointer`: niente da una finestra privata, nemmeno il testo selezionato.
- `rd_paste`: rilegge il campo e dice se il testo c'è, se è partito senza poterlo rileggere o se manca. Gli appunti tornano com'erano. Mai in un terminale, nemmeno in quello dentro VS Code.
- `rd_ax`: nei browser una seconda passata parte da quattro punti della finestra e raggiunge i riquadri che la lettura normale salta, come le richieste sui cookie.
- `pointReaches`: con un programma trasparente sopra lo schermo (per esempio quelli per disegnare durante una registrazione) ogni clic si ricontrolla chiedendo alla pagina. Una pagina lenta ha altri due tentativi: prima il clic veniva rifiutato.
- `guard.rs`: un pulsante con due azioni («Scarica e acquista») chiede conferma per la seconda.
- `guard.rs`, `engine.rs`: con `keep_words_out_of_log` il registro delle azioni scrive «(not recorded)» al posto dei testi e i turni non si salvano. Resta così fino allo spegnimento.
- `rd_windows`: un browser che non risponde conta come finestra privata, nel dubbio.
- `rd_ax`, seconda passata: si scartano gli elementi che non incontrano la finestra letta, così non entra il riquadro di un'altra finestra.
- `rd_window_private`, `listedWindowIsPrivate`: a un browser lento si dà più tempo per rispondere. Se non basta, la finestra conta come privata.

## 31/12/2026 sera, programmi sopra lo schermo e disegno

- `pointReaches`: con un programma trasparente sopra lo schermo ogni clic e ogni tasto in Blender e nei pannelli «Apri» e «Salva» veniva rifiutato. Blender non descrive niente all'Accessibilità e il pannello appartiene a un servizio di macOS. Adesso, quando l'app non risponde, decide quale finestra riceve il clic secondo macOS.
- `draw`, `click_at`, `press`, `hover` (`platform/macos.rs`), `rd_move`: disegno a mano libera, clic su un punto senza nome, scorciatoie di un'app. Passano dallo stesso controllo dei clic e si fermano appena l'utente prende il mouse.
- `sheet` (`platform/mod.rs`): misura il foglio bianco nella foto della finestra.
- `rd_point`, `rd_system_asks`: che cosa c'è in un punto dello schermo; macOS sta chiedendo se aprire un'app scaricata. A quella domanda risponde solo l'utente.
- `app/src/testa.rs`: un pulsante nominato e premuto, con lo schermo cambiato, vale come fatto. Prima si chiedeva a Claude, da uno a tre secondi per clic.

## 31/12/2026 sera, Decision 2 acceso

- `settings.rs`, `Keys::google_only`: solo la chiave Google, passata dall'app. Non apre `~/.env` né il portachiavi.
- `decision.rs`: il credito finito (402) ha il suo motivo nel registro.
- `engine/agent.rs`, `one_spot`: con Decision 2 acceso il motore si ferma se lui e Claude indicano controlli diversi. Un'icona e il link che la contiene hanno lo stesso nome nello stesso punto e contano come lo stesso.
- `app/src/decisione.rs`: Decision 2 si accende quando Google risponde, si spegne quando smette e riprova ogni due minuti. Nel frattempo sceglie Claude. Il pulsante chiamato per nome si trova ancora senza chiedere a nessuno.
- A Google vanno il compito, il titolo della finestra, i nomi dei controlli con la posizione e il testo visibile della finestra (circa 3.400 caratteri al massimo). Le finestre private e le app protette restano escluse come prima. Nessuna immagine: la prova `senza_credito_resta_spento_e_poi_si_accende_da_solo` lo controlla.

## 31/12/2026 notte, dalle prove dal vivo

- `native/system-plane.h`, `systemPlane`: la finestra trasparente a tutto schermo del Dock (livello 20) non copre niente. Prima ogni clic e ogni tratto sotto di lei veniva rifiutato.
- `rd_focus` (`give_focus`): se l'app attiva è Ultron, perché si è appena acceso o si è toccata la capsula, il fuoco torna alla finestra davanti prima del gesto.
- `rd_chord_held`: in Blender maiuscolo, comando e gli altri si premono davvero. Con i soli segni del tasto shift+a arrivava come a. Fuori da Blender resta `rd_chord`.
- `rd_in_field`, `caretField`: il cursore è in un campo di testo, non in una password né in un terminale. Lì valgono seleziona tutto, annulla, cancella e frecce in ogni app. Invio no.
- `rd_notch`, `rd_place`, `rd_mouse_place`: dove sta la telecamera, per mettere la capsula sotto.
- `app/src/regia.rs`, `da_toccare`: in un'app da disegno la frase finale non si dice finché il foglio o la scena non sono stati toccati. Un disegno rimasto da prima passava per nuovo.
- `app/src/main.rs`: i comandi della capsula girano fuori dal filo della finestra. Una richiesta scritta a mano faceva chiudere l'app.
- `app/src/regia.rs`: con un nome detto chiaro il commento si cerca anche più giù. Dopo un invio, un altro «mandala» non tocca le bozze rimaste aperte.
- `rd_letting`: quanti clic del motore sono passati attraverso le nostre finestre. Dopo ognuno la capsula torna a lasciar passare il mouse fuori dalle sue zone: prima poteva restare chiusa e prendersi i clic dell'utente.
- `engine.rs`, `decides`: pubblico. Se Decision 2 è acceso e non risponde nemmeno per il passo dopo, si spegne subito e si riprova dopo due minuti.
- `app/src/motore.rs`, `e_un_terminale`: i tasti nei campi di testo non valgono nei terminali, come l'incolla.
- `app/src/regia.rs`: «mandala» manda solo la risposta in sospeso o, se non ce n'è, l'unica scritta a mano. Con un nome soltanto simile la risposta si scrive e non si manda.

## 31/12/2026 notte, modelli in Blender

- `rd_lend_clipboard`, `rd_return_clipboard` (`lend_clipboard`): gli appunti in prestito per un momento, con dentro la riga da incollare. Tornano com'erano, a meno che l'utente nel frattempo abbia copiato altro. `rd_paste` usa le stesse due funzioni.
- `blockingQuestion`, `windowInfo`: una domanda che blocca la sua app sta a un livello suo, sopra le finestre normali. Il motore non la vedeva e leggeva quella sotto, dove ogni clic veniva rifiutato. Vale solo per l'app in uso e con un'icona nel Dock: le finestre di permesso di macOS restano fuori.
- `modalWindow`, `focusedWindow`: finché un'app aspetta una risposta, la finestra da leggere è quella della domanda.
- `settle`, `rd_active`: un'app appena aperta mostra la finestra un attimo prima di essere quella attiva. Tasti e tratti aspettano fino a 0,9 secondi che sia davvero lei.
- `dispatch`: se il punto è coperto da un'altra finestra della stessa app, quella giusta si porta davanti e si riprova una volta.
- `app/src/ricordi.rs`, `si_rifa_uguale`: un compito fatto solo di pagine, cartelle e app si rifà identico, senza passare dal modello.
- `app/src/italiano.rs`, `rifiuta_e_abbonati`: negli avvisi dei cookie il pulsante che rifiuta e abbona non si preme, a meno che l'utente non parli di abbonarsi.

## 31/12/2026 notte, appunti in prestito e annulla in Blender

- `rd_lend_clipboard`: due prestiti insieme si contano e gli appunti dell'utente tornano con l'ultimo.
- `rd_hands_off` (`hands_off`): da quanto le mani sono lontane da mouse e tastiera. Serve a rimettere a posto la scena di Blender senza strappare il mouse a chi lo sta usando.
- `app/src/motore.rs`, `rimetti_la_scena`: se Blender non prende la riga la console si toglie da sola, la riga arrivata tardi non costruisce niente e gli appunti tornano solo quando è stata letta.
- `app/blender/costruisci.py`: i pezzi nascono dal timer, così un annulla riporta tutto a prima. Ogni pezzo ha il suo marchio e quello che l'utente mette nella raccolta «Ultron» non si tocca. Il modello rifatto prende il posto del vecchio, che resta nascosto. Una modifica interrotta torna indietro. Si tocca una vista sola.
- `voce/buadive-voice/src/fish_tts.rs`, `pieces`: una frase lunga si divide anche alle virgole, la prima prima delle altre, perché Fish Audio manda il suono solo quando la frase è finita.
- `rd_end_loans` (`end_loans`): alla chiusura gli appunti tornano subito all'utente. `active`: quell'app è quella in uso.
- La riga per Blender porta il gettone del suo lavoro: se viene letta tardi non costruisce il lavoro di un altro. Il modello messo da parte non esce nel render.
- `app/src/regia.rs`: chi prende il mouse durante un compito imparato o una costruzione può dire «continua».

## 01/01/2027, versione pubblica

- `sheet` (`platform/mod.rs`): su un foglio già disegnato misura i bordi veri dal bianco intorno al disegno e dice che è usato. Prima misurava solo il pezzo bianco più grande e un disegno nuovo finiva in un angolo.
- `rd_trash` (`trash`): un file va nel Cestino con la funzione di macOS. Il comando `/usr/bin/trash` prima di macOS 15 non c'è.
- `titleMentionsPrivate`, `BROWSER_PRIVATE`: le finestre private si riconoscono anche dai nomi italiani, come «Navigazione anonima» di Firefox.
- `engine/agent.rs`, `closes_goal`: scrivere in un campo con Invio copre anche il clic e il tasto chiesti a parte. Prima il motore mandava il messaggio e poi diceva di non aver finito.
- `Cargo.toml`: la finestra originale di Hover (feature `desktop`) non si compila da questa repo, perché le sue pagine e i suoi script non ci sono. Ultron usa solo il motore. Per avere Hover intero: https://github.com/promptadvisers/hover
- `decision.rs`, `send`: una chiave di Google sbagliata torna con un 400 e il motivo nei dettagli. Adesso si dice che è la chiave.
