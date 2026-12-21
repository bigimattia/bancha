# Bancha

Bancha prende il nome dal tè verde giapponese di tutti i giorni. È una piccola utility Rust per macOS e Linux Wayland. **PC attivo** chiede al desktop di non sospendersi per un’ora, per una durata personalizzata o senza scadenza. La preferenza **Tieni acceso lo schermo** ha effetto solo mentre PC attivo è acceso. La finestra e la CLI condividono lo stesso stato: non serve lasciare la finestra aperta. Su Linux i pannelli usano lo stesso servizio D-Bus; macOS usa un backend nativo separato. Su entrambi puoi abilitare il ripristino di **PC attivo**.

## macOS (Apple Silicon e Intel)

Bancha apre una tazza nella **barra dei menu**, senza occupare il Dock. Un clic sulla tazza attiva o disattiva il blocco; la tazza piena indica che è attivo. Con il tasto destro apri il menu con stato, durata predefinita e preferenze. In **Durata predefinita → Personalizza…** puoi inserire i minuti direttamente dalla barra dei menu. Cambiare la durata non altera il timer già in corso. Chiudere la finestra non interrompe il timer. **Esci da Bancha** rilascia entrambi i blocchi ed esce dal menu.

L’app e la CLI usano lo stesso servizio locale e lo stesso timer, anche se la GUI non è aperta. Su macOS Bancha usa IOKit, non D-Bus: impedisce la sospensione automatica da inattività e, se richiesto, lo spegnimento automatico del display. Non forza il risveglio dello schermo, non blocca la sospensione manuale né la chiusura del coperchio. La preferenza schermo è ON al primo avvio, resta salvata quando disattivi «PC attivo» e ha effetto solo quando lo attivi.

