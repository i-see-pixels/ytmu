use gpui_kit::{
    AnyElement, Context, Entity, IntoElement, Render, Role, ScrollHandle, Subscription,
    TestSupportExt, Window, component::StyledExt, div, prelude::*, retain_all,
};
use ytmu_core::{PlaybackState, Track};

use crate::{
    PlayerModel,
    artwork::{artwork, overlay, status_icon},
    format::{describe, format_time},
    theme,
};

/// The queue: what has played, what is playing, and what comes next. Clicking
/// a track jumps to it.
pub struct QueuePanel {
    player: Entity<PlayerModel>,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

impl QueuePanel {
    pub fn new(player: Entity<PlayerModel>, cx: &mut Context<Self>) -> Self {
        let scroll = ScrollHandle::new();
        let queue = player.read(cx).queue();
        // The heading above the recommended tracks counts as an item too.
        let heading = usize::from(queue.current_index() >= queue.recommended_index());
        scroll.scroll_to_item(queue.current_index() + heading);

        Self {
            _subscription: cx.observe(&player, |_, _, cx| cx.notify()),
            player,
            scroll,
        }
    }

    fn row(
        &self,
        index: usize,
        track: &Track,
        current: Option<&PlaybackState>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .id(("queued", index))
            .role(Role::Button)
            .aria_label(format!("{}, {}", track.title, describe(track)))
            .tab_index(0)
            .focus_visible(|row| row.bg(theme::highlight()))
            .test_support()
            .h(theme::QUEUE_ROW_HEIGHT)
            .flex_none()
            .px_2()
            .flex()
            .items_center()
            .gap_4()
            .border_b_1()
            .border_color(theme::highlight())
            .cursor_pointer()
            .hover(|row| row.bg(theme::highlight()))
            .when(current.is_some(), |row| row.bg(theme::highlight()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.player
                    .update(cx, |player, cx| player.play_from_queue(index, cx));
            }))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(artwork(track, theme::QUEUE_ARTWORK))
                    .children(current.map(|state| overlay().child(status_icon(state)))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_medium().child(track.title.clone()))
                    .child(
                        div()
                            .truncate()
                            .text_color(theme::secondary_text())
                            .child(track.artist.clone()),
                    ),
            )
            .children(track.duration.map(|duration| {
                div()
                    .text_color(theme::secondary_text())
                    .child(format_time(duration))
            }))
    }
}

fn similar_heading() -> AnyElement {
    div()
        .flex_none()
        .pt_6()
        .pb_2()
        .text_color(theme::secondary_text())
        .child("Similar songs")
        .into_any_element()
}

impl Render for QueuePanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.player.read(cx);
        let queue = player.queue();
        let current = queue.current_index();
        let recommended = queue.recommended_index();
        let state = player.playback().state().clone();
        // Copied, because creating the rows needs `cx` too.
        let tracks = queue.tracks().to_vec();

        div()
            .id("queue-panel")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .px_4()
            .bg(theme::background())
            .border_l_1()
            .border_color(theme::outline())
            .child(
                div()
                    .h(theme::TOP_BAR_HEIGHT)
                    .flex_none()
                    .flex()
                    .items_center()
                    .text_size(theme::NAVIGATION_TEXT)
                    .font_medium()
                    .child("Up next"),
            )
            .when(tracks.is_empty(), |panel| {
                panel.child(
                    div()
                        .text_color(theme::secondary_text())
                        .child("Songs you play or add appear here."),
                )
            })
            .child(
                div()
                    .image_cache(retain_all("queue-artwork"))
                    .id("queue")
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(tracks.iter().enumerate().flat_map(|(index, track)| {
                        let heading = (index == recommended).then(similar_heading);
                        let current = (index == current).then_some(&state);
                        let row = self.row(index, track, current, cx).into_any_element();
                        heading.into_iter().chain([row])
                    })),
            )
    }
}
