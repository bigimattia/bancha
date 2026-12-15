use async_io::{block_on, Timer};
use event_listener::Event;
use std::io::Write;
use std::path::{Path as FsPath, PathBuf};
use futures_lite::{future, StreamExt};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use zbus::zvariant::{OwnedFd, OwnedObjectPath, OwnedValue, Value};
use zbus::{fdo, Connection, Proxy};

pub const BUS: &str = "io.github.bigimattia.Bancha.Control";
pub const PATH: &str = "/io/github/bigimattia/Bancha/Control";
const IFACE: &str = "io.github.bigimattia.Bancha.Control1";
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const REQUEST: &str = "org.freedesktop.portal.Request";
const PORTAL_LIMIT: Duration = Duration::from_secs(8);
pub const OFF: u8 = 0;
pub const ACTIVE: u8 = 1;
pub const REQUESTED: u8 = 2;
/// Suspend status, screen status, saved screen preference, remaining seconds.
pub type PowerState = (u8, u8, bool, u64);
/// The original D-Bus tuple plus the saved duration for the next activation.
pub type PowerDetails = (u8, u8, bool, u64, u64);
pub const DEFAULT_POWER_SECONDS: u64 = 0;
pub const MAX_POWER_SECONDS: u64 = 7 * 24 * 60 * 60;
static SERIAL: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Idle,
    Suspend,
}
impl Kind {
    fn flag(self) -> u32 {
        match self {
            Self::Idle => 8,
            Self::Suspend => 4,
        }
    }
    fn reason(self) -> &'static str {
        match self {
            Self::Idle => "Bancha: mantieni lo schermo attivo",
            Self::Suspend => "Bancha: impedisci la sospensione automatica",
        }
    }

}

enum Guard {
    Portal(Connection, OwnedObjectPath, u8),
    Logind(OwnedFd),
}
pub struct Inhibitor(Guard);

fn use_logind(override_value: Option<&str>, desktop: &str) -> bool {
    match override_value {
        Some("1") => true,
        Some(_) => false,
        None => desktop.split(':').any(|name| name.eq_ignore_ascii_case("COSMIC")),
    }
}

impl Inhibitor {
    fn status(&self) -> u8 {
        match &self.0 {
            Guard::Portal(_, _, status) => *status,
            Guard::Logind(_) => ACTIVE,
        }
    }

    async fn acquire(kind: Kind) -> Result<Self, String> {
        if kind == Kind::Suspend
            && use_logind(
                std::env::var("BANCHA_LOGIND").ok().as_deref(),
                &std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
            )
        {
            return acquire_logind()
                .await
                .map(|fd| Self(Guard::Logind(fd)))
                .map_err(|error| format!("logind: {error}"));
        }
        let connection = Connection::session().await.map_err(|e| e.to_string())?;
        let result = future::race(acquire_portal(&connection, kind), async {
            Timer::after(PORTAL_LIMIT).await;
            Err("Il portale non ha restituito la richiesta in tempo".into())
        })
        .await;
        match result {
            Ok((path, status)) => Ok(Self(Guard::Portal(connection, path, status))),
            Err(error) => {
                let _ = connection.close().await;
                Err(error)
            }
        }
    }

    async fn release(self) {
        match self.0 {
            Guard::Portal(connection, path, _) => {
                let _ = future::race(
                    async {
                        if let Ok(request) = Proxy::new(&connection, PORTAL, path, REQUEST).await {
                            let _: Result<(), _> = request.call("Close", &()).await;
                        }
                    },
                    async {
                        Timer::after(Duration::from_secs(2)).await;
                    },
                )
                .await;
                let _ = connection.close().await;
            }
            Guard::Logind(fd) => drop(fd),
        }
    }
}

