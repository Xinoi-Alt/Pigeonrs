//! Desktop-App von Pigeonrs mit iced.
mod app;
mod theme;
mod views;

use app::App;

/// Fenster öffnen.
fn main() -> iced::Result {
    iced::application(App::default, App::update, App::view)
        .title("Pigeonrs")
        .window_size(iced::Size::new(960.0, 600.0))
        .centered()
        .theme(theme::taube())
        .run()
}
