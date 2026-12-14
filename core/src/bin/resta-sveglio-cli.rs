use keepawake_core::{read_state, serve, set_enabled, stop_all, Kind, ACTIVE, REQUESTED};
use std::process::ExitCode;

fn run(args: &[String]) -> Result<(), String> {
    let state = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["service"] => return serve(),
        [] | ["status"] => read_state()?,
        ["off"] => stop_all()?,
        [mode @ ("screen" | "sleep"), value @ ("on" | "off")] => set_enabled(
            if *mode == "screen" {
                Kind::Idle
            } else {
                Kind::Suspend
            },
            *value == "on",
        )?,
        ["--help"] | ["-h"] | ["help"] => {
            println!("resta-sveglio-cli status | screen on|off | sleep on|off | off");
            return Ok(());
        }
        _ => {
            return Err("Uso: resta-sveglio-cli status | screen on|off | sleep on|off | off".into())
        }
    };
    println!("screen={} sleep={}", status(state.0), status(state.1));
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