Scarica `bancha-*-macos-universal.zip` dalle [Release](https://github.com/bigimattia/bancha/releases), estrailo e sposta `Bancha.app` in Applicazioni. La build privata è firmata ad hoc, non notarizzata: se hai scaricato il pacchetto da questa fonte e macOS lo blocca, usa **Impostazioni di Sistema → Privacy e Sicurezza → Apri comunque** ([istruzioni Apple](https://support.apple.com/it-it/102445)). Per aprire Bancha all’accesso, aggiungi l’app agli **Elementi di login** di macOS. Separatamente, in **Impostazioni → Ripristina «PC attivo» all’avvio** puoi scegliere se riattivare lo stato precedente quando si apre Bancha. L’opzione è disattivata di default. Se il timer è ancora valido, riprende dalla scadenza originale; se è scaduto, Bancha resta disattivata. **Esci da Bancha** rilascia il blocco subito, ma non dimentica lo stato; per dimenticarlo, disattiva **PC attivo** prima di uscire.

```sh
bancha() { /Applications/Bancha.app/Contents/MacOS/bancha-cli "$@"; }
bancha status
bancha power toggle 1h
bancha power off
bancha settings screen on
bancha settings restore on  # Abilita il ripristino all’apertura dell’app
bancha settings restore     # Mostra la preferenza
bancha settings restore off # Disabilita il ripristino
bancha power restore        # Ripristina esplicitamente senza aprire l’app
```

Per compilare sul Mac con gli strumenti Xcode e Rust stabile:

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
bash packaging/macos/package.sh
```

Il workflow verifica architetture e firma del bundle, poi controlla con `pmset -g assertions` che la CLI attivi e rilasci i blocchi reali. Lo ZIP è un asset separato dal Flatpak nella stessa release.

## Installa Bancha su Linux

Scarica **`bancha-VERSION-x86_64.flatpak`** e **`bancha-setup.sh`** dalle [Release](https://github.com/bigimattia/bancha/releases). Il bundle contiene GUI, CLI, applet COSMIC, estensione GNOME e widget KDE Plasma. Dalla tua sessione desktop, senza sudo:

```sh
sh bancha-setup.sh --install ./bancha-0.3.4-x86_64.flatpak
```

Lo script registra solo l’integrazione del desktop in uso. Per installare solamente GUI e CLI, usa `flatpak install --user ./bancha-0.3.4-x86_64.flatpak` oppure passa `--desktop none` allo script. Se il bundle è già presente, basta `sh bancha-setup.sh`. Puoi scegliere `--desktop cosmic|gnome|kde`, per esempio se usi più sessioni. Lo script riconosce un’installazione già presente e aggiorna nello stesso ambito, senza disinstallare né cancellare le preferenze; se hai due installazioni, indica `--user` o `--system`. La registrazione del pannello resta sempre per utente. Per GNOME e Plasma riesegui il setup dopo aver aggiornato il bundle, così il pannello riceve anche i file aggiornati.

La 0.1.x usava un ID diverso: spegni i blocchi e, se presente, rimuovi il suo applet dal pannello prima di disinstallare `io.github.bigimattia.RestaSveglio`. Gli override di quell’ID non vengono trasferiti.

Il Flatpak non chiede accesso a rete o file personali. Il servizio D-Bus viene esportato dal Flatpak; lo stato resta attivo dopo aver chiuso la finestra, fino alla scadenza, alla disattivazione o alla fine della sessione.

## Compila dai sorgenti

Servono Flatpak, flatpak-builder, elfutils, Rust/Cargo recente e il remote `flathub` configurato per l’utente. Lo script scarica le dipendenze fissate nei lockfile e fa compilare al GNOME SDK 51 senza rete. Nessun `npm install`.

```sh
./package-flatpak.sh --bundle-only # bancha.flatpak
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

`power on` e `power toggle` senza durata usano l’ultima durata salvata (senza scadenza al primo avvio). Nella GUI, «PC attivo» parte con un clic e senza dialogo. Il selettore «Durata» salva la scelta per la prossima attivazione senza cambiare un timer in corso. In COSMIC e GNOME il clic sinistro commuta «PC attivo» con la durata salvata; il tasto destro apre durata e preferenze. Su Plasma il clic sinistro commuta il blocco manuale di Batteria di KDE, quando disponibile; il timer indipendente di Bancha resta nel menu. Le durate personalizzate accettano `s`, `m`, `h`, `d` (fino a sette giorni). Lo stato indica `requested` quando il backend non conferma l’inibizione. «Mantieni acceso lo schermo» è attivo come preferenza predefinita. Il controllo GUI è disabilitato quando «PC attivo» è spento, ma conserva il valore. `settings screen on|off` può configurarlo da terminale anche a PC attivo spento, senza accendere lo schermo.

Per una scorciatoia, crea un comando personalizzato in **Impostazioni → Tastiera** del desktop. Per esempio, per attivare/disattivare il blocco da un’ora:

```sh
flatpak run --command=bancha-cli io.github.bigimattia.Bancha power toggle 1h
```

Bancha non intercetta i tasti né registra scorciatoie globali. Puoi cambiare tasto, durata o comando dal pannello del desktop. Anche su compositor che configurano i tasti via file, usa lo stesso comando.

### Ripristino su Linux

In **Impostazioni → Ripristina «PC attivo» all’avvio** o con `bancha settings restore on`, puoi abilitare lo stesso comportamento su Wayland. L’opzione è spenta di default. Il servizio D-Bus ripristina lo stato quando parte, ad esempio all’apertura dell’app o quando un applet già installato lo contatta. Bancha non si aggiunge da sola all’avvio della sessione: senza un applet, usa le impostazioni del desktop per aprire Bancha all’accesso.

Una durata in corso conserva la scadenza originale e non modifica la durata della prossima attivazione. Disattivando **PC attivo** cancelli lo stato da ripristinare; disattivare la preferenza di ripristino lascia invece invariato un blocco già in corso.

## Nei pannelli desktop

- **COSMIC**: apri Impostazioni → Desktop → Pannello → Applet e aggiungi **Bancha**. Il pulsante usa una tazza monocromatica coordinata con macOS: vuota da spenta e piena da attiva, senza sfondo di stato. L’icona della GUI resta colorata. Su Flatpak che filtrano `X-CosmicApplet`, lo script crea un launcher locale; il binario resta sandboxato. [Dettagli e rimozione](cosmic/README.md).
- **GNOME**: lo script registra l’estensione e prova ad attivarla da GNOME Shell. Se la sessione non la vede ancora, esci e rientra. [Dettagli e rimozione](gnome/README.md).
- **KDE Plasma 6**: apri Modalità modifica → Aggiungi oggetti e cerca **Bancha**. [Requisiti e rimozione](kde/README.md).

## Cosa dipende dal desktop

Il servizio usa il [portale XDG Inhibit](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Inhibit.html), con `Idle` (8) per lo schermo e `Suspend` (4) per la sospensione. Sui portali che confermano la richiesta, l’app distingue una conferma da un rifiuto. Alcune versioni stabili di xdg-desktop-portal restituiscono solo un handle, anche se il backend non esegue l’azione: in quel caso l’app mantiene l’handle e mostra «effetto non confermato», invece di dichiarare attiva l’inibizione. Non simula input e non promette di bloccare la sospensione manuale, la chiusura del coperchio o il blocco manuale dello schermo. Su alcuni desktop l’inibizione dell’inattività può anche rimandare la sospensione automatica: i due interruttori rappresentano richieste separate, non garantiscono effetti hardware isolati.

Su COSMIC il [backend GTK non implementa il blocco di sospensione](https://github.com/pop-os/cosmic-idle/issues/4). Nella sessione **COSMIC**, Bancha usa quindi `systemd-logind` di default **solo per la sospensione** e permette il dialogo D-Bus con `org.freedesktop.login1`. Il blocco dello schermo passa sempre dal portale. GNOME, Plasma e le altre sessioni usano il portale per entrambe le richieste.

Su COSMIC, prova `systemd-inhibit --list` dopo aver attivato il blocco: la presenza di Bancha nella lista conferma il blocco logind, non che qualunque desktop o azione hardware lo rispetti. Per tornare al portale per entrambe le funzioni su COSMIC, spegni PC attivo e chiudi il servizio prima di impostare `flatpak override --user --env=BANCHA_LOGIND=0 --system-no-talk-name=org.freedesktop.login1 io.github.bigimattia.Bancha`. Poi riapri Bancha.

## Test

```sh
cargo test --locked -p keepawake-core
node app/tests/ui.cjs # facoltativo: test controlli con IPC simulato
RESTA_TEST_SESSION_BUS=1 dbus-run-session -- \
  cargo test --locked -p keepawake-core --test session_bus -- --ignored
```

Il comando con `dbus-run-session` avvia un bus isolato e un portale simulato. Per la prova reale su Wayland: abbassa temporaneamente i timeout del desktop; verifica PC attivo con e senza la preferenza schermo; chiudi GUI e popup, attendi la scadenza e controlla lo stato da CLI. Poi spegni tutto e verifica che i timeout ordinari tornino a funzionare. Ripristina infine i tuoi timeout.

## Release private su GitHub

Da **Actions → Build and release Bancha → Run workflow**, avvia il workflow manualmente. Senza `publish` produce due artefatti di prova: `bancha-universal` (Flatpak) e `bancha-macos-universal` (ZIP). Con `publish` sul branch predefinito pubblica entrambi, con lo script di registrazione Linux e i relativi checksum SHA-256.

Per pubblicare senza ricompilare, passa `promote_run_id` con l’ID di un run verificato **dello stesso commit** e spunta `publish`. Il percorso equivalente da Git è aggiornare esplicitamente `release/vVERSIONE` al commit già verificato e presente su `main`; il workflow recupera lo stesso set di artefatti senza rebuild. Un normale push su `main` non pubblica nulla. Se il sorgente è diverso o manca uno dei due artefatti, si ferma senza lanciare una build sostitutiva. Per ritentare la CI sullo stesso sorgente puoi usare **Re-run failed jobs**.

Il riepilogo Actions misura separatamente il tempo speso per compilare l’applet COSMIC e il tempo dell’intero pacchetto. Il solo grafo Rust di COSMIC usa un livello di ottimizzazione più leggero per le dipendenze; la build della GUI non cambia. Il socket Wayland ereditato resta solo nel launcher utente di COSMIC, non nel manifest.

La versione viene letta da `app/tauri.conf.json`. Il workflow non riutilizza un tag già esistente e non sostituisce asset pubblicati.
