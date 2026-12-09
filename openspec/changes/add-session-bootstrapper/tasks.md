# Tasks

## 1. Spike di verifica delle assunzioni (prima di scrivere l'app)

- [x] 1.1 Verificare che `claude.exe --settings <file>` con un hook `SessionStart` lo esegua **in aggiunta** agli hook dell'utente: un hook di prova scrive su file e gli hook globali continuano a funzionare. Annotare il risultato in `docs/spikes.md`; se fallisce, applicare il piano B di design.md (Risks)
- [x] 1.2 Verificare il payload stdin dei hook (`session_id`, `transcript_path`, `cwd`, `hook_event_name`, `source`) per `SessionStart` (startup/resume/clear/compact), `UserPromptSubmit`, `Stop`, `Notification`, `SessionEnd`; verificare che `SessionStart` senza stdout non alteri il contesto. Salvare payload reali come fixture in `crates/core/tests/fixtures/hooks/`
- [x] 1.3 Verificare se `<configDir>\sessions\<pid>.json` aggiorna `sessionId` dopo `/clear` e che `procStart` coincida con la creation time di `GetProcessTimes`. Salvare fixture anonimizzate e annotare l'esito in `docs/spikes.md`
- [x] 1.4 Verificare con un prototipo Rust minimale: classe finestra di WT (`CASCADIA_HOSTING_WINDOW_CLASS`), titolo finestra con `--suppressApplicationTitle`, comportamento di `-w new` con `windowingBehavior: useExisting`, unità di `--pos`. Annotare i valori confermati in `docs/spikes.md`
- [x] 1.5 Misurare il tempo di spawn di un exe Rust minimale invocato come hook (a freddo e a caldo, con Defender attivo) e decidere se includere `PostToolUse`. Registrare i numeri in `docs/spikes.md`

## 2. Scaffolding del progetto

- [x] 2.1 Creare il workspace Cargo (`crates/core`, `crates/win`, `crates/hook`, `app/src-tauri`) e l'app Tauri 2 con Svelte 5 + TypeScript + Vite; verificare che `cargo build --workspace` e `npm run tauri dev` aprano una finestra vuota
- [x] 2.2 Aggiungere i plugin Tauri (tray-icon, single-instance, autostart, global-shortcut, dialog) e il manifest PerMonitorV2; verificare che l'app compili e che `GetAwarenessFromDpiAwarenessContext` restituisca PerMonitorV2 a runtime
- [x] 2.3 Configurare lint e test (`cargo clippy -D warnings`, `cargo test`, `svelte-check`) e uno workflow GitHub Actions su `windows-latest`; verificare che la pipeline passi sul commit di scaffolding
- [x] 2.4 Scrivere `README.md` con scopo, requisiti (Windows Terminal, claude.exe) e comandi di build; verificare che i comandi documentati funzionino da un clone pulito

## 3. Core: modelli e persistenza (project-registry)

- [x] 3.1 Implementare in `core` i modelli `Profile`, `Project`, `Settings`, `ResumeStrategy` e `config.json` con `schemaVersion`; test serde di round-trip
- [x] 3.2 Implementare la scrittura atomica (temp + `MoveFileExW` tramite un trait iniettabile), la rotazione `.bak` e il recupero da file corrotto con rinomina `*.corrupt-<ts>`; test su file troncato e JSON invalido
- [x] 3.3 Implementare la normalizzazione dei percorsi e il rifiuto dei duplicati, l'unicità dei titoli con avviso, l'ordinamento e il flag abilitato; test con varianti di maiuscole e separatori
- [x] 3.4 Implementare il rilevamento dei profili al primo avvio (`.claude-personal` → `personal` predefinito, `.claude-work` → `work`) e la validazione del percorso dell'eseguibile; test con directory temporanee

## 4. Core: lettura dei file di Claude (session-tracking, fallback)

- [x] 4.1 Implementare il parser tollerante di `sessions\<pid>.json`; test sulle fixture del task 1.3 e su campi mancanti o sconosciuti
- [x] 4.2 Implementare l'indicizzazione dello storico: scansione di `projects\*\*.jsonl`, lettura della `cwd` dai primi record, conteggio delle sessioni, ultimo uso, cache per mtime, esclusione delle cartelle inesistenti; test su fixture
- [x] 4.3 Implementare la risoluzione del candidato di resume (hook → lastSeen → storico → `--continue`) con verifica dell'esistenza del transcript; test che coprono ogni ramo, incluso il transcript cancellato

