# Bancha · Widget KDE Plasma 6

Il Flatpak unico include GUI, CLI e il pacchetto del widget. Plasma carica i widget dal
profilo utente, fuori dalla sandbox Flatpak; per registrarlo usa lo script di setup
della stessa release. Servono Plasma 6, il modulo Plasma5Support, `kpackagetool6` e
`gdbus`, disponibili come pacchetti della distribuzione.

Clic sinistro per attivare o disattivare con la durata salvata; clic destro per aprire durata e preferenze. La durata salvata vale dalla prossima attivazione.

```sh
sh bancha-setup.sh --install ./bancha-0.3.2-x86_64.flatpak
```

Per registrare un bundle già installato, usa `sh bancha-setup.sh`. Se Bancha
è installato sia per l’utente sia per il sistema, aggiungi `--user` o `--system`.
Non avviare lo script con `sudo`: la registrazione è sempre per l’utente corrente.
Poi apri **Modalità modifica → Aggiungi oggetti → Bancha**. Il widget legge lo
stesso stato di **PC attivo** della GUI/CLI; lo stato «non confermato» è distinto da
un’inibizione confermata. Dopo un aggiornamento del bundle, riesegui lo script per
aggiornare il widget registrato.

Per rimuoverlo, toglilo prima dal pannello e poi esegui
`kpackagetool6 --type Plasma/Applet --remove io.github.bigimattia.Bancha`.
Questo non disinstalla il Flatpak.

Controllo manuale su Plasma 6: apri il popup, prova le durate da un’ora, senza limite e personalizzata; verifica
lo stato anche dalla CLI; «Apri app» deve mostrare la GUI. Disattiva infine **PC attivo**.
