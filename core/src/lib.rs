use async_io::{block_on, Timer};
use futures_lite::{future, StreamExt};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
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
pub type State = (u8, u8);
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
    fn parse(flag: u32) -> fdo::Result<Self> {
        match flag {
            8 => Ok(Self::Idle),
            4 => Ok(Self::Suspend),
            _ => Err(fdo::Error::InvalidArgs(
                "Modalità di inibizione sconosciuta".into(),
            )),
        }
    }
}

enum Guard {
    Portal(Connection, OwnedObjectPath, u8),
    Logind(OwnedFd),
}
pub struct Inhibitor(Guard);

impl Inhibitor {
    fn status(&self) -> u8 {
        match &self.0 {
            Guard::Portal(_, _, status) => *status,
            Guard::Logind(_) => ACTIVE,
        }
    }

    async fn acquire(kind: Kind) -> Result<Self, String> {
        if kind == Kind::Suspend && std::env::var("BANCHA_LOGIND").as_deref() == Ok("1") {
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

#[derive(Default)]
pub struct Control {
    idle: Option<Inhibitor>,
    suspend: Option<Inhibitor>,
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

    fn state(&self) -> State {
        (
            self.idle.as_ref().map_or(OFF, Inhibitor::status),
            self.suspend.as_ref().map_or(OFF, Inhibitor::status),
        )
    }

    async fn set_enabled(&mut self, flag: u32, enabled: bool) -> fdo::Result<State> {
        let kind = Kind::parse(flag)?;
        let slot = match kind {
            Kind::Idle => &mut self.idle,
            Kind::Suspend => &mut self.suspend,
        };
        match (enabled, slot.is_some()) {
            (true, false) => {
                *slot = Some(Inhibitor::acquire(kind).await.map_err(fdo::Error::Failed)?)
            }
            (false, true) => {
                if let Some(guard) = slot.take() {
                    guard.release().await;
                }
            }
            _ => {}
        }
        Ok(self.state())
    }

    async fn stop_all(&mut self) -> State {
        if let Some(guard) = self.idle.take() {
            guard.release().await;
        }
        if let Some(guard) = self.suspend.take() {
            guard.release().await;
        }
        self.state()
    }
}

pub fn serve() -> Result<(), String> {
    block_on(async {
        let _service = zbus::connection::Builder::session()
            .and_then(|b| b.name(BUS))
            .and_then(|b| b.serve_at(PATH, Control::default()))
            .map_err(|e| e.to_string())?
            .build()
            .await
            .map_err(|e| e.to_string())?;
        std::future::pending::<()>().await;
        Ok(())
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

pub fn read_state() -> Result<State, String> {
    call("State", &())
}
pub fn set_enabled(kind: Kind, enabled: bool) -> Result<State, String> {
    call("SetEnabled", &(kind.flag(), enabled))
}
pub fn stop_all() -> Result<State, String> {
    call("StopAll", &())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flags_are_independent() {
        assert_eq!(Kind::parse(8).unwrap(), Kind::Idle);
        assert_eq!(Kind::parse(4).unwrap(), Kind::Suspend);
        assert!(Kind::parse(12).is_err());
    }
    #[test]
    fn state_starts_off_and_disabling_is_idempotent() {
        block_on(async {
            let mut state = Control::default();
            assert_eq!(state.state(), (OFF, OFF));
            assert_eq!(state.set_enabled(8, false).await.unwrap(), (OFF, OFF));
            assert_eq!(state.stop_all().await, (OFF, OFF));
        });
    }
}
