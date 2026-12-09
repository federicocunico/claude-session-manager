# Design

## Context

Repository nuovo: oggi contiene solo `openspec/`. Le motivazioni sono in proposal.md (Why); i requisiti sono nelle spec della change. Ecco i vincoli dell'ambiente, osservati su questa macchina.

- **Comando attuale.** `claude-personal` è una funzione del profilo PowerShell. Imposta `CLAUDE_CONFIG_DIR=%USERPROFILE%\.claude-personal` ed esegue `C:\Users\<user>\.local\bin\claude.exe $args`. Esiste anche `claude-work`, che usa `.claude-work`. La funzione è definita in `profile.ps1`, che le shell non interattive non caricano: l'app non deve dipendere da essa.
- **File interni di Claude**, letti in sola lettura e non documentati:
  - `<configDir>\sessions\<pid>.json` contiene `pid`, `sessionId`, `cwd`, `startedAt`, `procStart` (FILETIME del processo) e `kind: "interactive"`. Esiste solo mentre la sessione è viva.
  - `<configDir>\projects\<cwd-codificata>\<sessionId>.jsonl` contiene i transcript. La codifica del nome cartella è lossy (`D--Github-foo`), quindi la `cwd` reale va letta dai record JSONL.
- **Monitor**: tre, a DPI misti, con coordinate negative (DISPLAY1 2560×1440 @ 0,0 primario; DISPLAY2 1600×900 @ −1600,589; DISPLAY3 1680×1050 @ 3840,432, valori scalati). Serve consapevolezza DPI per monitor.
- **Toolchain disponibili**: Rust/cargo 1.93, Node, .NET 9. Windows Terminal è installato come app execution alias (`wt.exe`). La shell predefinita è Windows PowerShell 5.1; `pwsh` non è installato.
- **Windows Terminal**: tutte le tab di una finestra condividono un HWND e dalla 1.18 tutte le finestre vivono in un unico processo `WindowsTerminal.exe`. Il PID non identifica quindi una finestra; un HWND per sessione richiede una finestra per sessione, come deciso con l'utente.
- **Prior art.** session-restore usa un hook `SessionStart` che scrive un file per sessione e poi `--resume <id>`. Quil inietta gli hook via `claude --settings` per singolo pannello. PersistentWindows e RestoreWindowPos tengono layout per configurazione dei monitor e fanno snapshot periodici. ccmanager ricava lo stato busy/waiting dagli hook.

## Goals / Non-Goals

**Goals:**
- Logica di dominio (registro, costruzione comandi, matematica dei piazzamenti, parsing dei file Claude) separata dal codice Win32 e coperta da test unitari.
- Nessuna scrittura nelle impostazioni di Claude o di Windows Terminal.
- Ripristino deterministico: sequenziale, una finestra alla volta, con verifica del piazzamento.
- Footprint ridotto: niente WebView quando la finestra principale è chiusa, a parte il selettore pre-caricato.

**Non-Goals:**
- Supportare host diversi da Windows Terminal (conhost, terminali di terze parti).
- Gestire finestre con più tab o pannelli, o riordinare tab.
- Muovere finestre elevate: per UIPI un processo non elevato non può farlo. L'app gira senza privilegi.
- Firma del codice e auto-update: verranno valutati in seguito.

## Decisions

### D1 — Stack: Tauri 2 + Rust, UI Svelte 5 + TypeScript (Vite)
È lo stack scelto dall'utente, già usato in HiveTeX. Il backend Rust usa il crate `windows` (windows-rs) per Win32 e WinRT. La UI è in Svelte perché produce bundle minimi e non ha runtime pesante.
- *Alternative*: .NET WPF (interop comoda, ma runtime pesante e avvio più lento); WinForms con NativeAOT (UI povera); Electron (troppo pesante).

Plugin Tauri:
- `tray-icon`
- `single-instance`
- `autostart` (chiave `HKCU\...\Run`)
- `global-shortcut`
- `dialog` (selezione cartella)

