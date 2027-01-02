//! What the pages have in common.

use gpui_kit::{
    AnyElement, App, ClickEvent, Div, Hsla, IntoElement, SharedString, TestSupportExt, Window,
    component::button::{Button, ButtonVariants},
    div,
    prelude::*,
    px,
};

use crate::{spinner::Spinner, theme};

/// Something that takes a while to load.
pub enum Load<T> {
    Waiting,
    Ready(T),
    Failed(String),
}

/// The column that a page's content is in, which lines up with the search box.
pub fn column() -> Div {
    div().w_full().max_w(theme::PAGE_MAX_WIDTH).mx_auto()
}

pub fn heading(text: impl Into<SharedString>) -> Div {
    use gpui_kit::component::StyledExt;
    div()
        .text_size(theme::DISPLAY_TEXT)
        .line_height(px(32.))
        .font_bold()
        .child(text.into())
}

pub fn loading() -> AnyElement {
    centered(Spinner::page())
}

pub fn message(text: impl Into<SharedString>, color: Hsla) -> AnyElement {
    centered(message_text(text, color))
}

pub fn failure(
    reason: &str,
    retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    centered(
        div()
            .id("load-error")
            .test_support()
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .child(message_text(reason.to_owned(), theme::error()))
            .child(
                Button::new("try-again")
                    .primary()
                    .label("Try again")
                    .on_click(retry),
            ),
    )
}

fn message_text(text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .max_w(px(480.))
        .text_center()
        .text_color(color)
        .child(text.into())
}

fn centered(content: impl IntoElement) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(content)
        .into_any_element()
}