async fn acquire_portal(
    connection: &Connection,
    kind: Kind,
) -> Result<(OwnedObjectPath, u8), String> {
    let owner = connection
        .unique_name()
        .ok_or("Session bus senza nome univoco")?
        .as_str();
    let sender = owner.trim_start_matches(':').replace('.', "_");
    let token = format!("awake_{}", SERIAL.fetch_add(1, Ordering::Relaxed));
    let expected = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let request = Proxy::new(connection, PORTAL, expected.as_str(), REQUEST)
        .await
        .map_err(|e| e.to_string())?;
    // Subscribe before Inhibit: some backends return Response immediately.
    let mut replies = request
        .receive_signal("Response")
        .await
        .map_err(|e| e.to_string())?;
    let portal = Proxy::new(
        connection,
        PORTAL,
        PORTAL_PATH,
        "org.freedesktop.portal.Inhibit",
    )
    .await
    .map_err(|e| e.to_string())?;
    let options = HashMap::from([
        ("handle_token", Value::from(token.as_str())),
        ("reason", Value::from(kind.reason())),
    ]);
    // Empty window ID is intentional: CLI and the panel share this service.
    let actual: OwnedObjectPath = portal
        .call("Inhibit", &("", kind.flag(), options))
        .await
        .map_err(|e| e.to_string())?;
    if actual.as_str() != expected {
        return Err("Il portale ha restituito un handle inatteso".into());
    }
    // Existing stable portals return a handle but can report backend errors only in their log.
    // Keep that request until explicitly released; never present it as confirmed.
    let reply = future::race(
        async {
            replies
                .next()
                .await
                .ok_or("Il portale ha chiuso la connessione")
                .map(Some)
        },
        async {
            Timer::after(Duration::from_millis(1200)).await;
            Ok(None)
        },
    )
    .await?;
    let Some(signal) = reply else {
        return Ok((actual, REQUESTED));
    };
    let (status, _): (u32, HashMap<String, OwnedValue>) =
        signal.body().deserialize().map_err(|e| e.to_string())?;
    match status {
        0 => Ok((actual, ACTIVE)),
        1 => Err("Richiesta annullata o rifiutata dal portale".into()),
        _ => Err("Il backend non supporta o non ha completato la richiesta".into()),
    }
}

async fn acquire_logind() -> Result<OwnedFd, String> {
    future::race(
        async {
            let connection = Connection::system().await.map_err(|e| e.to_string())?;
            let proxy = Proxy::new(
                &connection,
                "org.freedesktop.login1",
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
            )
            .await
            .map_err(|e| e.to_string())?;
            proxy
                .call(
                    "Inhibit",
                    &("sleep", "Bancha", Kind::Suspend.reason(), "block"),
                )
                .await
                .map_err(|e| e.to_string())
        },
        async {
            Timer::after(PORTAL_LIMIT).await;
            Err("logind non ha risposto".into())
        },
    )
    .await
}

const RESTORE_FILE: &str = "restore-power";

#[derive(Clone, Copy, PartialEq, Eq)]
enum StartupPower {
    Disabled,
    Idle,
    Forever,
    Until(u64),
}

impl StartupPower {
    fn parse(value: &str) -> Self {
        match value.trim() {
            "idle" => Self::Idle,
            "forever" => Self::Forever,
            value => value.parse().map_or(Self::Disabled, Self::Until),
        }
    }

    fn duration_at(self, now: u64) -> Option<u64> {
        match self {
            Self::Forever => Some(0),
            Self::Until(end) if end > now && end - now <= MAX_POWER_SECONDS => Some(end - now),
            _ => None,
        }
    }
}

fn unix_seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

pub struct Control {
    idle: Option<Inhibitor>,
    suspend: Option<Inhibitor>,
    deadline: Option<Instant>,
    active_until: Option<u64>,
    startup: StartupPower,
    initialized: bool,
    keep_screen: bool,
    last_duration: u64,
    config_dir: Option<PathBuf>,
    wake_timer: std::sync::Arc<Event>,
}

