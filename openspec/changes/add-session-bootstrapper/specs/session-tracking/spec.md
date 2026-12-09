# Spec Delta

## Purpose

Sa in ogni momento quale conversazione Claude è attiva in ciascun progetto, se la sessione è in esecuzione e in che stato si trova (al lavoro o in attesa). Questo permette di riprendere la conversazione giusta dopo un riavvio e di mostrare lo stato delle sessioni.

## ADDED Requirements

### Requirement: Cattura del session ID nelle sessioni avviate dall'app
Il sistema SHALL registrare, per ogni sessione avviata dall'app, il session ID Claude corrente associato al progetto. Lo aggiorna ogni volta che Claude inizia o cambia sessione (avvio, resume, `/clear`, compattazione).

#### Scenario: Cambio di sessione con /clear
- **WHEN** nella finestra di `hivetex` l'utente esegue `/clear` e Claude inizia una nuova sessione `9f1c…`
- **THEN** l'ultimo session ID tracciato per `hivetex` diventa `9f1c…`

#### Scenario: Persistenza
- **WHEN** il PC si riavvia dopo che il session ID di `hivetex` è stato tracciato
- **THEN** al riavvio il session ID è ancora disponibile per la strategia di resume `ultima`

### Requirement: Nessuna modifica alle impostazioni globali di Claude
Il sistema SHALL ottenere il tracciamento senza modificare i file di impostazioni dell'utente di Claude, né globali né di progetto. Le sessioni avviate fuori dall'app non devono essere toccate.

#### Scenario: Sessione lanciata manualmente
- **WHEN** l'utente apre Claude a mano in un terminale qualsiasi
- **THEN** quella sessione non esegue alcun hook dell'app e i file di impostazioni di Claude restano invariati

### Requirement: Rilevamento delle sessioni in esecuzione
Il sistema SHALL determinare per ogni progetto se esiste una sessione Claude interattiva in esecuzione nella sua cartella, per qualunque profilo, anche se non è stata avviata dall'app. Una sessione conta come in esecuzione solo se il suo processo è vivo; file residui di processi terminati vanno ignorati.

#### Scenario: Sessione aperta a mano
- **WHEN** l'utente ha aperto manualmente `claude-personal` in `D:\Github\hivetex`
- **THEN** il progetto `hivetex` risulta "in esecuzione" e il suo session ID viene adottato come ultimo tracciato

#### Scenario: File residuo dopo un crash
- **WHEN** dopo un riavvio esistono file di stato di sessioni i cui processi non esistono più
- **THEN** i progetti corrispondenti risultano "chiusi"

### Requirement: Fallback del session ID
Il sistema SHALL usare come candidato di resume, se un progetto non ha un session ID tracciato via hook, il session ID dell'ultima sessione vista in esecuzione nella sua cartella. Se manca anche quello, usa la conversazione più recente dello storico del profilo per quella cartella.

#### Scenario: Progetto importato dallo storico
- **WHEN** un progetto appena importato non è mai stato avviato dall'app e lo storico contiene due conversazioni per la sua cartella
- **THEN** il candidato di resume è il session ID della conversazione modificata più di recente

### Requirement: Stato della sessione
Il sistema SHALL mostrare per ogni progetto uno stato tra `chiusa`, `in lavorazione` e `in attesa`. `In attesa` indica che Claude ha terminato il turno o chiede input o permessi. Per le sessioni avviate dall'app lo stato si aggiorna entro 2 secondi dall'evento.

#### Scenario: Claude chiede un permesso
- **WHEN** Claude, nella sessione di `hivetex`, si ferma per chiedere un permesso all'utente
- **THEN** entro 2 secondi il progetto `hivetex` appare `in attesa` nell'app e nel menu della tray

#### Scenario: Utente invia un prompt
- **WHEN** l'utente invia un nuovo prompt nella sessione di `hivetex`
- **THEN** lo stato diventa `in lavorazione`

#### Scenario: Sessione non avviata dall'app
- **WHEN** una sessione è in esecuzione ma non è stata avviata dall'app
- **THEN** lo stato mostrato è `in esecuzione (stato sconosciuto)` e non `in attesa` o `in lavorazione`

### Requirement: Notifica di attesa
Il sistema SHALL poter mostrare una notifica di Windows quando una sessione avviata dall'app passa a `in attesa` mentre la sua finestra non è in primo piano. Cliccando la notifica, la finestra della sessione viene portata in primo piano. La funzione è disattivabile.

#### Scenario: Notifica con finestra in background
- **WHEN** le notifiche sono attive e la sessione di `hivetex` passa a `in attesa` mentre l'utente lavora in un'altra finestra
- **THEN** compare una notifica "hivetex è in attesa", che cliccata porta in primo piano la finestra di `hivetex`
