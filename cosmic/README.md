# Bancha · Applet COSMIC
Applet nativa opzionale per il pannello COSMIC, con una tazza monocromatica come su macOS (vuota da spenta, piena da attiva) e due azioni: clic sinistro per commutare «PC attivo» con la durata salvata, clic destro per durata predefinita e preferenze. La finestra Flatpak e l’applet leggono e modificano lo stesso stato tramite il bus di sessione: l’applet non crea un secondo blocco. «Preferenze…» avvia la finestra Flatpak.

## Registrazione del Flatpak, senza ricompilare

Scarica `bancha-setup.sh` dalla release ed eseguilo dal terminale della tua sessione COSMIC:

```sh
sh bancha-setup.sh --install ./bancha-0.3.2-x86_64.flatpak
```

Se il bundle è già installato, non serve `--install`. Su Flatpak che filtrano `X-CosmicApplet`, lo script registra un launcher utente che riusa il binario nel Flatpak e il socket Wayland assegnato dal pannello. Non richiede sudo e non scrive negli export di Flatpak. Riconosce il launcher manuale suggerito in precedenza e lo lascia intatto.

Aggiungi **Bancha** in Impostazioni COSMIC → Desktop → Pannello → Applet. Per annullare, rimuovilo dal pannello e lancia `sh "$(flatpak info --show-location io.github.bigimattia.Bancha)/files/share/bancha/setup/cosmic.sh" --unregister`; lo script non elimina file creati a mano né disinstalla Bancha.

## Alternativa: installazione nativa

Normalmente bastano il Flatpak unico e il setup utente. Usa questi passaggi solo se preferisci compilare e installare l’applet sul sistema ospite.
Installa prima l’app Flatpak `io.github.bigimattia.Bancha`. Su una sessione COSMIC servono Rust stabile recente (almeno 1.93), Cargo, Python 3 e le dipendenze di compilazione Linux per [libcosmic](https://github.com/pop-os/libcosmic#building). Su openSUSE i pacchetti di sviluppo corrispondenti a Wayland, xkbcommon, udev e GBM sono normalmente disponibili con suffisso `-devel`.

Esegui `./install.sh` da questa cartella, poi aggiungi **Bancha** in **Impostazioni COSMIC → Desktop → Pannello → Applet**. Se l’elenco non si aggiorna, esci e rientra nella sessione. L’installazione è limitata al tuo utente e non richiede sudo. Questa installazione nativa fornisce il proprio file desktop e non modifica gli export Flatpak. Non installarla insieme all’applet Flatpak se quest’ultima è già visibile nel pannello.

L’apertura del popup attiva il servizio D-Bus esportato dal Flatpak; non è necessario aprire prima la finestra. Se vedi un errore di connessione, controlla che il Flatpak sia installato e che il nuovo servizio sia visibile alla tua sessione. Gli errori del portale rimangono visibili nel popup.
