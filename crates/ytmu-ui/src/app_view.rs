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
    PlayerBar, PlayerModel, QueuePanel, SearchModel, SearchResults,
    collection_page::CollectionPage,
    home_page::{HomePage, OpenCollection},
    page::column,
    player_bar::ToggleQueue,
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
    /// Exists only while it is open.
    queue_panel: Option<Entity<QueuePanel>>,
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
            cx.subscribe(&player_bar, Self::on_toggle_queue),
        ];

        Self {
            catalog,
            page: Page::Home,
            history: Vec::new(),
            home,
            search_results: cx.new(|cx| SearchResults::new(search.clone(), player.clone(), cx)),
            player,
            player_bar,
            queue_panel: None,
            search,
            search_input,
            _subscriptions: subscriptions,
        }
    }

    fn open(&mut self, page: Page, cx: &mut Context<Self>) {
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
        if let Some(page) = self.history.pop() {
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

    fn on_toggle_queue(&mut self, _: Entity<PlayerBar>, _: &ToggleQueue, cx: &mut Context<Self>) {
        self.queue_panel = match self.queue_panel {
            Some(_) => None,
            None => Some(cx.new(|cx| QueuePanel::new(self.player.clone(), cx))),
        };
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
        let home = sidebar_item("sidebar-home", IconName::House, "Home")
            .when(matches!(self.page, Page::Home), |item| {
                item.bg(theme::highlight())
            })
            .on_click(cx.listener(|this, _, _, cx| this.open(Page::Home, cx)))
            .test_support();
        let search = sidebar_item("sidebar-search", IconName::Search, "Search")
            .when(matches!(self.page, Page::Search), |item| {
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
        let back = (!self.history.is_empty()).then(|| {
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
        let page: AnyElement = match &self.page {
            Page::Home => self.home.clone().into_any_element(),
            Page::Search => self.search_results.clone().into_any_element(),
            Page::Collection(page) => page.clone().into_any_element(),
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
                    .relative()
                    .min_h_0()
                    .flex()
                    .child(self.sidebar(cx))
                    .child(div().flex_1().min_w_0().h_full().child(page))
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
}
