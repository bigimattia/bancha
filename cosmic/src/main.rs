use std::time::Duration;

use cosmic::iced::platform_specific::shell::wayland::commands::popup::{destroy_popup, get_popup};
use cosmic::iced::{Limits, Subscription, time, window::Id};
use cosmic::prelude::*;
use cosmic::widget;
use keepawake_core::{Kind, OFF, REQUESTED, State, open_app, read_state, set_enabled};

#[derive(Debug, Clone)]
enum Message {
    Pop,
    Closed(Id),
    Change(usize, bool),
    Refresh,
    OpenApp,
    AppOpened(Result<(), String>),
    Finished(bool, Result<State, String>),
}

#[derive(Default)]
struct Awake {
    core: cosmic::Core,
    popup: Option<Id>,
    active: [u8; 2],
    busy: bool,
    known: bool,
    error: Option<String>,
    action_error: bool,
}

impl Awake {
    fn row<'a>(&'a self, slot: usize, title: &'static str) -> Element<'a, Message> {
        let control = widget::toggler(self.active[slot] != OFF);
        let control = if self.busy || !self.known {
            control
        } else {
            control.on_toggle(move |next| Message::Change(slot, next))
        };
        widget::settings::item(
            if self.active[slot] == REQUESTED {
                if slot == 0 {
                    "Schermo: non confermato"
                } else {
                    "Sospensione: non confermata"
                }
            } else {
                title
            },
            control,
        )
        .into()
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
            .icon_button("weather-clear-symbolic")
            .on_press(Message::Pop)
            .into()
    }

    fn view_window(&self, _: Id) -> Element<'_, Message> {
        let mut content = widget::list_column()
            .add(widget::text("Bancha"))
            .add(self.row(0, "Previeni inattività schermo"))
            .add(self.row(1, "Impedisci sospensione"))
            .add(widget::button::standard("Apri app").on_press(Message::OpenApp));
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
                    return Task::batch([get_popup(settings), call(false, read_state)]);
                }
            }
            Message::Closed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
            Message::Refresh if !self.busy => {
                self.busy = true;
                return call(false, read_state);
            }
            Message::Change(slot, next)
                if !self.busy && self.known && (self.active[slot] != OFF) != next =>
            {
                self.busy = true;
                return call(true, move || {
                    let kind = if slot == 0 { Kind::Idle } else { Kind::Suspend };
                    set_enabled(kind, next)
                });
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
                    Ok((idle, suspend)) => {
                        self.known = true;
                        self.active = [idle, suspend];
                        // Retain errors from user actions until a successful change.
                        if write || !self.action_error {
                            self.error = None;
                            self.action_error = false;
                        }
                    }
                    Err(error) => {
                        if !write {
                            self.known = false;
                            self.active = [OFF; 2];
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

fn call(
    write: bool,
    operation: impl FnOnce() -> Result<State, String> + Send + 'static,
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
