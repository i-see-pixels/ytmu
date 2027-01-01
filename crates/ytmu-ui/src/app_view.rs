use gpui_kit::{
    AppContext, Context, Entity, IntoElement, Render, Subscription, TestSupportExt, Window,
    assets::IconName,
    component::{
        Icon, Sizable, StyledExt,
        input::{Input, InputEvent, InputState},
    },
    div,
    prelude::*,
    px,
};

use crate::{
    PlayerBar, PlayerModel, QueuePanel, SearchModel, SearchResults, player_bar::ToggleQueue, theme,
};

/// The root view: fills the window and arranges every other view.
pub struct AppView {
    search: Entity<SearchModel>,
    search_input: Entity<InputState>,
    search_results: Entity<SearchResults>,
    player: Entity<PlayerModel>,
    player_bar: Entity<PlayerBar>,
    /// Exists only while it is open.
    queue_panel: Option<Entity<QueuePanel>>,
    _subscriptions: [Subscription; 2],
}

impl AppView {
    pub fn new(
        search: Entity<SearchModel>,
        player: Entity<PlayerModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search songs"));
        search_input.update(cx, |input, cx| input.focus(window, cx));
        let player_bar = cx.new(|cx| PlayerBar::new(player.clone(), window, cx));
        let subscriptions = [
            cx.subscribe(&search_input, Self::on_search_input),
            cx.subscribe(&player_bar, Self::on_toggle_queue),
        ];

        Self {
            search_results: cx.new(|cx| SearchResults::new(search.clone(), player.clone(), cx)),
            player,
            player_bar,
            queue_panel: None,
            search,
            search_input,
            _subscriptions: subscriptions,
        }
    }

    fn on_search_input(
        &mut self,
        input: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        if let InputEvent::PressEnter { .. } = event {
            let query = input.read(cx).value();
            self.search
                .update(cx, |search, cx| search.search(&query, cx));
        }
    }

    fn on_toggle_queue(&mut self, _: Entity<PlayerBar>, _: &ToggleQueue, cx: &mut Context<Self>) {
        self.queue_panel = match self.queue_panel {
            Some(_) => None,
            None => Some(cx.new(|cx| QueuePanel::new(self.player.clone(), cx))),
        };
        cx.notify();
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let logo = div()
            .h(theme::TOP_BAR_HEIGHT)
            .px_6()
            .flex()
            .items_center()
            .gap_2()
            .text_size(px(22.))
            .font_bold()
            .child(
                Icon::new(IconName::AudioLines)
                    .size(px(26.))
                    .text_color(theme::brand()),
            )
            .child("ytmu");

        let search = div()
            .id("sidebar-search")
            .h(px(48.))
            .mx_2()
            .px_4()
            .flex()
            .items_center()
            .gap_5()
            .rounded(theme::RADIUS)
            .bg(theme::highlight())
            .text_size(theme::NAVIGATION_TEXT)
            .font_medium()
            .cursor_pointer()
            .on_click(cx.listener(|this, _, window, cx| {
                this.search_input
                    .update(cx, |input, cx| input.focus(window, cx));
            }))
            .child(Icon::new(IconName::Search).size(px(24.)))
            .child("Search");

        div()
            .w(theme::SIDEBAR_WIDTH)
            .h_full()
            .flex_none()
            .border_r_1()
            .border_color(theme::outline())
            .child(logo)
            .child(search)
    }

