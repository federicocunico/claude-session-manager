# Claude Session Manager

App desktop per Windows che rende il riavvio del PC indolore quando si lavora con molte sessioni di [Claude Code](https://claude.com/claude-code) in parallelo:

- tiene un **elenco di progetti** (cartella, titolo, colore, profilo `personal`/`work`), ognuno abilitabile e disabilitabile;
- apre ogni sessione in una **finestra di Windows Terminal dedicata**, con titolo fisso, e **riprende la conversazione giusta** (`claude --resume <id>`);
- **ricorda posizione, dimensione e monitor** di ogni finestra, anche con più schermi a DPI diversi, e li ripristina;
- **aggancia le sessioni aperte a mano**: se Claude gira in una cartella registrata, l'app trova da sola la sua finestra di Windows Terminal (dal processo della sessione, non dal titolo) e ne salva la posizione. Se la sessione è in una scheda di una finestra già collegata a un altro progetto, o fuori da Windows Terminal, resta "Collega una finestra aperta…";
- al login propone dalla tray **"Ripristinare N sessioni?"**;
- mostra lo **stato** di ogni sessione (chiusa / al lavoro / in attesa) e offre un **selettore rapido** globale (`Ctrl+Alt+Space`).

Requisiti e design sono in [`openspec/changes/add-session-bootstrapper/`](openspec/changes/add-session-bootstrapper/); le verifiche preliminari sono in [`docs/spikes.md`](docs/spikes.md).

## Requisiti

- Windows 10/11 con [Windows Terminal](https://aka.ms/terminal) (`wt.exe`) e WebView2 (già presente in Windows 11)
- Claude Code installato (`claude.exe`, default `%USERPROFILE%\.local\bin\claude.exe`)

Per compilare servono anche:

- Rust stable ≥ 1.93 con target `x86_64-pc-windows-msvc`
- Node.js ≥ 22 con npm

## Struttura

```
crates/core   logica di dominio, senza Win32 (testata con cargo test)
crates/win    wrapper Win32: finestre, monitor, DPI, processi
crates/hook   csm-hook.exe, l'hook che Claude Code invoca per segnalare sessione e stato
app/          app Tauri 2: UI Svelte 5 (app/src) e backend Rust (app/src-tauri)
```

## Comandi

Da Git Bash, nella radice del repo (`make help` elenca tutto):

```bash
make dev                         # app in sviluppo con hot reload
make dev DATA="$TEMP/csm-prova"  # idem, senza toccare i dati reali
make check                       # gli stessi controlli della CI
make installer                   # installer NSIS in installers/ (con .sha256)
```

L'installer è per l'utente corrente, senza privilegi di amministratore, e include `csm-hook.exe`. La disinstallazione rimuove la voce di avvio automatico; i dati in `%APPDATA%\ClaudeSessionManager\` vengono eliminati solo se lo chiedi nella finestra di disinstallazione.

## Release

Ogni tag `vX.Y.Z` pushato su GitHub avvia `.github/workflows/release.yml`: compila l'installer e pubblica una GitHub Release con l'installer e il suo SHA-256. La versione viene presa dal tag, quindi non serve modificare i manifest. I tag `vX.Y.Z-N` escono come pre-release.

```bash
make release VERSION=0.2.0   # da main pulito e allineato a origin/main
make ci-status               # stato di CI e release
make release-status          # ultima release e i suoi file
```

L'app salva i dati in `%APPDATA%\ClaudeSessionManager\`. Non modifica né le impostazioni di Claude Code né quelle di Windows Terminal: gli hook di tracciamento sono passati a ogni sessione con `--settings`.

Le build di debug non registrano l'avvio automatico con Windows.
