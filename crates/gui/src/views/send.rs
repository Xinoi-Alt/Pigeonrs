//! Ansicht Senden: Datei wählen, Empfänger wählen, senden.
use iced::Element;
use iced::widget::{button, column, text};

use crate::app::Message;
use crate::views::card;

/// Baut die Ansicht Senden, Knöpfe ohne on_press sind ausgegraut.
pub fn view() -> Element<'static, Message> {
    let file = card(
        "Datei",
        column![
            text("Noch keine Datei gewählt"),
            button(text("Datei wählen..."))
        ]
        .spacing(8)
        .into(),
    );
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
