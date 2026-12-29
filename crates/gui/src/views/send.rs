//! Ansicht Senden: Datei wählen, Empfänger wählen, senden.
use iced::Element;
use iced::widget::{button, column, text};

use crate::app::{App, Message};
use crate::views::card;

/// Baut die Ansicht Senden, Datei wählen ist aktiv, Knöpfe ohne on_press sind ausgegraut.
pub fn view(app: &App) -> Element<'_, Message> {
    let chosen = match app.file() {
        Some(path) => text(path.to_string_lossy()),
        None => text("Noch keine Datei gewählt"),
    };

    let pick = button(text("Datei wählen ..."));
    let pick = if app.dialog_open() {
        pick
    } else {
        pick.on_press(Message::PickFile)
    };

    let file = card("Datei", column![chosen, pick].spacing(8).into());
    let recipient = card(
        "Empfänger",
        text("Geräte erscheinen hier, sobald die Suche läuft").into(),
    );
    column![
        text("Senden").size(24),
        file,
        recipient,
        button(text("Senden"))
    ]
    .spacing(16)
    .into()
}
