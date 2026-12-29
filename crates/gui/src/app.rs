//! Zustand der App nach Elm-Architektur.
//! Nur update ändert den Zustand, view liest ihn nur.
use std::path::{Path, PathBuf};

use crate::{theme, views};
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
    PickFile,
    FilePicked(Option<PathBuf>),
    PickFolder,
    FolderPicked(Option<PathBuf>),
}

// Gesamter Zustand der App, derive(Default) baut App::default für die main Funktion.
#[derive(Default)]
pub struct App {
    tab: Tab,
    file: Option<PathBuf>,
    target_dir: Option<PathBuf>,
    dialog_open: bool,
}

impl App {
    /// Einzige Stelle, die den Zustand ändert.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::TabSelected(tab) => self.tab = tab,

            // Läuft schon ein Dialog, wird kein zweiter geöffnet.
            Message::PickFile | Message::PickFolder if self.dialog_open => {}
            Message::PickFile => {
                self.dialog_open = true;
                return Task::perform(pick_file(), Message::FilePicked);
            }
            Message::PickFolder => {
                self.dialog_open = true;
                return Task::perform(pick_folder(), Message::FolderPicked);
            }
            // Ergebnis heißt Dialog zu, auch bei None (abgebrochen), dann bleibt die alte Auswahl.
            Message::FilePicked(path) => {
                self.dialog_open = false;
                if let Some(path) = path {
                    self.file = Some(path);
                }
            }
            Message::FolderPicked(path) => {
                self.dialog_open = false;
                if let Some(path) = path {
                    self.target_dir = Some(path);
                }
            }
        }
        Task::none()
    }
    /// Seitenleiste links, aktuelle Ansicht rechts daneben.
    pub fn view(&self) -> Element<'_, Message> {
        let sidebar = container(
            column![
                text("Pigeonrs").size(20),
                self.nav_button("Senden", Tab::Send),
                self.nav_button("Empfangen", Tab::Receive),
                self.nav_button("Geräte", Tab::Devices),
            ]
            .spacing(8),
        )
        .style(theme::sidebar)
        .padding(16)
        .width(200)
        .height(Fill);

        let content = match self.tab {
            Tab::Send => views::send::view(self),
            Tab::Receive => views::receive::view(self),
            Tab::Devices => views::devices::view(),
        };

        row![sidebar, container(content).padding(24).width(Fill)].into()
    }

    /// Eintrag der Seitenleiste, der aktive ist Farbig, die anderen Schlicht.
    fn nav_button(&self, label: &'static str, tab: Tab) -> Element<'_, Message> {
        let style = if self.tab == tab {
            theme::nav_active
        } else {
            theme::nav_inactive
        };
        button(text(label))
            .on_press(Message::TabSelected(tab))
            .style(style)
            .width(Fill)
            .into()
    }

    /// Gewählte Datei zum Lesen für die Ansichten.
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// Gewählter Zielordner für die Ansichten
    pub fn target_dir(&self) -> Option<&Path> {
        self.target_dir.as_deref()
    }

    /// Ist gerade ein Dialog offen, damit die Ansichten den Knopf ausgrauen.
    pub fn dialog_open(&self) -> bool {
        self.dialog_open
    }
}

/// Öffnet den Dateidialog im Hintergrund.
async fn pick_file() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title("Datei zum Senden wählen")
        .pick_file()
        .await
        .map(PathBuf::from)
}

/// Öffnet den Ordnerdialog für den Zielordner.
async fn pick_folder() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title("Zielordner wählen")
        .pick_folder()
        .await
        .map(PathBuf::from)
}

#[cfg(test)]
mod test {
    use super::*;

    // Abgebrochener Dialog behält die alte Datei.
    #[test]
    fn cancelled_dialog_keeps_file() {
        let mut app = App::default();
        let _ = app.update(Message::FilePicked(Some(PathBuf::from("urlaub.zip"))));
        let _ = app.update(Message::FilePicked(None));
        assert_eq!(app.file(), Some(Path::new("urlaub.zip")));
    }
}
