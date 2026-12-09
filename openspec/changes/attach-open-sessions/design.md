# Design

## Context

Il problema è descritto in proposal.md (Why), i requisiti sono nella spec `window-layout` di questa modifica. Lo stato attuale del codice:

- **Finestre collegate.** `windows_svc` tiene la mappa progetto → HWND in `AppState.windows`, salvata in `runtime.json`.
  - La mappa si riempie in tre modi: all'avvio di una sessione dall'app (attesa di una nuova finestra di Windows Terminal), con `link_foreground_window` (clic entro 10 s), e con `reassociate` all'avvio dell'app.
  - `reassociate` usa gli HWND salvati, se la finestra ha ancora il titolo del progetto, oppure un'unica finestra con quel titolo.
  - `capture_all`, `reposition`, `focus` e "Salva layout ora" lavorano solo sulle finestre della mappa.
- **Sessioni in esecuzione.** `tracker::refresh` legge `<configDir>\sessions\<pid>.json` di ogni profilo, scarta i processi morti e abbina le sessioni ai progetti per cartella (`match_live`). Il risultato, progetto → `LiveSession` con `pid`, finisce in `Tracking.matched`. Il refresh avviene a ogni evento sui file e comunque ogni 2 s.
- **Windows Terminal.**
  - Un unico processo `WindowsTerminal.exe` ospita tutte le finestre, quindi il PID del terminale non identifica una finestra.
  - Ogni scheda ha una pseudo-console (classe `PseudoConsoleWindow`), che Windows Terminal rende "posseduta" (owner) dalla finestra che la ospita.
  - Provato il 9/12/2026 su questa macchina con le 3 sessioni aperte: `AttachConsole(pid della sessione)` → `GetConsoleWindow()` → `GetWindow(GW_OWNER)` restituisce per ognuna la finestra `CASCADIA_HOSTING_WINDOW_CLASS` giusta.
- **Titolo delle schede.** L'app avvia le sessioni con `--title <progetto> --suppressApplicationTitle`, quindi il titolo regge. Le sessioni aperte a mano hanno invece il titolo scelto da Claude.
- **Processo dell'app.** `csm.exe` è un'app GUI senza console in release e un'app console in debug.

## Goals / Non-Goals

**Goals:**
- Trovare la finestra di una sessione dal suo PID, senza dipendere dal titolo.
- Lasciare il processo dell'app sempre libero da console altrui.
- Tenere le regole di aggancio (precedenze, finestra condivisa) in una funzione pura testabile.
- Costo trascurabile a regime: nessuna sonda per i progetti già collegati.

**Non-Goals:**
- Mostrare lo stato "in lavorazione"/"in attesa" per le sessioni non avviate dall'app: resta `in esecuzione (stato sconosciuto)`, come da spec `session-tracking`.
- Agganciare host diversi da Windows Terminal (conhost, VS Code, terminali di terze parti).
- Cambiare il titolo delle schede agganciate.
- Rinunciare al modello "una finestra per progetto": una finestra con più schede di progetti resta collegata a un solo progetto.

## Decisions

### D1 — Dal PID alla finestra tramite la pseudo-console

Per ogni PID: `AttachConsole(pid)` → `GetConsoleWindow()` → owner (`GetWindow(GW_OWNER)`, con ripiego su `GetAncestor(GA_ROOTOWNER)`) → `FreeConsole()`. Il risultato vale solo se la finestra esiste ed è di classe `CASCADIA_HOSTING_WINDOW_CLASS`. In ogni altro caso il risultato è "nessuna finestra": owner nullo, altra classe, attach negato.

È lettura di metadati della console: non legge il buffer, non scrive, non invia input. Rispetta quindi il requisito "Aggancio senza interazione con il terminale".

- *Alternative scartate*:
  - Titolo della scheda: Claude lo cambia nelle sessioni aperte a mano.
  - Albero dei processi: risale a `WindowsTerminal.exe`, che è unico per tutte le finestre.
  - UI Automation sulle schede di Windows Terminal: pesante, fragile tra versioni, e non espone il PID della scheda.
  - Chiedere a Claude, con un hook, di scrivere l'HWND: l'hook non è attivo nelle sessioni aperte fuori dall'app, per scelta (spec `session-tracking`).

### D2 — Sonda in un processo separato: `csm.exe --console-host <pid>…`

`AttachConsole` cambia lo stato dell'intero processo. Se il terminale venisse chiuso proprio mentre l'app è agganciata, l'app riceverebbe `CTRL_CLOSE_EVENT` e verrebbe terminata. In debug, poi, l'app ha già una console propria e l'attach fallirebbe.

Per questo la sonda gira in un processo figlio: lo stesso `csm.exe`, avviato con `--console-host` seguito dai PID.
- **Nel figlio.** `main.rs` riconosce l'argomento prima di avviare Tauri, quindi senza single-instance né WebView. Il figlio:
  - salva l'handle di stdout prima di qualunque attach;
  - ignora gli eventi di controllo console (`SetConsoleCtrlHandler(None, TRUE)`);
  - sonda i PID uno alla volta;
  - scrive un JSON `{ "<pid>": <hwnd o null> }` ed esce.