impl Control {
    fn new(config_dir: Option<PathBuf>, wake_timer: std::sync::Arc<Event>) -> Self {
        let read = |file| config_dir.as_ref()
            .and_then(|dir| std::fs::read_to_string(dir.join(file)).ok());
        // Missing preference is ON, but upgrades retain an explicit 0.
        let keep_screen = read("keep-screen").is_none_or(|value| value.trim() != "0");
        let last_duration = read("last-duration")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .filter(|seconds| *seconds <= MAX_POWER_SECONDS)
            .unwrap_or(DEFAULT_POWER_SECONDS);
        let startup = read(RESTORE_FILE)
            .as_deref().map_or(StartupPower::Disabled, StartupPower::parse);
        Self {
            idle: None, suspend: None, deadline: None, active_until: None,
            startup, initialized: false, keep_screen, last_duration, config_dir, wake_timer,
        }
    }

    fn remember_duration(&mut self, seconds: u64) -> std::io::Result<()> {
        if self.last_duration != seconds {
            if let Some(dir) = &self.config_dir {
                save_setting(&dir.join("last-duration"), format!("{seconds}\n").as_bytes())?;
            }
            self.last_duration = seconds;
        }
        Ok(())
    }

    fn save_startup(&mut self, next: StartupPower) -> std::io::Result<()> {
        if next != self.startup {
            if let Some(dir) = &self.config_dir {
                let value = match next {
                    StartupPower::Disabled => "disabled".to_owned(),
                    StartupPower::Idle => "idle".to_owned(),
                    StartupPower::Forever => "forever".to_owned(),
                    StartupPower::Until(end) => end.to_string(),
                };
                save_setting(&dir.join(RESTORE_FILE), value.as_bytes())?;
            }
            self.startup = next;
        }
        Ok(())
    }

    fn startup_error(error: std::io::Error) -> fdo::Error {
        fdo::Error::Failed(format!("Impossibile salvare il ripristino di PC attivo: {error}"))
    }

    fn forget_activation(&mut self) -> fdo::Result<()> {
        if self.startup != StartupPower::Disabled {
            self.save_startup(StartupPower::Idle).map_err(Self::startup_error)?;
        }
        Ok(())
    }

    async fn restore_activation(&mut self) -> fdo::Result<()> {
        self.expire().await;
        if self.suspend.is_some() {
            return Ok(());
        }
        let saved = self.startup;
        if saved.duration_at(unix_seconds()).is_none() {
            if matches!(saved, StartupPower::Until(_)) {
                self.forget_activation()?;
            }
            return Ok(());
        }
        let guard = Inhibitor::acquire(Kind::Suspend).await.map_err(fdo::Error::Failed)?;
        // A slow backend can outlive the saved deadline. Never start a fresh timer.
        let now = Instant::now();
        let Some(seconds) = saved.duration_at(unix_seconds()) else {
            guard.release().await;
            return self.forget_activation();
        };
        self.suspend = Some(guard);
        self.active_until = match saved { StartupPower::Until(end) => Some(end), _ => None };
        self.deadline = (seconds > 0).then(|| now + Duration::from_secs(seconds));
        self.wake_timer.notify(1);
        self.sync_screen().await;
        self.expire().await;
        Ok(())
    }

    // Startup and the first D-Bus caller share the same exclusive Control lock.
    // Retry an unavailable backend only on an explicit RestorePower request.
    async fn initialize(&mut self) {
        if !self.initialized {
            self.initialized = true;
            if let Err(error) = self.restore_activation().await {
                eprintln!("Bancha: ripristino non riuscito: {error}");
            }
        }
    }

    async fn stop(&mut self) {
        self.deadline = None;
        self.active_until = None;
        self.wake_timer.notify(1);
        let idle = self.idle.take();
        let suspend = self.suspend.take();
        future::zip(release(idle), release(suspend)).await;
    }

