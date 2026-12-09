# Spec Delta

## Purpose

Mantiene l'elenco persistente dei progetti di cui l'utente vuole gestire le sessioni Claude Code: per ciascuno cartella, titolo, colore, profilo di lancio e flag di abilitazione. Questo elenco è la base del bootstrap.

## ADDED Requirements

### Requirement: Aggiunta di un progetto
Il sistema SHALL permettere di aggiungere un progetto indicando una cartella esistente. Il titolo predefinito è il nome della cartella. Il profilo di lancio predefinito è quello impostato come default. Il nuovo progetto è abilitato.

#### Scenario: Aggiunta tramite selezione cartella
- **WHEN** l'utente sceglie "Aggiungi progetto" e seleziona `D:\Github\hivetex`
- **THEN** l'elenco mostra un nuovo progetto con titolo `hivetex`, percorso `D:\Github\hivetex`, profilo predefinito, abilitato

#### Scenario: Aggiunta tramite trascinamento
- **WHEN** l'utente trascina una o più cartelle sulla finestra dell'app
- **THEN** il sistema aggiunge un progetto per ciascuna cartella trascinata che non è già registrata

#### Scenario: Cartella già registrata
- **WHEN** l'utente aggiunge una cartella il cui percorso normalizzato (maiuscole/minuscole e separatori ignorati) coincide con quello di un progetto esistente
- **THEN** il sistema non crea un duplicato ed evidenzia il progetto esistente

### Requirement: Modifica e rimozione di un progetto
Il sistema SHALL permettere di modificare titolo, percorso, colore della tab, profilo di lancio, argomenti Claude aggiuntivi e strategia di resume di un progetto, e di rimuoverlo dall'elenco. La rimozione non deve chiudere sessioni già aperte né toccare i file del progetto.

#### Scenario: Rinomina
- **WHEN** l'utente cambia il titolo di un progetto da `hivetex` a `HiveTeX - server`
- **THEN** il nuovo titolo viene salvato e usato al successivo avvio come titolo della finestra

#### Scenario: Rimozione con sessione aperta
- **WHEN** l'utente rimuove un progetto la cui sessione è in esecuzione
- **THEN** il progetto sparisce dall'elenco e la finestra del terminale resta aperta e intatta

### Requirement: Abilitazione e disabilitazione
Ogni progetto SHALL avere un flag abilitato/disabilitato, modificabile con un singolo click. Le operazioni in blocco ("Avvia tutti", ripristino al login) considerano solo i progetti abilitati. Un progetto disabilitato resta avviabile singolarmente.

#### Scenario: Progetto disabilitato escluso dal ripristino
- **WHEN** l'utente disabilita il progetto `vecchio-esperimento` ed esegue "Avvia tutti"
- **THEN** il sistema avvia tutti i progetti abilitati e non apre `vecchio-esperimento`

#### Scenario: Avvio singolo di un progetto disabilitato
- **WHEN** l'utente preme "Avvia" sulla riga di un progetto disabilitato
- **THEN** il sistema avvia quella sessione senza cambiarne il flag

### Requirement: Ordinamento dei progetti
Il sistema SHALL mantenere un ordine dei progetti definito dall'utente (riordinabile con drag & drop). Le operazioni in blocco seguono quest'ordine.

#### Scenario: Riordino
- **WHEN** l'utente sposta `hivetex` in cima all'elenco
- **THEN** l'ordine viene salvato e il prossimo "Avvia tutti" apre `hivetex` per primo

### Requirement: Profili di lancio
Il sistema SHALL gestire profili di lancio con nome, ciascuno con percorso dell'eseguibile Claude, directory di configurazione Claude (`CLAUDE_CONFIG_DIR`), argomenti aggiuntivi e shell da usare. Al primo avvio crea un profilo `personal` con configurazione `%USERPROFILE%\.claude-personal`, se quella cartella esiste. Fa lo stesso per `work` con `%USERPROFILE%\.claude-work`.

#### Scenario: Profili rilevati al primo avvio
- **WHEN** l'app si avvia per la prima volta ed esistono `%USERPROFILE%\.claude-personal` e `%USERPROFILE%\.claude-work`
- **THEN** il sistema crea i profili `personal` e `work` con le rispettive directory di configurazione e imposta `personal` come predefinito

#### Scenario: Eseguibile mancante
- **WHEN** il percorso dell'eseguibile Claude di un profilo non esiste
- **THEN** il sistema segnala il profilo come non valido e impedisce l'avvio delle sessioni che lo usano, mostrando il motivo

### Requirement: Importazione delle sessioni aperte
Il sistema SHALL offrire "Importa sessioni aperte", che rileva le sessioni Claude interattive in esecuzione per ogni profilo. Per ogni cartella non ancora registrata propone un progetto, insieme al suo ultimo session ID.

#### Scenario: Onboarding dalle sessioni correnti
- **WHEN** sono in esecuzione sessioni Claude in `D:\Github\hivetex` e `D:\Github\sysdat\arIA_Assistant` e l'utente sceglie "Importa sessioni aperte"
- **THEN** il sistema propone due progetti con quei percorsi, il profilo corrispondente e il session ID attivo; aggiunge solo quelli confermati dall'utente

### Requirement: Importazione dallo storico di Claude
Il sistema SHALL offrire l'importazione dei progetti dallo storico di ogni profilo: le cartelle in cui Claude è stato usato, ordinate per ultimo utilizzo e con il numero di sessioni. Non propone cartelle che non esistono più sul disco.

#### Scenario: Selezione dallo storico
- **WHEN** l'utente apre "Importa dallo storico" per il profilo `personal`
- **THEN** il sistema mostra le cartelle usate con Claude ordinate dalla più recente, indicando data di ultimo uso e numero di sessioni, e aggiunge quelle selezionate

### Requirement: Persistenza della configurazione
Il sistema SHALL salvare progetti, profili e impostazioni su disco nella cartella dati dell'utente, con scrittura atomica: un'interruzione non deve lasciare file corrotti. Al successivo avvio la configurazione deve essere identica.

#### Scenario: Sopravvivenza al riavvio
- **WHEN** l'utente configura 12 progetti e il PC si riavvia
- **THEN** all'avvio successivo l'app mostra gli stessi 12 progetti con le stesse impostazioni e lo stesso ordine

#### Scenario: File di configurazione illeggibile
- **WHEN** il file di configurazione principale è corrotto all'avvio
- **THEN** il sistema carica l'ultima copia valida, segnala all'utente il ripristino e conserva il file corrotto per ispezione
