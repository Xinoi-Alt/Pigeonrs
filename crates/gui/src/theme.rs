//! Farben der App.
//! Alle Farben stehen nur hier, Ansichten rufen nur die Style-Funktionen auf.
use iced::theme::Palette;
use iced::widget::{button, container};
use iced::{Background, Color, Theme, border};

const BACKGROUND: Color = Color::from_rgb8(0xF5, 0xF6, 0xF8);
const TEXT: Color = Color::from_rgb8(0x1B, 0x22, 0x30);
const PRIMARY: Color = Color::from_rgb8(0x3D, 0x5A, 0x80);
const ACCENT: Color = Color::from_rgb8(0x0F, 0x76, 0x6E);
const WARNING: Color = Color::from_rgb8(0xB4, 0x53, 0x09);
const DANGER: Color = Color::from_rgb8(0xB9, 0x1C, 0x1C);
const LINE: Color = Color::from_rgb8(0xDD, 0xE1, 0xE7);
const SIDEBAR: Color = Color::from_rgb8(0x1F, 0x2A, 0x3A);
const SIDEBAR_HOVER: Color = Color::from_rgb8(0x2B, 0x3A, 0x4F);
const SIDEBAR_TEXT: Color = Color::from_rgb8(0xC9, 0xD2, 0xDE);

/// Eigenes Theme aus der Palette, iced berechnet hellere/dunklere Abstufungen.
pub fn taube() -> Theme {
    Theme::custom(
        "Taube",
        Palette {
            background: BACKGROUND,
            text: TEXT,
            primary: PRIMARY,
            success: ACCENT,
            warning: WARNING,
            danger: DANGER,
        },
    )
}

/// Dunkler Hintergrund der Seitenleiste, Text darin wird weiß.
pub fn sidebar(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SIDEBAR)),
        text_color: Some(Color::WHITE),
        ..container::Style::default()
    }
}

/// Aktiver Eintrag der Seitenleiste.
pub fn nav_active(_theme: &Theme, _status: button::Status) -> button::Style {
    button::Style {
        background: Some(Background::Color(PRIMARY)),
        text_color: Color::WHITE,
        border: border::rounded(8.0),
        ..button::Style::default()
    }
}

/// Inaktiver Eintrag, beim Drüberfahren leicht hervorgehoben.
pub fn nav_inactive(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => Some(Background::Color(SIDEBAR_HOVER)),
        _ => None,
    };
    button::Style {
        background,
        text_color: SIDEBAR_TEXT,
        border: border::rounded(8.0),
        ..button::Style::default()
    }
}

/// Weiße Karte mit hellem Rahmen auf grauem Hintergrund.
pub fn card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::WHITE)),
        border: border::rounded(12.0).color(LINE).width(1.0),
        ..container::Style::default()
    }
}
