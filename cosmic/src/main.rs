use std::time::Duration;

use cosmic::iced::platform_specific::shell::wayland::commands::popup::{destroy_popup, get_popup};
use cosmic::iced::{time, window::Id, Limits, Subscription};
use cosmic::prelude::*;
use cosmic::widget;
use keepawake_core::{
    open_app, read_power_details, set_duration_preference, toggle_power_remembered, PowerDetails,
    OFF, REQUESTED,
};

#[derive(Debug, Clone)]
enum Message {
    Pop,
    Closed(Id),
    Toggle,
    Durations,
    Duration(u64),
    Custom,
    Minutes(String),
    ApplyCustom,
    Back,
    Refresh,
    OpenApp,
    AppOpened(Result<(), String>),
    Finished(bool, Result<PowerDetails, String>),
}

#[derive(Default)]
enum Page {
    #[default]
    Main,
    Duration,
    Custom,
}

#[derive(Default)]
struct Awake {
    core: cosmic::Core,
    popup: Option<Id>,
    power: PowerDetails,
    page: Page,
    minutes: String,
    busy: bool,
    pending_toggle: bool,
    known: bool,
    error: Option<String>,
    action_error: bool,
}

impl Awake {
    fn status(&self) -> String {
        if !self.known {
            return "Stato non disponibile".into();
        }
        if self.power.0 == OFF {
            return "PC attivo · no".into();
        }
        let duration = if self.power.3 == 0 {
            "senza scadenza".into()
        } else {
            let minutes = self.power.3.div_ceil(60);
            match (minutes / 60, minutes % 60) {
                (0, m) => format!("{m} min"),
                (h, 0) => format!("{h} h"),
                (h, m) => format!("{h} h {m} min"),
            }
        };
        if self.power.0 == REQUESTED {
            format!("PC attivo · non confermato ({duration})")
        } else {
            format!("PC attivo · {duration}")
        }
    }

    fn custom_seconds(&self) -> Option<u64> {
        self.minutes
            .trim()
            .parse::<u64>()
            .ok()
            .filter(|&minutes| (1..=keepawake_core::MAX_POWER_SECONDS / 60).contains(&minutes))
            .and_then(|minutes| minutes.checked_mul(60))
    }
}

impl cosmic::Application for Awake {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "io.github.bigimattia.Bancha.Applet";

