//! The menu bar at the top of the screen. macOS only offers Cmd+Q through it.

use gpui_kit::{App, KeyBinding, Menu, MenuItem, actions};

actions!(ytmu, [Quit]);

pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.set_menus([Menu::new("ytmu").items([MenuItem::action("Quit ytmu", Quit)])]);
}
