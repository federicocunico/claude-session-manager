# Spec Delta

## Purpose

Rende il ritorno al lavoro dopo un riavvio un'azione di un click. L'app parte da sola al login e resta nella tray; propone di ripristinare tutte le sessioni abilitate col loro layout e offre accesso rapido alle sessioni aperte.

## ADDED Requirements

### Requirement: Avvio automatico al login
Il sistema SHALL potersi avviare automaticamente al login dell'utente Windows, senza privilegi di amministratore. L'opzione è attivabile e disattivabile dalle impostazioni ed è attiva per default dopo la prima configurazione.

#### Scenario: Login dopo riavvio
- **WHEN** l'avvio automatico è attivo e l'utente effettua il login
- **THEN** l'app si avvia ridotta nella tray, senza aprire la finestra principale

#### Scenario: Disattivazione
- **WHEN** l'utente disattiva l'avvio automatico
- **THEN** al login successivo l'app non parte

### Requirement: Istanza singola
Il sistema SHALL eseguire al massimo un'istanza per utente. Un secondo avvio porta in primo piano la finestra principale dell'istanza esistente.

#### Scenario: Doppio avvio
- **WHEN** l'app è già nella tray e l'utente la lancia di nuovo dal menu Start
- **THEN** non parte una seconda istanza e si apre la finestra principale di quella esistente

### Requirement: Attesa dell'ambiente pronto
Il sistema SHALL attendere, prima di proporre o eseguire il ripristino dopo il login, che la configurazione dei monitor sia stabile e che la shell di Windows sia pronta. L'attesa ha un ritardo minimo configurabile (predefinito 10 secondi) e un tempo massimo dopo il quale procede comunque.

#### Scenario: Monitor che si attivano in ritardo
- **WHEN** al login il terzo monitor viene rilevato 6 secondi dopo gli altri
- **THEN** il ripristino usa la configurazione a 3 monitor e non quella parziale

### Requirement: Proposta di ripristino
Il sistema SHALL mostrare, dopo il login, una notifica che propone di ripristinare le sessioni: indica quanti progetti abilitati verranno avviati e offre "Ripristina" e "Non ora". Se è configurato un ripristino automatico con ritardo, la notifica mostra il conto alla rovescia e allo scadere avvia il ripristino.

#### Scenario: Ripristino con un click
- **WHEN** dopo il login compare "Ripristinare 9 sessioni?" e l'utente clicca "Ripristina"
- **THEN** il sistema esegue la sequenza di ripristino per i 9 progetti abilitati

#### Scenario: Ripristino automatico
- **WHEN** il ripristino automatico è impostato a 20 secondi e l'utente non interagisce con la notifica
- **THEN** dopo 20 secondi il ripristino parte da solo

#### Scenario: Rinvio
- **WHEN** l'utente clicca "Non ora"
- **THEN** non viene avviata alcuna sessione e il ripristino resta disponibile dal menu della tray

### Requirement: Sequenza di ripristino
Il sistema SHALL ripristinare, per ogni progetto abilitato non già in esecuzione e nell'ordine dell'elenco, la sessione (secondo la sua strategia di resume) e il piazzamento della finestra. Mostra l'avanzamento, può essere annullato e a fine sequenza riporta un riepilogo dei successi e degli errori.

#### Scenario: Ripristino completo
- **WHEN** parte il ripristino di 9 progetti abilitati di cui 1 già aperto
- **THEN** il sistema apre 8 finestre, ognuna con la sessione ripresa, il titolo del progetto e il piazzamento salvato, e mostra "8 ripristinate, 1 già aperta"

#### Scenario: Annullamento
- **WHEN** l'utente annulla il ripristino dopo 3 progetti
- **THEN** le 3 sessioni già aperte restano aperte e gli altri progetti non vengono avviati

### Requirement: Avviso per il ripristino nativo di Windows Terminal
Il sistema SHALL rilevare se Windows Terminal è configurato per riaprire da solo le finestre della sessione precedente, cosa che causerebbe finestre duplicate al login. In quel caso avvisa l'utente e spiega come disattivare l'opzione. Non modifica autonomamente le impostazioni di Windows Terminal.

#### Scenario: persistedWindowLayout attivo
- **WHEN** le impostazioni di Windows Terminal hanno `firstWindowPreference` uguale a `persistedWindowLayout`
- **THEN** l'app mostra un avviso con le istruzioni per cambiare l'impostazione

### Requirement: Menu della tray
Il sistema SHALL offrire dall'icona nella tray: l'elenco dei progetti con il loro stato, per portare in primo piano o avviare ciascuno; "Ripristina sessioni"; "Riposiziona tutte"; "Salva layout ora"; apertura della finestra principale; uscita. L'icona indica quando almeno una sessione è `in attesa`.

#### Scenario: Focus dalla tray
- **WHEN** l'utente clicca `hivetex` nel menu della tray mentre la sessione è aperta
- **THEN** la finestra di `hivetex` viene ripristinata se minimizzata e portata in primo piano

#### Scenario: Indicatore di attesa
- **WHEN** almeno una sessione avviata dall'app è `in attesa`
- **THEN** l'icona della tray mostra un indicatore visivo distinto

### Requirement: Selettore rapido globale
Il sistema SHALL offrire una scorciatoia globale configurabile (predefinita `Ctrl+Alt+Space`) che apre un selettore con ricerca per nome tra i progetti. Selezionando un progetto aperto se ne porta in primo piano la finestra; selezionando un progetto chiuso lo si avvia. Il selettore deve comparire entro 150 ms.

#### Scenario: Cambio rapido
- **WHEN** l'utente preme `Ctrl+Alt+Space`, digita `hive` e preme Invio
- **THEN** la finestra di `hivetex` passa in primo piano

#### Scenario: Scorciatoia occupata
- **WHEN** la scorciatoia configurata è già registrata da un'altra applicazione
- **THEN** il sistema segnala il conflitto nelle impostazioni e permette di sceglierne un'altra

### Requirement: Leggerezza
Il sistema SHALL restare leggero quando è inattivo nella tray. Il processo principale deve restare sotto i 60 MB di memoria residente e l'insieme dei suoi processi (inclusi quelli del motore di rendering dell'interfaccia) sotto i 200 MB. L'uso della CPU tra un controllo periodico e l'altro deve essere trascurabile. La finestra principale deve aprirsi in meno di 1 secondo dalla tray.

#### Scenario: Consumo a riposo
- **WHEN** l'app è nella tray da un'ora con 10 sessioni associate e la finestra principale chiusa
- **THEN** il processo principale usa meno di 60 MB, l'insieme dei processi dell'app meno di 200 MB e la CPU media è sotto l'1%
