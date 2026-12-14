use keepawake_core::{PowerState, read_power, set_power, set_screen_preference};
use serde::Serialize;

#[derive(Serialize)]
struct State {
    sleep: u8,
    screen: u8,
    keep_screen: bool,
    remaining_seconds: u64,
}

impl From<PowerState> for State {
    fn from((sleep, screen, keep_screen, remaining_seconds): PowerState) -> Self {
        Self {
            sleep,
            screen,
            keep_screen,
            remaining_seconds,
        }
    }
}

async fn in_worker(
    work: impl FnOnce() -> Result<PowerState, String> + Send + 'static,
) -> Result<State, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
        .map(Into::into)
}

#[tauri::command]
async fn state() -> Result<State, String> {
    in_worker(read_power).await
}

#[tauri::command]
async fn power(enabled: bool, duration_seconds: u64) -> Result<State, String> {
    in_worker(move || set_power(enabled, duration_seconds)).await
}

#[tauri::command]
async fn screen_preference(keep: bool) -> Result<State, String> {
    in_worker(move || set_screen_preference(keep)).await
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![state, power, screen_preference])
        .run(tauri::generate_context!())
        .expect("Impossibile avviare Bancha");
}
