# Bancha · Applet COSMIC
Applet nativa opzionale per il pannello COSMIC, con un’icona e due interruttori indipendenti. La finestra Flatpak e l’applet leggono e modificano lo stesso stato tramite il bus di sessione: l’applet non crea un secondo blocco. «Apri app» avvia la finestra Flatpak.

## Alternativa: installazione nativa

Normalmente basta il bundle Flatpak COSMIC della release. Usa questi passaggi solo se il tuo Flatpak non esporta le chiavi COSMIC. Puoi usare l’edizione standard come app principale.
Installa prima l’app Flatpak `io.github.bigimattia.Bancha`. Su una sessione COSMIC servono Rust stabile recente (almeno 1.93), Cargo, Python 3 e le dipendenze di compilazione Linux per [libcosmic](https://github.com/pop-os/libcosmic#building). Su openSUSE i pacchetti di sviluppo corrispondenti a Wayland, xkbcommon, udev e GBM sono normalmente disponibili con suffisso `-devel`.

Esegui `./install.sh` da questa cartella, poi aggiungi **Bancha** in **Impostazioni COSMIC → Desktop → Pannello → Applet**. Se l’elenco non si aggiorna, esci e rientra nella sessione. L’installazione è limitata al tuo utente e non richiede sudo. Questa installazione nativa fornisce il proprio file desktop e non modifica gli export Flatpak. Non installarla insieme all’applet Flatpak se quest’ultima è già visibile nel pannello.

L’apertura del popup attiva il servizio D-Bus esportato dal Flatpak; non è necessario aprire prima la finestra. Se vedi un errore di connessione, controlla che il Flatpak sia installato e che il nuovo servizio sia visibile alla tua sessione. Gli errori del portale rimangono visibili nel popup.
