//! A per-user helper owns the IOKit assertions, independently of GUI/CLI lifetime.
use std::{
    ffi::{c_char, c_void, OsStr},
    fs::{self, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
        net::{UnixListener, UnixStream},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const OFF: u8 = 0;
pub const ACTIVE: u8 = 1;
pub const REQUESTED: u8 = 2; // For the shared CLI status vocabulary.
pub const DEFAULT_POWER_SECONDS: u64 = 0;
pub const MAX_POWER_SECONDS: u64 = 7 * 24 * 60 * 60;
pub type PowerState = (u8, u8, bool, u64);
pub type PowerDetails = (u8, u8, bool, u64, u64);
const IO_TIMEOUT: Duration = Duration::from_secs(2);
const IDLE_TIMEOUT: Duration = Duration::from_secs(120);
const CONTROL_SOCKET: &str = "control-v2";
const WORKER_LOCK: &str = "worker-v2.lock";
const LEGACY_SOCKET: &str = "control";
const INVALID_COMMAND: &str = "Comando Bancha non valido";

type CfString = *const c_void;
const UTF8: u32 = 0x0800_0100;

#[cfg_attr(target_os = "macos", link(name = "CoreFoundation", kind = "framework"))]
extern "C" {
    fn CFStringCreateWithCString(
        allocator: *const c_void,
        value: *const c_char,
        encoding: u32,
    ) -> CfString;
    fn CFRelease(value: *const c_void);
}
#[cfg_attr(target_os = "macos", link(name = "IOKit", kind = "framework"))]
extern "C" {
    fn IOPMAssertionCreateWithName(kind: CfString, level: u32, name: CfString, id: *mut u32)
        -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}
extern "C" {
    fn geteuid() -> u32;
    fn setsid() -> i32;
}

struct Assertion(u32);

impl Assertion {
    fn acquire(display: bool) -> Result<Self, String> {
        let kind = if display {
            c"PreventUserIdleDisplaySleep"
        } else {
            c"PreventUserIdleSystemSleep"
        };
        let name = if display {
            c"Bancha: screen"
        } else {
            c"Bancha: awake"
        };
        let mut id = 0;
        // IOKit borrows both CFStrings only during the call. Release our references on all paths.
        let result = unsafe {
            let kind = CFStringCreateWithCString(std::ptr::null(), kind.as_ptr(), UTF8);
            let name = CFStringCreateWithCString(std::ptr::null(), name.as_ptr(), UTF8);
            let result = if !kind.is_null() && !name.is_null() {
                Some(IOPMAssertionCreateWithName(kind, 255, name, &mut id))
            } else {
                None
            };
            for value in [kind, name] {
                if !value.is_null() {
                    CFRelease(value);
                }
            }
            result
        };
        match result {
            Some(0) => Ok(Self(id)),
            Some(code) => Err(format!(
                "macOS ha rifiutato la richiesta di Bancha (IOKit 0x{:08x})",
                code as u32
            )),
            None => Err("Impossibile inizializzare la richiesta di Bancha".into()),
        }
    }
}

impl Drop for Assertion {
    fn drop(&mut self) {
        unsafe {
            IOPMAssertionRelease(self.0);
        }
    }
}

const RESTORE_FILE: &str = "restore-power";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartupPower {
    Disabled,
    Idle,
    Forever,
    Until(u64),
}

impl StartupPower {
    fn read(config: &Path) -> Self {
        match fs::read_to_string(config.join(RESTORE_FILE)).as_deref().map(str::trim) {
            Ok("idle") => Self::Idle,
            Ok("forever") => Self::Forever,
            Ok(value) => value.parse().map(Self::Until).unwrap_or(Self::Disabled),
            Err(_) => Self::Disabled,
        }
    }

    fn duration_at(self, now: u64) -> Option<u64> {
        match self {
            Self::Forever => Some(0),
            Self::Until(end) => end.checked_sub(now).filter(|s| (1..=MAX_POWER_SECONDS).contains(s)),
            Self::Disabled | Self::Idle => None,
        }
    }
}

fn unix_seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

struct Control {
    idle: Option<Assertion>,
    suspend: Option<Assertion>,
    deadline: Option<Instant>,
    keep_screen: bool,
    last_duration: u64,
    config: PathBuf,
    startup: StartupPower,
    active_until: Option<u64>,
}

impl Control {
    fn new(config: PathBuf) -> Self {
        let keep_screen =
            fs::read_to_string(config.join("keep-screen")).map_or(true, |s| s.trim() != "0");
        let last_duration = fs::read_to_string(config.join("last-duration"))
            .ok()
            .and_then(|s| parse_secs(s.trim()).ok())
            .unwrap_or(DEFAULT_POWER_SECONDS);
        Self {
            idle: None,
            suspend: None,
            deadline: None,
            keep_screen,
            last_duration,
            startup: StartupPower::read(&config),
            config,
            active_until: None,
        }
    }

    fn save(&self, key: &str, value: impl std::fmt::Display) -> Result<(), String> {
        let write = || -> io::Result<()> {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&self.config)?;
            let temp = self.config.join(format!(".{key}.{}", std::process::id()));
            let mut file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&temp)?;
            let result = (|| {
                writeln!(file, "{value}")?;
                fs::rename(&temp, self.config.join(key))
            })();
            if result.is_err() {
                let _ = fs::remove_file(temp);
            }
            result
        };
        write().map_err(|error| format!("Impossibile salvare la preferenza: {error}"))
    }

    fn remember(&mut self, seconds: u64) -> Result<(), String> {
        if self.last_duration != seconds {
            self.save("last-duration", seconds)?;
            self.last_duration = seconds;
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.idle = None;
        self.suspend = None;
        self.deadline = None;
        self.active_until = None;
    }

    fn expire(&mut self) {
        if self.deadline.is_some_and(|end| end <= Instant::now()) {
            self.stop();
            if self.startup != StartupPower::Disabled {
                let _ = self.save_startup(StartupPower::Idle);
            }
        }
    }

    fn save_startup(&mut self, next: StartupPower) -> Result<(), String> {
        if next != self.startup {
            let value = match next {
                StartupPower::Disabled => "disabled".to_owned(),
                StartupPower::Idle => "idle".to_owned(),
                StartupPower::Forever => "forever".to_owned(),
                StartupPower::Until(end) => end.to_string(),
            };
            self.save(RESTORE_FILE, value)?;
            self.startup = next;
        }
        Ok(())
    }

    fn deactivate(&mut self) -> Result<(), String> {
        // Release immediately even if the user's settings directory is unwritable.
        self.stop();
        if self.startup != StartupPower::Disabled {
            self.save_startup(StartupPower::Idle)?;
        }
        Ok(())
    }

    fn sync_screen(&mut self) {
        if self.keep_screen && self.suspend.is_some() {
            if self.idle.is_none() {
                self.idle = Assertion::acquire(true).ok();
            }
        } else {
            self.idle = None;
        }
    }

    fn enable(&mut self, seconds: u64) -> Result<(), String> {
        self.activate(seconds, (seconds != 0).then(|| unix_seconds() + seconds), false)
    }

    fn restore(&mut self) -> Result<(), String> {
        if self.suspend.is_some() {
            return Ok(());
        }
        if let Some(seconds) = self.startup.duration_at(unix_seconds()) {
            let until = match self.startup {
                StartupPower::Until(end) => Some(end),
                _ => None,
            };
            self.activate(seconds, until, true)?;
        }
        Ok(())
    }

    fn activate(&mut self, seconds: u64, until: Option<u64>, restoring: bool) -> Result<(), String> {
        let guard = if self.suspend.is_none() {
            Some(Assertion::acquire(false)?)
        } else {
            None
        };
        if !restoring {
            self.remember(seconds)?;
            if self.startup != StartupPower::Disabled {
                self.save_startup(until.map_or(StartupPower::Forever, StartupPower::Until))?;
            }
        }
        self.active_until = until;
        if guard.is_some() {
            self.suspend = guard;
        }
        self.deadline = (seconds > 0).then(|| Instant::now() + Duration::from_secs(seconds));
        self.sync_screen();
        Ok(())
    }

    fn details(&self) -> PowerDetails {
        let remaining = self.deadline.map_or(0, |end| {
            let left = end.saturating_duration_since(Instant::now());
            (left.as_secs() + u64::from(left.subsec_nanos() > 0)).max(1)
        });
        (
            active(&self.suspend),
            active(&self.idle),
            self.keep_screen,
            remaining,
            self.last_duration,
        )
    }

    fn run(&mut self, line: &str) -> Result<PowerDetails, String> {
        self.expire();
        match line.split_ascii_whitespace().collect::<Vec<_>>().as_slice() {
            ["status"] => {}
            ["off"] => self.deactivate()?,
            ["quit"] => self.stop(),
            ["restore"] => self.restore()?,
            ["restore-preference", value @ ("0" | "1")] => {
                let next = if *value == "0" {
                    StartupPower::Disabled
                } else if self.startup != StartupPower::Disabled {
                    self.startup
                } else if self.suspend.is_some() {
                    self.active_until.map_or(StartupPower::Forever, StartupPower::Until)
                } else {
                    StartupPower::Idle
                };
                self.save_startup(next)?;
            }
            ["on"] => self.enable(self.last_duration)?,
            ["on", secs] => self.enable(parse_secs(secs)?)?,
            ["toggle"] => {
                if self.suspend.is_some() {
                    self.deactivate()?;
                } else {
                    self.enable(self.last_duration)?;
                }
            }
            ["toggle", secs] => {
                let seconds = parse_secs(secs)?;
                if self.suspend.is_some() {
                    self.deactivate()?;
                } else {
                    self.enable(seconds)?;
                }
            }
            ["duration", secs] => self.remember(parse_secs(secs)?)?,
            ["screen", value @ ("0" | "1")] => {
                let keep = *value == "1";
                if self.keep_screen != keep {
                    self.save("keep-screen", u8::from(keep))?;
                    self.keep_screen = keep;
                }
                self.sync_screen();
            }
            _ => return Err(INVALID_COMMAND.into()),
        }
        Ok(self.details())
    }
}

fn active(assertion: &Option<Assertion>) -> u8 {
    if assertion.is_some() {
        ACTIVE
    } else {
        OFF
    }
}

fn parse_secs(value: &str) -> Result<u64, String> {
    value
        .parse()
        .ok()
        .filter(|s| *s <= MAX_POWER_SECONDS)
        .ok_or_else(|| "Durata non valida (massimo 7 giorni)".into())
}

fn config() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|home| home.join("Library/Application Support/io.github.bigimattia.Bancha"))
        .ok_or_else(|| "Cartella personale non disponibile".into())
}

