use std::sync::Arc;

use gpui_kit::{
    AnyElement, Context, Entity, EventEmitter, IntoElement, Render, Role, ScrollHandle,
    SharedString, Subscription, Task, TestSupportExt, Window,
    assets::IconName,
    component::{
        Disableable, Icon, Sizable, StyledExt,
        button::{Button, ButtonVariants},
    },
    div, point,
    prelude::*,
    px,
};
use ytmu_core::{Collection, MusicCatalog, Shelf, ShelfItem, Track};

use crate::{
    PlayerModel,
    artwork::{artwork, cover, overlay, status_icon},
    assets::OwnIcon,
    format::credits,
    page::{Load, column, failure, heading, loading, message},
    theme,
};

/// Songs are shown in columns of this many.
const SONGS_PER_COLUMN: usize = 4;

/// Sent when the user clicks an album or playlist.
pub struct OpenCollection(pub Collection);

impl EventEmitter<OpenCollection> for HomePage {}

/// Rows of suggested songs, albums and playlists.
pub struct HomePage {
    catalog: Arc<dyn MusicCatalog>,
    player: Entity<PlayerModel>,
    shelves: Load<Vec<ShelfRow>>,
    images: Entity<gpui_kit::RetainAllImageCache>,
    _loading: Task<()>,
    _subscription: Subscription,
}

struct ShelfRow {
    shelf: Shelf,
    /// Lets the arrow buttons move the row sideways.
    scroll: ScrollHandle,
}

impl HomePage {
    pub fn new(
        catalog: Arc<dyn MusicCatalog>,
        player: Entity<PlayerModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut page = Self {
            catalog,
            _subscription: cx.observe(&player, |_, _, cx| cx.notify()),
            player,
            shelves: Load::Waiting,
            // Kept with the page, so that going back to it shows them at once.
            images: gpui_kit::RetainAllImageCache::new(cx),
            _loading: Task::ready(()),
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let found = cx.background_spawn({
            let catalog = Arc::clone(&self.catalog);
            async move { catalog.home().await }
        });
        self._loading = cx.spawn(async move |this, cx| {
            let result = found.await;
            let _ = this.update(cx, |this, cx| {
                this.shelves = match result {
                    Ok(shelves) => {
                        let row = |shelf| ShelfRow {
                            shelf,
                            scroll: ScrollHandle::new(),
                        };
                        Load::Ready(shelves.into_iter().map(row).collect())
                    }
                    Err(error) => Load::Failed(error.to_string()),
                };
                cx.notify();
            });
        });
        self.shelves = Load::Waiting;
        cx.notify();
    }

    fn play(&mut self, track: &Track, cx: &mut Context<Self>) {
        self.player.update(cx, |player, cx| {
            if player.is_current(track) {
                player.toggle(cx);
            } else {
                player.play(track.clone(), cx);
            }
        });
    }

    fn shelf(&self, index: usize, row: &ShelfRow, cx: &mut Context<Self>) -> AnyElement {
        let mut songs = Vec::new();
        let mut cards = Vec::new();
        for (item_index, item) in row.shelf.items.iter().enumerate() {
            let id = SharedString::from(format!("shelf-{index}-{item_index}"));
            match item {
                ShelfItem::Track(track) => songs.push(self.song(id, track, cx)),
                ShelfItem::Collection(collection) => cards.push(self.card(id, collection, cx)),
            }
        }
        let mut columns = Vec::new();
        let mut songs = songs.into_iter().peekable();
        while songs.peek().is_some() {
            let column = songs.by_ref().take(SONGS_PER_COLUMN);
            columns.push(
                div()
                    .w(theme::SONG_COLUMN_WIDTH)
                    .flex_none()
                    .children(column),
            );
        }

        div()
            .pb_10()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pb_4()
                    .child(
                        heading(row.shelf.title.clone())
                            .flex_1()
                            .min_w_0()
                            .truncate(),
                    )
                    .child(self.arrow(index, row, Direction::Left, cx))
                    .child(self.arrow(index, row, Direction::Right, cx)),
            )
            .child(
                div()
                    .id(("shelf", index))
                    .flex()
                    .gap_6()
                    .overflow_x_scroll()
                    // So that an ordinary mouse wheel still scrolls the page.
                    .restrict_scroll_to_axis()
                    .track_scroll(&row.scroll)
                    .children(columns)
                    .children(cards),
            )
            .into_any_element()
    }

    fn arrow(
        &self,
        index: usize,
        row: &ShelfRow,
        direction: Direction,
        cx: &mut Context<Self>,
    ) -> Button {
        let (name, icon, label) = match direction {
            Direction::Left => ("shelf-left", IconName::ChevronLeft, "Previous"),
            Direction::Right => ("shelf-right", IconName::ChevronRight, "More"),
        };
        // The offset goes from zero down to minus the maximum.
        let (offset, max) = (row.scroll.offset().x, row.scroll.max_offset().x);
        let at_end = match direction {
            Direction::Left => offset >= px(0.),
            // Nothing is known about the size before it is first drawn.
            Direction::Right => max > px(0.) && offset <= -max,
        };
        let scroll = row.scroll.clone();

        Button::new((name, index))
            .ghost()
            .with_size(px(32.))
            .icon(Icon::new(icon))
            .accessibility_label(label)
            .disabled(at_end)
            .on_click(cx.listener(move |_, _, _, cx| {
                let step = scroll.bounds().size.width * 0.8;
                let target = match direction {
                    Direction::Left => scroll.offset().x + step,
                    Direction::Right => scroll.offset().x - step,
                };
                let target = target.clamp(-scroll.max_offset().x, px(0.));
                scroll.set_offset(point(target, px(0.)));
                cx.notify();
            }))
    }

