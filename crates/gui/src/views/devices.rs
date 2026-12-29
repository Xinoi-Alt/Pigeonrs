//! Ansicht Geräte: gefundene Geräte im LAN koppeln.
use iced::Element;
use iced::widget::{column, text};

use crate::app::Message;
use crate::views::card;

/// Baut die Ansicht Geräte, die Liste bleibt vorerst leer.
pub fn view() -> Element<'static, Message> {
    let found = card(
        "Im Netz gefunden",
        text("Noch keine Geräte gefunden").into(),
    );

    column![text("Geräte").size(24), found].spacing(16).into()
}
