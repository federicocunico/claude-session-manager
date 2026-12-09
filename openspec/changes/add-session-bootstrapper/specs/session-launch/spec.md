# Spec Delta

## Purpose

Apre la sessione Claude Code di un progetto in una finestra di Windows Terminal dedicata, già configurata (cartella, titolo, colore, profilo). Riprende la conversazione corretta ed evita di aprire duplicati.

## ADDED Requirements

### Requirement: Una finestra di Windows Terminal per sessione
Il sistema SHALL avviare ogni sessione in una nuova finestra di Windows Terminal che contiene una sola tab, con directory di lavoro uguale alla cartella del progetto. Non deve aggiungere tab a finestre esistenti, né dell'utente né di altri progetti.

#### Scenario: Avvio di un progetto
- **WHEN** l'utente avvia il progetto `hivetex` (cartella `D:\Github\hivetex`)
- **THEN** si apre una nuova finestra di Windows Terminal con una sola tab, la cui shell ha come directory corrente `D:\Github\hivetex`

#### Scenario: Più progetti
- **WHEN** l'utente avvia tre progetti
- **THEN** si aprono tre finestre distinte, ciascuna con la propria tab

### Requirement: Titolo e colore della tab
Il sistema SHALL impostare come titolo della tab (e quindi della finestra) il titolo del progetto, impedendo alla shell e a Claude di sovrascriverlo. Se il progetto ha un colore, lo applica alla tab.

#### Scenario: Titolo stabile
- **WHEN** la sessione di `HiveTeX - server` è avviata e Claude o la shell tentano di cambiare il titolo del terminale
- **THEN** la tab e la finestra continuano a mostrare `HiveTeX - server`

#### Scenario: Colore della tab
- **WHEN** il progetto ha colore `#E5534B`
- **THEN** la tab della sua finestra è colorata `#E5534B`

### Requirement: Lancio di Claude con il profilo del progetto
Il sistema SHALL eseguire nella shell l'eseguibile Claude del profilo, con `CLAUDE_CONFIG_DIR` del profilo e gli argomenti aggiuntivi di profilo e progetto. Non deve dipendere da funzioni o alias del profilo PowerShell dell'utente. Quando Claude termina, la shell resta aperta nella cartella del progetto.

#### Scenario: Profilo personal
- **WHEN** si avvia un progetto con profilo `personal` (config `%USERPROFILE%\.claude-personal`)
- **THEN** Claude parte con `CLAUDE_CONFIG_DIR` impostato a `%USERPROFILE%\.claude-personal`, come farebbe il comando `claude-personal`

#### Scenario: Uscita da Claude
- **WHEN** l'utente esce da Claude nella finestra del progetto
- **THEN** la finestra resta aperta con il prompt della shell nella cartella del progetto

### Requirement: Strategia di resume
Il sistema SHALL decidere come lanciare Claude in base alla strategia di resume del progetto, che è una tra `ultima` (predefinita), `continue` e `nuova`. Con `ultima` riprende l'ultimo session ID tracciato per quel progetto; se non ce n'è uno valido, ricade su `continue`.

#### Scenario: Resume della sessione tracciata
- **WHEN** la strategia è `ultima` e l'ultimo session ID tracciato per il progetto è `283a2b15-…` con transcript presente
- **THEN** Claude viene lanciato con `--resume 283a2b15-…`

#### Scenario: Nessuna sessione tracciata
- **WHEN** la strategia è `ultima` e non esiste un session ID tracciato valido, oppure il suo transcript non esiste più
- **THEN** Claude viene lanciato con `--continue`

#### Scenario: Strategia nuova
- **WHEN** la strategia del progetto è `nuova`
- **THEN** Claude viene lanciato senza argomenti di resume

### Requirement: Protezione dai duplicati
Il sistema SHALL verificare, prima di avviare un progetto, se la sua sessione è già in esecuzione. Se lo è, non apre una nuova finestra e porta in primo piano quella esistente.

#### Scenario: Sessione già aperta
- **WHEN** l'utente avvia `hivetex` mentre la sua finestra è già aperta
- **THEN** non si apre una seconda finestra e quella esistente viene portata in primo piano

#### Scenario: Avvio forzato
- **WHEN** l'utente sceglie esplicitamente "Avvia nuova istanza" su un progetto già in esecuzione
- **THEN** il sistema apre comunque una nuova finestra, con strategia `nuova`

### Requirement: Avvio in blocco
Il sistema SHALL offrire "Avvia tutti", che avvia in sequenza, nell'ordine dell'elenco, tutti i progetti abilitati non già in esecuzione. Mostra l'avanzamento ed elenca alla fine i progetti falliti con il motivo. Il fallimento di un progetto non interrompe gli altri.

#### Scenario: Avvio con un errore
- **WHEN** l'utente esegue "Avvia tutti" su 8 progetti abilitati e la cartella di uno non esiste più
- **THEN** il sistema avvia gli altri 7, segnala il progetto con cartella mancante e ne riporta il motivo

### Requirement: Prerequisiti
Il sistema SHALL verificare, prima di un avvio, che Windows Terminal sia disponibile e che la cartella del progetto esista. Se un prerequisito manca, non avvia e mostra un errore comprensibile.

#### Scenario: Windows Terminal assente
- **WHEN** `wt.exe` non è disponibile sul sistema
- **THEN** il sistema non avvia sessioni e mostra un messaggio che indica di installare Windows Terminal
