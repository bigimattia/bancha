#![cfg(target_os = "linux")]

use async_io::block_on;
use keepawake_core::{read_power, read_power_details, set_duration_preference, set_power, set_power_remembered, set_screen_preference, toggle_power, toggle_power_remembered, ACTIVE, DEFAULT_POWER_SECONDS, OFF, REQUESTED};
use std::collections::HashMap;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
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
fn timer_releases_both_guards_and_screen_pref_follows_power() {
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
    let user_config = std::env::temp_dir().join(format!("bancha-mock-{}", std::process::id()));
    std::fs::create_dir(&user_config).unwrap();
    let service = || Service(
        Command::new(env!("CARGO_BIN_EXE_bancha-cli"))
            .arg("service")
            .env("XDG_CONFIG_HOME", &user_config)
            .env("BANCHA_LOGIND", "0")
            .spawn().unwrap(),
    );
    let first = service();
    for _ in 0..50 {
        if read_power().is_ok() { break; }
        std::thread::sleep(Duration::from_millis(40));
    }
    assert_eq!(read_power().unwrap(), (OFF, OFF, true, 0));
    assert_eq!(read_power_details().unwrap(), (OFF, OFF, true, 0, DEFAULT_POWER_SECONDS));
    assert!(log.lock().unwrap().opens.is_empty());
    assert_eq!(set_duration_preference(3600).unwrap(), (OFF, OFF, true, 0, 3600));
    assert!(log.lock().unwrap().opens.is_empty());
    assert!(set_duration_preference(604801).is_err());
    assert_eq!(set_power(true, 2).unwrap(), (ACTIVE, ACTIVE, true, 2));
    let state_dbus = Command::new("gdbus")
        .args(["call", "--session", "--dest", "io.github.bigimattia.Bancha.Control",
            "--object-path", "/io/github/bigimattia/Bancha/Control", "--method",
            "io.github.bigimattia.Bancha.Control1.PowerState"])
        .output().unwrap();
    assert!(state_dbus.status.success());
    assert!(String::from_utf8_lossy(&state_dbus.stdout).contains("byte 0x01, byte 0x01, true, uint64 "));
    let deadline = Instant::now() + Duration::from_secs(4);
    // Check release in the portal mock before requesting status, proving no
    // applet/CLI activity is needed for the timer to release both locks.
    while log.lock().unwrap().closes.len() < 2 {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(read_power_details().unwrap(), (OFF, OFF, true, 0, 2));
    assert_eq!(toggle_power(0).unwrap(), (ACTIVE, ACTIVE, true, 0));
    assert_eq!(set_duration_preference(3600).unwrap(), (ACTIVE, ACTIVE, true, 0, 3600));
    assert_eq!(set_screen_preference(false).unwrap(), (ACTIVE, OFF, false, 0));
    assert_eq!(toggle_power(3600).unwrap(), (OFF, OFF, false, 0));
    assert_eq!(read_power_details().unwrap(), (OFF, OFF, false, 0, 3600));
    assert_eq!(log.lock().unwrap().opens, vec![4, 8, 4, 8]);
    log.lock().unwrap().reject_suspend = true;
    assert!(set_power(true, 2700).unwrap_err().contains("annullata o rifiutata"));
    assert_eq!(read_power_details().unwrap(), (OFF, OFF, false, 0, 3600));
    log.lock().unwrap().reject_suspend = false;
    log.lock().unwrap().silent = true;
    assert_eq!(set_power(true, 2700).unwrap(), (REQUESTED, OFF, false, 2700));
    assert_eq!(set_power(false, 0).unwrap(), (OFF, OFF, false, 0));
    assert_eq!(read_power_details().unwrap(), (OFF, OFF, false, 0, 2700));
    drop(first);
    let second = service();
    for _ in 0..50 {
        if read_power().is_ok() { break; }
        std::thread::sleep(Duration::from_millis(40));
    }
    // Existing explicit OFF is respected across calls, expiry and process restart.
    assert_eq!(read_power_details().unwrap(), (OFF, OFF, false, 0, 2700));
    log.lock().unwrap().silent = false;
    assert_eq!(set_power_remembered().unwrap(), (ACTIVE, OFF, false, 2700));
    assert_eq!(toggle_power_remembered().unwrap(), (OFF, OFF, false, 0));
    assert_eq!(toggle_power_remembered().unwrap(), (ACTIVE, OFF, false, 2700));
    assert_eq!(set_screen_preference(true).unwrap(), (ACTIVE, ACTIVE, true, 2700));
    assert_eq!(toggle_power_remembered().unwrap(), (OFF, OFF, true, 0));
    assert_eq!(read_power_details().unwrap(), (OFF, OFF, true, 0, 2700));
    drop(second);
    std::fs::remove_dir_all(user_config).unwrap();
}