    async fn sync_screen(&mut self) {
        if self.suspend.is_some() && self.keep_screen {
            if self.idle.is_none() {
                // Screen is optional: don't discard a valid suspend inhibitor when
                // the portal rejects idle. PowerState exposes the actual outcome.
                self.idle = Inhibitor::acquire(Kind::Idle).await.ok();
            }
        } else {
            release(self.idle.take()).await;
        }
    }

    async fn expire(&mut self) {
        if self.deadline.is_some_and(|deadline| deadline <= Instant::now()) {
            self.stop().await;
            if let Err(error) = self.forget_activation() {
                eprintln!("Bancha: {error}");
            }
        }
    }

    fn current_power(&self) -> PowerState {
        let remaining = self.deadline.map_or(0, |deadline| {
            let duration = deadline.saturating_duration_since(Instant::now());
            // A timed state cannot report 0 (indefinite) while awaiting release.
            (duration.as_secs() + u64::from(duration.subsec_nanos() > 0)).max(1)
        });
        (
            self.suspend.as_ref().map_or(OFF, Inhibitor::status),
            self.idle.as_ref().map_or(OFF, Inhibitor::status),
            self.keep_screen,
            remaining,
        )
    }

    fn current_details(&self) -> PowerDetails {
        let (sleep, screen, keep_screen, remaining) = self.current_power();
        (sleep, screen, keep_screen, remaining, self.last_duration)
    }
}

async fn release(guard: Option<Inhibitor>) {
    if let Some(guard) = guard {
        guard.release().await;
    }
}

fn settings_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    dir.is_absolute().then(|| dir.join("bancha"))
}

fn save_setting(path: &FsPath, value: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let parent = path.parent().expect("preference file has a parent");
    std::fs::create_dir_all(parent)?;
    let temp = parent.join(format!(".setting-{}-{}", std::process::id(), SERIAL.fetch_add(1, Ordering::Relaxed)));
    let mut file = std::fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(&temp)?;
    let result = (|| {
        file.write_all(value)?;
        file.sync_all()?;
        std::fs::rename(&temp, path)
    })();
    if result.is_err() { let _ = std::fs::remove_file(temp); }
    result
}

#[zbus::interface(name = "io.github.bigimattia.Bancha.Control1")]
impl Control {
    fn open_app(&self) -> fdo::Result<()> {
        // This service is activated by the session bus, independently of the panel.
        let mut child = std::process::Command::new("/app/bin/bancha")
            .env_remove("WAYLAND_SOCKET")
            .spawn()
            .map_err(|error| fdo::Error::Failed(format!("Impossibile aprire Bancha: {error}")))?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }

    async fn power_state(&mut self) -> PowerState {
        self.initialize().await;
        self.current_power()
    }

    async fn power_state_details(&mut self) -> PowerDetails {
        self.initialize().await;
        self.current_details()
    }

    async fn restore_preference_enabled(&mut self) -> bool {
        self.initialize().await;
        self.startup != StartupPower::Disabled
    }

    async fn set_restore_preference(&mut self, keep: bool) -> fdo::Result<PowerDetails> {
        if keep {
            self.initialize().await;
        }
        // Opting out before initialization must not reacquire a saved inhibitor.
        self.expire().await;
        let next = if !keep {
            StartupPower::Disabled
        } else if self.suspend.is_none() {
            StartupPower::Idle
        } else {
            self.active_until.map_or(StartupPower::Forever, StartupPower::Until)
        };
        self.save_startup(next).map_err(Self::startup_error)?;
        self.initialized = true;
        Ok(self.current_details())
    }

    async fn restore_power(&mut self) -> fdo::Result<PowerDetails> {
        self.initialized = true;
        self.restore_activation().await?;
        Ok(self.current_details())
    }

