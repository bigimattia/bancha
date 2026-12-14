use std::time::Duration;

use cosmic::iced::platform_specific::shell::wayland::commands::popup::{destroy_popup, get_popup};
use cosmic::iced::{Limits, Subscription, time, window::Id};
use cosmic::prelude::*;
use cosmic::widget;
use keepawake_core::{DEFAULT_POWER_SECONDS, OFF, PowerDetails, REQUESTED, open_app, read_power_details, set_power};

#[derive(Debug, Clone)]
enum Message {
    Pop,
    Closed(Id),
    Toggle(bool),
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
    known: bool,
    error: Option<String>,
    action_error: bool,
}

impl Awake {
    fn status(&self) -> String {
        if !self.known || self.power.0 == OFF {
            return "PC attivo".into();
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
                ..Self::default()
            },
            Task::none(),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        self.core
            .applet
            .icon_button_from_handle(widget::icon::from_raster_bytes(
                include_bytes!("../../packaging/io.github.bigimattia.Bancha.png").as_slice(),
            ))
            .on_press(Message::Pop)
            .into()
    }

    fn view_window(&self, _: Id) -> Element<'_, Message> {
        let content = widget::list_column().add(widget::text("Bancha"));
        let mut content = match self.page {
            Page::Main => {
                let toggle = widget::toggler(self.known && self.power.0 != OFF);
                let toggle = if self.busy || !self.known {
                    toggle
                } else {
                    toggle.on_toggle(Message::Toggle)
                };
                content
                    .add(widget::settings::item(self.status(), toggle))
                    .add(widget::button::standard("Apri app").on_press(Message::OpenApp))
            }
            Page::Duration => {
                let previous = self.power.4;
                let mark = |seconds, label: &str| {
                    if previous == seconds { format!("✓ {label}") } else { label.to_owned() }
                };
                let mut options = content
                    .add(widget::text("Per quanto tempo?"))
                    .add(widget::button::standard(mark(DEFAULT_POWER_SECONDS, "1 ora"))
                        .on_press(Message::Duration(DEFAULT_POWER_SECONDS)))
                    .add(widget::button::standard(mark(0, "Senza scadenza"))
                        .on_press(Message::Duration(0)));
                if previous != 0 && previous != DEFAULT_POWER_SECONDS {
                    options = options.add(
                        widget::button::standard(format!("✓ Personalizzata: {}", duration_label(previous)))
                            .on_press(Message::Duration(previous)),
                    );
                }
                options
                    .add(widget::button::standard("Personalizza…").on_press(Message::Custom))
                    .add(widget::button::standard("Annulla").on_press(Message::Back))
            }
            Page::Custom => {
                let enabled = self.custom_seconds().is_some() && self.known && !self.busy;
                let apply = widget::button::standard("Attiva");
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
        if self.popup.is_some() {
            time::every(Duration::from_secs(1)).map(|_| Message::Refresh)
        } else {
            Subscription::none()
        }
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
                    self.known = false;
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
            Message::Toggle(true) if !self.busy && self.known && self.power.0 == OFF => {
                self.page = Page::Duration;
            }
            Message::Toggle(false) if !self.busy && self.known && self.power.0 != OFF => {
                self.busy = true;
                return call(true, || set_power_and_read(false, 0));
            }
            Message::Duration(seconds) if !self.busy && self.known => {
                self.page = Page::Main;
                self.busy = true;
                return call(true, move || set_power_and_read(true, seconds));
            }
            Message::Custom => {
                let previous = self.power.4;
                let minutes = if previous == 0 { 60 } else { previous.div_ceil(60) };
                self.minutes = minutes.to_string();
                self.page = Page::Custom;
            }
            Message::Minutes(value) => self.minutes = value,
            Message::ApplyCustom if !self.busy && self.known => {
                if let Some(seconds) = self.custom_seconds() {
                    self.page = Page::Main;
                    self.busy = true;
                    return call(true, move || set_power_and_read(true, seconds));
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

fn set_power_and_read(enabled: bool, seconds: u64) -> Result<PowerDetails, String> {
    set_power(enabled, seconds)?;
    read_power_details()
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
