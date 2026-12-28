//! Ansicht Empfangen: Zielordner wählen und eingehende Anfragen annehmen.
use iced::Element;
use iced::widget::{button, column, text};

use crate::app::{App, Message};
use crate::views::card;

/// Baut die Ansicht Empfangen, Anfragen bleiben leer bis die Engine angebunden ist.
pub fn view(app: &App) -> Element<'_, Message> {
    let chosen = match app.target_dir() {
        Some(path) => text(path.to_string_lossy()),
        None => text("Noch kein Ordner gewählt"),
    };

    let pick = button(text("Ordner wählen ..."));
    let pick = if app.dialog_open() {
        pick
    } else {
        pick.on_press(Message::PickFolder)
    };

    let folder = card("Zielordner", column![chosen, pick].spacing(8).into());
    let requests = card("Anfragen", text("Keine eingehenden Dateien").into());
    column![text("Empfangen").size(24), folder, requests]
        .spacing(16)
        .into()
}