### D2 — Struttura del workspace Cargo
```
Cargo.toml (workspace)
crates/core/        # logica pura, nessuna dipendenza Win32: modelli, config store,
                    # command builder, placement math, fingerprint, parser Claude
crates/win/         # wrapper Win32: enum finestre, placement, monitor/DisplayConfig,
                    # WinEvent hook thread, focus, end-session window, toast
crates/hook/        # binario `csm-hook.exe` minuscolo (solo serde_json)
app/src-tauri/      # app Tauri: comandi, tray, orchestratore, watcher
app/src/            # UI Svelte (finestra principale, selettore, popup ripristino)
```
`core` si testa con `cargo test` su qualunque macchina; `win` ha test d'integrazione marcati `#[ignore]` da eseguire a mano.

### D3 — Dati su disco (`%APPDATA%\ClaudeSessionManager\`)
- `config.json`: `schemaVersion`, `profiles[]`, `projects[]` (id ULID, title, path, enabled, order, color, profileId, extraArgs, resumeStrategy), `settings` (intervalli, ritardi, hotkey, notifiche, autoRestoreDelay).
- `layouts.json`: `byFingerprint[fp][projectId] = Placement` più `lastKnown[projectId] = {fp, Placement}`.
- `state\<projectId>.json`: scritto dal hook con `sessionId`, `transcriptPath`, `status`, `event`, `updatedAt`, `claudePid`.
- `runtime.json`: associazioni `projectId → hwnd` della sessione di login corrente, per riassociare dopo un riavvio dell'app.
- `hooks-settings.json`: generato dall'app, passato a Claude con `--settings`.

Tutte le scritture sono atomiche: file temporaneo nella stessa cartella, flush, poi `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)`. Prima di sovrascrivere `config.json` si ruota `config.json.bak` (ultima versione valida). Un file corrotto viene rinominato `*.corrupt-<timestamp>` e si carica il backup. Si sceglie JSON e non SQLite perché i volumi sono minimi e i file restano ispezionabili e modificabili a mano.

### D4 — Lancio: `wt.exe -w new` + PowerShell con `-EncodedCommand`
L'app invoca `CreateProcessW` direttamente, senza passare da una shell:
```
wt.exe -w new [--pos X,Y] new-tab --title "<title>" --suppressApplicationTitle
       [--tabColor "#RRGGBB"] -d "<path>"
       powershell.exe -NoLogo -NoExit -EncodedCommand <base64 UTF-16LE>
```
Lo script codificato è:
`$env:CLAUDE_CONFIG_DIR='<dir>'; $env:CSM_PROJECT_ID='<id>'; $env:CSM_STATE_DIR='<dir>'; & '<claude.exe>' --settings '<hooks-settings.json>' <resumeArgs> <extraArgs>`

- `-w new` garantisce una finestra nuova anche se l'utente ha `windowingBehavior: useExisting`.
- L'encoding base64 evita i problemi di quoting e soprattutto il `;`, che per `wt` separa i sottocomandi. Nel titolo il `;` va comunque scritto come `\;` e le virgolette vanno escapate: c'è un test unitario dedicato.
- Le variabili d'ambiente si impostano nello script e non nell'ambiente del processo `wt.exe`. Se Windows Terminal è già in esecuzione, la nuova tab nasce nel processo esistente e non ne eredita l'ambiente.
- `-NoExit` lascia la shell aperta nella cartella quando Claude termina. Il profilo PowerShell dell'utente viene caricato normalmente.
- La shell è configurabile per profilo (`powershell.exe` o `pwsh.exe`).
- `--pos` serve solo da suggerimento iniziale per ridurre il salto visivo; il piazzamento effettivo lo decide D7.
- *Alternative scartate*: chiamare la funzione `claude-personal` (dipende dal profilo, fragile); usare `-Command` con quoting manuale (fragile con `;` e apici); conhost diretto (niente titoli fissi né colori di tab).

