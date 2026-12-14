# Bancha

Bancha prende il nome dal tè verde giapponese di tutti i giorni. È una piccola utility Rust per Wayland. Puoi chiedere al desktop di **tenere acceso lo schermo** e di **impedire la sospensione** con due interruttori indipendenti. La finestra Tauri, la CLI e l’applet COSMIC usano lo stesso servizio D-Bus: non serve lasciare la finestra aperta. All’avvio del servizio è tutto disattivato; i blocchi non vengono salvati tra sessioni.

## Installa una delle due edizioni

Scarica il bundle x86_64 dalle [Release](https://github.com/bigimattia/bancha/releases):

| Bundle | Contenuto |
| --- | --- |
| `bancha-VERSION-x86_64.flatpak` | Finestra Tauri e CLI |
| `bancha-cosmic-VERSION-x86_64.flatpak` | Finestra Tauri, CLI e applet COSMIC |

```sh
flatpak install --user ./bancha-cosmic-0.2.0-x86_64.flatpak
flatpak run io.github.bigimattia.Bancha
```

Le edizioni sono alternative: hanno lo stesso ID e la stessa configurazione. Per passare da una all’altra, disinstalla prima `io.github.bigimattia.Bancha` senza `--delete-data`, poi installa l’altro bundle. La 0.1.x usava un ID diverso: spegni i due blocchi e, se presente, rimuovi il suo applet dal pannello prima di disinstallare `io.github.bigimattia.RestaSveglio`. Gli override Flatpak precedenti non vengono trasferiti.

Il manifest non concede accesso alla rete o ai file personali. Il servizio D-Bus viene esportato dal Flatpak; lo stato resta attivo dopo aver chiuso la finestra finché non spegni gli interruttori o termina la sessione. Se una sessione appena installata non vede il servizio, esci e rientra.

## Compila dai sorgenti

Servono Flatpak, flatpak-builder, elfutils, Rust/Cargo recente e il remote `flathub` configurato per l’utente. Lo script scarica le dipendenze fissate nei lockfile e fa compilare al GNOME SDK 51 senza rete. Nessun `npm install`.

```sh
./package-flatpak.sh --bundle-only          # bancha.flatpak
./package-flatpak.sh --bundle-only --cosmic # bancha-cosmic.flatpak
```

## Terminale

```sh
bancha() { flatpak run --command=bancha-cli io.github.bigimattia.Bancha "$@"; }
bancha status
bancha screen on
bancha sleep on
bancha screen off
bancha sleep off
bancha off                 # rilascia entrambi i blocchi
```

`status` restituisce una riga come `screen=on sleep=off`. Una richiesta mantenuta ma non confermata vale `requested` invece di `on`. Le richieste esplicitamente fallite restituiscono un messaggio su stderr e un codice di uscita diverso da zero.

## Pannello COSMIC

Con l’edizione COSMIC installata, aggiungi **Bancha** in **Impostazioni COSMIC → Desktop → Pannello → Applet**. Un solo clic apre il menu con i due interruttori e **Apri app**. L’applet usa lo stesso servizio della finestra e della CLI.

La scoperta del pannello dipende da come Flatpak esporta `X-CosmicApplet`. Le versioni upstream 1.18.4–1.18.6 la filtrano; [1.19.4](https://github.com/flatpak/flatpak/releases/tag/1.19.4) l’ha ammessa nella serie di sviluppo. La tua distribuzione potrebbe aver applicato la correzione a una versione diversa. Se Bancha non compare, usa una versione della distribuzione che supporti l’esportazione oppure [l’applet nativa opzionale](cosmic/README.md). Non occorre abbassare le protezioni di Flatpak.

## Cosa dipende dal desktop

Il servizio usa il [portale XDG Inhibit](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Inhibit.html), con `Idle` (8) per lo schermo e `Suspend` (4) per la sospensione. Sui portali che confermano la richiesta, l’app distingue una conferma da un rifiuto. Alcune versioni stabili di xdg-desktop-portal restituiscono solo un handle, anche se il backend non esegue l’azione: in quel caso l’app mantiene l’handle e mostra «effetto non confermato», invece di dichiarare attiva l’inibizione. Non simula input e non promette di bloccare la sospensione manuale, la chiusura del coperchio o il blocco manuale dello schermo. Su alcuni desktop l’inibizione dell’inattività può anche rimandare la sospensione automatica: i due interruttori rappresentano richieste separate, non garantiscono effetti hardware isolati.

Su COSMIC il backend GTK può [rifiutare `Suspend`](https://github.com/flatpak/xdg-desktop-portal-gtk/issues/479). Puoi scegliere `systemd-logind` come alternativa **solo per la sospensione**; il comando per lo schermo usa sempre il portale. Non c’è un ripiego automatico. Se vuoi provare questa modalità, spegni prima entrambi gli interruttori, chiudi l’app e arresta eventuali processi del Flatpak con `flatpak kill io.github.bigimattia.Bancha`; poi esegui:

```sh
flatpak override --user --env=BANCHA_LOGIND=1 \
  --system-talk-name=org.freedesktop.login1 io.github.bigimattia.Bancha
```

Questo override non garantisce che una determinata versione di COSMIC rispetti il blocco e può richiedere autorizzazione da logind. Per disattivarlo senza toccare altri override, spegni i blocchi, arresta il Flatpak e usa `flatpak override --user --unset-env=BANCHA_LOGIND --system-no-talk-name=org.freedesktop.login1 io.github.bigimattia.Bancha`.

## Test

```sh
cargo test --locked -p keepawake-core
node app/tests/ui.cjs # facoltativo: test controlli con IPC simulato
RESTA_TEST_SESSION_BUS=1 dbus-run-session -- \
  cargo test --locked -p keepawake-core --test session_bus -- --ignored
```

Il comando con `dbus-run-session` avvia un bus isolato e un portale simulato. Per la prova reale su Wayland: abbassa temporaneamente i timeout dal pannello del desktop; attiva ogni interruttore separatamente; chiudi la finestra e verifica lo stato dalla CLI e dal popup. Poi spegni tutto e controlla che i timeout ordinari tornino a funzionare. Ripristina infine i tuoi timeout.

## Release private su GitHub

Da **Actions → Build and release Flatpak → Run workflow**, avvia il workflow dal branch predefinito. Il workflow non parte sui push e non pubblica fuori da GitHub. Esegue i test, compila separatamente entrambi i Flatpak x86_64, ne verifica il contenuto e allega i due bundle con i relativi checksum SHA-256 alla stessa release privata.

La versione viene letta da `app/tauri.conf.json`: per una nuova release incrementala prima del lancio. Il workflow non riutilizza un tag già esistente e non sostituisce asset pubblicati.
