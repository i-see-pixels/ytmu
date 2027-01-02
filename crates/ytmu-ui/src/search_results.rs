use gpui_kit::{
    AnyElement, AppContext, Context, Entity, IntoElement, Render, Subscription, TestSupportExt,
    Window, div, prelude::*, retain_all,
};

use crate::{
    PlayerModel, SearchModel,
    page::{column, heading, loading, message},
    search_model::SearchState,
    theme,
    track_list::{Afterwards, TrackList},
};

/// The songs that were found.
pub struct SearchResults {
    search: Entity<SearchModel>,
    player: Entity<PlayerModel>,
    /// Exists only while there are results.
    list: Option<Entity<TrackList>>,
    _subscription: Subscription,
}

impl SearchResults {
    pub fn new(
        search: Entity<SearchModel>,
        player: Entity<PlayerModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            _subscription: cx.observe(&search, |this, _, cx| this.on_search_change(cx)),
            search,
            player,
            list: None,
        }
    }

    fn on_search_change(&mut self, cx: &mut Context<Self>) {
        self.list = None;
        if let SearchState::Found(tracks) = self.search.read(cx).state()
            && let Some(first) = tracks.first()
        {
            // The best match is what people usually want, so it gets a head start.
            let (id, tracks) = (first.id.clone(), tracks.clone());
            self.player.update(cx, |player, cx| player.suggest(id, cx));

            let player = self.player.clone();
            self.list = Some(cx.new(|cx| TrackList::new(tracks, Afterwards::Similar, player, cx)));
        }
        cx.notify();
    }

    fn results(&self, list: Entity<TrackList>) -> AnyElement {
        div()
            // Without its own cache, GPUI would keep every image until the app
            // closes. This one goes away with the list.
            .image_cache(retain_all("artwork"))
            .id("search-results")
            .test_support()
            .size_full()
            .px(theme::PAGE_PADDING)
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .child(column().py_6().child(heading("Songs").pb_4()).child(list))
            .into_any_element()
    }
}

impl Render for SearchResults {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let secondary = theme::secondary_text();
        match (self.search.read(cx).state(), &self.list) {
            (SearchState::Idle, _) => message("Search for a song to start listening", secondary),
            (SearchState::Searching, _) => loading(),
            (SearchState::Failed(reason), _) => message(reason.clone(), theme::error()),
            (SearchState::Found(_), Some(list)) => self.results(list.clone()),
            (SearchState::Found(_), None) => {
                message("No songs found. Try different words.", secondary)
            }
        }
    }
}
