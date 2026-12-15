use keepawake_core::{
    read_power_details, release_for_exit, restore_power, set_duration_preference, toggle_power_remembered,
    PowerDetails,
};
use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Manager, PhysicalPosition, Position, Size, WindowEvent, Wry,
};

// The tea bowl, leaf and saucer follow the Linux Bancha mark. Keep the
// status item a template so macOS chooses the contrast for the menu bar.
const ICON_SIZE: usize = 36;

fn oval(x: f32, y: f32, rx: f32, ry: f32) -> bool {
    (x / rx).powi(2) + (y / ry).powi(2) <= 1.0
}

fn silhouette(x: f32, y: f32, active: bool) -> bool {
    let cx = x - 64.0;
    let rim = oval(cx, y - 54.0, 27.0, 7.0) && !oval(cx, y - 54.0, 20.0, 3.1);
    let taper = |y: f32| 28.0 - 0.15 * (y - 54.0);
    let bowl = (54.0..=88.0).contains(&y) && cx.abs() <= taper(y)
        || y > 88.0 && oval(cx, y - 88.0, taper(88.0), 12.0);
    let hollow = (55.0..=86.0).contains(&y) && cx.abs() <= taper(y) - 5.0
        || y > 86.0 && oval(cx, y - 86.0, taper(86.0) - 5.0, 9.0);
    let lx = x - 66.0;
    let ly = y - 32.0;
    let leaf = oval((lx - ly) * 0.7071, (lx + ly) * 0.7071, 13.0, 5.8);
    let saucer = oval((cx.abs() - 26.0).max(0.0), y - 108.0, 2.4, 2.4);
    rim || (bowl && (active || !hollow)) || leaf || saucer
}

fn icon(active: bool) -> Image<'static> {
    let mut rgba = Vec::with_capacity(ICON_SIZE * ICON_SIZE * 4);
    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let mut covered = 0u16;
            for dy in 0..4 {
                for dx in 0..4 {
                    let coord = |pixel, sub| {
                        (pixel as f32 + (sub as f32 + 0.5) / 4.0) * 104.0 / ICON_SIZE as f32
                    };
                    covered +=
                        u16::from(silhouette(coord(x, dx) + 12.0, coord(y, dy) + 12.0, active));
                }
            }
            rgba.extend([0, 0, 0, ((covered * 255 + 8) / 16) as u8]);
        }
    }
    Image::new_owned(rgba, ICON_SIZE as u32, ICON_SIZE as u32)
}

struct Tray {
    title: MenuItem<Wry>,
    forever: CheckMenuItem<Wry>,
    hour: CheckMenuItem<Wry>,
    custom: CheckMenuItem<Wry>,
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
                let _ = self.forever.set_checked(duration == 0);
                let _ = self.hour.set_checked(duration == 3600);
                let is_custom = duration > 0 && duration != 3600;
                let _ = self.custom.set_checked(is_custom);
                let custom_label = if is_custom {
                    format!("Personalizzata: {} min…", duration.div_ceil(60))
                } else {
                    "Personalizza…".into()
                };
                let _ = self.custom.set_text(custom_label);
                if *previous != Some(active) {
                    let _ = self.tray.set_icon_templated(Some(icon(active)));
                    let _ = self.tray.set_tooltip(Some(if active {
                        "Bancha: attivo · clic per disattivare"
                    } else {
                        "Bancha: non attivo · clic per attivare"
                    }));
                    *previous = Some(active);
                }
            }
            Err(error) => {
                let _ = self.title.set_text(format!("Bancha: {error}"));
                let _ = self.forever.set_checked(false);
                let _ = self.hour.set_checked(false);
                let _ = self.custom.set_checked(false);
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

fn show_duration_popup(app: &AppHandle) {
    let Some(window) = app.get_webview_window("duration-popup") else {
        return;
    };
    if let Some(rect) = app.tray_by_id("bancha").and_then(|tray| tray.rect().ok().flatten()) {
        // The tray backend reports a physical rectangle, including on Retina screens.
        if let (Position::Physical(point), Size::Physical(icon)) = (rect.position, rect.size) {
            if let Ok(Some(monitor)) = window.monitor_from_point(f64::from(point.x), f64::from(point.y)) {
                let scale = monitor.scale_factor();
                let width = (308.0 * scale).round() as i32;
                let origin = monitor.position().x;
                let margin = (6.0 * scale).round() as i32;
                let right = (origin + monitor.size().width as i32 - width - margin).max(origin + margin);
                let x = (point.x + icon.width as i32 / 2 - width / 2).clamp(origin + margin, right);
                let y = point.y + icon.height as i32 + margin;
                let _ = window.set_position(PhysicalPosition::new(x, y));
            }
        }
    }
    let _ = window.show();
    let _ = window.set_focus();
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
    if let Some(popup) = app.get_webview_window("duration-popup") {
        let dismiss = popup.clone();
        popup.on_window_event(move |event| match event {
            WindowEvent::Focused(false) => { let _ = dismiss.hide(); }
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = dismiss.hide();
            }
            _ => {}
        });
    }
    let title = MenuItem::with_id(app, "status", "Connessione a Bancha…", false, None::<&str>)?;
    let forever = CheckMenuItem::with_id(app, "forever", "Per sempre", true, false, None::<&str>)?;
    let hour = CheckMenuItem::with_id(app, "hour", "1 ora", true, false, None::<&str>)?;
    let custom = CheckMenuItem::with_id(app, "custom", "Personalizza…", true, false, None::<&str>)?;
    let durations =
        Submenu::with_items(app, "Durata predefinita", true, &[&forever, &hour, &custom])?;
    let preferences = MenuItem::with_id(app, "preferences", "Preferenze…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Esci da Bancha", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&title, &durations, &sep, &preferences, &quit])?;
    let (send, receive) = std::sync::mpsc::channel::<String>();
    let click = send.clone();
    let tray = TrayIconBuilder::with_id("bancha")
        .icon_templated(icon(false))
        .tooltip("Bancha")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(move |_, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = click.send("toggle".into());
            }
        })
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "preferences" => show_preferences(app),
            "custom" => show_duration_popup(app),
            "forever" | "hour" | "quit" => {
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
            forever,
            hour,
            custom,
            tray,
        };
        let mut previous = None;
        let first = match keepawake_core::restore_preference_enabled() {
            Ok(true) => restore_power(),
            _ => read_power_details(),
        };
        contents.refresh(first, &mut previous);
        loop {
            let result = match receive.recv_timeout(std::time::Duration::from_secs(2)) {
                Ok(command) => match command.as_str() {
                    "toggle" => toggle_power_remembered().and_then(|_| read_power_details()),
                    "forever" => set_duration_preference(0),
                    "hour" => set_duration_preference(3600),
                    "quit" => match release_for_exit() {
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
