use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString, assets::AllAssets, component::IconNamed};

/// ytmu's own icons, plus every icon that `gpui-kit` provides.
pub struct Assets;

/// Player buttons are solid here, where the ones in `gpui-kit` are outlines. The
/// window buttons look like GNOME's.
#[derive(Clone, Copy)]
pub enum OwnIcon {
    Play,
    Pause,
    Previous,
    Next,
    ArrowUp,
    ArrowDown,
    WindowMinimize,
    WindowMaximize,
    WindowRestore,
    WindowClose,
}

impl IconNamed for OwnIcon {
    fn path(self) -> SharedString {
        match self {
            Self::Play => "ytmu/play.svg",
            Self::Pause => "ytmu/pause.svg",
            Self::Previous => "ytmu/previous.svg",
            Self::Next => "ytmu/next.svg",
            Self::ArrowUp => "ytmu/arrow-up.svg",
            Self::ArrowDown => "ytmu/arrow-down.svg",
            Self::WindowMinimize => "ytmu/window-minimize.svg",
            Self::WindowMaximize => "ytmu/window-maximize.svg",
            Self::WindowRestore => "ytmu/window-restore.svg",
            Self::WindowClose => "ytmu/window-close.svg",
        }
        .into()
    }
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            "ytmu/play.svg" => Ok(Some(include_bytes!("../icons/play.svg").into())),
            "ytmu/pause.svg" => Ok(Some(include_bytes!("../icons/pause.svg").into())),
            "ytmu/previous.svg" => Ok(Some(include_bytes!("../icons/previous.svg").into())),
            "ytmu/next.svg" => Ok(Some(include_bytes!("../icons/next.svg").into())),
            "ytmu/arrow-up.svg" => Ok(Some(include_bytes!("../icons/arrow-up.svg").into())),
            "ytmu/arrow-down.svg" => Ok(Some(include_bytes!("../icons/arrow-down.svg").into())),
            "ytmu/window-minimize.svg" => {
                Ok(Some(include_bytes!("../icons/window-minimize.svg").into()))
            }
            "ytmu/window-maximize.svg" => {
                Ok(Some(include_bytes!("../icons/window-maximize.svg").into()))
            }
            "ytmu/window-restore.svg" => {
                Ok(Some(include_bytes!("../icons/window-restore.svg").into()))
            }
            "ytmu/window-close.svg" => Ok(Some(include_bytes!("../icons/window-close.svg").into())),
            _ => AllAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        AllAssets.list(path)
    }
}
