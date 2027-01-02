//! The buttons at the right of the player bar, as commands: values that know
//! what a button looks like and what it does. The bar only draws and runs them.

use gpui_kit::{App, Context, SharedString, assets::IconName, component::IconNamed};
use ytmu_core::Repeat;

use crate::{PlayerBar, assets::OwnIcon, player_bar::ToggleNowPlaying};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarCommand {
    ToggleMute,
    ChangeRepeat,
    ToggleShuffle,
    ToggleNowPlaying,
}

/// How the button for a command looks at the moment.
pub struct Look {
    pub icon: SharedString,
    pub label: &'static str,
    /// Buttons that are off are muted.
    pub is_on: bool,
    pub is_enabled: bool,
}

impl BarCommand {
    pub fn id(self) -> &'static str {
        match self {
            Self::ToggleMute => "mute",
            Self::ChangeRepeat => "repeat",
            Self::ToggleShuffle => "shuffle",
            Self::ToggleNowPlaying => "now-playing-button",
        }
    }

    pub fn look(self, bar: &PlayerBar, cx: &App) -> Look {
        let player = bar.player().read(cx);
        let (icon, label, is_on) = match self {
            Self::ToggleMute => match player.volume().percent() {
                0 => (IconName::VolumeOff.path(), "Unmute", false),
                1..50 => (IconName::Volume1.path(), "Mute", true),
                _ => (IconName::Volume2.path(), "Mute", true),
            },
            Self::ChangeRepeat => match player.queue().repeat() {
                Repeat::Off => (IconName::Repeat.path(), "Repeat off", false),
                Repeat::All => (IconName::Repeat.path(), "Repeat all", true),
                Repeat::One => (IconName::Repeat1.path(), "Repeat one", true),
            },
            Self::ToggleShuffle => match player.queue().is_shuffled() {
                true => (IconName::Shuffle.path(), "Shuffle on", true),
                false => (IconName::Shuffle.path(), "Shuffle off", false),
            },
            // The arrow's direction shows whether the page is open. Muted, it
            // would look as if it couldn't be clicked.
            Self::ToggleNowPlaying => match bar.is_expanded() {
                true => (OwnIcon::ArrowDown.path(), "Close player page", true),
                false => (OwnIcon::ArrowUp.path(), "Open player page", true),
            },
        };
        let has_track = player.playback().track().is_some();

        Look {
            icon,
            label,
            is_on,
            is_enabled: self != Self::ToggleNowPlaying || has_track,
        }
    }

    pub fn run(self, bar: &PlayerBar, cx: &mut Context<PlayerBar>) {
        let player = bar.player().clone();
        match self {
            Self::ToggleMute => player.update(cx, |player, cx| player.toggle_mute(cx)),
            Self::ChangeRepeat => player.update(cx, |player, cx| player.change_repeat(cx)),
            Self::ToggleShuffle => player.update(cx, |player, cx| player.toggle_shuffle(cx)),
            Self::ToggleNowPlaying => cx.emit(ToggleNowPlaying),
        }
    }
}
