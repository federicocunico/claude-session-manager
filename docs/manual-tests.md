# Test manuali e d'integrazione

Questi test aprono finestre reali o richiedono azioni dell'utente, quindi la CI non li esegue. Ambiente di riferimento: Windows 11 Pro 26300, Windows Terminal 1.25. Monitor:

| GDI | Modello | Risoluzione fisica | Origine | DPI |
|---|---|---|---|---|
| `\\.\DISPLAY1` (primario) | Samsung U28E590 | 3840×2160 | 0,0 | 144 (150%) |
| `\\.\DISPLAY2` | DELL P2010H | 1600×900 | −1600,589 | 96 |
| `\\.\DISPLAY3` | DELL 2009W | 1680×1050 | 3840,432 | 96 |

## Crate `csm-win`

Comandi:

```powershell
cargo test -p csm-win -- --ignored --nocapture                       # test unitari ignorati
cargo test -p csm-win --test manual_window -- --ignored --nocapture  # finestre reali
```

| Test | Cosa verifica | Esito (2026-12-09) |
|---|---|---|
| `process::spawns_a_terminal_window` | `wt.exe` trovato e avviato con `CreateProcessW` | ✅ |
| `window::detects_new_terminal_window` | nuovo HWND rilevato per differenza e titolo, entro 10 s | ✅ (~1,5 s) |
| `monitors::print_monitors` | 3 monitor con device path DisplayConfig come id, rettangoli fisici, DPI per monitor | ✅ |
| `manual_window::placement_round_trip_across_monitors_with_different_dpi` | posizionamento primario (144 DPI) → DISPLAY2 (96 DPI) → primario e finestra massimizzata su DISPLAY2 | ✅ scarto **0 px** in tutti i passaggi; dopo la massimizzazione il rettangolo normale è conservato esattamente |

Da verificare **dopo un riavvio reale**, nel task 13.1: che gli id dei monitor (device path `\\?\DISPLAY#SAM0C4D#…`, `…DEL4056…`, `…DEL4042…`) restino identici.

## App (verifiche manuali da completare)

Prova senza toccare i dati reali: `$env:CSM_DATA_DIR = "$env:TEMP\csm-prova"; cd app; npm run tauri dev` (dopo `cargo build -p csm-hook`). Con l'app installata si usano invece i dati in `%APPDATA%\ClaudeSessionManager\`.

Già verificato (2026-12-09, build di debug): avvio, finestra principale vuota e con 5 progetti, stato `in esecuzione (stato sconosciuto)` di una sessione aperta a mano, progetto disabilitato, avviso cartella inesistente, mappa dei 3 monitor con la disposizione fisica corretta, hotkey registrata senza conflitti.

| Task | Verifica | Esito |
|---|---|---|
| 8.3 | Spostare una finestra di sessione: la posizione è in `layouts.json` entro 5 s. Disconnettersi da Windows: al rientro il layout salvato è quello di prima del logout | da fare |
| 8.4 | Avviare 3 progetti, mischiare le finestre, "Riposiziona tutte" le rimette a posto; "Collega una finestra aperta…" + clic su una finestra WT la associa | da fare |
| 9.1 | Lo stato passa a `in lavorazione` e poi a `in attesa` entro 2 s dall'invio di un prompt e dalla fine della risposta | da fare |
| 9.2 | `claude-personal` lanciato a mano in una cartella registrata: dopo la chiusura, "Avvia" riprende quella sessione | da fare |
| 9.3 | Con la finestra della sessione in secondo piano, alla fine della risposta arriva il toast; il clic porta la finestra in primo piano | da fare |
| 10.1 | Avvio singolo: titolo, colore della tab, sessione ripresa, posizione salvata; secondo "Avvia" porta in primo piano senza duplicare | da fare |
| 11.1 / 11.2 | Riavvio reale: dopo il login compare "Riaprire N sessioni di Claude?"; "Non ora", "Riapri" e il conto alla rovescia funzionano | da fare |
| 11.3 | Menu della tray con stato per progetto; icona con il pallino arancione quando una sessione è in attesa | da fare |
| 11.4 | `Ctrl+Alt+Space` apre il selettore in meno di 150 ms; ricerca, frecce, Invio, Esc | da fare |
| 12.1–12.4 | Riordino col trascinamento (e Alt+frecce), aggiunta trascinando cartelle, modifica, rimozione, importazioni, impostazioni che restano dopo il riavvio dell'app | da fare |
| 13.1–13.3 | Scenario completo con riavvio, footprint dopo un'ora con 10 sessioni, installazione e disinstallazione | da fare |

## Aggancio delle sessioni aperte (modifica `attach-open-sessions`)

