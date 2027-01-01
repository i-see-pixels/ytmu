use std::time::Duration;

use gpui_kit::{
    AnyElement, App, Context, Entity, Hsla, IntoElement, Render, Role, SharedString, Subscription,
    Task, TestSupportExt, Window,
    assets::IconName,
    component::{
        Icon, Sizable, StyledExt,
        button::{Button, ButtonVariants},
    },
    div,
    prelude::*,
    px, retain_all,
};
use ytmu_core::Track;

use crate::{
    PlayerModel, SearchModel,
    artwork::{artwork, overlay, status_icon},
    assets::SolidIcon,
    format::describe,
    search_model::SearchState,
    spinner::Spinner,
    theme,
};

/// How long a check mark confirms that a track was added to the queue.
const CHECK_MARK_TIME: Duration = Duration::from_millis(1500);

/// The songs that were found. Clicking one plays it.
pub struct SearchResults {
    search: Entity<SearchModel>,
    player: Entity<PlayerModel>,
    /// The row that shows a check mark, and the task that will remove it.
    just_added: Option<(usize, Task<()>)>,
    _subscriptions: [Subscription; 2],
}

impl SearchResults {
    pub fn new(
        search: Entity<SearchModel>,
        player: Entity<PlayerModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = [
            cx.observe(&search, |this, _, cx| {
                this.suggest_top_result(cx);
                cx.notify();
            }),
            cx.observe(&player, |_, _, cx| cx.notify()),
        ];
        Self {
            search,
            player,
            just_added: None,
            _subscriptions: subscriptions,
        }
    }

    fn track(&self, index: usize, cx: &App) -> Option<Track> {
        match self.search.read(cx).state() {
            SearchState::Found(tracks) => tracks.get(index).cloned(),
            _ => None,
        }
    }

    /// The best match is what people usually want, so it gets a head start.
    fn suggest_top_result(&self, cx: &mut Context<Self>) {
        if let SearchState::Found(tracks) = self.search.read(cx).state()
            && let Some(track) = tracks.first()
        {
            let id = track.id.clone();
            self.player.update(cx, |player, cx| player.suggest(id, cx));
        }
    }

    /// Plays a track, or pauses and resumes it if it's the current one.
    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(track) = self.track(index, cx) else {
            return;
        };
        self.player.update(cx, |player, cx| {
            let is_current = player.playback().track().map(|track| &track.id) == Some(&track.id);
            if is_current {
                player.toggle(cx);
            } else {
                player.play(track, cx);
            }
        });
    }

    fn add_to_queue(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(track) = self.track(index, cx) else {
            return;
        };
        self.player
            .update(cx, |player, cx| player.add_to_queue(track, cx));

        let remove_check = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CHECK_MARK_TIME).await;
            let _ = this.update(cx, |this, cx| {
                this.just_added = None;
                cx.notify();
            });
        });
        self.just_added = Some((index, remove_check));
        cx.notify();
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
        let icon = match is_current {
            true => status_icon(playback.state()),
            false => Icon::new(SolidIcon::Play).into_any_element(),
        };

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
            .on_click(cx.listener(move |this, _, _, cx| this.choose(index, cx)))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(artwork(track, theme::TRACK_ARTWORK))
                    .child(
                        overlay()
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
            .child(self.add_button(index, cx))
    }

    /// Appears while the mouse is over the row.
    fn add_button(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let just_added = matches!(self.just_added, Some((added, _)) if added == index);
        let icon = match just_added {
            true => IconName::Check,
            false => IconName::ListPlus,
        };

        div()
            .flex_none()
            .when(!just_added, |button| {
                button
                    .invisible()
                    .group_hover("track", |button| button.visible())
            })
            .child(
                Button::new(("add-to-queue", index))
                    .ghost()
                    .with_size(px(36.))
                    .icon(Icon::new(icon))
                    .accessibility_label("Add to queue")
                    .tooltip("Add to queue")
                    .tab_stop(false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // The button is inside the row, which would play the track.
                        cx.stop_propagation();
                        this.add_to_queue(index, cx);
                    })),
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