    fn top_bar(&self) -> impl IntoElement {
        div()
            .h(theme::TOP_BAR_HEIGHT)
            .flex_none()
            .px_4()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div().w_full().max_w(theme::CONTENT_MAX_WIDTH).child(
                    div()
                        .w_full()
                        .max_w(theme::SEARCH_BOX_WIDTH)
                        .h(px(42.))
                        .flex()
                        .items_center()
                        .rounded(theme::RADIUS)
                        .border_1()
                        .border_color(theme::outline())
                        .bg(theme::outline())
                        .text_size(theme::NAVIGATION_TEXT)
                        .child(
                            Input::new(&self.search_input)
                                .id("search-input")
                                .aria_label("Search songs")
                                .large()
                                .appearance(false)
                                .cleanable(true)
                                .prefix(
                                    Icon::new(IconName::Search)
                                        .size(px(20.))
                                        .mr_2()
                                        .text_color(theme::muted_text()),
                                ),
                        ),
                ),
            )
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("app-view")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::background())
            .font_family(theme::FONT)
            .text_size(theme::BODY_TEXT)
            .line_height(px(20.))
            .text_color(theme::text())
            .child(
                div()
                    .flex_1()
                    .relative()
                    .min_h_0()
                    .flex()
                    .child(self.sidebar(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(self.top_bar())
                            .child(div().flex_1().min_h_0().child(self.search_results.clone())),
                    )
                    .children(self.queue_panel.clone().map(|panel| {
                        // Covers the results, and keeps clicks from reaching them.
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right_0()
                            .w(theme::QUEUE_WIDTH)
                            .occlude()
                            .child(panel)
                    })),
            )
            .child(self.player_bar.clone())
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, VisualTestContext, component::Root, test::TestWindowExt};
    use ytmu_core::{AudioSource, PlaybackState, PlayerEvent};

    use super::*;
    use crate::fakes::{Command, Fakes, track};

    /// The whole app in a window, showing results "a" and "b".
    fn app_with_results<'a>(
        fakes: &Fakes,
        cx: &'a mut TestAppContext,
    ) -> (Entity<PlayerModel>, &'a mut VisualTestContext) {
        cx.update(theme::init);
        let (search, player) = (fakes.search_model(cx), fakes.player_model(cx));
        let (_root, cx) = cx.add_window_view(|window, cx| {
            let app = cx.new(|cx| AppView::new(search, player.clone(), window, cx));
            // As `gpui_kit::open_window` does. It makes Tab move the focus.
            Root::new(app, window, cx)
        });

        cx.update(|window, cx| {
            window.render_frame(cx);
            window.input("some song", cx); // the search box starts focused
            window.press("enter", cx);
        });
        fakes.finish_search("some song", Ok(vec![track("a"), track("b")]));
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        (player, cx)
    }

    #[gpui_kit::test]
    fn fills_the_window(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (_player, cx) = app_with_results(&fakes, cx);

        cx.update(|window, _| {
            let view = window.find("app-view");
            assert_eq!(view.bounds().size, window.viewport_size());
        });
    }

    #[gpui_kit::test]
    fn searching_and_clicking_a_result_plays_it(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (player, cx) = app_with_results(&fakes, cx);

        cx.update(|window, cx| window.click(("track", 1_usize), cx));

        player.read_with(cx, |player, _| {
            assert_eq!(player.playback().track(), Some(&track("b")));
            assert_eq!(player.playback().state(), &PlaybackState::Resolving);
        });
    }

    #[gpui_kit::test]
    fn a_result_can_be_chosen_with_the_keyboard(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (player, cx) = app_with_results(&fakes, cx);

        // The first Tab can land on the search box's clear button.
        cx.update(|window, cx| {
            for _ in 0..3 {
                window.press("tab", cx);
                window.press("enter", cx);
                window.render_frame(cx);
                if player.read(cx).playback().track().is_some() {
                    break;
                }
            }
        });

        player.read_with(cx, |player, _| {
            assert_eq!(player.playback().track(), Some(&track("a")));
        });
    }

    #[gpui_kit::test]
    fn clicking_the_current_track_pauses_it(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (_player, cx) = app_with_results(&fakes, cx);
        cx.update(|window, cx| window.click(("track", 0_usize), cx));
        fakes.finish_lookup("a", Ok(AudioSource::new("a")));
        cx.run_until_parked();
        fakes.send(PlayerEvent::Started { duration: None });
        cx.run_until_parked();

        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("track", 0_usize), cx);
        });

        assert_eq!(fakes.last_command(), Command::SetPaused(true));
    }

    #[gpui_kit::test]
    fn the_add_button_queues_a_track_without_playing_it(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (player, cx) = app_with_results(&fakes, cx);
        cx.update(|window, cx| window.click(("track", 0_usize), cx));
        cx.run_until_parked();

        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("add-to-queue", 0_usize), cx);
        });

        player.read_with(cx, |player, _| {
            assert_eq!(player.queue().tracks(), [track("a"), track("a")]);
            assert_eq!(player.playback().track(), Some(&track("a")));
            assert_eq!(player.playback().state(), &PlaybackState::Resolving);
        });
    }

    #[gpui_kit::test]
    fn the_queue_opens_jumps_and_closes(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (player, cx) = app_with_results(&fakes, cx);
        cx.update(|window, cx| window.click(("track", 0_usize), cx));
        fakes.finish_similar("a", Ok(vec![track("b")]));
        cx.run_until_parked();

        cx.update(|window, cx| window.click("queue-button", cx));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("queued", 1_usize), cx);
        });
        player.read_with(cx, |player, _| {
            assert_eq!(player.playback().track(), Some(&track("b")));
        });

        cx.update(|window, cx| window.click("queue-button", cx));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("queue-panel").is_none());
        });
    }
}
