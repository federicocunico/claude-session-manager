# Spike di verifica (task 1.x)

Ambiente: Windows 11 Pro 26300, Claude Code 2.1.340, Windows Terminal 1.25.3131.0, 3 monitor (primario al 150%), Windows PowerShell 5.1. Data: 2026-12-09.

## 1.1 Hook iniettati con `--settings`: si sommano a quelli esistenti

**Esito: confermato.** Prova: una cartella con un hook "A" in `.claude/settings.json` di progetto, più `--settings settingsB.json` con un hook "B" sugli stessi eventi. Gli eventi `SessionStart`, `UserPromptSubmit`, `Stop` e `SessionEnd` hanno eseguito **sia A sia B**. Anche gli hook dei plugin dell'utente, come il `SessionStart` di superpowers, continuano a funzionare.

La variabile d'ambiente impostata prima di lanciare `claude.exe` (`CSM_PROJECT_ID`) arriva ai processi hook. Il piano B di design.md non serve.

## 1.2 Payload degli hook

I campi comuni a tutti gli eventi sono `session_id`, `transcript_path` (percorso assoluto del `.jsonl`), `cwd` e `hook_event_name`.

| Evento | Campi specifici osservati |
|---|---|
| `SessionStart` | `source`: `startup`, `clear` (osservati); `resume` e `compact` (da documentazione) |
| `UserPromptSubmit` | `prompt` (**testo dell'utente: non va mai salvato**), `prompt_id`, `permission_mode` |
| `Stop` | `last_assistant_message` (**non salvare**), `stop_hook_active`, `background_tasks` |
| `SessionEnd` | `reason`: `other` (fine di `-p`), `clear` (osservato), `prompt_input_exit`/`logout` (da documentazione) |
| `Notification` | non osservato nello spike: nessun prompt di permesso. Fixture sintetica con `message` e `notification_type` da documentazione |

**Sequenza osservata su `/clear`:** `SessionEnd(reason=clear, id vecchio)` → `SessionStart(source=clear, id nuovo)`. Ne segue che **`SessionEnd` con `reason=clear` non deve marcare la sessione come chiusa**.

Chiudendo la finestra di Windows Terminal (`WM_CLOSE`), Claude termina **senza** eseguire `SessionEnd`. Lo stato "chiusa" va quindi ricavato dalla vivacità del processo, non solo dall'hook.

Un hook `SessionStart` che non scrive nulla su stdout non altera la sessione.

Le fixture anonimizzate (testi rimossi) sono in `crates/core/tests/fixtures/hooks/`.

## 1.3 `<configDir>\sessions\<pid>.json`

**Esito: confermato.**
- Il file esiste solo mentre il processo è vivo: viene rimosso anche quando la finestra viene chiusa con `WM_CLOSE`.
- Dopo `/clear` il campo `sessionId` **si aggiorna** al nuovo ID, con lo stesso `pid`.
- `procStart` è uguale a `GetProcessTimes().CreationTime` espresso come FILETIME UTC (stringa decimale). Verificato su 2 processi: `134412706533310436` coincide in entrambe le misure.
- Ci sono campi in più che lo spike non prevedeva: `status` (`busy`/`idle`), `updatedAt`, `statusUpdatedAt` (ms epoch), `name`, `entrypoint`, `version`.

**Ricaduta sul design.** `status` è una fonte di stato gratuita, cioè senza spawn di processi. L'aggregatore la usa insieme agli eventi degli hook: vince il dato più recente. Così si recupera il passaggio `in attesa → in lavorazione` dopo un permesso concesso, senza `PostToolUse`. Per le sessioni **non** avviate dall'app la spec chiede "stato sconosciuto", e così si fa.

Le fixture sono in `crates/core/tests/fixtures/sessions/`.

## 1.4 Windows Terminal

| Verifica | Esito |
|---|---|
| Classe della finestra | `CASCADIA_HOSTING_WINDOW_CLASS` (confermata) |
| `-w new` con altre finestre WT aperte | crea sempre una finestra nuova |
| Tempo di comparsa dell'HWND | ~1,5 s dal lancio (WT già in esecuzione) |
| `--title "A\; B" --suppressApplicationTitle` | titolo della finestra `A; B`, che resta stabile dopo l'avvio di Claude e dopo `/clear` |
| `--pos 200,150` (con PerMonitorV2) | `GetWindowRect` = L=189 T=150 → pixel fisici dello schermo virtuale. Lo scarto orizzontale di ~11 px è il bordo invisibile di ridimensionamento |
| DPI finestra sul primario | 144 (150%) |
| `windowingBehavior` / `firstWindowPreference` | assenti nella configurazione dell'utente, quindi valgono i default (`useNew` / `defaultProfile`). **Non testato** con `useExisting`: per la documentazione di WT, `-w new` crea una finestra nuova a prescindere |

Nota: il prototipo è stato scritto in PowerShell con P/Invoke (`EnumWindows`, `GetClassName`, `GetWindowRect`, `GetDpiForWindow`) invece che in Rust. Le API chiamate sono le stesse che userà il crate `win`.

Al primo avvio in una cartella mai aperta con quel profilo, Claude mostra il **dialogo di fiducia della cartella**. È un controllo di sicurezza di Claude e l'app non lo aggira. Le cartelle già usate sono già fidate.

**Lezione dallo spike:** simulare la tastiera con `SendKeys` da un processo in background non è affidabile, perché Windows impedisce di portare una finestra in primo piano e i tasti finiscono nella finestra attiva. L'app non deve **mai** inviare tasti alle sessioni.

## 1.5 Costo dello spawn dei processi hook

Tempo da `Process.Start` a `WaitForExit`, con stdin rediretto, su 15–30 campioni:

| Eseguibile | Mediana |
|---|---|
| `whoami.exe` (sistema) | ~312 ms |
| exe Rust minimo (133 KB) su `D:` | ~220 ms |
| exe Rust minimo in `%TEMP%` | ~212–336 ms |
| `node -e …` | ~359 ms |

Su questa macchina avviare **qualsiasi** processo costa 200–300 ms, probabilmente per l'antivirus o l'EDR. Un hook Rust nativo è quanto di più veloce si possa ottenere ed è più rapido di node o PowerShell.

**Decisione:** registrare solo `SessionStart`, `UserPromptSubmit`, `Stop`, `Notification` e `SessionEnd`, cioè pochi eventi per turno. **Niente `PostToolUse`**, che costerebbe circa 200 ms per ogni tool. Lo stato "in lavorazione" dopo un permesso concesso si ricava da `sessions\<pid>.json` (`status: busy`).