fn runtime(config: &Path) -> Result<PathBuf, String> {
    // A short, stable AF_UNIX path (macOS sun_path is 104 bytes); no TCP listener.
    let uid = unsafe { geteuid() };
    let hash = OsStr::as_bytes(config.as_os_str())
        .iter()
        .fold(0xcbf29ce484222325u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
        });
    let dir = PathBuf::from(format!("/tmp/bancha-{uid}-{hash:016x}"));
    match fs::DirBuilder::new().mode(0o700).create(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.to_string()),
    }
    let metadata = fs::symlink_metadata(&dir).map_err(|e| e.to_string())?;
    if !metadata.is_dir() || metadata.uid() != uid || metadata.mode() & 0o077 != 0 {
        return Err("La cartella del servizio Bancha non è privata".into());
    }
    Ok(dir)
}

fn session(stream: UnixStream, control: &mut Control) -> io::Result<()> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let mut line = String::new();
    BufReader::new((&stream).take(128)).read_line(&mut line)?;
    if !line.ends_with('\n') {
        return Ok(());
    }
    let mut writer = &stream;
    match control.run(&line) {
        Ok((sleep, screen, keep, remaining, last)) => writeln!(
            writer,
            "{sleep} {screen} {} {remaining} {last}",
            u8::from(keep)
        ),
        Err(error) => writeln!(writer, "!{error}"),
    }
}