**Prova senza Claude.** Crea un profilo di prova con `configDir` in una cartella temporanea. Apri delle PowerShell in Windows Terminal e scrivi a mano un file `sessions/<pid>.json` per ognuna, con questi campi:
- `pid`;
- `sessionId`;
- `cwd`;
- `procStart`, uguale a `(Get-Process -Id <pid>).StartTime.ToFileTimeUtc()`;
- `kind: "interactive"`.

**Comando della PowerShell finta.** Non usare `;` nel comando passato a `wt`, perché `wt` lo interpreta come separatore e apre una scheda in più. Fai uscire le PowerShell con codice 0: con un altro codice Windows Terminal lascia la scheda aperta.

**Prova della sola sonda.** `target/debug/claude-session-manager.exe --console-host <pid>…` stampa `{"<pid>": hwnd | null}`.

**Accanto all'app installata.** La build di sviluppo deve usare un altro identificativo, altrimenti il single-instance la chiude. Avviala con `npx tauri dev --config '{"identifier":"io.github.csm.sessionmanager.dev"}'` e `CSM_DATA_DIR` su una cartella di prova.

| Verifica | Esito (2026-12-09, build di debug) |
|---|---|
| Avvio dell'app con 2 sessioni Claude vere aperte a mano e importate: entrambe le finestre collegate, `layouts.json` con 2 piazzamenti | ✅ log `2 by session` |
| Riavvio dell'app: le finestre tornano collegate senza rilanciare nulla | ✅ (anche con 4 sessioni) |
| Sessione aperta con l'app già avviata: finestra collegata entro 5 s | ✅ nello stesso secondo |
| Due sessioni come schede della stessa finestra: una collegata, l'altra con la nota "La sessione è in una scheda della finestra di …"; la sessione condivisa viene risondata ogni 10 s | ✅ |
| Scheda condivisa chiusa e riaperta in una finestra propria: la nota sparisce e la nuova finestra viene collegata | ✅ in 3 s |
| Sonda in build release (`--console-host`): stessi HWND della build di debug | ✅ |
| **Trascinare** una scheda condivisa in una finestra nuova (non si può fare da script): entro 10 s la nota sparisce e la finestra viene collegata | da fare |
| "Importa sessioni aperte" con 2 sessioni: chiuso il dialogo, le righe hanno la finestra collegata e "Salva layout ora" non risponde "Nessuna finestra di sessione aperta" | da fare |
| Sessione nel terminale integrato di VS Code: risulta in esecuzione, senza finestra collegata e senza errori | da fare |
| Durante l'aggancio il contenuto del terminale, il titolo della scheda e l'input della sessione restano invariati | da fare |
| Dopo un aggiornamento importante di Windows Terminal: `--console-host` restituisce ancora le finestre giuste | da rifare a ogni aggiornamento |

**Limite noto.** Se una sessione esce con un errore, Windows Terminal può lasciare aperta la scheda ("processo terminato"). Finché quella finestra resta aperta, il progetto rimane collegato a lei, e una nuova sessione aperta altrove non viene agganciata. Lo stesso vale per le sessioni avviate dall'app.

## Footprint (13.2, misura parziale)

Build release (`tauri build`), 5 progetti registrati, **nessuna sessione avviata dall'app**, misura dopo ~40 s (non dopo un'ora con 10 sessioni come chiede il task). Memoria privata sommata su `csm.exe` e tutti i processi WebView2 figli; il working set non è sommabile (pagine condivise contate più volte).

| Situazione | `csm.exe` privata / WS | Totale privata |
|---|---|---|
| Finestra principale aperta, accelerazione GPU WebView2 attiva | 6,9 / 33,6 MB | 244 MB |
| Solo tray (finestra chiusa, selettore nascosto), GPU attiva | 7,0 / 33,7 MB | 214 MB ❌ |
| Finestra principale aperta, `--disable-gpu` | 7 / 33 MB | 141 MB |
| Solo tray, `--disable-gpu` | 7,0 / 33,0 MB | **111 MB** ✅ |

- Il processo GPU di WebView2 da solo occupava ~125 MB privati: l'app ora avvia tutte le webview in rendering software (`BROWSER_ARGS` in `app/src-tauri/src/lib.rs`).
- CPU a riposo di `csm.exe`: 0,16 s di CPU in 60 s (~0,3% di un core).
- Apertura della finestra principale (avvio del processo → finestra visibile): **578 ms**.
- Installer NSIS: 2,04 MiB; `csm.exe` 7,8 MB, `csm-hook.exe` 222 KB.

Da completare: misura dopo un'ora con 10 sessioni avviate dall'app.
