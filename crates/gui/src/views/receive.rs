//! Ansicht Empfangen: Zielordner wählen und eingehende Anfragen annehmen.
use iced::Element;
use iced::widget::{button, column, text};

use crate::app::Message;
use crate::views::card;

/// Baut die Ansicht Empfangen, Anfragen bleiben leer bis die Engine angebunden ist.
pub fn view() -> Element<'static, Message> {
    let folder = card(
        "Zielordner",
        column![
            text("Noch kein Ordner gewählt"),
            button(text("Ordner wählen..."))
        ]
        .spacing(8)
        .into(),
    );
    let requests = card("Anfragen", text("Keine eingehenden Dateien").into());
    column![text("Empfangen").size(24), folder, requests]
        .spacing(16)
        .into()
}
