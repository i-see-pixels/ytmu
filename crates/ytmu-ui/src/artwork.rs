use gpui_kit::{
    AnyElement, IntoElement, ObjectFit, Pixels, StyledImage, assets::IconName, component::Icon,
    div, img, prelude::*,
};
use ytmu_core::Track;

use crate::theme;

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