- **Nel padre.** Avvia il figlio con `DETACHED_PROCESS | CREATE_NO_WINDOW`, legge stdout con timeout di 3 s e uccide il figlio se scade. Poi convalida ogni HWND (esistenza e classe).

Un solo processo per passaggio, qualunque sia il numero di PID. L'installer non cambia.
- *Alternative*:
  - Sonda nel processo dell'app con un mutex: rischio di terminazione descritto sopra, e non funziona in debug.
  - Sottocomando di `csm-hook.exe`: l'hook dovrebbe dipendere da `csm-win` e diventerebbe più grande, mentre deve restare minimo perché Claude lo esegue a ogni evento.

### D3 — Regole di aggancio in `csm-core`, funzione pura

`plan_attachments(ordine dei progetti, sessioni abbinate progetto→pid, host pid→hwnd, collegamenti attuali progetto→hwnd)` restituisce `{ attach: [(progetto, hwnd)], shared: progetto → progetto proprietario }`.

Le regole seguono la spec:
1. Un progetto già collegato a una finestra esistente non cambia.
2. Un HWND già collegato a un progetto non viene dato a un altro: chi ha la sessione in quella finestra riceve l'avviso `shared`.
3. Tra i progetti senza finestra che puntano allo stesso HWND libero, vince il primo nell'ordine dell'elenco; gli altri ricevono `shared`.
4. Un progetto senza sessione abbinata, o con host sconosciuto, non produce nulla.

Il codice Win32 resta solo nel guscio (`windows_svc`). Le regole sono coperte da test unitari.

### D4 — Quando sondare e cache

Il passaggio di aggancio (`windows_svc::attach_open_sessions`) parte dopo ogni `tracker::refresh`, ma solo se c'è almeno un progetto abbinato senza finestra collegata o con avviso `shared`. Sonda solo i PID che ne hanno bisogno.

La cache è indicizzata per `(pid, procStart)`, così un PID riciclato non eredita un vecchio risultato:
- **Host non Windows Terminal, attach negato, owner nullo:** il risultato è definitivo per quel processo e il PID non si risonda.
- **PID senza risposta o con sonda scaduta:** si riprova dopo 10 s.
- **PID con finestra trovata ma non collegata** (`shared`): si risonda ogni 10 s, perché l'utente può spostare la scheda in un'altra finestra (scenario "Scheda spostata in una finestra propria").

Un PID nuovo viene sondato al primo refresh che lo vede. Il tracker reagisce agli eventi sui file `sessions/`, quindi il limite di 5 s della spec è rispettato con margine.

Il passaggio gira in un thread dedicato, alimentato da un canale, così il refresh del tracker (ogni 2 s) non viene mai bloccato dalla sonda. I passaggi richiesti mentre uno è in corso si fondono in uno.

### D5 — Ordine all'avvio e dopo l'importazione

`reassociate` diventa:
1. HWND salvati in `runtime.json` (invariato);
2. aggancio per PID, dopo un `tracker::refresh` sincrono;
3. titolo, come ultimo ripiego.

L'aggancio per PID viene prima del titolo perché è esatto.

`import_projects` chiede un passaggio subito dopo aver aggiunto i progetti, così la finestra è collegata prima che l'utente torni all'elenco.

### D6 — Avviso di finestra condivisa nella vista

`AppState` tiene la mappa progetto → titolo del progetto proprietario, aggiornata a ogni passaggio. `ProjectView` espone `sharedWindowWith: string | null`. `Main.svelte` mostra nella riga una nota del tipo "Sessione nella finestra di hivetex", con "Collega finestra" come azione. La mappa non va su disco: si ricalcola.

## Risks / Trade-offs

- **[Comportamento non documentato di Windows Terminal]** L'owner della pseudo-console è un dettaglio d'implementazione. → Se cambia, la sonda restituisce "nessuna finestra" e si torna al comportamento attuale: titolo e "Collega finestra". Nessun errore e nessun collegamento sbagliato, grazie alla convalida della classe. Da verificare a ogni aggiornamento importante di Windows Terminal (riga in `docs/manual-tests.md`).
- **[Sessioni elevate]** `AttachConsole` su un processo amministratore da un processo normale fallisce. → Niente aggancio; coerente con il non-goal del bootstrapper sulle finestre elevate.
- **[Costo della sonda]** Avviare `csm.exe` costa decine di ms, di più al primo avvio per l'antivirus. → Una sola istanza per passaggio, solo per i PID non risolti, con cache definitiva per gli host non supportati. A regime, con tutti i progetti collegati, zero processi.
- **[Finestra condivisa]** "Riposiziona" sul progetto proprietario sposta anche le schede degli altri progetti. → È visibile dall'avviso; la soluzione è una finestra per sessione.
- **[Terminale chiuso durante la sonda]** Il figlio può essere terminato. → Il padre va in timeout o legge un JSON parziale, scarta il risultato e riprova dopo 10 s.

## Migration Plan

Nessuna migrazione: il formato di `runtime.json` e degli altri file non cambia. Gli utenti con progetti importati senza finestra vengono agganciati al primo avvio della nuova versione. Per tornare indietro basta reinstallare la versione precedente; i dati restano compatibili.
