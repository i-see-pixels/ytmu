use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString, assets::AllAssets, component::IconNamed};

/// ytmu's own icons, plus every icon that `gpui-kit` provides.
pub struct Assets;

/// Solid versions, because the ones in `gpui-kit` are outlines.
#[derive(Clone, Copy)]
pub enum SolidIcon {
    Play,
    Pause,
    Previous,
    Next,
}

impl IconNamed for SolidIcon {
    fn path(self) -> SharedString {
        match self {
            Self::Play => "ytmu/play.svg",
            Self::Pause => "ytmu/pause.svg",
            Self::Previous => "ytmu/previous.svg",
            Self::Next => "ytmu/next.svg",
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
            _ => AllAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        AllAssets.list(path)
    }
}
