# Bancha · Widget KDE Plasma 6

Il Flatpak unico include GUI, CLI e il pacchetto del widget. Plasma carica i widget dal
profilo utente, fuori dalla sandbox Flatpak; per registrarlo usa lo script di setup
della stessa release. Servono Plasma 6, il modulo Plasma5Support, `kpackagetool6` e
`gdbus`, disponibili come pacchetti della distribuzione.

Clic sinistro per commutare lo stesso blocco manuale di **Batteria** di KDE
(«Blocca sospensione e blocco dello schermo»). I due widget riflettono lo stesso
stato: spegnendolo da uno, si spegne anche nell’altro. È il blocco nativo di
Plasma, senza timer. Le richieste di altre app non accendono l'indicatore e non
vengono toccate.

Il clic destro apre le preferenze e il **Timer Bancha (separato)**, che continua
a usare lo stato e la durata di GUI/CLI. Un timer Bancha già attivo, o il blocco
di un’altra app, può quindi tenere sveglio il PC anche dopo aver spento il blocco
nativo di KDE. Su installazioni senza il controller QML privato di Plasma, il
clic sinistro conserva il comportamento precedente e commuta il timer Bancha.

```sh
sh bancha-setup.sh --install ./bancha-0.3.2-x86_64.flatpak
```

Per registrare un bundle già installato, usa `sh bancha-setup.sh`. Se Bancha
è installato sia per l’utente sia per il sistema, aggiungi `--user` o `--system`.
Non avviare lo script con `sudo`: la registrazione è sempre per l’utente corrente.
Poi apri **Modalità modifica → Aggiungi oggetti → Bancha**. Il pannello mostra distintamente il blocco di Plasma e il timer Bancha. Dopo un aggiornamento del bundle, riesegui lo script per
aggiornare il widget registrato.

Per rimuoverlo, toglilo prima dal pannello e poi esegui
`kpackagetool6 --type Plasma/Applet --remove io.github.bigimattia.Bancha`.
Questo non disinstalla il Flatpak.

Controllo manuale su Plasma 6:
1. Con timer Bancha spento, attiva il blocco manuale da Batteria e verifica che
   Bancha si accenda. Spegnilo da Bancha e verifica che anche Batteria si spenga.
2. Ripeti nell’altra direzione. Un blocco di un’altra applicazione non deve
   cambiare l’indicatore Bancha né essere annullato.
3. Dal popup prova le durate da un’ora, senza limite e personalizzata. Verifica
   lo stato dalla CLI e apri le preferenze. Disattiva infine entrambi i blocchi.
