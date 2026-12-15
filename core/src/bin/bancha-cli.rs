use keepawake_core::{
    read_power, serve, set_power, set_power_remembered, set_screen_preference, toggle_power, toggle_power_remembered, ACTIVE, MAX_POWER_SECONDS,
    OFF, REQUESTED,
};
use std::process::ExitCode;

const USAGE: &str = "bancha-cli status | power on [1h|forever|45m] | power off | power toggle [1h|forever|45m] | settings screen on|off";

fn duration(input: &str) -> Result<u64, String> {
    if input == "forever" {
        return Ok(0);
    }
    let (value, factor) = match input.as_bytes().last() {
        Some(b's') => (&input[..input.len() - 1], 1),
        Some(b'm') => (&input[..input.len() - 1], 60),
        Some(b'h') => (&input[..input.len() - 1], 3600),
        Some(b'd') => (&input[..input.len() - 1], 86400),
        _ => return Err("Durata non valida. Usa s, m, h, d o forever.".into()),
    };
    value
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(factor))
        .filter(|n| (1..=MAX_POWER_SECONDS).contains(n))
        .ok_or_else(|| "La durata deve essere compresa tra 1 secondo e 7 giorni.".into())
}

fn run(args: &[String]) -> Result<(), String> {
    let (power, screen, keep_screen, remaining) = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        #[cfg(target_os = "macos")]
        ["settings", "restore"] => {
            println!("restore={}", if keepawake_core::restore_preference_enabled()? { "on" } else { "off" });
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        ["settings", "restore", value @ ("on" | "off")] => {
            keepawake_core::set_restore_preference(*value == "on")?;
            println!("restore={value}");
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        ["power", "restore"] => {
            let (power, screen, keep, remaining, _) = keepawake_core::restore_power()?;
            (power, screen, keep, remaining)
        }
        ["service"] => return serve(),
        [] | ["status"] => read_power()?,
        ["power" | "sleep", "on"] => set_power_remembered()?,
        ["power" | "sleep", "on", value] => set_power(true, duration(value)?)?,
        ["power" | "sleep", "off"] | ["off"] => set_power(false, 0)?,
        ["power", "toggle"] => toggle_power_remembered()?,
        ["power", "toggle", value] => toggle_power(duration(value)?)?,
        ["settings", "screen", value @ ("on" | "off")] | ["screen", value @ ("on" | "off")] => {
            set_screen_preference(*value == "on")?
        }
        ["--help"] | ["-h"] | ["help"] => {
            println!("{USAGE}");
            #[cfg(target_os = "macos")]
            println!("macOS: settings restore [on|off] | power restore");
            return Ok(());
        }
        _ => return Err(format!("Uso: {USAGE}")),
    };
    let time = if power == OFF { "-".into() } else if remaining == 0 { "forever".into() } else { format!("{remaining}s") };
    println!("power={} screen={} keep-screen={} remaining={time}", status(power), status(screen), if keep_screen { "on" } else { "off" });
    Ok(())
}

fn status(state: u8) -> &'static str {
    match state {
        ACTIVE => "on",
        REQUESTED => "requested",
        _ => "off",
    }
}

fn main() -> ExitCode {
    match run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_duration_and_units() {
        assert_eq!(duration("1h").unwrap(), 3600);
        assert_eq!(duration("45m").unwrap(), 2700);
        assert_eq!(duration("forever").unwrap(), 0);
        assert_eq!(duration("7d").unwrap(), MAX_POWER_SECONDS);
        for value in ["", "8d", "0s", "4", "-5h", "🐱h", "18446744073709551615d"] {
            assert!(duration(value).is_err(), "{value}");
        }
    }
}
