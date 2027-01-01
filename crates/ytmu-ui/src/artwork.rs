use gpui_kit::{
    AnyElement, Div, IntoElement, ObjectFit, Pixels, StyledImage, assets::IconName,
    component::Icon, div, img, prelude::*,
};
use ytmu_core::{PlaybackState, Track};

use crate::{assets::SolidIcon, spinner::Spinner, theme};

/// A track's square artwork, or a music note if it has none or can't load.
pub fn artwork(track: &Track, size: Pixels) -> impl IntoElement {
    let image = match &track.artwork_url {
        Some(url) => img(url.clone())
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
        _ => Icon::new(SolidIcon::Play).into_any_element(),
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