### D5 — Tracciamento: hook iniettati con `--settings` + binario `csm-hook.exe`
`hooks-settings.json` registra `csm-hook.exe` per questi eventi:
- `SessionStart`: session ID e `transcript_path`; stato `in attesa`, perché dopo l'avvio, il resume o `/clear` Claude aspetta un prompt.
- `UserPromptSubmit`: stato `in lavorazione`.
- `Stop` e `Notification`: stato `in attesa`.
- `SessionEnd`: stato `chiusa`, ma **non** se `reason` è `clear`, perché `/clear` emette `SessionEnd(reason=clear)` seguito subito da `SessionStart(source=clear)` (vedi `docs/spikes.md`). Chiudere la finestra non emette `SessionEnd`, quindi lo stato "chiusa" si ricava anche dalla vivacità del processo.

Lo stato `in lavorazione`/`in attesa` delle sessioni avviate dall'app combina gli eventi degli hook con il campo `status` (`busy`/`idle`) di `sessions\<pid>.json`, e vince il dato più recente. Così si evita `PostToolUse`, che su questa macchina costerebbe circa 200 ms per tool.

Il binario legge il JSON da stdin e prende il progetto dalla variabile `CSM_PROJECT_ID`. Le sessioni non avviate dall'app non hanno la variabile e il hook esce subito senza fare nulla. Poi scrive `state\<projectId>.json` in modo atomico e termina con codice 0 **senza scrivere su stdout**, perché l'output di `SessionStart` verrebbe iniettato nel contesto di Claude. Gli hook hanno un `timeout` breve, e qualsiasi errore viene ignorato per non disturbare mai Claude.

L'app osserva `state\` con `ReadDirectoryChangesW` (crate `notify`) e aggiorna la UI entro 2 secondi. Lo stesso file serve anche a persistere il session ID quando l'app è chiusa: non serve una pipe IPC.

- *Alternativa scartata*: aggiungere gli hook in `settings.json` globale. È invasivo, contraddice la spec e coinvolge anche le sessioni manuali.
- *Verificato (task 1.x, `docs/spikes.md`)*: `--settings` somma i propri hook a quelli dell'utente e dei plugin; `CSM_PROJECT_ID` arriva al processo hook; `PostToolUse` è escluso per il costo dello spawn.

### D6 — Sessioni in esecuzione e fallback del session ID
Lettura di `<configDir>\sessions\*.json` per ogni profilo. Una voce è viva se esiste un processo con quel `pid` la cui creation time (`GetProcessTimes`) coincide con `procStart`; questo scarta i PID riciclati e i file residui. L'associazione al progetto avviene confrontando la `cwd` normalizzata: `dunce::canonicalize`, minuscole, senza separatore finale.

Il candidato di resume si sceglie in quest'ordine:
1. session ID dal hook, se il transcript esiste;
2. ultima sessione viva vista nella cartella, salvata in `lastSeenSessionId`;
3. il `.jsonl` più recente nello storico per quella `cwd`;
4. `--continue`.

L'esistenza del transcript si verifica con `transcriptPath` se noto, altrimenti cercando `<configDir>\projects\*\<id>.jsonl`. Lo storico si indicizza leggendo i primi record di ogni `.jsonl` fino al primo campo `cwd`, con cache per mtime.

Questi file non sono un'API pubblica. Il parsing è tollerante (campi sconosciuti ignorati, campi mancanti significano "non disponibile") e testato su fixture; un formato non riconosciuto degrada solo i fallback, non l'avvio.