pub fn serve() -> Result<(), String> {
    let config = config()?;
    let dir = runtime(&config)?;
    let socket = dir.join(CONTROL_SOCKET);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(dir.join(WORKER_LOCK))
        .map_err(|e| e.to_string())?;
    // The lock spans worker lifetime. A losing starter must not unlink the winner's socket.
    match file.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
        Err(error) => return Err(error.to_string()),
    }
    match fs::remove_file(&socket) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    let listener = UnixListener::bind(&socket).map_err(|e| e.to_string())?;
    let mut control = Control::new(config);
    if let Err(error) = handover_legacy_worker(&mut control, |command| {
        legacy_call(&dir.join(LEGACY_SOCKET), command)
    }) {
        let _ = fs::remove_file(&socket);
        return Err(error);
    }
    let (send, receive) = mpsc::sync_channel(16);
    thread::spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => {
                    if send.send(stream).is_err() {
                        break;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    });
    let result = loop {
        control.expire();
        let event = match control.deadline {
            Some(end) => receive.recv_timeout(end.saturating_duration_since(Instant::now())),
            None if control.suspend.is_none() => receive.recv_timeout(IDLE_TIMEOUT),
            None => receive
                .recv()
                .map_err(|_| mpsc::RecvTimeoutError::Disconnected),
        };
        match event {
            Ok(stream) => {
                let _ = session(stream, &mut control);
            }
            Err(mpsc::RecvTimeoutError::Timeout) if control.deadline.is_some() => control.expire(),
            Err(mpsc::RecvTimeoutError::Timeout) => break Ok(()),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                break Err("Il servizio Bancha si è fermato".into())
            }
        }
    };
    let _ = fs::remove_file(socket);
    result
}

