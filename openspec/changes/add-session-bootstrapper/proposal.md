# Proposal

## Why

Lavoro con molte sessioni Claude Code in parallelo, ognuna in una finestra di terminale dedicata a un progetto, rinominata e posizionata con cura su tre monitor. A ogni riavvio del PC (aggiornamenti, crash, spegnimenti) devo ricostruire tutto a mano: riaprire le cartelle, lanciare `claude-personal`, fare il resume della sessione giusta, rinominare le tab, ridimensionare e riposizionare le finestre. Ci vogliono parecchi minuti, è facile sbagliare (ad esempio riprendendo la sessione sbagliata) e va rifatto ogni volta.

Dalla ricerca su progetti esistenti (session-restore, ccmanager, Quil, claude-squad, agent-deck, opcode, PersistentWindows, PowerToys Workspaces, RestoreWindowPos) risulta che nessuno strumento nativo per Windows unisce le due metà del problema: **riprendere la sessione Claude corretta** e **ripristinare il layout delle finestre sui vari monitor**. Gli strumenti per le sessioni ignorano le finestre, quelli per le finestre non sanno nulla di Claude. Questa change introduce un'app desktop leggera che fa entrambe le cose.

## What Changes

- Nuova app desktop Windows (Tauri 2 + Rust) residente nella system tray, con avvio automatico al login.
- **Registro progetti**: elenco di cartelle progetto, ciascuna con titolo, colore, profilo di lancio (es. `personal` → `CLAUDE_CONFIG_DIR=~/.claude-personal`, `work` → `~/.claude-work`) e flag abilitato/disabilitato. Si possono importare le sessioni Claude già aperte e i progetti presenti nello storico di Claude.
- **Avvio sessioni**: per ogni progetto abilitato apre **una finestra di Windows Terminal dedicata**, nella cartella del progetto, con titolo fisso (non sovrascritto dall'applicazione) e colore della tab. Lancia Claude con il profilo scelto, riprendendo l'ultima sessione nota tramite `--resume <id>`, con fallback a `--continue` o a una sessione nuova. Il lancio è idempotente: se una sessione è già aperta, porta la sua finestra in primo piano invece di duplicarla.
- **Tracciamento sessioni**: l'app registra quale session ID Claude è attivo in ogni progetto, anche quando cambia per `/clear`, `/resume` o la compattazione. Lo fa con un hook `SessionStart` iniettato solo nelle sessioni avviate dall'app, senza modificare le impostazioni globali di Claude. Gli hook mostrano anche lo stato della sessione (in lavorazione / in attesa di input).
- **Layout finestre**: rileva l'handle di ogni finestra (HWND) e salva periodicamente, e alla chiusura di Windows, posizione, dimensione, monitor e stato (normale/massimizzata) di ogni finestra. I layout sono distinti per configurazione monitor e gestiscono DPI diversi tra schermi. Al ripristino riposiziona le finestre com'erano, con fallback sicuro se un monitor manca.
- **Ripristino al login**: dopo il login, una volta pronti i monitor, compare una notifica "Ripristina N sessioni?". Il ripristino può anche partire in automatico dopo un ritardo configurabile. Ripristino sequenziale con avanzamento visibile.
- **Gestione quotidiana**: vista con lo stato di ogni sessione (aperta/chiusa/in attesa), azioni per sessione (avvia, porta in primo piano, salva posizione, riposiziona), "Salva layout ora", "Riposiziona tutte le finestre" senza rilanciare, e una scorciatoia globale per passare rapidamente da una sessione all'altra.

## Capabilities

### New Capabilities

- `project-registry`: elenco persistente dei progetti con abilitazione, titolo, colore, profilo di lancio e importazione da sessioni aperte o dallo storico di Claude.
- `session-launch`: apertura di una finestra Windows Terminal dedicata per progetto, con comando Claude, profilo, strategia di resume e protezione dai duplicati.
- `session-tracking`: cattura dei session ID e dello stato delle sessioni tramite hook iniettati, con fallback su file locali di Claude e rilevamento delle sessioni in esecuzione.
- `window-layout`: associazione finestra↔progetto, salvataggio periodico di posizione e dimensione per configurazione monitor, ripristino consapevole del DPI.
- `startup-restore`: avvio al login, icona nella tray, notifica di ripristino, sequenza di ripristino in blocco e scorciatoia globale per cambiare sessione.

### Modified Capabilities

Nessuna (progetto nuovo, non esistono spec).

## Impact

- **Codice**: nuovo repository applicativo. Backend Rust: crate `windows` per Win32 (enumerazione finestre, `SetWindowPlacement`, API DPI e display configuration). UI web leggera. Un piccolo eseguibile "hook" separato, richiamato da Claude.
- **Dipendenze esterne**: Windows Terminal (`wt.exe`) installato; `claude.exe` (percorso configurabile, default `~/.local/bin/claude.exe`); PowerShell 5.1 o 7 come shell nelle finestre.
- **Integrazione con Claude Code**: usa solo interfacce pubbliche (`--resume`, `--continue`, `--settings`, hook `SessionStart`/`Stop`/`Notification`/`UserPromptSubmit`). Legge in sola lettura i file interni `<config>/sessions/<pid>.json` e `<config>/projects/**.jsonl` come fallback best-effort: non sono documentati e possono cambiare.
- **Impostazioni di Windows Terminal**: l'app non le modifica. Se trova `firstWindowPreference: persistedWindowLayout`, che causerebbe finestre duplicate al login, avvisa l'utente.
- **Sistema**: voce di avvio automatico in `HKCU\...\Run`; dati in `%APPDATA%\ClaudeSessionManager\`.
- **Fuori scopo**: terminale integrato nell'app, finestre con più tab o pannelli, git worktree, tracciamento dei costi, macOS/Linux, ripristino del contenuto o dello scrollback del terminale, finestre elevate (admin).
