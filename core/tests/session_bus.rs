#![cfg(target_os = "linux")]

use async_io::block_on;
use keepawake_core::{restore_power, restore_preference_enabled, set_restore_preference};
use keepawake_core::{read_power, read_power_details, set_duration_preference, set_power, set_power_remembered, set_screen_preference, toggle_power, toggle_power_remembered, ACTIVE, DEFAULT_POWER_SECONDS, OFF, REQUESTED};
use std::collections::HashMap;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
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
    let wait = || {
        let until = Instant::now() + Duration::from_secs(4);
        while read_power().is_err() {
            assert!(Instant::now() < until, "Bancha did not register on the session bus");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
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
    assert!(!restore_preference_enabled().unwrap());
    // Default OFF on upgrade, opting in while off never turns the inhibitor on.
    assert_eq!(set_restore_preference(true).unwrap(), (OFF, OFF, true, 0, 2700));
    assert!(restore_preference_enabled().unwrap());
    let cli = Command::new(env!("CARGO_BIN_EXE_bancha-cli"))
        .args(["settings", "restore"]).output().unwrap();
    assert!(cli.status.success());
    assert_eq!(String::from_utf8_lossy(&cli.stdout).trim(), "restore=on");

    set_screen_preference(false).unwrap();
    set_power(true, 180).unwrap();
    set_duration_preference(3600).unwrap();
    let state_file = user_config.join("bancha/restore-power");
    let original_deadline = std::fs::read_to_string(&state_file).unwrap();
    drop(second);
    // The restart requests inhibition before a status call, just like D-Bus activation.
    let opens_before = log.lock().unwrap().opens.len();
    let third = service();
    let limit = Instant::now() + Duration::from_secs(3);
    while log.lock().unwrap().opens.len() == opens_before {
        assert!(Instant::now() < limit, "startup did not reacquire inhibition");
        std::thread::sleep(Duration::from_millis(20));
    }
    let (power, screen, keep, remaining, next_duration) = read_power_details().unwrap();
    assert_eq!((power, screen, keep, next_duration), (ACTIVE, OFF, false, 3600));
    assert!((1..=180).contains(&remaining));
    assert_eq!(std::fs::read_to_string(&state_file).unwrap(), original_deadline);
    // The old countdown did not become the next activation's preference.
    assert_eq!(restore_power().unwrap().4, 3600);
    assert_eq!(std::fs::read_to_string(&state_file).unwrap(), original_deadline);

    set_power(false, 0).unwrap();
    assert_eq!(std::fs::read_to_string(&state_file).unwrap(), "idle");
    drop(third);
    let expired = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() - 1;
    std::fs::write(&state_file, expired.to_string()).unwrap();
    let opens_before = log.lock().unwrap().opens.len();
    let fourth = service();
    wait();
    assert_eq!(read_power_details().unwrap(), (OFF, OFF, false, 0, 3600));
    assert_eq!(log.lock().unwrap().opens.len(), opens_before);
    assert_eq!(std::fs::read_to_string(&state_file).unwrap(), "idle");

    set_power(true, 0).unwrap();
    assert_eq!(std::fs::read_to_string(&state_file).unwrap(), "forever");
    drop(fourth);
    log.lock().unwrap().reject_suspend = true;
    let fifth = service();
    wait();
    assert_eq!(read_power().unwrap(), (OFF, OFF, false, 0));
    assert!(restore_preference_enabled().unwrap());
    assert!(restore_power().unwrap_err().contains("annullata o rifiutata"));
    log.lock().unwrap().reject_suspend = false;
    assert_eq!(restore_power().unwrap(), (ACTIVE, OFF, false, 0, 0));
    assert_eq!(set_restore_preference(false).unwrap(), (ACTIVE, OFF, false, 0, 0));
    drop(fifth);
    let sixth = service();
    wait();
    assert!(!restore_preference_enabled().unwrap());
    assert_eq!(read_power().unwrap(), (OFF, OFF, false, 0));
    drop(sixth);
    std::fs::remove_dir_all(user_config).unwrap();
}