    fn core(&self) -> &cosmic::Core {
        &self.core
    }
    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    fn init(core: cosmic::Core, _: ()) -> (Self, Task<cosmic::Action<Message>>) {
        (
            Self {
                core,
                busy: true,
                ..Self::default()
            },
            call(false, read_power_details),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        let icon = self
            .core
            .applet
            .icon_button_from_handle(widget::icon::from_raster_bytes(
                include_bytes!("../../packaging/io.github.bigimattia.Bancha.png").as_slice(),
            ))
            .on_press(Message::Toggle);
        let icon = if self.known && self.power.0 != OFF {
            icon.class(cosmic::theme::Button::Suggested)
        } else {
            icon
        };
        cosmic::iced::widget::mouse_area(icon)
            .on_right_press(Message::Pop)
            .into()
    }

    fn view_window(&self, _: Id) -> Element<'_, Message> {
        let content = widget::list_column().add(widget::text("Bancha"));
        let mut content = match self.page {
            Page::Main => content
                .add(widget::text(self.status()))
                .add(widget::button::standard("Durata predefinita…").on_press(Message::Durations))
                .add(widget::button::standard("Preferenze…").on_press(Message::OpenApp)),
            Page::Duration => {
                let previous = self.power.4;
                let mark = |seconds, label: &str| {
                    if previous == seconds {
                        format!("✓ {label}")
                    } else {
                        label.to_owned()
                    }
                };
                let mut options = content
                    .add(widget::text("Durata alla prossima attivazione"))
                    .add(
                        widget::button::standard(mark(3600, "1 ora"))
                            .on_press(Message::Duration(3600)),
                    )
                    .add(
                        widget::button::standard(mark(0, "Senza scadenza"))
                            .on_press(Message::Duration(0)),
                    );
                if previous != 0 && previous != 3600 {
                    options = options.add(
                        widget::button::standard(format!(
                            "✓ Personalizzata: {}",
                            duration_label(previous)
                        ))
                        .on_press(Message::Duration(previous)),
                    );
                }
                options
                    .add(widget::button::standard("Personalizza…").on_press(Message::Custom))
                    .add(widget::button::standard("Annulla").on_press(Message::Back))
            }
            Page::Custom => {
                let enabled = self.custom_seconds().is_some() && self.known && !self.busy;
                let apply = widget::button::standard("Salva durata");
                let apply = if enabled {
                    apply.on_press(Message::ApplyCustom)
                } else {
                    apply
                };
                content
                    .add(widget::text("Durata in minuti"))
                    .add(widget::text_input("Es. 90", &self.minutes).on_input(Message::Minutes))
                    .add(apply)
                    .add(widget::button::standard("Indietro").on_press(Message::Back))
            }
        };
        if let Some(error) = &self.error {
            content = content.add(widget::text(error));
        }
        self.core.applet.popup_container(content).into()
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::Closed(id))
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }

    fn subscription(&self) -> Subscription<Message> {
        time::every(Duration::from_secs(2)).map(|_| Message::Refresh)
    }

    fn update(&mut self, message: Message) -> Task<cosmic::Action<Message>> {
        match message {
            Message::Pop => {
                self.page = Page::Main;
                if let Some(id) = self.popup.take() {
                    return destroy_popup(id);
                }
                if let Some(parent) = self.core.main_window_id() {
                    let id = Id::unique();
                    let mut settings = self
                        .core
                        .applet
                        .get_popup_settings(parent, id, None, None, None);
                    settings.positioner.size_limits =
                        Limits::NONE.min_width(310.0).max_width(420.0);
                    self.popup = Some(id);
                    if self.busy {
                        return get_popup(settings);
                    }
                    self.busy = true;
                    return Task::batch([get_popup(settings), call(false, read_power_details)]);
                }
            }
            Message::Closed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
            Message::Refresh if !self.busy && matches!(self.page, Page::Main) => {
                self.busy = true;
                return call(false, read_power_details);
            }
            Message::Toggle => {
                if self.busy {
                    self.pending_toggle = !self.pending_toggle;
                    return Task::none();
                }
                self.busy = true;
                return call(true, || {
                    toggle_power_remembered()?;
                    read_power_details()
                });
            }
            Message::Durations => self.page = Page::Duration,
            Message::Duration(seconds) if !self.busy && self.known => {
                self.page = Page::Main;
                self.busy = true;
                return call(true, move || set_duration_preference(seconds));
            }
            Message::Custom => {
                let previous = self.power.4;
                let minutes = if previous == 0 {
                    60
                } else {
                    previous.div_ceil(60)
                };
                self.minutes = minutes.to_string();
                self.page = Page::Custom;
            }
            Message::Minutes(value) => self.minutes = value,
            Message::ApplyCustom if !self.busy && self.known => {
                if let Some(seconds) = self.custom_seconds() {
                    self.page = Page::Main;
                    self.busy = true;
                    return call(true, move || set_duration_preference(seconds));
                }
            }
            Message::Back => {
                self.page = match self.page {
                    Page::Custom => Page::Duration,
                    _ => Page::Main,
                };
            }
            Message::OpenApp => {
                return Task::perform(
                    async {
                        tokio::task::spawn_blocking(open_app)
                            .await
                            .map_err(|error| error.to_string())
                            .and_then(|result| result)
                    },
                    |result| cosmic::Action::App(Message::AppOpened(result)),
                );
            }
            Message::AppOpened(result) => {
                self.error = result.err();
                self.action_error = self.error.is_some();
            }
            Message::Finished(write, result) => {
                self.busy = false;
                match result {
                    Ok(power) => {
                        self.known = true;
                        self.power = power;
                        // Retain errors from user actions until a successful change.
                        if write || !self.action_error {
                            self.error = None;
                            self.action_error = false;
                        }
                    }
                    Err(error) => {
                        if !write {
                            self.known = false;
                            self.power = PowerDetails::default();
                        }
                        self.error = Some(error);
                        self.action_error = write;
                    }
                }
                if std::mem::take(&mut self.pending_toggle) {
                    return self.update(Message::Toggle);
                }
            }
            _ => {}
        }
        Task::none()
    }
}

fn duration_label(seconds: u64) -> String {
    let (minutes, rest) = (seconds / 60, seconds % 60);
    match (minutes, rest) {
        (0, _) => format!("{rest} s"),
        (_, 0) => format!("{minutes} min"),
        _ => format!("{minutes} min {rest} s"),
    }
}

fn call(
    write: bool,
    operation: impl FnOnce() -> Result<PowerDetails, String> + Send + 'static,
) -> Task<cosmic::Action<Message>> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(operation)
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result)
        },
        move |result| cosmic::Action::App(Message::Finished(write, result)),
    )
}

fn main() -> cosmic::iced::Result {
    cosmic::applet::run::<Awake>(())
}