    async fn set_power(&mut self, enabled: bool, duration_seconds: u64) -> fdo::Result<PowerState> {
        if duration_seconds > MAX_POWER_SECONDS {
            return Err(fdo::Error::InvalidArgs("Durata massima: 7 giorni".into()));
        }
        if enabled {
            self.initialize().await;
        }
        self.expire().await;
        if enabled {
            let new_guard = if self.suspend.is_none() {
                Some(Inhibitor::acquire(Kind::Suspend).await.map_err(fdo::Error::Failed)?)
            } else {
                None
            };
            if let Err(error) = self.remember_duration(duration_seconds) {
                release(new_guard).await;
                return Err(fdo::Error::Failed(format!("Impossibile salvare la durata: {error}")));
            }
            let (deadline, active_until) = if duration_seconds == 0 {
                (None, None)
            } else {
                (Some(Instant::now() + Duration::from_secs(duration_seconds)), Some(unix_seconds() + duration_seconds))
            };
            if self.startup != StartupPower::Disabled {
                let next = active_until.map_or(StartupPower::Forever, StartupPower::Until);
                if let Err(error) = self.save_startup(next) {
                    release(new_guard).await;
                    return Err(Self::startup_error(error));
                }
            }
            self.active_until = active_until;
            if new_guard.is_some() {
                self.suspend = new_guard;
            }
            self.deadline = deadline;
            self.wake_timer.notify(1);
            // Do not wait on a new idle portal request if the short timer has
            // already elapsed by the time the screen operation finishes.
            self.sync_screen().await;
            self.expire().await;
        } else {
            self.initialized = true;
            self.stop().await;
            self.forget_activation()?;
        }
        Ok(self.current_power())
    }

    async fn toggle_power(&mut self, duration_seconds: u64) -> fdo::Result<PowerState> {
        self.initialize().await;
        self.expire().await;
        let enable = self.suspend.is_none();
        self.set_power(enable, duration_seconds).await
    }

    async fn set_power_remembered(&mut self) -> fdo::Result<PowerState> {
        self.set_power(true, self.last_duration).await
    }

    async fn toggle_power_remembered(&mut self) -> fdo::Result<PowerState> {
        self.toggle_power(self.last_duration).await
    }

    async fn set_duration_preference(&mut self, seconds: u64) -> fdo::Result<PowerDetails> {
        if seconds > MAX_POWER_SECONDS {
            return Err(fdo::Error::InvalidArgs("Durata massima: 7 giorni".into()));
        }
        self.initialize().await;
        self.remember_duration(seconds)
            .map_err(|error| fdo::Error::Failed(format!("Impossibile salvare la durata: {error}")))?;
        Ok(self.current_details())
    }

    async fn set_screen_preference(&mut self, keep: bool) -> fdo::Result<PowerState> {
        self.initialize().await;
        self.expire().await;
        if self.keep_screen != keep {
            if let Some(dir) = &self.config_dir {
                save_setting(&dir.join("keep-screen"), if keep { b"1\n" } else { b"0\n" })
                    .map_err(|error| fdo::Error::Failed(format!("Impossibile salvare la preferenza schermo: {error}")))?;
            }
            self.keep_screen = keep;
        }
        self.sync_screen().await;
        self.expire().await;
        Ok(self.current_power())
    }
}

pub fn serve() -> Result<(), String> {
    block_on(async {
        let wake = std::sync::Arc::new(Event::new());
        let service = zbus::connection::Builder::session()
            .and_then(|b| b.name(BUS))
            .and_then(|b| b.serve_at(PATH, Control::new(settings_dir(), wake.clone())))
            .map_err(|e| e.to_string())?
            .build().await.map_err(|e| e.to_string())?;
        let handle = service.object_server().interface::<_, Control>(PATH).await.map_err(|e| e.to_string())?;
        handle.get_mut().await.initialize().await;
        loop {
            let changes = wake.listen();
            let deadline = handle.get().await.deadline;
            if let Some(deadline) = deadline {
                future::race(async { Timer::at(deadline).await; }, changes).await;
                handle.get_mut().await.expire().await;
            } else {
                changes.await;
            }
        }
    })
}