### D7 — Finestre: rilevamento, piazzamento, DPI
- **Rilevamento al lancio.** Prima di lanciare si fa uno snapshot di `EnumWindows` filtrato per classe Windows Terminal (`CASCADIA_HOSTING_WINDOW_CLASS`, da verificare nel task 1.x). Dopo il lancio si interroga ogni 50 ms, fino a 10 s, cercando un HWND nuovo con titolo uguale a quello del progetto. Il lancio è sequenziale, quindi la differenza tra prima e dopo non è ambigua.
- **Riassociazione dopo un riavvio dell'app.** Si usa `runtime.json` (hwnd ancora valido, stessa classe, stesso titolo); in alternativa la corrispondenza esatta del titolo, possibile perché la spec rende i titoli stabili. Il registro impone titoli unici, con un avviso sui duplicati. "Collega finestra" usa un overlay di puntamento e `WindowFromPoint` → `GetAncestor(GA_ROOT)`.
- **Contenuto di `Placement`.** `monitorId` (device path della DisplayConfig API, stabile per monitor e porta), `rectPhysical`, `rectRelWork` (relativo all'area di lavoro del monitor e normalizzato anche in frazioni della sua dimensione), `showCmd`, `normalRect`.
- **DPI.** L'app dichiara PerMonitorV2 nel manifest e lavora in pixel fisici. Applicare un piazzamento su un monitor con DPI diverso fa scattare `WM_DPICHANGED`, e la finestra si ridimensiona da sola. Si procede quindi in tre passi:
  1. `SetWindowPos` sul monitor di destinazione;
  2. dopo il cambio di DPI, un secondo `SetWindowPos` con il rettangolo esatto;
  3. `ShowWindow` per massimizzare o minimizzare.

  Infine si rilegge il rettangolo e, se differisce di più di 4 px, si riprova una volta. La procedura è la stessa usata da PersistentWindows.
- **Fallback.**
  - Monitor salvato assente: si usa `lastKnown` adattato con `rectRelWork` sul primario. Se la risoluzione del monitor è cambiata, si scala in proporzione.
  - Infine si limita il rettangolo all'area di lavoro, riducendo le dimensioni se serve. La matematica sta in `core` ed è coperta da test.
- **Fingerprint della configurazione.** Hash dell'elenco ordinato `(monitorId, risoluzione, posizione, scala)`.

### D8 — Salvataggio del layout: polling + WinEvent + fine sessione
Un thread Win32 dedicato, con message loop, gestisce:
- `SetWinEventHook(EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MINIMIZESTART..END)` filtrato sugli HWND associati, con debounce di 1 s;
- `EVENT_OBJECT_DESTROY` per rilevare la chiusura e congelare `lastKnown`;
- una finestra top-level nascosta che riceve `WM_QUERYENDSESSION`/`WM_ENDSESSION` (salvataggio sincrono, poi risposta `TRUE`) e `WM_DISPLAYCHANGE` (ricalcolo del fingerprint).

A questo si aggiunge un timer di polling (predefinito 30 s) con `GetWindowPlacement` su tutti gli HWND associati, come rete di sicurezza. Si scrive su disco solo se il contenuto serializzato cambia.

### D9 — Orchestratore di ripristino e attesa dell'ambiente
È una macchina a stati asincrona (tokio) che elabora un progetto alla volta:
1. salta il progetto se è già in esecuzione;
2. risolve il resume;
3. lancia;
4. attende l'HWND;
5. applica il piazzamento;
6. emette un evento di avanzamento verso la UI.

È annullabile tramite un `CancellationToken`. Gli errori di un progetto finiscono nel riepilogo senza interrompere gli altri.

Al login (rilevato perché il processo è stato avviato con l'argomento `--autostart` dalla voce Run):
1. ritardo minimo (predefinito 10 s);
2. attesa che esista `Shell_TrayWnd` e che il fingerprint dei monitor resti stabile per 3 s consecutivi, con tetto di 60 s;
3. popup di ripristino.

Prima del ripristino si legge `settings.json` di Windows Terminal (pacchetto Store, con fallback a quello non pacchettizzato); se contiene `firstWindowPreference: persistedWindowLayout` compare un avviso.

### D10 — UI e footprint
- **Finestra principale.** Viene distrutta, non nascosta, quando si chiude, così i processi WebView2 non restano in memoria.
- **Selettore rapido.** È una piccola finestra WebView pre-creata e nascosta, mostrata dalla hotkey globale; il pre-caricamento è necessario per stare sotto i 150 ms. È il compromesso principale sulla memoria e rientra nel budget dei 200 MB.
- **Popup di ripristino.** È una piccola finestra Tauri sempre in primo piano, ancorata vicino alla tray, con conto alla rovescia e pulsanti "Ripristina"/"Non ora". Si sceglie una finestra propria e non un toast di Windows perché i pulsanti di un toast per app non pacchettizzate richiedono AUMID e attivazione COM. Per le notifiche "in attesa" si usa invece un toast WinRT semplice, con AUMID registrato tramite il collegamento nel menu Start creato al primo avvio. Il click gestito dall'evento `Activated` porta la finestra in primo piano mentre l'app è in esecuzione; se l'attivazione non funziona, si ricade sul balloon della tray.
- **Portare una finestra in primo piano.** `ShowWindow(SW_RESTORE)` se minimizzata, poi `SetForegroundWindow`. L'app ha diritto al foreground quando l'azione parte da tray, hotkey o notifica; come fallback si usa `AttachThreadInput` con il thread in primo piano.
- **Indicatore nella tray.** Variante dell'icona con un pallino quando almeno una sessione è `in attesa`.
- **Rendering software di WebView2.** Tutte le webview partono con `--disable-gpu --disable-gpu-compositing` (più le opzioni predefinite di Tauri). Misura in `docs/manual-tests.md`: con l'accelerazione GPU l'app a riposo occupava 214 MB privati, di cui ~125 MB nel solo processo GPU di WebView2; senza, 111 MB. La UI è statica e non ne risente.

## Risks / Trade-offs

- [Una versione futura di Claude cambia il modo in cui unisce gli hook passati con `--settings`] → Verificato con la 2.1.340. Ripiego già presente: `sessions\<pid>.json` aggiorna `sessionId` anche dopo `/clear`.
- [I file interni di Claude cambiano formato in un aggiornamento] → Parser tolleranti, test su fixture, degradazione a `--continue`; il hook (interfaccia pubblica) resta la fonte primaria.
- [Classe o comportamento delle finestre di WT cambiano tra versioni] → Classe e titolo centralizzati in un unico modulo; "Collega finestra" manuale come ultima risorsa.
- [Salto visivo all'apertura: la finestra compare e poi si sposta] → Suggerimento `--pos` al lancio; resta accettabile, come documentato anche da PowerToys Workspaces.
- [Ridimensionamento indesiderato con DPI misti] → Piazzamento in tre passi con verifica e un nuovo tentativo; test manuale su tutte le combinazioni dei tre monitor.
- [Lo spawn di `csm-hook.exe` a ogni evento aggiunge latenza a Claude: ~200 ms misurati, perché su questa macchina avviare qualunque processo costa altrettanto] → Solo 5 eventi a bassa frequenza, nessun hook per tool; binario Rust nativo, il più veloce misurato.
- [Toast "in attesa" non cliccabili senza packaging] → Fallback balloon della tray; il requisito centrale (stato visibile in app e tray) non dipende dal toast.
- [Il riavvio per aggiornamenti termina l'app prima del salvataggio] → Snapshot periodico, salvataggio al termine di ogni spostamento e gestione di `WM_QUERYENDSESSION`; al peggio si perdono gli ultimi 30 s.
- [Titoli duplicati rendono ambigua la riassociazione] → Il registro impone titoli unici; l'HWND salvato in `runtime.json` ha precedenza sul titolo.

## Migration Plan

Non c'è uno stato precedente da migrare. Onboarding previsto:
1. al primo avvio vengono rilevati i profili `personal` e `work`;
2. "Importa sessioni aperte" cattura le sessioni correnti con i loro session ID;
3. "Avvia tutti" una volta;
4. l'utente dispone le finestre e preme "Salva layout ora".

Da quel momento il layout viene salvato periodicamente. Le sessioni oggi aperte come tab in finestre WT condivise non hanno un piazzamento proprio: lo acquisiscono al primo avvio dall'app.

Rollback: disattivare l'avvio automatico e disinstallare. L'app non modifica né le impostazioni di Claude né quelle di Windows Terminal, quindi non c'è nulla da ripristinare.

## Open Questions

- Icona e nome definitivi dell'app: per ora "Claude Session Manager", eseguibile `csm.exe`.
- Valori predefiniti fini (intervallo di polling, ritardo dopo il login, conto alla rovescia del ripristino automatico), da tarare dopo l'uso reale.
- Firma del codice e distribuzione (MSI/NSIS di Tauri), da decidere quando si vorrà condividere l'app.
