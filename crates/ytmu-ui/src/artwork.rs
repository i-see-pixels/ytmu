use gpui_kit::{
    AnyElement, Div, IntoElement, ObjectFit, Pixels, SharedString, StyledImage, assets::IconName,
    component::Icon, div, img, prelude::*, retain_all,
};
use ytmu_core::{PlaybackState, Track};

use crate::{assets::OwnIcon, spinner::Spinner, theme};

/// A track's square artwork.
pub fn artwork(track: &Track, size: Pixels) -> impl IntoElement {
    cover(track.artwork_url.as_deref(), size)
}

/// A track's artwork for when it is the main thing on screen. Until the large
/// image is there, and if it can't load, the small one shows.
pub fn large_artwork(track: &Track, size: Pixels) -> impl IntoElement + use<> {
    let large = track.large_artwork_url.clone().map(|url| {
        // Keeps only this track's image, as large ones need a lot of memory.
        let cache = SharedString::from(format!("large-{}", track.id.as_str()));
        div()
            .absolute()
            .inset_0()
            .image_cache(retain_all(cache))
            .child(
                img(url)
                    .size(size)
                    .rounded(theme::ARTWORK_RADIUS)
                    .object_fit(ObjectFit::Cover),
            )
    });
    div()
        .relative()
        .child(cover(track.artwork_url.as_deref(), size))
        .children(large)
}

/// A square image, or a music note if there is none or it can't load.
pub fn cover(url: Option<&str>, size: Pixels) -> impl IntoElement + use<> {
    let image = match url {
        Some(url) => img(url.to_owned())
            .size(size)
            .rounded(theme::ARTWORK_RADIUS)
            .object_fit(ObjectFit::Cover)
            .with_fallback(placeholder)
            .into_any_element(),
        None => placeholder(),
    };

    div()
        .size(size)
        .flex_none()
        .rounded(theme::ARTWORK_RADIUS)
        .overflow_hidden()
        .bg(theme::highlight())
        .child(image)
}

/// Darkens the artwork behind it, so that an icon on top is easy to see.
pub fn overlay() -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::ARTWORK_RADIUS)
        .bg(theme::artwork_overlay())
}

/// Shows on the current track what it is doing.
pub fn status_icon(state: &PlaybackState) -> AnyElement {
    match state {
        PlaybackState::Resolving | PlaybackState::Buffering => Spinner::row().into_any_element(),
        PlaybackState::Playing => Icon::new(IconName::Volume2).into_any_element(),
        _ => Icon::new(OwnIcon::Play).into_any_element(),
    }
}

fn placeholder() -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(theme::muted_text())
        .child(Icon::new(IconName::Music))
        .into_any_element()
}
