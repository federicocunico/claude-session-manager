# Proposal

## Why

L'app collega una finestra a un progetto solo in tre casi: se ha avviato lei la sessione, se ritrova la finestra dal titolo della scheda, o se l'utente usa "Collega finestra" e clicca entro 10 secondi. Le sessioni Claude aperte a mano, anche quando la loro cartella è un progetto (per esempio dopo "Importa sessioni aperte"), restano quindi senza finestra.

Per queste sessioni "Salva layout ora" risponde "Nessuna finestra di sessione aperta", e non funzionano né il riposizionamento né "porta in primo piano". Il titolo non aiuta: Claude lo cambia con l'argomento della conversazione.

Con la 0.1.0 installata è il primo problema che si incontra: chi parte importando le sessioni già aperte non ha nessuna finestra collegata.

## What Changes

- **Collegamento automatico.** L'app trova la finestra di Windows Terminal di ogni sessione Claude in esecuzione, partendo dal processo della sessione e non dal titolo, e la collega al progetto della stessa cartella se quel progetto non ha già una finestra collegata.
  - Succede all'avvio dell'app, quando compare una nuova sessione in esecuzione e subito dopo "Importa sessioni aperte".
- **Una finestra, un progetto.** Se più progetti hanno la sessione in schede della stessa finestra, la finestra viene collegata a uno solo. Gli altri mostrano un avviso che indica con quale progetto la condividono.
- **I collegamenti esistenti restano.** Il collegamento automatico non sostituisce mai una finestra già collegata, né quelle avviate dall'app né quelle scelte con "Collega finestra".
- **"Collega finestra" resta invariato**, come ripiego quando il collegamento automatico non è possibile: sessione fuori da Windows Terminal (per esempio nel terminale di VS Code) o finestra condivisa.
- **Nessuna interazione con il terminale.** L'app non scrive nel terminale, non invia tasti e non cambia il titolo delle schede agganciate.

## Capabilities

### New Capabilities

Nessuna.

### Modified Capabilities

- `window-layout`: si aggiunge il collegamento automatico delle finestre delle sessioni aperte fuori dall'app e la regola della finestra condivisa da più progetti.
  - La capability è introdotta dalla modifica `add-session-bootstrapper`, non ancora archiviata. Il delta usa solo requisiti `ADDED`, così si applica sia prima sia dopo l'archiviazione.

## Impact

- **`crates/win`:** nuova funzione che, dato il PID di un processo, restituisce la finestra di Windows Terminal che ospita la sua console.
- **`app/src-tauri`:**
  - `main.rs`: modalità di sonda della console, eseguita in un processo separato prima di avviare Tauri;
  - `windows_svc.rs`: nuovo passaggio di aggancio; `reassociate` cerca prima per processo e poi per titolo;
  - `tracker.rs`: avvia l'aggancio quando cambiano le sessioni in esecuzione;
  - `commands.rs`: `import_projects` aggancia subito;
  - `state.rs`: avviso di finestra condivisa nella vista del progetto.
- **`crates/core`:** funzione pura che decide gli agganci e i conflitti, con test.
- **UI:** `Main.svelte` mostra l'avviso di finestra condivisa nella riga del progetto.
- **Installer:** nessun cambiamento, perché la sonda usa lo stesso `csm.exe`.
- **Documentazione:** nuove righe in `docs/manual-tests.md`.
