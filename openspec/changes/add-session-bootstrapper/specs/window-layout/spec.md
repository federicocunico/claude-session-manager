# Spec Delta

## Purpose

Ricorda dove si trova la finestra di ogni sessione (monitor, posizione, dimensione, stato), salva questa informazione periodicamente e la ripristina, anche con più monitor a DPI diversi. Così il layout di lavoro sopravvive ai riavvii.

## ADDED Requirements

### Requirement: Associazione finestra–progetto
Il sistema SHALL identificare la finestra di Windows Terminal di ogni sessione avviata dall'app, entro 10 secondi dal lancio. Deve inoltre riassociare le finestre dei progetti ancora aperte quando l'app stessa viene riavviata, senza riavvio del PC.

#### Scenario: Finestra appena avviata
- **WHEN** il sistema avvia `hivetex`
- **THEN** entro 10 secondi la nuova finestra è associata al progetto `hivetex` e non a finestre di altri progetti o dell'utente

#### Scenario: Riavvio dell'app con sessioni aperte
- **WHEN** l'app viene chiusa e riaperta mentre 5 finestre di progetto sono aperte
- **THEN** le 5 finestre vengono riassociate ai rispettivi progetti senza rilanciare nulla

#### Scenario: Associazione manuale
- **WHEN** una finestra non può essere associata automaticamente
- **THEN** l'utente può scegliere "Collega finestra" sul progetto e cliccare la finestra da associare

### Requirement: Contenuto di un piazzamento
Il sistema SHALL memorizzare per ogni finestra associata: identità del monitor, rettangolo in coordinate fisiche dello schermo, rettangolo relativo all'area di lavoro di quel monitor e stato (normale, massimizzata, minimizzata). Per una finestra massimizzata memorizza anche il rettangolo da usare quando torna normale.

#### Scenario: Finestra massimizzata sul monitor di destra
- **WHEN** la finestra di `hivetex` è massimizzata sul terzo monitor
- **THEN** il piazzamento salvato riporta il terzo monitor, stato massimizzata e il rettangolo "normale" precedente

### Requirement: Salvataggio periodico
Il sistema SHALL controllare periodicamente i piazzamenti delle finestre associate, con intervallo configurabile (predefinito 30 secondi), e salvarli su disco solo se cambiati. Salva inoltre al termine di uno spostamento o ridimensionamento, all'uscita dall'app e quando Windows segnala la fine della sessione utente (riavvio, spegnimento, logout).

#### Scenario: Spostamento di una finestra
- **WHEN** l'utente sposta la finestra di `hivetex` dal primo al secondo monitor
- **THEN** il nuovo piazzamento viene salvato entro 5 secondi dalla fine dello spostamento

#### Scenario: Riavvio improvviso per aggiornamenti
- **WHEN** Windows avvia un riavvio
- **THEN** i piazzamenti correnti vengono salvati prima che l'app termini

#### Scenario: Nessun cambiamento
- **WHEN** nessuna finestra viene mossa per un'ora
- **THEN** il sistema non riscrive il file dei layout

### Requirement: Finestre chiuse dall'utente
Il sistema SHALL conservare l'ultimo piazzamento noto di un progetto quando la sua finestra viene chiusa. Lo riusa al successivo avvio di quel progetto.

#### Scenario: Riapertura dopo chiusura
- **WHEN** l'utente chiude la finestra di `hivetex` e più tardi la riavvia dall'app
- **THEN** la nuova finestra compare nella posizione e dimensione che aveva al momento della chiusura

### Requirement: Layout per configurazione dei monitor
Il sistema SHALL tenere piazzamenti separati per ogni configurazione di monitor: l'insieme dei monitor collegati, con identità, risoluzione e disposizione. Ripristina sempre i piazzamenti della configurazione corrente.

#### Scenario: Portatile scollegato dalla docking
- **WHEN** l'utente lavora con 3 monitor, poi con un solo monitor, poi torna a 3 monitor
- **THEN** con 3 monitor le finestre tornano alle posizioni salvate per la configurazione a 3 monitor, non a quelle usate con un solo monitor

### Requirement: Ripristino del piazzamento
Il sistema SHALL applicare a ogni nuova finestra di sessione il piazzamento salvato del suo progetto, sullo stesso monitor e con le stesse dimensioni e lo stesso stato. Il posizionamento deve essere corretto anche se i monitor hanno scale DPI diverse.

#### Scenario: Monitor con DPI diversi
- **WHEN** una finestra salvata sul secondo monitor (scala 100%) viene ripristinata mentre il primario è al 150%
- **THEN** la finestra compare sul secondo monitor con la stessa posizione e dimensione fisica che aveva al salvataggio

#### Scenario: Ripristino massimizzata
- **WHEN** il piazzamento salvato di `hivetex` è massimizzato sul terzo monitor
- **THEN** la finestra riaperta è massimizzata sul terzo monitor

### Requirement: Fallback per monitor mancanti
Il sistema SHALL calcolare una posizione di ripiego quando non esiste un piazzamento per la configurazione corrente o il monitor salvato non è collegato. Preferisce l'ultimo piazzamento noto adattato alla configurazione attuale; la finestra deve risultare interamente visibile su un monitor collegato.

#### Scenario: Monitor scollegato
- **WHEN** il piazzamento salvato si riferisce a un monitor non più collegato
- **THEN** la finestra viene aperta interamente visibile sul monitor principale, con dimensione ridotta se necessario

### Requirement: Riposizionamento senza riavvio
Il sistema SHALL offrire "Riposiziona tutte" e "Riposiziona" per singolo progetto: le finestre già aperte tornano al piazzamento salvato senza chiudere o rilanciare le sessioni.

#### Scenario: Finestre spostate da Windows
- **WHEN** dopo lo standby Windows ha ammassato le finestre sul monitor principale e l'utente sceglie "Riposiziona tutte"
- **THEN** ogni finestra associata torna sul monitor e nella posizione salvati

### Requirement: Salvataggio manuale
Il sistema SHALL offrire "Salva layout ora", che registra subito i piazzamenti di tutte le finestre associate come layout corrente della configurazione di monitor attiva.

#### Scenario: Fissare una disposizione
- **WHEN** l'utente ha appena sistemato le finestre e preme "Salva layout ora"
- **THEN** i piazzamenti correnti vengono salvati immediatamente e confermati con un messaggio
