//! The colours and sizes from `docs/UI_DESIGN.md`. Change both together.

use std::borrow::Cow;

use gpui_kit::{
    App, Hsla, Pixels,
    component::{Theme, ThemeMode},
    px, rgb, white,
};

pub const FONT: &str = "Roboto";

pub const SIDEBAR_WIDTH: Pixels = px(240.);
pub const TOP_BAR_HEIGHT: Pixels = px(64.);
pub const PLAYER_BAR_HEIGHT: Pixels = px(72.);
/// Pages and the search box share their left edge.
pub const PAGE_MAX_WIDTH: Pixels = px(1400.);
pub const PAGE_PADDING: Pixels = px(48.);
pub const LIST_MAX_WIDTH: Pixels = px(860.);
pub const SEARCH_BOX_WIDTH: Pixels = px(480.);
pub const TRACK_ROW_HEIGHT: Pixels = px(80.);
pub const TRACK_ARTWORK: Pixels = px(56.);
pub const QUEUE_ROW_HEIGHT: Pixels = px(56.);
pub const QUEUE_ARTWORK: Pixels = px(32.);
pub const CARD_WIDTH: Pixels = px(168.);
pub const SONG_COLUMN_WIDTH: Pixels = px(300.);
pub const SONG_ARTWORK: Pixels = px(48.);
pub const HEADER_ARTWORK: Pixels = px(200.);
/// The artwork on the Now Playing page, at most.
pub const LARGE_ARTWORK: Pixels = px(640.);
pub const PLAYER_ARTWORK: Pixels = px(40.);
pub const TAB_HEIGHT: Pixels = px(48.);
pub const RADIUS: Pixels = px(8.);
pub const ARTWORK_RADIUS: Pixels = px(4.);
/// As in GNOME's own apps. Only used where ytmu draws the window's edge.
pub const WINDOW_RADIUS: Pixels = px(15.);

pub const PAGE_TITLE_TEXT: Pixels = px(32.);
pub const DISPLAY_TEXT: Pixels = px(24.);
pub const LYRICS_TEXT: Pixels = px(20.);
pub const LYRICS_LINE_HEIGHT: Pixels = px(28.);
pub const NAVIGATION_TEXT: Pixels = px(16.);
pub const BODY_TEXT: Pixels = px(14.);
pub const CAPTION_TEXT: Pixels = px(12.);

pub fn background() -> Hsla {
    rgb(0x030303).into()
}

pub fn player_bar() -> Hsla {
    rgb(0x212121).into()
}

pub fn text() -> Hsla {
    white()
}

pub fn secondary_text() -> Hsla {
    white().opacity(0.7)
}

/// Lyrics that aren't being sung now.
pub fn faint_text() -> Hsla {
    white().opacity(0.5)
}

pub fn muted_text() -> Hsla {
    rgb(0xaaaaaa).into()
}

/// Rows under the mouse, selected items, and dividers between rows.
pub fn highlight() -> Hsla {
    white().opacity(0.1)
}

/// The search box, and the edge of the sidebar.
pub fn outline() -> Hsla {
    white().opacity(0.15)
}

pub fn brand() -> Hsla {
    rgb(0xff0000).into()
}

pub fn error() -> Hsla {
    rgb(0xff4e45).into()
}

pub fn artwork_overlay() -> Hsla {
    gpui_kit::black().opacity(0.6)
}

/// Prepares GPUI and its components. Call once, before opening a window.
pub fn init(cx: &mut App) {
    gpui_kit::init(cx);
    Theme::change(ThemeMode::Dark, None, cx);
    let theme = Theme::global_mut(cx);
    theme.font_family = FONT.into();
    theme.window_radius = WINDOW_RADIUS;

    let fonts: [&'static [u8]; 3] = [
        include_bytes!("../fonts/Roboto-Regular.ttf"),
        include_bytes!("../fonts/Roboto-Medium.ttf"),
        include_bytes!("../fonts/Roboto-Bold.ttf"),
    ];
    if let Err(error) = cx
        .text_system()
        .add_fonts(fonts.map(Cow::Borrowed).to_vec())
    {
        // Text still appears, in a font the system provides.
        eprintln!("ytmu: could not load the Roboto font: {error:#}");
    }
}
