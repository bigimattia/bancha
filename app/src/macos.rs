use keepawake_core::{
    read_power_details, set_duration_preference, set_power, toggle_power_remembered, PowerDetails,
};
use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{TrayIcon, TrayIconBuilder},
    App, AppHandle, Manager, WindowEvent, Wry,
};

// Tiny monochrome glyph: tea bowl + leaf. Draw at 2x for Retina screens.
// A dot beside the leaf indicates an active inhibitor.
const CUP: [&str; 16] = [
    "................",
    "..........##....",
    ".........##..++.",
    ".........##..++.",
    "........##......",
    ".......##.......",
    ".......##.......",
    "................",
    "..############..",
    "..#..........#..",
    "...#........#...",
    "...##......##...",
    "....##....##....",
    ".....######.....",
    "................",
    ".....######.....",
];

fn icon(active: bool) -> Image<'static> {
    let mut rgba = Vec::with_capacity(32 * 32 * 4);
    for row in CUP {
        for _ in 0..2 {
            for pixel in row.bytes() {
                let alpha = match pixel {
                    b'#' => 255,
                    b'+' if active => 255,
                    _ => 0,
                };
                rgba.extend([0, 0, 0, alpha, 0, 0, 0, alpha]);
            }
        }
    }
    Image::new_owned(rgba, 32, 32)
}

struct Tray {
    title: MenuItem<Wry>,
    toggle: MenuItem<Wry>,
    forever: CheckMenuItem<Wry>,
    hour: CheckMenuItem<Wry>,
    tray: TrayIcon<Wry>,
}

impl Tray {
    fn refresh(&self, status: Result<PowerDetails, String>, previous: &mut Option<bool>) {
        match status {
            Ok((sleep, _, _, remaining, duration)) => {
                let active = sleep != 0;
                let label = if !active {
                    "PC attivo: no".to_string()
                } else if remaining == 0 {
                    "PC attivo: senza scadenza".to_string()
                } else {
                    format!("PC attivo · {} min", remaining.div_ceil(60))
                };
                let _ = self.title.set_text(&label);
                let _ = self
                    .toggle
                    .set_text(if active { "Disattiva" } else { "Attiva" });
                let _ = self.forever.set_checked(duration == 0);
                let _ = self.hour.set_checked(duration == 3600);
                if *previous != Some(active) {
                    let _ = self.tray.set_icon_templated(Some(icon(active)));
                    *previous = Some(active);
                }
            }
            Err(error) => {
                let _ = self.title.set_text(format!("Bancha: {error}"));
                let _ = self.forever.set_checked(false);
                let _ = self.hour.set_checked(false);
            }
        }
    }
}

fn show_preferences(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub(super) fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    if let Some(window) = app.get_webview_window("main") {
        let stay = window.clone();
        window.on_window_event(move |event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = stay.hide();
            }
        });
    }
    let title = MenuItem::with_id(app, "status", "Connessione a Bancha…", false, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "Attiva", true, None::<&str>)?;
    let forever = CheckMenuItem::with_id(app, "forever", "Per sempre", true, false, None::<&str>)?;
    let hour = CheckMenuItem::with_id(app, "hour", "1 ora", true, false, None::<&str>)?;
    let custom = MenuItem::with_id(app, "custom", "Personalizza nell’app…", true, None::<&str>)?;
    let durations = Submenu::with_items(
        app,
        "Durata alla prossima attivazione",
        true,
        &[&forever, &hour, &custom],
    )?;
    let preferences = MenuItem::with_id(app, "preferences", "Apri Bancha…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Esci da Bancha", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[&title, &toggle, &durations, &sep, &preferences, &quit],
    )?;
    let (send, receive) = std::sync::mpsc::channel::<String>();
    let tray = TrayIconBuilder::with_id("bancha")
        .icon(icon(false))
        .icon_as_template(true)
        .tooltip("Bancha")
        .menu(&menu)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "preferences" | "custom" => show_preferences(app),
            "toggle" | "forever" | "hour" | "quit" => {
                let _ = send.send(event.id().as_ref().to_string());
            }
            _ => {}
        })
        .build(app)?;

    // IPC stays off the AppKit thread. Menu and icon setters dispatch back through Tauri.
    let handle = app.handle().clone();
    std::thread::spawn(move || {
        let contents = Tray {
            title,
            toggle,
            forever,
            hour,
            tray,
        };
        let mut previous = None;
        contents.refresh(read_power_details(), &mut previous);
        loop {
            let result = match receive.recv_timeout(std::time::Duration::from_secs(2)) {
                Ok(command) => match command.as_str() {
                    "toggle" => toggle_power_remembered().and_then(|_| read_power_details()),
                    "forever" => set_duration_preference(0),
                    "hour" => set_duration_preference(3600),
                    "quit" => match set_power(false, 0) {
                        Ok(_) => {
                            handle.exit(0);
                            break;
                        }
                        Err(error) => Err(error),
                    },
                    _ => continue,
                },
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => read_power_details(),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            };
            contents.refresh(result, &mut previous);
        }
    });
    Ok(())
}