## 5. Binario hook (session-tracking)

- [x] 5.1 Implementare `csm-hook.exe`: legge stdin e `CSM_PROJECT_ID`/`CSM_STATE_DIR`, mappa l'evento sullo stato, scrive `state\<projectId>.json` in modo atomico, non produce output e termina sempre con codice 0; test con le fixture del task 1.2 e test "variabile assente → nessuna scrittura"
- [x] 5.2 Implementare la generazione di `hooks-settings.json` con il percorso assoluto di `csm-hook.exe` e i timeout; test snapshot sul JSON generato

## 6. Core: costruzione del comando di lancio (session-launch)

- [x] 6.1 Implementare il builder degli argomenti `wt.exe` (`-w new`, `--pos`, `new-tab`, `--title` con escape di `;` e `"`, `--suppressApplicationTitle`, `--tabColor`, `-d`) e dello script PowerShell codificato in base64 UTF-16LE; test su titoli con `;`, apici, spazi, caratteri non ASCII e percorsi con spazi
- [x] 6.2 Implementare la scelta degli argomenti di resume per ogni strategia (`ultima`, `continue`, `nuova`, "nuova istanza" forzata) e l'unione degli argomenti extra di profilo e progetto; test unitari per ogni caso

## 7. Win32: processi, finestre, monitor (crate `win`)

- [x] 7.1 Implementare il lancio con `CreateProcessW` di `wt.exe`, con errore chiaro se assente; test d'integrazione `#[ignore]` che apre e chiude una finestra
- [x] 7.2 Implementare il controllo di vivacità dei processi (`OpenProcess` + `GetProcessTimes` confrontato con `procStart`); test d'integrazione sul processo corrente e su un PID inesistente
- [x] 7.3 Implementare l'enumerazione delle finestre WT (classe e titolo), il rilevamento del nuovo HWND per differenza con timeout di 10 s e la riassociazione da `runtime.json` o per titolo; test d'integrazione `#[ignore]` documentati in `docs/manual-tests.md`
- [ ] 7.4 Implementare l'enumerazione dei monitor via DisplayConfig API (device path, risoluzione, posizione, scala, area di lavoro) e il calcolo del fingerprint; verificare manualmente che sui 3 monitor reali risultino 3 id stabili tra due riavvii
- [x] 7.5 Implementare la lettura e l'applicazione dei piazzamenti (in tre passi DPI-aware con verifica e un nuovo tentativo) e il portare in primo piano (`SW_RESTORE` + `SetForegroundWindow` + fallback `AttachThreadInput`); test manuale che sposta una finestra tra il monitor al 150% e quello al 100% e verifica le dimensioni fisiche

## 8. Layout delle finestre (window-layout)

- [x] 8.1 Implementare in `core` la matematica dei piazzamenti: relativo↔assoluto rispetto all'area di lavoro, scalatura al cambio di risoluzione, clamp di visibilità, fallback su `lastKnown` e sul primario; test con la geometria reale (coordinate negative, DPI misti)
- [x] 8.2 Implementare lo store `layouts.json` (per fingerprint e `lastKnown`) con scrittura solo se il contenuto cambia; test che una seconda scrittura identica non tocca il file
- [ ] 8.3 Implementare il thread Win32 con WinEvent hook (fine spostamento/ridimensionamento, minimizzazione, distruzione) con debounce e la finestra nascosta per `WM_QUERYENDSESSION`/`WM_DISPLAYCHANGE`, più il timer di polling; verifica manuale: uno spostamento è salvato entro 5 s e il salvataggio avviene durante un logout
- [ ] 8.4 Esporre i comandi "Salva layout ora", "Riposiziona" (singolo) e "Riposiziona tutte", e "Collega finestra" con overlay di puntamento; verifica manuale con 3 finestre mischiate e poi riposizionate

## 9. Tracciamento e stato nell'app (session-tracking)

