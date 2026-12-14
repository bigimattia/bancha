use async_io::block_on;
use keepawake_core::{read_state, set_enabled, stop_all, Kind, ACTIVE, OFF, REQUESTED};
use std::collections::HashMap;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zbus::message::Header;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{interface, Connection};

#[derive(Default)]
struct Log {
    opens: Vec<u32>,
    closes: Vec<u32>,
    reject_suspend: bool,
    silent: bool,
}
struct Mock(Arc<Mutex<Log>>);
struct Request {
    flag: u32,
    log: Arc<Mutex<Log>>,
}

#[interface(name = "org.freedesktop.portal.Request")]
impl Request {
    fn close(&self) {
        self.log.lock().unwrap().closes.push(self.flag);
    }
}

#[interface(name = "org.freedesktop.portal.Inhibit")]
impl Mock {
    async fn inhibit(
        &self,
        _window: &str,
        flag: u32,
        options: HashMap<String, OwnedValue>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let token = <&str>::try_from(&options["handle_token"]).unwrap();
        let sender = header
            .sender()
            .unwrap()
            .as_str()
            .trim_start_matches(':')
            .replace('.', "_");
        let path = OwnedObjectPath::try_from(format!(
            "/org/freedesktop/portal/desktop/request/{sender}/{token}"
        ))
        .unwrap();
        let (status, silent) = {
            let mut log = self.0.lock().unwrap();
            log.opens.push(flag);
            (u32::from(log.reject_suspend && flag == 4), log.silent)
        };
        connection
            .object_server()
            .at(
                path.clone(),
                Request {
                    flag,
                    log: self.0.clone(),
                },
            )
            .await
            .unwrap();
        // Deliberately emit before the method reply to exercise the listener race.
        if silent {
            return Ok(path);
        }
        connection
            .emit_signal(
                header.sender().map(|name| name.as_str()),
                &path,
                "org.freedesktop.portal.Request",
                "Response",
                &(status, HashMap::<&str, OwnedValue>::new()),
            )
            .await
            .unwrap();
        Ok(path)
    }
}

struct Service(Child);
impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

// This must never run on an existing desktop session bus: the wrapper below
// creates an isolated D-Bus daemon. No real power or idle setting is exercised.
#[test]
#[ignore = "run via dbus-run-session with RESTA_TEST_SESSION_BUS=1"]
fn shared_sessions_are_independent_and_denial_is_visible() {
    assert_eq!(std::env::var("RESTA_TEST_SESSION_BUS").as_deref(), Ok("1"));
    let log = Arc::new(Mutex::new(Log::default()));
    let _portal = block_on(async {
        zbus::connection::Builder::session()
            .unwrap()
            .name("org.freedesktop.portal.Desktop")
            .unwrap()
            .serve_at("/org/freedesktop/portal/desktop", Mock(log.clone()))
            .unwrap()
            .build()
            .await
            .unwrap()
    });
    let _service = Service(
        Command::new(env!("CARGO_BIN_EXE_resta-sveglio-cli"))
            .arg("service")
            .spawn()
            .unwrap(),
    );
    for _ in 0..50 {
        if read_state().is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    assert_eq!(read_state().unwrap(), (OFF, OFF));
    assert_eq!(set_enabled(Kind::Idle, true).unwrap(), (ACTIVE, OFF));
    assert_eq!(set_enabled(Kind::Idle, true).unwrap(), (ACTIVE, OFF));
    assert_eq!(set_enabled(Kind::Suspend, true).unwrap(), (ACTIVE, ACTIVE));
    let cli = Command::new(env!("CARGO_BIN_EXE_resta-sveglio-cli"))
        .arg("status")
        .output()
        .unwrap();
    assert!(cli.status.success());
    assert_eq!(
        String::from_utf8_lossy(&cli.stdout).trim(),
        "screen=on sleep=on"
    );
    assert_eq!(set_enabled(Kind::Idle, false).unwrap(), (OFF, ACTIVE));
    assert_eq!(stop_all().unwrap(), (OFF, OFF));
    assert_eq!(log.lock().unwrap().closes, vec![8, 4]);
    log.lock().unwrap().reject_suspend = true;
    assert!(set_enabled(Kind::Suspend, true)
        .unwrap_err()
        .contains("annullata o rifiutata"));
    assert_eq!(read_state().unwrap(), (OFF, OFF));
    assert_eq!(log.lock().unwrap().opens, vec![8, 4, 4]);
    log.lock().unwrap().silent = true;
    assert_eq!(set_enabled(Kind::Idle, true).unwrap(), (REQUESTED, OFF));
    assert_eq!(read_state().unwrap(), (REQUESTED, OFF));
    assert_eq!(stop_all().unwrap(), (OFF, OFF));
    assert_eq!(log.lock().unwrap().closes, vec![8, 4, 8]);
}
