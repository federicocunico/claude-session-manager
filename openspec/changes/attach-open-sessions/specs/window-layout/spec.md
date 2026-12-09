# Spec Delta

## ADDED Requirements

### Requirement: Aggancio delle sessioni aperte fuori dall'app
Il sistema SHALL collegare a un progetto la finestra di Windows Terminal di una sessione Claude in esecuzione nella sua cartella, anche se la sessione non è stata avviata dall'app. Vale solo se il progetto non ha già una finestra collegata. La finestra viene trovata dal processo della sessione, non dal titolo. Avviene entro 5 secondi da quando la sessione risulta in esecuzione, all'avvio dell'app e dopo un'importazione.

#### Scenario: Sessioni aperte a mano e importate
- **WHEN** l'utente ha aperto a mano `claude-personal` in `D:\Github\hivetex` e in `F:\github\hmr-psi`, ognuno nella propria finestra di Windows Terminal, e li importa con "Importa sessioni aperte"
- **THEN** entro 5 secondi le due finestre sono collegate ai due progetti, e "Salva layout ora" salva i piazzamenti di entrambe

#### Scenario: Titolo cambiato da Claude
- **WHEN** la scheda della sessione di `hivetex` ha il titolo scelto da Claude, per esempio "✳ Refactoring del parser", diverso dal nome del progetto
- **THEN** la finestra viene comunque collegata a `hivetex`

#### Scenario: Riavvio dell'app
- **WHEN** l'app viene chiusa e riaperta mentre la sessione di `hivetex`, aperta a mano, è ancora in esecuzione
- **THEN** all'avvio la finestra di quella sessione viene ricollegata a `hivetex` senza rilanciare nulla

#### Scenario: Sessione aperta dopo l'avvio dell'app
- **WHEN** con l'app già in esecuzione l'utente apre a mano Claude nella cartella del progetto `hivetex`, che non ha finestre collegate
- **THEN** entro 5 secondi la nuova finestra è collegata a `hivetex`

#### Scenario: Cartella non registrata
- **WHEN** è in esecuzione una sessione Claude in una cartella che non è un progetto
- **THEN** la sua finestra non viene collegata a nessun progetto

### Requirement: I collegamenti esistenti hanno la precedenza
Il sistema MUST NOT sostituire con l'aggancio automatico una finestra già collegata a un progetto: non cambia quella collegata all'avvio di una sessione dall'app, né quella scelta dall'utente con "Collega finestra". Una finestra già collegata a un progetto non viene agganciata a un altro.

#### Scenario: Scelta manuale diversa
- **WHEN** l'utente ha collegato con "Collega finestra" una finestra a `hivetex`, e la sessione di `hivetex` gira in un'altra finestra
- **THEN** `hivetex` resta collegato alla finestra scelta dall'utente

### Requirement: Finestra condivisa da più progetti
Il sistema SHALL collegare ogni finestra al massimo a un progetto. Se più progetti hanno la sessione in schede della stessa finestra, la collega al primo nell'ordine dell'elenco, salvo che sia già collegata a uno di essi. Agli altri progetti mostra un avviso con il nome del progetto a cui la finestra è collegata. L'avviso scompare quando la condizione non vale più.

#### Scenario: Due sessioni come schede della stessa finestra
- **WHEN** le sessioni di `hivetex` e `hmr-psi` sono due schede della stessa finestra, `hivetex` viene prima nell'elenco e nessuno dei due ha finestre collegate
- **THEN** la finestra è collegata a `hivetex`, e `hmr-psi` mostra l'avviso che la sua sessione è nella finestra di `hivetex`

#### Scenario: Scheda spostata in una finestra propria
- **WHEN** l'utente sposta la scheda di `hmr-psi` in una nuova finestra
- **THEN** la nuova finestra viene collegata a `hmr-psi` e l'avviso scompare

### Requirement: Sessioni fuori da Windows Terminal
Il sistema SHALL agganciare automaticamente solo finestre di Windows Terminal. Se la sessione gira in un altro host, per esempio il terminale integrato di VS Code, non collega nulla e non mostra errori. Per quel progetto resta disponibile "Collega finestra".

#### Scenario: Sessione nel terminale di VS Code
- **WHEN** la sessione di `hivetex` gira nel terminale integrato di VS Code
- **THEN** `hivetex` risulta in esecuzione ma senza finestra collegata, e nessun messaggio di errore viene mostrato

### Requirement: Aggancio senza interazione con il terminale
Il sistema MUST NOT, per agganciare una finestra, scrivere nel terminale o nella sessione, inviare tasti, leggere il contenuto del terminale o cambiare il titolo delle schede. Le sessioni agganciate devono continuare a funzionare come se l'app non esistesse.

#### Scenario: Sessione agganciata durante un turno
- **WHEN** la finestra di una sessione viene agganciata mentre Claude sta scrivendo una risposta
- **THEN** il contenuto del terminale, il titolo della scheda e l'input della sessione restano invariati