fn start_worker() -> Result<(), String> {
    let current = std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|e| e.to_string())?;
    let cli = if current.file_name() == Some(OsStr::new("bancha-cli")) {
        current
    } else {
        current.with_file_name("bancha-cli")
    };
    let mut command = Command::new(cli);
    command
        .arg("service")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Detach from the CLI's controlling terminal so closing it cannot drop the assertions.
    unsafe {
        command.pre_exec(|| {
            if setsid() < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("Impossibile avviare bancha-cli: {e}"))?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn connect(path: &Path) -> Result<UnixStream, String> {
    match UnixStream::connect(path) {
        Ok(stream) => return Ok(stream),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) => {}
        Err(e) => return Err(e.to_string()),
    }
    start_worker()?;
    for _ in 0..50 {
        if let Ok(stream) = UnixStream::connect(path) {
            return Ok(stream);
        }
        thread::sleep(Duration::from_millis(40));
    }
    Err("Il servizio Bancha non si è avviato".into())
}

fn call(command: &str) -> Result<PowerDetails, String> {
    exchange(connect(&runtime(&config()?)?.join(CONTROL_SOCKET))?, command)
}

fn legacy_call(socket: &Path, command: &str) -> Result<Option<PowerDetails>, String> {
    match UnixStream::connect(socket) {
        Ok(stream) => exchange(stream, command).map(Some),
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => {
            Ok(None)
        }
        Err(e) => Err(e.to_string()),
    }
}

fn handover_legacy_worker(
    control: &mut Control,
    mut send: impl FnMut(&str) -> Result<Option<PowerDetails>, String>,
) -> Result<(), String> {
    // The old detached CLI can keep running after replacing Bancha.app. Don't
    // send new commands to it, and take over before it releases its assertions.
    let Some((ACTIVE, _, _, remaining, _)) = send("status")? else {
        return Ok(());
    };
    if remaining > MAX_POWER_SECONDS {
        return Err("Durata non valida dal servizio Bancha precedente".into());
    }
    let now = unix_seconds();
    let until = match (control.startup, remaining) {
        (_, 0) => None,
        (StartupPower::Until(end), _) => Some(end.min(now + remaining)),
        (_, _) => Some(now + remaining),
    };
    let remaining = until.map_or(0, |end| end.saturating_sub(now));
    if until.is_some() && remaining == 0 {
        return Ok(());
    }
    // Restoring skips writes to the default duration and startup preference.
    control.activate(remaining, until, true)?;
    release_legacy_worker(send)
}

fn release_legacy_worker(
    mut send: impl FnMut(&str) -> Result<Option<PowerDetails>, String>,
) -> Result<(), String> {
    match send("quit") {
        // 0.3.2 does not know "quit"; its "off" does not touch startup state.
        Err(error) if error == INVALID_COMMAND => send("off").map(|_| ()),
        result => result.map(|_| ()),
    }
}

fn exchange(mut stream: UnixStream, command: &str) -> Result<PowerDetails, String> {
    stream
        .set_read_timeout(Some(IO_TIMEOUT))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(IO_TIMEOUT))
        .map_err(|e| e.to_string())?;
    writeln!(stream, "{command}").map_err(|e| e.to_string())?;
    let mut answer = String::new();
    BufReader::new(stream.take(1024))
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    if let Some(error) = answer.strip_prefix('!') {
        return Err(error.trim().into());
    }
    let fields = answer
        .split_ascii_whitespace()
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    match fields.as_slice() {
        [sleep @ 0..=1, screen @ 0..=1, keep @ 0..=1, remaining, last] => {
            Ok((*sleep as u8, *screen as u8, *keep != 0, *remaining, *last))
        }
        _ => Err("Risposta non valida dal servizio Bancha".into()),
    }
}

