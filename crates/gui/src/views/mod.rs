//! Ansichten der App, eine Datei pro Ansicht.
//! Jede Ansicht liest nur und gibt ein Element zurück, ändern darf nur App::update.
pub mod devices;
pub mod receive;
pub mod send;

use iced::widget::{column, container, text};
use iced::{Element, Fill};

use crate::app::Message;

/// Kasten mit Überschrift und Rahmen, damit alle Ansichten gleich aussehen.
pub fn card<'a>(title: &'a str, content: Element<'a, Message>) -> Element<'a, Message> {
    container(column![text(title).size(16), content].spacing(8))
        .style(container::bordered_box)
        .padding(16)
        .width(Fill)
        .into()
}