fn call<B, R>(method: &str, body: &B) -> Result<R, String>
where
    B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    R: for<'de> serde::de::Deserialize<'de> + zbus::zvariant::Type,
{
    block_on(future::race(
        async {
            let connection = Connection::session().await.map_err(|e| e.to_string())?;
            let proxy = Proxy::new(&connection, BUS, PATH, IFACE)
                .await
                .map_err(|e| e.to_string())?;
            proxy.call(method, body).await.map_err(|e| e.to_string())
        },
        async {
            Timer::after(Duration::from_secs(20)).await;
            Err("Il servizio Bancha non ha risposto".into())
        },
    ))
}

pub fn open_app() -> Result<(), String> {
    call("OpenApp", &())
}

pub fn read_power() -> Result<PowerState, String> {
    call("PowerState", &())
}
pub fn read_power_details() -> Result<PowerDetails, String> {
    call("PowerStateDetails", &())
}
pub fn set_power_remembered() -> Result<PowerState, String> {
    call("SetPowerRemembered", &())
}
pub fn toggle_power_remembered() -> Result<PowerState, String> {
    call("TogglePowerRemembered", &())
}
pub fn set_power(enabled: bool, duration_seconds: u64) -> Result<PowerState, String> {
    call("SetPower", &(enabled, duration_seconds))
}
pub fn toggle_power(duration_seconds: u64) -> Result<PowerState, String> {
    call("TogglePower", &(duration_seconds,))
}
pub fn set_duration_preference(seconds: u64) -> Result<PowerDetails, String> {
    call("SetDurationPreference", &(seconds,))
}
pub fn set_screen_preference(keep: bool) -> Result<PowerState, String> {
    call("SetScreenPreference", &(keep,))
}

pub fn restore_preference_enabled() -> Result<bool, String> {
    call("RestorePreferenceEnabled", &())
}

pub fn set_restore_preference(keep: bool) -> Result<PowerDetails, String> {
    call("SetRestorePreference", &(keep,))
}

pub fn restore_power() -> Result<PowerDetails, String> {
    call("RestorePower", &())
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_cosmic_defaults_to_logind() {
        assert!(super::use_logind(None, "pop:COSMIC"));
        assert!(!super::use_logind(None, "NotCOSMIC:GNOME"));
        assert!(!super::use_logind(None, "KDE"));
        assert!(!super::use_logind(Some("0"), "COSMIC"));
        assert!(super::use_logind(Some("1"), "GNOME"));
    }

    use super::*;
    use std::fs::File;
    use std::os::fd::OwnedFd as StdFd;
    use std::sync::Arc;

    fn stub() -> Inhibitor {
        let fd: StdFd = File::open("/dev/null").unwrap().into();
        Inhibitor(Guard::Logind(fd.into()))
    }

    #[test]
    fn expiry_releases_both_guards_and_keeps_screen_preference() {
        block_on(async {
            let mut control = Control::new(None, Arc::new(Event::new()));
            control.keep_screen = true;
            control.suspend = Some(stub());
            control.idle = Some(stub());
            control.deadline = Some(Instant::now() + Duration::from_secs(60));
            control.expire().await;
            assert_eq!(control.current_power(), (ACTIVE, ACTIVE, true, 60));
            control.deadline = Some(Instant::now());
            control.expire().await;
            assert_eq!(control.current_power(), (OFF, OFF, true, 0));
        });
    }

    #[test]
    fn switching_screen_off_does_not_release_suspend() {
        block_on(async {
            let mut control = Control::new(None, Arc::new(Event::new()));
            control.keep_screen = true;
            control.suspend = Some(stub());
            control.idle = Some(stub());
            assert_eq!(control.set_screen_preference(false).await.unwrap(), (ACTIVE, OFF, false, 0));
            assert_eq!(control.set_power(false, 0).await.unwrap(), (OFF, OFF, false, 0));
        });
    }
}
