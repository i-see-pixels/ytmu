use gpui_kit::{
    AnyElement, Context, Entity, Hsla, IntoElement, Render, Role, SharedString, Subscription,
    TestSupportExt, Window,
    assets::IconName,
    component::{Icon, StyledExt},
    div,
    prelude::*,
    px, retain_all,
};
use ytmu_core::{PlaybackState, Track};

use crate::{
    PlayerModel, SearchModel, artwork::artwork, assets::SolidIcon, format::describe,
    search_model::SearchState, spinner::Spinner, theme,
};

/// The songs that were found. Clicking one plays it.
pub struct SearchResults {
    search: Entity<SearchModel>,
    player: Entity<PlayerModel>,
    _subscriptions: [Subscription; 2],
}

impl SearchResults {
    pub fn new(
        search: Entity<SearchModel>,
        player: Entity<PlayerModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = [
            cx.observe(&search, |_, _, cx| cx.notify()),
            cx.observe(&player, |_, _, cx| cx.notify()),
        ];
        Self {
            search,
            player,
            _subscriptions: subscriptions,
        }
    }

    /// Plays a track, or pauses and resumes it if it's the current one.
    fn choose(&mut self, track: Track, cx: &mut Context<Self>) {
        self.player.update(cx, |player, cx| {
            let is_current = player.playback().track().map(|track| &track.id) == Some(&track.id);
            if is_current {
                player.toggle(cx);
            } else {
                player.play(track, cx);
            }
        });
    }

    fn list(&self, tracks: &[Track], cx: &mut Context<Self>) -> AnyElement {
        div()
            // Without its own cache, GPUI would keep every image until the app
            // closes. This one goes away with the list, at the next search.
            .image_cache(retain_all("artwork"))
            .id("search-results")
            .size_full()
            .px_4()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .max_w(theme::CONTENT_MAX_WIDTH)
                    .mx_auto()
                    .py_6()
                    .child(
                        div()
                            .pb_4()
                            .text_size(theme::DISPLAY_TEXT)
                            .font_bold()
                            .child("Songs"),
                    )
                    .children(
                        tracks
                            .iter()
                            .enumerate()
                            .map(|(index, track)| self.row(index, track, cx)),
                    ),
            )
            .into_any_element()
    }

    fn row(&self, index: usize, track: &Track, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let playback = self.player.read(cx).playback();
        let is_current = playback.track().map(|track| &track.id) == Some(&track.id);
        let icon = match playback.state() {
            PlaybackState::Resolving | PlaybackState::Buffering if is_current => {
                Spinner::row().into_any_element()
            }
            PlaybackState::Playing if is_current => Icon::new(IconName::Volume2).into_any_element(),
            _ => Icon::new(SolidIcon::Play).into_any_element(),
        };
        let clicked = track.clone();

        div()
            .id(("track", index))
            .role(Role::Button)
            .aria_label(format!("{}, {}", track.title, describe(track)))
            .tab_index(0)
            .focus_visible(|row| row.bg(theme::highlight()))
            .test_support()
            .group("track")
            .h(theme::TRACK_ROW_HEIGHT)
            .px_2()
            .flex()
            .items_center()
            .gap_4()
            .border_b_1()
            .border_color(theme::highlight())
            .cursor_pointer()
            .hover(|row| row.bg(theme::highlight()))
            .on_click(cx.listener(move |this, _, _, cx| this.choose(clicked.clone(), cx)))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(artwork(track, theme::TRACK_ARTWORK))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(theme::ARTWORK_RADIUS)
                            .bg(theme::artwork_overlay())
                            .when(!is_current, |overlay| {
                                overlay
                                    .invisible()
                                    .group_hover("track", |overlay| overlay.visible())
                            })
                            .child(icon),
                    ),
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
                            .child(describe(track)),
                    ),
            )
    }
}

impl Render for SearchResults {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let secondary = theme::secondary_text();
        match self.search.read(cx).state().clone() {
            SearchState::Idle => message("Search for a song to start listening", secondary),
            SearchState::Searching => centered(Spinner::page()),
            SearchState::Found(tracks) if tracks.is_empty() => {
                message("No songs found. Try different words.", secondary)
            }
            SearchState::Found(tracks) => self.list(&tracks, cx),
            SearchState::Failed(reason) => message(reason, theme::error()),
        }
    }
}

fn message(text: impl Into<SharedString>, color: Hsla) -> AnyElement {
    centered(
        div()
            .max_w(px(480.))
            .text_center()
            .text_color(color)
            .child(text.into()),
    )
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
