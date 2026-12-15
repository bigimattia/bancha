# Bancha per GNOME Shell

Il Flatpak unico contiene la GUI, la CLI e i file dell’estensione. L’estensione usa il servizio D-Bus Bancha per il controllo «PC attivo» (un’ora, senza scadenza o durata personalizzata) e l’apertura della finestra. Non serve lasciare la finestra aperta.

Clic sinistro per attivare o disattivare con la durata salvata; clic destro per aprire durata e preferenze. La durata salvata vale dalla prossima attivazione.

Dal desktop GNOME, con lo script della release e il bundle locale:

```sh
sh bancha-setup.sh --install ./bancha-0.3.2-x86_64.flatpak
```

Per un’installazione già presente, esegui `sh bancha-setup.sh`. Aggiungi `--system` se Bancha è installato a livello di sistema. Lo script copia l’estensione nella cartella dell’utente da un’installazione Flatpak; non cambia le impostazioni di sicurezza globali. Se GNOME non la trova subito oppure se hai aggiornato i file, esci e rientra nella sessione. Per abilitarla manualmente: `gnome-extensions enable bancha@bigimattia.github.io`.

Per aggiornare l’estensione dopo aver aggiornato il bundle, riesegui lo script. Prima di disinstallare il Flatpak, rimuovi l’estensione con `sh "$(flatpak info --show-location io.github.bigimattia.Bancha)/files/share/bancha/setup/gnome.sh" --unregister`.

Compatibilità dichiarata: GNOME Shell 48–51. La CLI e la GUI non dipendono dall’estensione.
