use std::sync::Arc;

use gpui_kit::{
    AppContext, Context, Entity, IntoElement, Render, Task, TestSupportExt, Window,
    component::{
        Disableable, Icon, Sizable, StyledExt,
        button::{Button, ButtonVariants},
    },
    div,
    prelude::*,
    px, retain_all,
};
use ytmu_core::{Collection, MusicCatalog};

use crate::{
    PlayerModel,
    artwork::cover,
    assets::OwnIcon,
    format::describe_all,
    page::{Load, column, failure, loading, message},
    theme,
    track_list::{Afterwards, TrackList},
};

/// One album or playlist, with its tracks.
pub struct CollectionPage {
    collection: Collection,
    catalog: Arc<dyn MusicCatalog>,
    player: Entity<PlayerModel>,
    list: Load<Entity<TrackList>>,
    /// Leaving the page drops this, which stops the loading.
    _loading: Task<()>,
}

impl CollectionPage {
    pub fn new(
        collection: Collection,
        catalog: Arc<dyn MusicCatalog>,
        player: Entity<PlayerModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut page = Self {
            collection,
            catalog,
            player,
            list: Load::Waiting,
            _loading: Task::ready(()),
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let found = cx.background_spawn({
            let (catalog, id) = (Arc::clone(&self.catalog), self.collection.id.clone());
            async move { catalog.tracks(&id).await }
        });
        self._loading = cx.spawn(async move |this, cx| {
            let result = found.await;
            let _ = this.update(cx, |this, cx| {
                this.list = match result {
                    Ok(tracks) => {
                        let player = this.player.clone();
                        if let Some(first) = tracks.first() {
                            // Gives the Play button a head start.
                            let id = first.id.clone();
                            player.update(cx, |player, cx| player.suggest(id, cx));
                        }
                        Load::Ready(
                            cx.new(|cx| TrackList::new(tracks, Afterwards::Rest, player, cx)),
                        )
                    }
                    Err(error) => Load::Failed(error.to_string()),
                };
                cx.notify();
            });
        });
        self.list = Load::Waiting;
        cx.notify();
    }

    fn play(&mut self, cx: &mut Context<Self>) {
        if let Load::Ready(list) = &self.list {
            let tracks = list.read(cx).tracks().to_vec();
            self.player
                .update(cx, |player, cx| player.play_all(tracks, 0, cx));
        }
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tracks = match &self.list {
            Load::Ready(list) => list.read(cx).tracks(),
            _ => &[],
        };
        let summary = (!tracks.is_empty()).then(|| describe_all(tracks));
        let collection = &self.collection;

        div()
            .flex()
            .items_center()
            .gap_8()
            .pb_6()
            .child(cover(
                collection.artwork_url.as_deref(),
                theme::HEADER_ARTWORK,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_2()
                    .text_color(theme::secondary_text())
                    .child(
                        div()
                            .w_full()
                            .line_clamp(2)
                            .text_ellipsis()
                            .text_size(theme::PAGE_TITLE_TEXT)
                            .line_height(px(40.))
                            .font_bold()
                            .text_color(theme::text())
                            .child(collection.title.clone()),
                    )
                    .child(
                        div()
                            .w_full()
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(collection.description.clone()),
                    )
                    .children(summary)
                    .child(
                        Button::new("play-all")
                            .primary()
                            .with_size(px(40.))
                            .px_5()
                            .mt_2()
                            .rounded(px(20.))
                            .icon(Icon::new(OwnIcon::Play).size(px(20.)))
                            .label("Play")
                            .disabled(tracks.is_empty())
                            .on_click(cx.listener(|this, _, _, cx| this.play(cx))),
                    ),
            )
    }
}

impl Render for CollectionPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tracks = match &self.list {
            Load::Waiting => loading(),
            Load::Failed(reason) => failure(reason, cx.listener(|this, _, _, cx| this.load(cx))),
            Load::Ready(list) if list.read(cx).tracks().is_empty() => message(
                "There are no songs here that ytmu can play.",
                theme::secondary_text(),
            ),
            Load::Ready(list) => list.clone().into_any_element(),
        };

        div()
            .image_cache(retain_all("artwork"))
            .id("collection-page")
            .test_support()
            .size_full()
            .px(theme::PAGE_PADDING)
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .child(
                column()
                    .py_6()
                    .child(self.header(cx))
                    .child(div().min_h(px(200.)).child(tracks)),
            )
    }
}
