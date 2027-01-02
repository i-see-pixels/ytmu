use std::time::Duration;

use gpui_kit::{
    Context, Entity, IntoElement, Render, Role, Subscription, Task, TestSupportExt, Window,
    assets::IconName,
    component::{
        Icon, Sizable, StyledExt,
        button::{Button, ButtonVariants},
    },
    div,
    prelude::*,
    px,
};
use ytmu_core::Track;

use crate::{
    PlayerModel,
    artwork::{artwork, overlay, status_icon},
    assets::OwnIcon,
    format::describe,
    theme,
};

/// How long a check mark confirms that a track was added to the queue.
const CHECK_MARK_TIME: Duration = Duration::from_millis(1500);

/// What plays after the track the user chose.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Afterwards {
    /// Recommended tracks, as the others in the list are only alternatives.
    Similar,
    /// The rest of the list, as in an album.
    Rest,
}

/// Rows of tracks. Clicking one plays it.
pub struct TrackList {
    tracks: Vec<Track>,
    afterwards: Afterwards,
    player: Entity<PlayerModel>,
    /// The row that shows a check mark, and the task that will remove it.
    just_added: Option<(usize, Task<()>)>,
    _subscription: Subscription,
}

impl TrackList {
    pub fn new(
        tracks: Vec<Track>,
        afterwards: Afterwards,
        player: Entity<PlayerModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            tracks,
            afterwards,
            _subscription: cx.observe(&player, |_, _, cx| cx.notify()),
            player,
            just_added: None,
        }
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// Plays a track, or pauses and resumes it if it's the current one.
    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(track) = self.tracks.get(index) else {
            return;
        };
        self.player.update(cx, |player, cx| {
            if player.is_current(track) {
                player.toggle(cx);
            } else if self.afterwards == Afterwards::Rest {
                player.play_all(self.tracks.clone(), index, cx);
            } else {
                player.play(track.clone(), cx);
            }
        });
    }

    fn add_to_queue(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(track) = self.tracks.get(index).cloned() else {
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

    fn row(&self, index: usize, track: &Track, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let player = self.player.read(cx);
        let is_current = player.is_current(track);
        let icon = match is_current {
            true => status_icon(player.playback().state()),
            false => Icon::new(OwnIcon::Play).into_any_element(),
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

impl Render for TrackList {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(theme::LIST_MAX_WIDTH)
            .children((0..self.tracks.len()).map(|index| self.row(index, &self.tracks[index], cx)))
    }
}
