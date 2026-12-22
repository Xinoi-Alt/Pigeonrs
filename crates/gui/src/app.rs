//! Zustand der App nach Elm-Architektur.
//! Nur update ändert den Zustand, view liest ihn nur.
use crate::views;
use iced::widget::{button, column, container, row, text};
use iced::{Element, Fill, Task};

// Die drei Ansichten der Seitenleiste, Default ist Senden.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Tab {
    #[default]
    Send,
    Receive,
    Devices,
}

// Alles, was in der App passieren kann.
#[derive(Debug, Clone)]
pub enum Message {
    TabSelected(Tab),
}

// Gesamter Zustand der App, derive(Default) baut App::default für die main Funktion.
#[derive(Default)]
pub struct App {
    tab: Tab,
}

impl App {
    /// Einzige Stelle, die den Zustand ändert.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::TabSelected(tab) => self.tab = tab,
        }
        Task::none()
    }
    /// Seitenleiste links, aktuelle Ansicht rechts daneben.
    pub fn view(&self) -> Element<'_, Message> {
        let sidebar = column![
            text("Pigeonrs").size(20),
            self.nav_button("Senden", Tab::Send),
            self.nav_button("Empfangen", Tab::Receive),
            self.nav_button("Geräte", Tab::Devices),
        ]
        .spacing(8)
        .padding(16)
        .width(200)
        .height(Fill);

        let content = match self.tab {
            Tab::Send => views::send::view(),
            Tab::Receive => views::receive::view(),
            Tab::Devices => views::devices::view(),
        };

        row![sidebar, container(content).padding(24).width(Fill)].into()
    }

    fn nav_button(&self, label: &'static str, tab: Tab) -> Element<'_, Message> {
        let style = if self.tab == tab {
            button::primary
        } else {
            button::text
        };
        button(text(label))
            .on_press(Message::TabSelected(tab))
            .style(style)
            .width(Fill)
            .into()
    }
}