- [ ] 9.1 Implementare il watcher di `state\` (crate `notify`) e l'aggregatore di stato per progetto (`chiusa`, `in lavorazione`, `in attesa`, `in esecuzione (stato sconosciuto)`), che unisce i file del hook, la vivacità dei processi e `sessions\*.json`; test unitari dell'aggregatore e verifica manuale dell'aggiornamento entro 2 s
- [ ] 9.2 Implementare l'adozione del session ID delle sessioni aperte a mano (`lastSeenSessionId`); test unitario e verifica manuale con `claude-personal` lanciato a mano
- [ ] 9.3 Implementare il toast WinRT "in attesa" (AUMID tramite collegamento nel menu Start, click che porta in primo piano) con fallback al balloon della tray e un'impostazione per disattivarlo; verifica manuale con la finestra della sessione in background

## 10. Avvio sessioni e orchestratore (session-launch, startup-restore)

- [ ] 10.1 Implementare l'avvio di un singolo progetto: prerequisiti (wt, cartella, profilo valido), protezione dai duplicati con portare in primo piano, lancio, attesa dell'HWND, applicazione del piazzamento; verifica manuale di tutti gli scenari della spec `session-launch`
- [x] 10.2 Implementare l'orchestratore di ripristino sequenziale con eventi di avanzamento, annullamento e riepilogo finale; test unitari con launcher e finestre finti (fallimento di un progetto, annullamento a metà, progetto già aperto)
- [x] 10.3 Implementare il rilevamento di `firstWindowPreference: persistedWindowLayout` nel `settings.json` di WT (percorso Store e non pacchettizzato, JSON con commenti) con avviso; test su fixture di settings

## 11. App shell: tray, avvio automatico, popup, selettore (startup-restore)

- [ ] 11.1 Implementare istanza singola, avvio automatico (`--autostart`) attivo per default e attesa dell'ambiente pronto (ritardo minimo, `Shell_TrayWnd`, fingerprint stabile per 3 s, tetto di 60 s); verifica manuale con un riavvio reale
- [ ] 11.2 Implementare il popup "Ripristinare N sessioni?" con conto alla rovescia opzionale, "Ripristina" e "Non ora"; verifica manuale di tutti e tre gli scenari della spec
- [ ] 11.3 Implementare il menu della tray (progetti con stato, avvia o porta in primo piano, Ripristina, Riposiziona tutte, Salva layout, Apri, Esci) e la variante di icona con indicatore di attesa; verifica manuale
- [ ] 11.4 Implementare il selettore rapido globale (finestra nascosta pre-caricata, ricerca fuzzy, Invio per portare in primo piano o avviare, rilevamento dei conflitti di hotkey); misurare che il tempo dalla hotkey alla finestra visibile sia sotto i 150 ms

## 12. UI principale (project-registry)

- [ ] 12.1 Implementare l'elenco dei progetti: stato, toggle abilitato, drag & drop dell'ordine, azioni per riga (Avvia, Primo piano, Riposiziona, Collega finestra, Avvia nuova istanza); verifica manuale e `svelte-check` pulito
- [ ] 12.2 Implementare aggiunta (selettore di cartella e trascinamento), modifica (titolo, percorso, colore, profilo, argomenti extra, strategia di resume) e rimozione; verifica manuale degli scenari della spec `project-registry`
- [ ] 12.3 Implementare le finestre di dialogo "Importa sessioni aperte" e "Importa dallo storico" con selezione e conferma; verifica manuale sui dati reali di `.claude-personal`
- [ ] 12.4 Implementare la pagina Impostazioni (profili, intervallo di polling, ritardi, ripristino automatico, hotkey, notifiche, avvio automatico) e la pagina di avanzamento del ripristino; verifica manuale che le modifiche persistano dopo il riavvio dell'app

## 13. Integrazione end-to-end

- [ ] 13.1 Eseguire lo scenario completo su questa macchina: importazione delle sessioni aperte, Avvia tutti, disposizione sui 3 monitor, Salva layout, riavvio del PC, ripristino dal popup. Verificare titoli, colori, session ID ripresi e posizioni (tolleranza 4 px); annotare l'esito in `docs/manual-tests.md`
- [ ] 13.2 Misurare il footprint a riposo dopo un'ora con 10 sessioni (processo principale sotto 60 MB, totale sotto 200 MB, CPU sotto 1%) e il tempo di apertura della finestra principale (sotto 1 s); annotare i numeri in `docs/manual-tests.md`
- [ ] 13.3 Produrre un installer con `npm run tauri build` (NSIS) e verificare installazione, avvio automatico e disinstallazione pulita (voce Run rimossa, nessuna modifica residua alle impostazioni di Claude o di WT)

## Workflow follow-up

- Eseguire `/opsx:archive` dopo aver completato e verificato i task, per promuovere le spec in `openspec/specs/`.
