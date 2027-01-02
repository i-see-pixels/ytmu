use std::sync::Arc;

use gpui_kit::{
    AppContext, Context, Entity, IntoElement, Pixels, Render, Role, Subscription, TestSupportExt,
    Window, component::StyledExt, div, prelude::*, px, relative,
};
use ytmu_core::MusicCatalog;

use crate::{PlayerModel, QueuePanel, artwork::large_artwork, lyrics_view::LyricsView, theme};

/// The part of the page that the tabs take up.
const TABS_SHARE: f32 = 0.4;
const ARTWORK_PADDING: Pixels = px(32.);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    UpNext,
    Lyrics,
}

/// The current track, large: its artwork, with the queue and lyrics beside it.
pub struct NowPlayingPage {
    catalog: Arc<dyn MusicCatalog>,
    player: Entity<PlayerModel>,
    tab: Tab,
    queue: Entity<QueuePanel>,
    /// Created when its tab is first opened, as it loads the lyrics.
    lyrics: Option<Entity<LyricsView>>,
    _subscription: Subscription,
}

impl NowPlayingPage {
    pub fn new(
        catalog: Arc<dyn MusicCatalog>,
        player: Entity<PlayerModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            _subscription: cx.observe(&player, |_, _, cx| cx.notify()),
            tab: Tab::UpNext,
            queue: cx.new(|cx| QueuePanel::new(player.clone(), cx)),
            lyrics: None,
            catalog,
            player,
        }
    }

    pub fn show(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        if tab == Tab::Lyrics && self.lyrics.is_none() {
            let (catalog, player) = (Arc::clone(&self.catalog), self.player.clone());
            self.lyrics = Some(cx.new(|cx| LyricsView::new(catalog, player, cx)));
        }
        cx.notify();
    }

    fn artwork(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        // As large as fits, while staying square.
        let window = window.viewport_size();
        let width = (window.width - theme::SIDEBAR_WIDTH) * (1. - TABS_SHARE);
        let height = window.height - theme::TOP_BAR_HEIGHT - theme::PLAYER_BAR_HEIGHT;
        let size = (width.min(height) - ARTWORK_PADDING * 2.)
            .clamp(theme::HEADER_ARTWORK, theme::LARGE_ARTWORK);

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .children(
                self.player
                    .read(cx)
                    .playback()
                    .track()
                    .map(|track| large_artwork(track, size)),
            )
    }

    fn tab(
        &self,
        id: &'static str,
        label: &'static str,
        tab: Tab,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let selected = self.tab == tab;
        div()
            .id(id)
            .role(Role::Tab)
            .aria_label(label)
            .aria_selected(selected)
            .tab_index(0)
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .border_b_2()
            .border_color(gpui_kit::transparent_black())
            .font_medium()
            .text_color(theme::secondary_text())
            .cursor_pointer()
            .hover(|tab| tab.text_color(theme::text()))
            .focus_visible(|tab| tab.bg(theme::highlight()))
            .when(selected, |tab| {
                tab.text_color(theme::text()).border_color(theme::text())
            })
            .on_click(cx.listener(move |this, _, _, cx| this.show(tab, cx)))
            .test_support()
            .child(label)
    }
}

impl Render for NowPlayingPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match (self.tab, &self.lyrics) {
            (Tab::Lyrics, Some(lyrics)) => lyrics.clone().into_any_element(),
            _ => self.queue.clone().into_any_element(),
        };

        div()
            .id("now-playing-page")
            .test_support()
            .size_full()
            .flex()
            .child(self.artwork(window, cx))
            .child(
                div()
                    .w(relative(TABS_SHARE))
                    .h_full()
                    .flex_none()
                    .pr_4()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(theme::TAB_HEIGHT)
                            .flex_none()
                            .flex()
                            .border_b_1()
                            .border_color(theme::outline())
                            .child(self.tab("tab-up-next", "Up next", Tab::UpNext, cx))
                            .child(self.tab("tab-lyrics", "Lyrics", Tab::Lyrics, cx)),
                    )
                    .child(div().flex_1().min_h_0().child(content)),
            )
    }
}
