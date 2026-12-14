# Bancha

Bancha prende il nome dal tè verde giapponese di tutti i giorni. È una piccola utility Rust per Wayland. Puoi chiedere al desktop di **tenere acceso lo schermo** e di **impedire la sospensione** con due interruttori indipendenti. La finestra Tauri, la CLI e l’applet COSMIC usano lo stesso servizio D-Bus: non serve lasciare la finestra aperta. All’avvio del servizio è tutto disattivato; i blocchi non vengono salvati tra sessioni.

L’app era inizialmente chiamata Resta Sveglio. L’ID Flatpak e il comando esistente non cambiano, così Bancha sostituisce la versione precedente senza installare una seconda app.

## Compila e installa il Flatpak

Servono Flatpak, flatpak-builder, Rust/Cargo recente e il remote `flathub` configurato per l’utente. Il primo avvio dello script scarica le dipendenze Cargo fissate nel lockfile e fa compilare al GNOME SDK 51 senza rete. Nessun `npm install`.

```sh
./package-flatpak.sh
flatpak run io.github.bigimattia.RestaSveglio
```

Per esportare anche un file installabile su un altro computer:

```sh
./package-flatpak.sh --bundle
flatpak install --user ./bancha.flatpak
```

Il manifest non concede accesso alla rete o ai file personali. Il servizio D-Bus viene esportato dal Flatpak; lo stato resta attivo dopo aver chiuso la finestra finché non spegni gli interruttori o termina la sessione. Se una sessione appena installata non vede il servizio, esci e rientra.

## Terminale

```sh
bancha() { flatpak run --command=resta-sveglio-cli io.github.bigimattia.RestaSveglio "$@"; }
bancha status
bancha screen on
bancha sleep on
bancha screen off
bancha sleep off
bancha off                 # rilascia entrambi i blocchi
```

`status` restituisce una riga come `screen=on sleep=off`. Una richiesta mantenuta ma non confermata vale `requested` invece di `on`. Le richieste esplicitamente fallite restituiscono un messaggio su stderr e un codice di uscita diverso da zero.

## Pannello COSMIC

Dopo aver installato il Flatpak, entra in `cosmic/` ed esegui `./install.sh`. Aggiungi **Bancha** in **Impostazioni COSMIC → Desktop → Pannello → Applet**. Un solo clic sull’icona apre il menu con i due interruttori e **Apri app**. L’applet è nativa per l’integrazione col pannello; non acquisisce blocchi propri. Vedi [i requisiti di compilazione dell’applet](cosmic/README.md).

## Cosa dipende dal desktop

Il servizio usa il [portale XDG Inhibit](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Inhibit.html), con `Idle` (8) per lo schermo e `Suspend` (4) per la sospensione. Sui portali che confermano la richiesta, l’app distingue una conferma da un rifiuto. Alcune versioni stabili di xdg-desktop-portal restituiscono solo un handle, anche se il backend non esegue l’azione: in quel caso l’app mantiene l’handle e mostra «effetto non confermato», invece di dichiarare attiva l’inibizione. Non simula input e non promette di bloccare la sospensione manuale, la chiusura del coperchio o il blocco manuale dello schermo. Su alcuni desktop l’inibizione dell’inattività può anche rimandare la sospensione automatica: i due interruttori rappresentano richieste separate, non garantiscono effetti hardware isolati.

Su COSMIC il backend GTK può [rifiutare `Suspend`](https://github.com/flatpak/xdg-desktop-portal-gtk/issues/479). Puoi scegliere `systemd-logind` come alternativa **solo per la sospensione**; il comando per lo schermo usa sempre il portale. Non c’è un ripiego automatico. Se vuoi provare questa modalità, spegni prima entrambi gli interruttori, chiudi l’app e arresta eventuali processi del Flatpak con `flatpak kill io.github.bigimattia.RestaSveglio`; poi esegui:

```sh
flatpak override --user --env=RESTA_SVEGLIO_LOGIND=1 \
  --system-talk-name=org.freedesktop.login1 io.github.bigimattia.RestaSveglio
```

Questo override non garantisce che una determinata versione di COSMIC rispetti il blocco e può richiedere autorizzazione da logind. Per disattivarlo senza toccare altri override, spegni i blocchi, arresta il Flatpak e usa `flatpak override --user --unset-env=RESTA_SVEGLIO_LOGIND --system-no-talk-name=org.freedesktop.login1 io.github.bigimattia.RestaSveglio`.

## Test

```sh
cargo test --locked -p keepawake-core
node app/tests/ui.cjs # facoltativo: test controlli con IPC simulato
RESTA_TEST_SESSION_BUS=1 dbus-run-session -- \
  cargo test --locked -p keepawake-core --test session_bus -- --ignored
```

Il secondo comando avvia un bus isolato e un portale simulato. Per la prova reale su Wayland: abbassa temporaneamente i timeout dal pannello del desktop; attiva ogni interruttore separatamente; chiudi la finestra e verifica lo stato dalla CLI e dal popup. Poi spegni tutto e controlla che i timeout ordinari tornino a funzionare. Ripristina infine i tuoi timeout.

## Release private su GitHub

Da **Actions → Build and release Flatpak → Run workflow**, avvia il workflow dal branch predefinito. Il workflow non parte sui push e non pubblica fuori da GitHub. Esegue i test, compila il Flatpak x86_64, verifica l’integrità del bundle e allega il file e il checksum SHA-256 alla release privata. L’applet COSMIC rimane nei sorgenti e si installa separatamente.

La versione viene letta da `app/tauri.conf.json`: per una nuova release incrementala prima del lancio. Il workflow non riutilizza un tag già esistente e non sostituisce asset pubblicati.