fn state((sleep, screen, keep, remaining, _): PowerDetails) -> PowerState {
    (sleep, screen, keep, remaining)
}

pub fn read_power_details() -> Result<PowerDetails, String> {
    call("status")
}
pub fn read_power() -> Result<PowerState, String> {
    read_power_details().map(state)
}
pub fn set_power_remembered() -> Result<PowerState, String> {
    call("on").map(state)
}
pub fn toggle_power_remembered() -> Result<PowerState, String> {
    call("toggle").map(state)
}
pub fn set_power(enabled: bool, seconds: u64) -> Result<PowerState, String> {
    if enabled {
        call(&format!("on {seconds}"))
    } else {
        call("off")
    }
    .map(state)
}
pub fn toggle_power(seconds: u64) -> Result<PowerState, String> {
    call(&format!("toggle {seconds}")).map(state)
}
pub fn set_duration_preference(seconds: u64) -> Result<PowerDetails, String> {
    call(&format!("duration {seconds}"))
}
pub fn set_screen_preference(keep: bool) -> Result<PowerState, String> {
    call(if keep { "screen 1" } else { "screen 0" }).map(state)
}

pub fn restore_power() -> Result<PowerDetails, String> {
    call("restore")
}
pub fn release_for_exit() -> Result<(), String> {
    call("quit").map(|_| ())
}
pub fn restore_preference_enabled() -> Result<bool, String> {
    Ok(StartupPower::read(&config()?) != StartupPower::Disabled)
}
pub fn set_restore_preference(keep: bool) -> Result<PowerDetails, String> {
    call(if keep { "restore-preference 1" } else { "restore-preference 0" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_does_not_extend_a_timer() {
        assert_eq!(StartupPower::Disabled.duration_at(100), None);
        assert_eq!(StartupPower::Idle.duration_at(100), None);
        assert_eq!(StartupPower::Forever.duration_at(100), Some(0));
        assert_eq!(StartupPower::Until(3600).duration_at(1000), Some(2600));
        assert_eq!(StartupPower::Until(3600).duration_at(3600), None);
        assert_eq!(StartupPower::Until(3600).duration_at(3601), None);
        assert_eq!(StartupPower::Until(u64::MAX).duration_at(1), None);
    }

    #[test]
    fn legacy_release_uses_off_only_if_quit_is_unsupported() {
        let mut commands = Vec::new();
        release_legacy_worker(|command| {
            commands.push(command.to_owned());
            match command {
                "quit" => Err(INVALID_COMMAND.into()),
                "off" => Ok(Some((OFF, OFF, true, 0, 3600))),
                _ => panic!("unexpected command"),
            }
        })
        .unwrap();
        assert_eq!(commands, ["quit", "off"]);

        assert!(release_legacy_worker(|command| {
            assert_eq!(command, "quit");
            Ok(Some((OFF, OFF, true, 0, 3600)))
        })
        .is_ok());
        assert_eq!(
            release_legacy_worker(|command| {
                assert_eq!(command, "quit");
                Err("timeout".into())
            }),
            Err("timeout".into())
        );
    }
}
