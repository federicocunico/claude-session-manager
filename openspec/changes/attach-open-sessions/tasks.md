# Tasks

## 1. Core: regole di aggancio

- [x] 1.1 Implementare in `crates/core` la funzione pura `plan_attachments` (design D3) con il tipo di risultato `{ attach, shared }`. Verifica: test unitari per i casi della spec:
  - progetto senza finestra agganciato;
  - progetto già collegato non toccato;
  - HWND già collegato non riassegnato, e l'altro progetto riceve `shared`;
  - due progetti sullo stesso HWND libero: vince il primo nell'elenco;
  - host sconosciuto o sessione assente: nessun effetto.
- [x] 1.2 Implementare in `crates/core` la cache delle sonde indicizzata per `(pid, procStart)`, con risultati definitivi e da riprovare dopo 10 s (design D4) e un orologio iniettabile. Verifica: test unitari su PID riciclato, risultato definitivo non risondato, nuovo tentativo dopo 10 s, `shared` risondato.

## 2. Win32: sonda della console

- [x] 2.1 Implementare in `crates/win` `console_host_window(pid) -> Option<Hwnd>`: attach, finestra della console, owner con ripiego su root owner, convalida della classe `CASCADIA_HOSTING_WINDOW_CLASS`, free. Verifica: test `#[ignore]` manuale che, con una sessione Claude aperta, stampa la finestra trovata, e confronto con il risultato dello script di prova di design.md.
- [x] 2.2 Gestire in `app/src-tauri/src/main.rs` la modalità `--console-host <pid>…` prima di `csm_app::run()`:
  - salvare l'handle di stdout prima dell'attach e ignorare gli eventi di controllo console;
  - scrivere il JSON `{pid: hwnd|null}` e uscire senza avviare Tauri.

  Verifica: `csm.exe --console-host <pid>` lanciato da Git Bash con una sessione aperta restituisce l'HWND atteso, sia in build debug sia in release.
- [x] 2.3 Implementare in `crates/win` `probe_console_hosts(exe, pids) -> HashMap<u32, Option<Hwnd>>`: avvia il figlio con `DETACHED_PROCESS | CREATE_NO_WINDOW`, applica un timeout di 3 s con kill, scarta l'output non valido e riconvalida gli HWND. Verifica: test unitario del parsing dell'output (valido, parziale, vuoto) e prova manuale senza finestre di console visibili.

## 3. App: passaggio di aggancio

- [x] 3.1 Aggiungere `windows_svc::attach_open_sessions` in un thread dedicato, alimentato da un canale, con fusione delle richieste (design D4):
  - legge `Tracking.matched`, interroga la cache e sonda solo i PID necessari;
  - applica `plan_attachments` e collega con `associate`;
  - aggiorna la mappa degli avvisi `shared`.

  Verifica: con l'app in `make dev`, aprire a mano una sessione in una cartella già registrata; entro 5 s il progetto risulta collegato e "Salva layout ora" lo salva.
- [x] 3.2 Richiedere un passaggio dopo ogni `tracker::refresh` che lascia progetti abbinati senza finestra. Verifica: chiudere e riaprire la sessione a mano; la nuova finestra viene ricollegata e nessuna sonda parte quando tutti i progetti abbinati sono collegati (controllare il log).
- [x] 3.3 Rivedere `reassociate` (design D5): `runtime.json`, poi `tracker::refresh` sincrono e aggancio per PID, poi titolo. Verifica: chiudere e riaprire l'app con due sessioni aperte a mano; entrambe le finestre tornano collegate senza rilanciare nulla.
- [ ] 3.4 In `import_projects`, richiedere un passaggio subito dopo l'aggiunta. Verifica: importare due sessioni aperte; alla chiusura del dialog entrambe le righe mostrano la finestra collegata e "Salva layout ora" non risponde più "Nessuna finestra di sessione aperta".

## 4. UI: avviso di finestra condivisa

- [x] 4.1 Esporre `sharedWindowWith` in `ProjectView` e nel tipo TypeScript di `api.ts`. Verifica: `cargo test` e `npm run check` passano.
- [x] 4.2 Mostrare in `Main.svelte` la nota "Sessione nella finestra di <progetto>" nella riga, con "Collega finestra" a portata di mano. Verifica: con due sessioni come schede della stessa finestra, una riga mostra la nota; staccando la scheda in una finestra propria, la nota scompare entro 10 s e il progetto risulta collegato.

## 5. Documentazione e verifica d'insieme

- [x] 5.1 Aggiungere a `docs/manual-tests.md` le righe di questa modifica:
  - sessioni aperte a mano e importate;
  - riavvio dell'app;
  - schede nella stessa finestra;
  - terminale di VS Code;
  - nessuna modifica a titolo e contenuto del terminale;
  - verifica dopo un aggiornamento di Windows Terminal.

  Aggiornare `README.md`, dove descrive "Collega finestra". Verifica: i documenti descrivono il comportamento nuovo e i passaggi si possono eseguire come scritti.
- [x] 5.2 Eseguire `make check` (fmt, clippy, test Rust, test node, svelte-check). Verifica: esito 0.
- [ ] 5.3 Provare il caso dell'utente con l'installer (`make installer`, installazione sopra la 0.1.0):
  - i progetti `arIA_Assistant` e `hmr-psi`, importati senza finestra, risultano collegati all'avvio;
  - "Salva layout ora" salva due piazzamenti.

  Verifica: `runtime.json` contiene i due HWND e `layouts.json` i due piazzamenti.

## Workflow follow-up

- Archiviare `add-session-bootstrapper` prima di questa modifica, così la spec `window-layout` esiste in `openspec/specs/` quando si applica il delta.
- Pubblicare una nuova versione (`make release VERSION=0.2.0`) dopo la verifica 5.3.
