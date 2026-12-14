use keepawake_core::{read_state, set_enabled, stop_all, Kind, State as BusState};
use serde::Serialize;

#[derive(Serialize)]
struct State {
    screen: u8,
    sleep: u8,
}
impl From<BusState> for State {
    fn from(pair: BusState) -> Self {
        Self {
            screen: pair.0,
            sleep: pair.1,
        }
    }
}
async fn in_worker(
    work: impl FnOnce() -> Result<BusState, String> + Send + 'static,
) -> Result<State, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
        .map(Into::into)
}
#[tauri::command]
async fn state() -> Result<State, String> {
    in_worker(read_state).await
}
#[tauri::command]
async fn toggle(mode: String, enabled: bool) -> Result<State, String> {
    let kind = match mode.as_str() {
        "screen" => Kind::Idle,
        "sleep" => Kind::Suspend,
        _ => return Err("Modalità sconosciuta".into()),
    };
    in_worker(move || set_enabled(kind, enabled)).await
}
#[tauri::command]
async fn disable_all() -> Result<State, String> {
    in_worker(stop_all).await
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![state, toggle, disable_all])
        .run(tauri::generate_context!())
        .expect("Impossibile avviare Bancha");
}
