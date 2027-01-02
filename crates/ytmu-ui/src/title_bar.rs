//! Lets the top row of the window be its title bar, on desktops that leave
//! drawing one to the app. GNOME on Wayland does; elsewhere the system adds one
//! above ytmu, and the top row is only a row.

use gpui_kit::{
    AnyElement, App, Decorations, IntoElement, MouseButton, Pixels, TestSupportExt, Window,
    WindowButton,
    component::{Icon, TitleBar},
    div,
    prelude::*,
    px,
};

use crate::{assets::OwnIcon, theme};

// As in GNOME's own apps (libadwaita).
const BUTTON_SIZE: Pixels = px(24.);
const BUTTON_GAP: Pixels = px(13.);
const BUTTON_MARGIN: Pixels = px(12.);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// The top row of the window. Dragging it where nothing else takes the click
/// moves the window.
pub fn title_bar(content: impl IntoElement, window: &Window, cx: &App) -> AnyElement {
    let row = div().relative().size_full().child(content);
    if !draws_title_bar(window) {
        return div()
            .h(theme::TOP_BAR_HEIGHT)
            .flex_none()
            .child(row)
            .into_any_element();
    }

    TitleBar::new()
        .window_controls(false) // They look like those of Windows.
        .h(theme::TOP_BAR_HEIGHT)
        .pl_0()
        .border_b_0()
        .bg(gpui_kit::transparent_black())
        .child(
            row.child(buttons(Side::Left, window, cx))
                .child(buttons(Side::Right, window, cx)),
        )
        .into_any_element()
}

/// How much of the row the window buttons on this side cover.
pub fn buttons_width(side: Side, window: &Window, cx: &App) -> Pixels {
    match shown_buttons(side, window, cx).len() {
        0 => px(0.),
        count => BUTTON_MARGIN * 2. + BUTTON_SIZE * count as f32 + BUTTON_GAP * (count - 1) as f32,
    }
}

fn draws_title_bar(window: &Window) -> bool {
    matches!(window.window_decorations(), Decorations::Client { .. })
}

/// The buttons the user's desktop settings put on this side.
fn shown_buttons(side: Side, window: &Window, cx: &App) -> Vec<WindowButton> {
    if !draws_title_bar(window) {
        return Vec::new();
    }
    let supported = window.window_controls();
    let buttons = match (cx.button_layout(), side) {
        (Some(layout), Side::Left) => layout.left,
        (Some(layout), Side::Right) => layout.right,
        // The desktop doesn't say, so use the most common order.
        (None, Side::Left) => [None; 3],
        (None, Side::Right) => [
            Some(WindowButton::Minimize),
            Some(WindowButton::Maximize),
            Some(WindowButton::Close),
        ],
    };
    buttons
        .into_iter()
        .flatten()
        .filter(|button| match button {
            WindowButton::Minimize => supported.minimize,
            WindowButton::Maximize => supported.maximize,
            WindowButton::Close => true,
        })
        .collect()
}

fn buttons(side: Side, window: &Window, cx: &App) -> impl IntoElement {
    div()
        .absolute()
        .top_0()
        .h_full()
        .map(|group| match side {
            Side::Left => group.left(BUTTON_MARGIN),
            Side::Right => group.right(BUTTON_MARGIN),
        })
        .flex()
        .items_center()
        .gap(BUTTON_GAP)
        // GNOME fades the buttons of windows in the background.
        .when(!window.is_window_active(), |group| group.opacity(0.5))
        .children(
            shown_buttons(side, window, cx)
                .into_iter()
                .map(|kind| button(kind, window)),
        )
}

fn button(kind: WindowButton, window: &Window) -> impl IntoElement {
    let (id, label, icon) = match kind {
        WindowButton::Minimize => ("minimize", "Minimize", OwnIcon::WindowMinimize),
        WindowButton::Maximize if window.is_maximized() => {
            ("maximize", "Restore", OwnIcon::WindowRestore)
        }
        WindowButton::Maximize => ("maximize", "Maximize", OwnIcon::WindowMaximize),
        WindowButton::Close => ("close", "Close", OwnIcon::WindowClose),
    };

    div()
        .id(id)
        .role(gpui_kit::Role::Button)
        .aria_label(label)
        .size(BUTTON_SIZE)
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(theme::text().opacity(0.1))
        .hover(|button| button.bg(theme::text().opacity(0.15)))
        .active(|button| button.bg(theme::text().opacity(0.3)))
        // Otherwise the title bar would start moving the window.
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            match kind {
                WindowButton::Minimize => window.minimize_window(),
                WindowButton::Maximize => window.zoom_window(),
                WindowButton::Close => window.remove_window(),
            }
        })
        .test_support()
        .child(Icon::new(icon).size(px(16.)))
}
