use std::{mem::discriminant, sync::Arc};

use gpui_kit::{
    AnyElement, AppContext, Context, Div, Entity, IntoElement, MouseButton, NavigationDirection,
    Render, Stateful, Subscription, TestSupportExt, Window,
    assets::IconName,
    component::{
        Icon, Sizable, StyledExt,
        button::{Button, ButtonVariants},
        input::{Input, InputEvent, InputState},
        window_corner_radii,
    },
    div,
    prelude::*,
    px,
};
use ytmu_core::MusicCatalog;

use crate::{
    PlayerBar, PlayerModel, SearchModel, SearchResults,
    collection_page::CollectionPage,
    home_page::{HomePage, OpenCollection},
    now_playing_page::NowPlayingPage,
    page::column,
    player_bar::ToggleNowPlaying,
    theme,
    title_bar::{Side, buttons_width, title_bar},
};

/// What the middle of the window shows.
#[derive(Clone)]
enum Page {
    Home,
    Search,
    Collection(Entity<CollectionPage>),
}

/// The root view: fills the window and arranges every other view.
pub struct AppView {
    catalog: Arc<dyn MusicCatalog>,
    page: Page,
    /// The pages to go back to, the latest one last.
    history: Vec<Page>,
    home: Entity<HomePage>,
    search: Entity<SearchModel>,
    search_input: Entity<InputState>,
    search_results: Entity<SearchResults>,
    player: Entity<PlayerModel>,
    player_bar: Entity<PlayerBar>,
    /// Exists only while it is open. It covers the other pages.
    now_playing: Option<Entity<NowPlayingPage>>,
    _subscriptions: [Subscription; 3],
}

impl AppView {
    pub fn new(
        catalog: Arc<dyn MusicCatalog>,
        search: Entity<SearchModel>,
        player: Entity<PlayerModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search songs"));
        search_input.update(cx, |input, cx| input.focus(window, cx));
        let player_bar = cx.new(|cx| PlayerBar::new(player.clone(), window, cx));
        let home = cx.new(|cx| HomePage::new(Arc::clone(&catalog), player.clone(), cx));
        let subscriptions = [
            cx.subscribe(&home, Self::on_open_collection),
            cx.subscribe(&search_input, Self::on_search_input),
            cx.subscribe(&player_bar, Self::on_toggle_now_playing),
        ];

        Self {
            catalog,
            page: Page::Home,
            history: Vec::new(),
            home,
            search_results: cx.new(|cx| SearchResults::new(search.clone(), player.clone(), cx)),
            player,
            player_bar,
            now_playing: None,
            search,
            search_input,
            _subscriptions: subscriptions,
        }
    }

    fn open(&mut self, page: Page, cx: &mut Context<Self>) {
        self.set_now_playing(None, cx);
        // Searching again, for example, stays on the same page.
        let is_open =
            discriminant(&page) == discriminant(&self.page) && !matches!(page, Page::Collection(_));
        if !is_open {
            let previous = std::mem::replace(&mut self.page, page);
            self.history.push(previous);
            cx.notify();
        }
    }

    fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.now_playing.is_some() {
            self.set_now_playing(None, cx);
        } else if let Some(page) = self.history.pop() {
            self.page = page;
            cx.notify();
        }
    }

    fn on_open_collection(
        &mut self,
        _: Entity<HomePage>,
        OpenCollection(collection): &OpenCollection,
        cx: &mut Context<Self>,
    ) {
        let (collection, catalog) = (collection.clone(), Arc::clone(&self.catalog));
        let player = self.player.clone();
        let page = cx.new(|cx| CollectionPage::new(collection, catalog, player, cx));
        self.open(Page::Collection(page), cx);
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
            if !query.trim().is_empty() {
                self.open(Page::Search, cx);
            }
        }
    }

    fn on_toggle_now_playing(
        &mut self,
        _: Entity<PlayerBar>,
        _: &ToggleNowPlaying,
        cx: &mut Context<Self>,
    ) {
        let page = self.now_playing.is_none().then(|| {
            let (catalog, player) = (Arc::clone(&self.catalog), self.player.clone());
            cx.new(|cx| NowPlayingPage::new(catalog, player, cx))
        });
        self.set_now_playing(page, cx);
    }

    fn set_now_playing(&mut self, page: Option<Entity<NowPlayingPage>>, cx: &mut Context<Self>) {
        self.player_bar
            .update(cx, |bar, cx| bar.set_expanded(page.is_some(), cx));
        self.now_playing = page;
        cx.notify();
    }

    /// The top row: logo, search box and, if ytmu has to draw them, the window
    /// buttons.
    fn header(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let logo = div()
            .w(theme::SIDEBAR_WIDTH)
            .h_full()
            .flex_none()
            .pl(px(24.).max(buttons_width(Side::Left, window, cx)))
            .flex()
            .items_center()
            .gap_2()
            .border_r_1()
            .border_color(theme::outline())
            .text_size(px(22.))
            .font_bold()
            .child(
                Icon::new(IconName::AudioLines)
                    .size(px(26.))
                    .text_color(theme::brand()),
            )
            .child("ytmu");
        let content = div()
            .size_full()
            .flex()
            .child(logo)
            .child(self.search_box(window, cx));
        title_bar(content, window, cx)
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let covered = self.now_playing.is_some();
        let home = sidebar_item("sidebar-home", IconName::House, "Home")
            .when(matches!(self.page, Page::Home) && !covered, |item| {
                item.bg(theme::highlight())
            })
            .on_click(cx.listener(|this, _, _, cx| this.open(Page::Home, cx)))
            .test_support();
        let search = sidebar_item("sidebar-search", IconName::Search, "Search")
            .when(matches!(self.page, Page::Search) && !covered, |item| {
                item.bg(theme::highlight())
            })
            .on_click(cx.listener(|this, _, window, cx| {
                this.open(Page::Search, cx);
                this.search_input
                    .update(cx, |input, cx| input.focus(window, cx));
            }))
            .test_support();

        div()
            .w(theme::SIDEBAR_WIDTH)
            .h_full()
            .flex_none()
            .border_r_1()
            .border_color(theme::outline())
            .child(home)
            .child(search)
    }

    fn search_box(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Keeps the box clear of the window buttons in a narrow window.
        let covered = buttons_width(Side::Right, window, cx) - theme::PAGE_PADDING;

        // In the margin, so that the search box stays where it is.
        let can_go_back = self.now_playing.is_some() || !self.history.is_empty();
        let back = can_go_back.then(|| {
            div().absolute().left_1().child(
                Button::new("back")
                    .ghost()
                    .with_size(px(32.))
                    .icon(Icon::new(IconName::ArrowLeft))
                    .accessibility_label("Back")
                    .tooltip("Back")
                    .on_click(cx.listener(|this, _, _, cx| this.go_back(cx))),
            )
        });

        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(theme::PAGE_PADDING)
            .flex()
            .items_center()
            .children(back)
            .child(
                column().pr(covered.max(px(0.))).child(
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
                        // Selecting text shouldn't move the window.
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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

fn sidebar_item(id: &'static str, icon: IconName, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(48.))
        .mx_2()
        .px_4()
        .flex()
        .items_center()
        .gap_5()
        .rounded(theme::RADIUS)
        .text_size(theme::NAVIGATION_TEXT)
        .font_medium()
        .cursor_pointer()
        .hover(|item| item.bg(theme::highlight()))
        .child(Icon::new(icon).size(px(24.)))
        .child(label)
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page: AnyElement = match (&self.now_playing, &self.page) {
            (Some(page), _) => page.clone().into_any_element(),
            (None, Page::Home) => self.home.clone().into_any_element(),
            (None, Page::Search) => self.search_results.clone().into_any_element(),
            (None, Page::Collection(page)) => page.clone().into_any_element(),
        };

        div()
            .id("app-view")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::background())
            .rounded(window_corner_radii(window, cx).top_left)
            .font_family(theme::FONT)
            .text_size(theme::BODY_TEXT)
            .line_height(px(20.))
            .text_color(theme::text())
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, _, cx| this.go_back(cx)),
            )
            .child(self.header(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.sidebar(cx))
                    .child(div().flex_1().min_w_0().h_full().child(page)),
            )
            .child(self.player_bar.clone())
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, VisualTestContext, component::Root, test::TestWindowExt};
    use ytmu_core::{
        AudioSource, CatalogError, Collection, CollectionId, PlaybackState, PlayerEvent, Shelf,
        ShelfItem,
    };

    use super::*;
    use crate::fakes::{Command, Fakes, track};

    /// The whole app in a window, showing results "a" and "b".
    fn app_with_results<'a>(
        fakes: &Fakes,
        cx: &'a mut TestAppContext,
    ) -> (Entity<PlayerModel>, &'a mut VisualTestContext) {
        cx.update(theme::init);
        let (search, player) = (fakes.search_model(cx), fakes.player_model(cx));
        let catalog = fakes.catalog();
        let (_root, cx) = cx.add_window_view(|window, cx| {
            let app = cx.new(|cx| AppView::new(catalog, search, player.clone(), window, cx));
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
    fn the_queue_opens_and_jumps(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (player, cx) = app_with_results(&fakes, cx);
        cx.update(|window, cx| window.click(("track", 0_usize), cx));
        fakes.finish_similar("a", Ok(vec![track("b")]));
        cx.run_until_parked();

        cx.update(|window, cx| window.click("player-bar", cx));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("queued", 1_usize), cx);
        });
        player.read_with(cx, |player, _| {
            assert_eq!(player.playback().track(), Some(&track("b")));
        });
    }

    #[gpui_kit::test]
    fn an_album_opens_from_home_and_plays_in_order(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (player, cx) = app_with_results(&fakes, cx);
        let album = Collection {
            id: CollectionId::new("album"),
            title: "An album".into(),
            description: String::new(),
            artwork_url: None,
        };
        fakes.finish_home(Ok(vec![Shelf {
            title: "New releases".into(),
            items: vec![ShelfItem::Collection(album)],
        }]));
        cx.update(|window, cx| window.click("sidebar-home", cx));
        cx.run_until_parked();

        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("shelf-0-0", cx);
        });
        fakes.finish_tracks("album", Ok(vec![track("x"), track("y"), track("z")]));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("track", 1_usize), cx);
        });
        player.read_with(cx, |player, _| {
            assert_eq!(player.playback().track(), Some(&track("y")));
            assert_eq!(player.queue().next(), Some(&track("z")));
        });

        cx.update(|window, cx| window.click("play-all", cx));
        player.read_with(cx, |player, _| {
            assert_eq!(player.playback().track(), Some(&track("x")));
        });

        // Back to home, and then to the search before it.
        for page in ["home-page", "search-results"] {
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.click("back", cx);
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.render_frame(cx);
                assert!(window.try_find(page).is_some(), "{page}");
            });
        }
    }

    #[gpui_kit::test]
    fn loading_home_can_be_retried(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (_player, cx) = app_with_results(&fakes, cx);
        cx.update(|window, cx| window.click("sidebar-home", cx));
        fakes.finish_home(Err(CatalogError::Connection("offline".into())));
        cx.run_until_parked();

        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("try-again", cx);
        });
        fakes.finish_home(Ok(vec![Shelf {
            title: "Songs".into(),
            items: vec![ShelfItem::Track(track("a"))],
        }]));
        cx.run_until_parked();

        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("load-error").is_none());
            assert!(window.try_find("shelf-0-0").is_some());
        });
    }

    #[gpui_kit::test]
    fn the_now_playing_page_opens_from_the_bar_and_closes_again(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (_player, cx) = app_with_results(&fakes, cx);
        cx.update(|window, cx| window.click(("track", 0_usize), cx));
        cx.run_until_parked();

        // Each way to close it, and whether the results show afterwards.
        for (close, shows_results) in [
            ("now-playing-button", true),
            ("back", true),
            ("sidebar-search", true),
            ("sidebar-home", false),
        ] {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.click("player-bar", cx);
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.render_frame(cx);
                assert!(window.try_find("now-playing-page").is_some());
                assert!(window.try_find("queue-panel").is_some());
                window.click(close, cx);
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.render_frame(cx);
                assert!(window.try_find("now-playing-page").is_none(), "{close}");
                let results = window.try_find(("track", 1_usize)).is_some();
                assert_eq!(results, shows_results, "{close}");
            });
        }
    }

    #[gpui_kit::test]
    fn controls_in_the_bar_do_not_open_the_page(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (player, cx) = app_with_results(&fakes, cx);
        cx.update(|window, cx| window.click(("track", 0_usize), cx));
        fakes.finish_lookup("a", Ok(AudioSource::new("a")));
        cx.run_until_parked();
        fakes.send(PlayerEvent::Started { duration: None });
        cx.run_until_parked();

        for button in ["play-pause", "mute", "repeat", "shuffle"] {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.click(button, cx);
                window.render_frame(cx);
                assert!(window.try_find("now-playing-page").is_none(), "{button}");
            });
        }
        player.read_with(cx, |player, _| {
            assert_eq!(player.playback().state(), &PlaybackState::Paused);
            assert_eq!(player.queue().repeat(), ytmu_core::Repeat::All);
        });
    }
}
