#[cfg(target_os = "macos")]
mod macos;

use keepawake_core::{
    read_power_details, set_duration_preference, set_power, set_power_remembered,
    set_screen_preference, PowerDetails,
};
use serde::Serialize;

#[derive(Serialize)]
struct State {
    sleep: u8,
    screen: u8,
    keep_screen: bool,
    remaining_seconds: u64,
    last_duration_seconds: u64,
}

impl From<PowerDetails> for State {
    fn from(
        (sleep, screen, keep_screen, remaining_seconds, last_duration_seconds): PowerDetails,
    ) -> Self {
        Self {
            sleep,
            screen,
            keep_screen,
            remaining_seconds,
            last_duration_seconds,
        }
    }
}

async fn in_worker(
    work: impl FnOnce() -> Result<PowerDetails, String> + Send + 'static,
) -> Result<State, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
        .map(Into::into)
}

#[tauri::command]
async fn state() -> Result<State, String> {
    in_worker(read_power_details).await
}

#[tauri::command]
async fn power(enabled: bool) -> Result<State, String> {
    in_worker(move || {
        if enabled {
            set_power_remembered()?;
        } else {
            set_power(false, 0)?;
        }
        read_power_details()
    })
    .await
}

#[tauri::command]
async fn duration_preference(duration_seconds: u64) -> Result<State, String> {
    in_worker(move || set_duration_preference(duration_seconds)).await
}

#[tauri::command]
async fn screen_preference(keep: bool) -> Result<State, String> {
    in_worker(move || {
        set_screen_preference(keep)?;
        read_power_details()
    })
    .await
}

#[tauri::command]
fn platform() -> &'static str {
    std::env::consts::OS
}

fn main() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.setup(macos::setup);
    builder
        .invoke_handler(tauri::generate_handler![
            state,
            power,
            duration_preference,
            screen_preference,
            platform
        ])
        .run(tauri::generate_context!())
        .expect("Impossibile avviare Bancha");
}
