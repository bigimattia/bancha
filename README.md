# Bancha

Bancha prende il nome dal tè verde giapponese di tutti i giorni. È una piccola utility Rust per Wayland. **PC attivo** chiede al desktop di non sospendersi per un’ora, per una durata personalizzata o senza scadenza. La preferenza **Tieni acceso lo schermo** ha effetto solo mentre PC attivo è acceso. La finestra Tauri, la CLI e l’applet COSMIC usano lo stesso servizio D-Bus: non serve lasciare la finestra aperta. All’avvio del servizio è tutto disattivato; la preferenza schermo viene salvata, i blocchi e i timer no. Funziona solo su Wayland.

## Installa una sola edizione

Scarica il bundle x86_64 dalle [Release](https://github.com/bigimattia/bancha/releases):

| Bundle | Contenuto |
| --- | --- |
| `bancha-VERSION-x86_64.flatpak` | Finestra Tauri e CLI |
| `bancha-cosmic-VERSION-x86_64.flatpak` | Finestra, CLI e applet COSMIC |
| `bancha-gnome-VERSION-x86_64.flatpak` | Finestra, CLI ed estensione GNOME Shell |
| `bancha-kde-VERSION-x86_64.flatpak` | Finestra, CLI e widget Plasma 6 |

Per l’edizione standard usa `flatpak install --user ./bancha-VERSION-x86_64.flatpak`.
Per un’integrazione desktop scarica anche lo script corrispondente e lancialo dalla sessione del tuo utente, senza sudo. Per esempio:

```sh
sh bancha-cosmic-setup.sh --install ./bancha-cosmic-0.3.1-x86_64.flatpak
```

Per GNOME o KDE usa rispettivamente `bancha-gnome-setup.sh` o `bancha-kde-setup.sh` e passa il bundle corrispondente. Se il bundle è già installato, esegui lo script senza `--install`. Lo script registra l’integrazione nella sessione utente, senza scrivere negli export di Flatpak. Usa `--system` prima di `--install` se vuoi installare il **Flatpak** a livello di sistema; la registrazione del pannello resta per utente.

Tutte le edizioni hanno lo stesso ID. Per cambiare edizione, rimuovi l’eventuale integrazione precedentemente attivata, disinstalla `io.github.bigimattia.Bancha` senza `--delete-data`, poi installa l’altro bundle. La 0.1.x usava un ID diverso: spegni i due blocchi e, se presente, rimuovi il suo applet dal pannello prima di disinstallare `io.github.bigimattia.RestaSveglio`. Gli override Flatpak di quell’ID non vengono trasferiti.

Nessuna edizione chiede accesso a rete o file personali. Il servizio D-Bus viene esportato dal Flatpak; lo stato resta attivo dopo aver chiuso la finestra finché non spegni gli interruttori o termina la sessione. Se una sessione appena installata non vede il servizio, esci e rientra.

## Compila dai sorgenti

Servono Flatpak, flatpak-builder, elfutils, Rust/Cargo recente e il remote `flathub` configurato per l’utente. Lo script scarica le dipendenze fissate nei lockfile e fa compilare al GNOME SDK 51 senza rete. Nessun `npm install`.

```sh
./package-flatpak.sh --bundle-only          # bancha.flatpak
./package-flatpak.sh --bundle-only --cosmic # bancha-cosmic.flatpak
./package-flatpak.sh --bundle-only --gnome  # bancha-gnome.flatpak
./package-flatpak.sh --bundle-only --kde    # bancha-kde.flatpak
```

## Terminale e scorciatoie

```sh
bancha() { flatpak run --command=bancha-cli io.github.bigimattia.Bancha "$@"; }
bancha status
bancha power on 1h
bancha power on 45m
bancha power on forever
bancha power toggle 1h
bancha power off
bancha settings screen on
bancha settings screen off
```

`power on` e `power toggle` senza durata usano l’ultima durata attivata (un’ora al primo avvio). La GUI e l’applet COSMIC chiedono la durata all’attivazione e indicano con una spunta l’ultima usata. Annullare la scelta non attiva nulla. Le durate personalizzate accettano `s`, `m`, `h`, `d` (fino a sette giorni). Lo stato indica `requested` quando il backend non conferma l’inibizione. «Mantieni acceso lo schermo» è attivo come preferenza predefinita. Il controllo GUI è disabilitato quando «PC attivo» è spento, ma conserva il valore. `settings screen on|off` può configurarlo da terminale anche a PC attivo spento, senza accendere lo schermo.

Per una scorciatoia, crea un comando personalizzato in **Impostazioni → Tastiera** del desktop. Per esempio, per attivare/disattivare il blocco da un’ora:

```sh
flatpak run --command=bancha-cli io.github.bigimattia.Bancha power toggle 1h
```

Bancha non intercetta i tasti né registra scorciatoie globali. Puoi cambiare tasto, durata o comando dal pannello del desktop. Anche su compositor che configurano i tasti via file, usa lo stesso comando.

## Nei pannelli desktop

- **COSMIC**: apri Impostazioni → Desktop → Pannello → Applet e aggiungi **Bancha**. Il pulsante usa la stessa icona della GUI. Su Flatpak che filtrano `X-CosmicApplet`, lo script crea un launcher locale; il binario resta sandboxato. [Dettagli e rimozione](cosmic/README.md).
- **GNOME**: lo script registra l’estensione e prova ad attivarla da GNOME Shell. Se la sessione non la vede ancora, esci e rientra. [Dettagli e rimozione](gnome/README.md).
- **KDE Plasma 6**: apri Modalità modifica → Aggiungi oggetti e cerca **Bancha**. [Requisiti e rimozione](kde/README.md).

## Cosa dipende dal desktop

Il servizio usa il [portale XDG Inhibit](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Inhibit.html), con `Idle` (8) per lo schermo e `Suspend` (4) per la sospensione. Sui portali che confermano la richiesta, l’app distingue una conferma da un rifiuto. Alcune versioni stabili di xdg-desktop-portal restituiscono solo un handle, anche se il backend non esegue l’azione: in quel caso l’app mantiene l’handle e mostra «effetto non confermato», invece di dichiarare attiva l’inibizione. Non simula input e non promette di bloccare la sospensione manuale, la chiusura del coperchio o il blocco manuale dello schermo. Su alcuni desktop l’inibizione dell’inattività può anche rimandare la sospensione automatica: i due interruttori rappresentano richieste separate, non garantiscono effetti hardware isolati.

Su COSMIC il [backend GTK non implementa il blocco di sospensione](https://github.com/pop-os/cosmic-idle/issues/4). L’edizione **COSMIC** usa quindi `systemd-logind` di default **solo per la sospensione** e permette il dialogo D-Bus con `org.freedesktop.login1`. Il blocco dello schermo passa sempre dal portale. Le altre edizioni usano il portale per entrambe le richieste.

Su COSMIC, prova `systemd-inhibit --list` dopo aver attivato il blocco: la presenza di Bancha nella lista conferma il blocco logind, non che qualunque desktop o azione hardware lo rispetti. Per tornare al portale per entrambe le funzioni nell’edizione COSMIC, spegni PC attivo e chiudi il servizio prima di impostare `flatpak override --user --env=BANCHA_LOGIND=0 --system-no-talk-name=org.freedesktop.login1 io.github.bigimattia.Bancha`. Poi riapri Bancha.

## Test

```sh
cargo test --locked -p keepawake-core
node app/tests/ui.cjs # facoltativo: test controlli con IPC simulato
RESTA_TEST_SESSION_BUS=1 dbus-run-session -- \
  cargo test --locked -p keepawake-core --test session_bus -- --ignored
```

Il comando con `dbus-run-session` avvia un bus isolato e un portale simulato. Per la prova reale su Wayland: abbassa temporaneamente i timeout del desktop; verifica PC attivo con e senza la preferenza schermo; chiudi GUI e popup, attendi la scadenza e controlla lo stato da CLI. Poi spegni tutto e verifica che i timeout ordinari tornino a funzionare. Ripristina infine i tuoi timeout.

## Release private su GitHub

Da **Actions → Build and release Flatpaks → Run workflow**, avvia il workflow manualmente. Senza `publish` produce solo gli artefatti Actions. Con `publish`, dal branch predefinito, allega a una release privata i quattro Flatpak x86_64, i tre script di registrazione e i checksum SHA-256. Non pubblica fuori da GitHub e non parte sui push.

Per recuperare una build parzialmente riuscita, avvia lo stesso workflow sul branch con il fix e inserisci in `reuse_run_id` il numero del run precedente (la parte dopo `/actions/runs/`). Il run sorgente deve essere completato e provenire da un commit dello stesso repository già nella storia del branch. Vengono ricompilate le edizioni fallite, quelle senza artefatto disponibile e quelle i cui sorgenti sono cambiati. Una modifica condivisa ricompila tutte le edizioni. A build completata, `bancha-flatpaks` contiene tutti e quattro i bundle, gli script e i relativi checksum verificati. Se non hai apportato modifiche al codice, puoi anche usare **Re-run failed jobs** sul run originale; GitHub usa lo stesso commit.

Per pubblicare senza ricompilare, usa invece `promote_run_id` con l’ID di un run riuscito che contiene l’artefatto completo `bancha-flatpaks`. Lascia vuoto `reuse_run_id`, seleziona il branch predefinito e spunta `publish`. Il workflow scarica il set esistente, ne ricontrolla checksum e corrispondenza con i sorgenti della release, e pubblica senza avviare build. Senza `publish` puoi fare una prova senza creare una release. Se i sorgenti sono cambiati, l’artefatto è scaduto o manca un file, la promozione si ferma: non parte una ricompilazione di nascosto.

Nell'edizione COSMIC il manifest espone Wayland normalmente. Lo script host aggiunge il socket ereditato **solo** al comando che lancia l’applet dal pannello, così il builder non deve conoscere quel permesso.

La versione viene letta da `app/tauri.conf.json`: per una nuova release incrementala prima del lancio. Il workflow non riutilizza un tag già esistente e non sostituisce asset pubblicati.