    fn song(&self, id: SharedString, track: &Track, cx: &mut Context<Self>) -> AnyElement {
        let player = self.player.read(cx);
        let is_current = player.is_current(track);
        let icon = match is_current {
            true => status_icon(player.playback().state()),
            false => Icon::new(OwnIcon::Play).into_any_element(),
        };
        let clicked = track.clone();

        div()
            .id(id)
            .role(Role::Button)
            .aria_label(format!("{}, {}", track.title, credits(track)))
            .tab_index(0)
            .focus_visible(|song| song.bg(theme::highlight()))
            .test_support()
            .group("song")
            .p_1()
            .flex()
            .items_center()
            .gap_4()
            .rounded(theme::ARTWORK_RADIUS)
            .cursor_pointer()
            .hover(|song| song.bg(theme::highlight()))
            .on_click(cx.listener(move |this, _, _, cx| this.play(&clicked, cx)))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(artwork(track, theme::SONG_ARTWORK))
                    .child(
                        overlay()
                            .when(!is_current, |overlay| {
                                overlay
                                    .invisible()
                                    .group_hover("song", |overlay| overlay.visible())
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
                            .child(credits(track)),
                    ),
            )
            .into_any_element()
    }

    fn card(
        &self,
        id: SharedString,
        collection: &Collection,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let clicked = collection.clone();

        div()
            .id(id)
            .role(Role::Button)
            .aria_label(collection.title.clone())
            .tab_index(0)
            .focus_visible(|card| card.bg(theme::highlight()))
            .test_support()
            .group("card")
            .w(theme::CARD_WIDTH)
            .flex_none()
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(OpenCollection(clicked.clone()))))
            .child(
                div()
                    .relative()
                    .child(cover(collection.artwork_url.as_deref(), theme::CARD_WIDTH))
                    .child(
                        overlay()
                            .invisible()
                            .group_hover("card", |overlay| overlay.visible()),
                    ),
            )
            .child(
                div()
                    .pt_3()
                    .line_clamp(2)
                    .text_ellipsis()
                    .font_medium()
                    .child(collection.title.clone()),
            )
            .child(
                div()
                    .line_clamp(2)
                    .text_ellipsis()
                    .text_color(theme::secondary_text())
                    .child(collection.description.clone()),
            )
            .into_any_element()
    }
}

#[derive(Clone, Copy)]
enum Direction {
    Left,
    Right,
}

impl Render for HomePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shelves = match &self.shelves {
            Load::Waiting => return loading(),
            Load::Failed(reason) => {
                return failure(reason, cx.listener(|this, _, _, cx| this.load(cx)));
            }
            Load::Ready(shelves) if shelves.is_empty() => {
                return message(
                    "YouTube Music has no suggestions right now. Try searching instead.",
                    theme::secondary_text(),
                );
            }
            Load::Ready(shelves) => shelves,
        };
        let shelves: Vec<_> = (shelves.iter().enumerate())
            .map(|(index, row)| self.shelf(index, row, cx))
            .collect();

        div()
            .image_cache(self.images.clone())
            .id("home-page")
            .test_support()
            .size_full()
            .px(theme::PAGE_PADDING)
            .overflow_y_scroll()
            .child(column().py_6().children(shelves))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, test::TestWindowExt};
    use ytmu_core::CollectionId;

    use super::*;
    use crate::fakes::Fakes;

    #[gpui_kit::test]
    fn the_arrows_move_a_row_and_stop_at_its_ends(cx: &mut TestAppContext) {
        cx.update(theme::init);
        let fakes = Fakes::new();
        let (catalog, player) = (fakes.catalog(), fakes.player_model(cx));
        let (page, cx) = cx.add_window_view(|_, cx| HomePage::new(catalog, player, cx));
        let card = |index| {
            ShelfItem::Collection(Collection {
                id: CollectionId::new(format!("{index}")),
                title: format!("Album {index}"),
                description: String::new(),
                artwork_url: None,
            })
        };
        fakes.finish_home(Ok(vec![Shelf {
            title: "Albums".into(),
            items: (0..30).map(card).collect(),
        }]));
        cx.run_until_parked();

        let mut offsets = Vec::new();
        for arrow in ["shelf-right", "shelf-left", "shelf-left"] {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.click((arrow, 0_usize), cx);
            });
            cx.run_until_parked();
            offsets.push(page.read_with(cx, |page, _| match &page.shelves {
                Load::Ready(rows) => rows[0].scroll.offset().x,
                _ => panic!("the page should have loaded"),
            }));
        }
        assert!(offsets[0] < px(-100.), "{offsets:?}");
        assert_eq!(offsets[1..], [px(0.), px(0.)]);
    }
}
