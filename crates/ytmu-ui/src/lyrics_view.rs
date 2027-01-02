use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyElement, AppContext, Context, Entity, IntoElement, Pixels, Render, Role, ScrollHandle,
    Subscription, Task, TestSupportExt, Window, component::StyledExt, div, point, prelude::*, px,
};
use ytmu_core::{LyricLine, Lyrics, MusicCatalog, TrackId};

use crate::{
    PlayerModel,
    page::{Load, failure, loading, message},
    theme,
};

/// Lines light up this much early. The position is only reported four times per
/// second, and a line that is late is more noticeable than one that is early.
const LEAD: Duration = Duration::from_millis(150);
/// How long the lyrics stay where the user scrolled to.
const BROWSING_PAUSE: Duration = Duration::from_secs(4);
const GLIDE_TIME: Duration = Duration::from_millis(400);
/// How long to wait before loading the lyrics of the next track, so that
/// skipping past several doesn't load them all.
const SKIP_PAUSE: Duration = Duration::from_millis(300);

/// The lyrics of the current track, which follow the music. Clicking a line
/// jumps to it.
pub struct LyricsView {
    catalog: Arc<dyn MusicCatalog>,
    player: Entity<PlayerModel>,
    track: Option<TrackId>,
    lyrics: Load<Option<Lyrics>>,
    current_line: Option<usize>,
    scroll: ScrollHandle,
    /// Whether the current line still has to be moved to the middle.
    should_centre: bool,
    glide: Option<Glide>,
    /// Runs while the user looks around in the lyrics, which then don't move.
    browsing: Option<Task<()>>,
    /// Replacing it cancels the request for an earlier track.
    _request: Option<Task<()>>,
    _subscription: Subscription,
}

/// A smooth movement from one scroll position to another.
struct Glide {
    started: Instant,
    from: Pixels,
    to: Pixels,
}

impl Glide {
    /// Where it is now, and whether it has arrived.
    fn position(&self) -> (Pixels, bool) {
        let progress = self.started.elapsed().as_secs_f32() / GLIDE_TIME.as_secs_f32();
        if progress >= 1. {
            return (self.to, true);
        }
        let eased = 1. - (1. - progress).powi(3); // slows down towards the end
        (self.from + (self.to - self.from) * eased, false)
    }
}

impl LyricsView {
    pub fn new(
        catalog: Arc<dyn MusicCatalog>,
        player: Entity<PlayerModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            _subscription: cx.observe(&player, |this, _, cx| this.follow_player(cx)),
            catalog,
            player,
            track: None,
            lyrics: Load::Ready(None),
            current_line: None,
            scroll: ScrollHandle::new(),
            should_centre: false,
            glide: None,
            browsing: None,
            _request: None,
        };
        this.load(Duration::ZERO, cx);
        this
    }

    /// The player reports its position often, so this only redraws the lyrics
    /// when another line has started.
    fn follow_player(&mut self, cx: &mut Context<Self>) {
        let playback = self.player.read(cx).playback();
        if playback.track().map(|track| &track.id) != self.track.as_ref() {
            self.load(SKIP_PAUSE, cx);
            return;
        }

        let line = match &self.lyrics {
            Load::Ready(Some(lyrics)) => lyrics.line_at(playback.position() + LEAD),
            _ => None,
        };
        if line != self.current_line {
            self.current_line = line;
            self.should_centre = self.browsing.is_none();
            cx.notify();
        }
    }

    fn load(&mut self, pause: Duration, cx: &mut Context<Self>) {
        let track = self.player.read(cx).playback().track();
        self.track = track.map(|track| track.id.clone());
        self.current_line = None;
        self.glide = None;
        self.browsing = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();

        let Some(id) = self.track.clone() else {
            self.lyrics = Load::Ready(None);
            return;
        };
        self.lyrics = Load::Waiting;
        let catalog = Arc::clone(&self.catalog);
        self._request = Some(cx.spawn(async move |this, cx| {
            if !pause.is_zero() {
                cx.background_executor().timer(pause).await;
            }
            let result = cx
                .background_spawn(async move { catalog.lyrics(&id).await })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.lyrics = match result {
                    Ok(lyrics) => Load::Ready(lyrics.filter(|lyrics| !lyrics.lines.is_empty())),
                    Err(error) => Load::Failed(error.to_string()),
                };
                this.follow_player(cx);
                cx.notify();
            });
        }));
    }

    fn jump_to(&mut self, start: Duration, cx: &mut Context<Self>) {
        self.browsing = None;
        self.player.update(cx, |player, cx| player.seek(start, cx));
    }

    fn on_scrolled(&mut self, cx: &mut Context<Self>) {
        self.glide = None;
        self.should_centre = false;
        self.browsing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(BROWSING_PAUSE).await;
            let _ = this.update(cx, |this, cx| {
                this.browsing = None;
                this.should_centre = true;
                cx.notify();
            });
        }));
    }

    /// Moves the lyrics a step closer to where they should be.
    fn move_lyrics(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.should_centre
            && let Some(line) = self.current_line
        {
            // The sizes are those of the previous frame, so there are none yet
            // in the first one.
            let view = self.scroll.bounds();
            match self.scroll.bounds_for_item(line) {
                Some(bounds) if view.size.height > px(0.) => {
                    let to = (view.center().y - bounds.center().y)
                        .clamp(-self.scroll.max_offset().y, px(0.));
                    self.should_centre = false;
                    self.glide = Some(Glide {
                        started: Instant::now(),
                        from: self.scroll.offset().y,
                        to,
                    });
                }
                _ => window.request_animation_frame(),
            }
        }

        if let Some(glide) = &self.glide {
            let (position, arrived) = match cx.reduce_motion() {
                true => (glide.to, true),
                false => glide.position(),
            };
            self.scroll.set_offset(point(px(0.), position));
            if arrived {
                self.glide = None;
            } else {
                window.request_animation_frame();
            }
        }
    }

    fn line(&self, index: usize, line: &LyricLine, cx: &mut Context<Self>) -> AnyElement {
        let text = div().flex_none().min_h(theme::LYRICS_LINE_HEIGHT);
        let Some(start) = line.start else {
            return text
                .text_size(theme::NAVIGATION_TEXT)
                .child(line.text.clone())
                .into_any_element();
        };

        text.id(("lyric", index))
            .role(Role::Button)
            .aria_label(line.text.clone())
            .py_2()
            .text_size(theme::LYRICS_TEXT)
            .line_height(theme::LYRICS_LINE_HEIGHT)
            .font_bold()
            .text_color(match self.current_line == Some(index) {
                true => theme::text(),
                false => theme::faint_text(),
            })
            .cursor_pointer()
            .hover(|line| line.text_color(theme::text()))
            .on_click(cx.listener(move |this, _, _, cx| this.jump_to(start, cx)))
            .test_support()
            .child(line.text.clone())
            .into_any_element()
    }

    fn lines(&self, lyrics: &Lyrics, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("lyrics")
            .size_full()
            .flex()
            .flex_col()
            .px_4()
            .py_6()
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .track_scroll(&self.scroll)
            .on_scroll(cx.listener(|this, _, _, cx| this.on_scrolled(cx)))
            .test_support()
            .children(
                lyrics
                    .lines
                    .iter()
                    .enumerate()
                    .map(|(index, line)| self.line(index, line, cx)),
            )
            .children(lyrics.source.clone().map(|source| {
                div()
                    .flex_none()
                    .pt_6()
                    .text_size(theme::CAPTION_TEXT)
                    .text_color(theme::secondary_text())
                    .child(source)
            }))
            .into_any_element()
    }
}

impl Render for LyricsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.move_lyrics(window, cx);

        match &self.lyrics {
            Load::Waiting => loading(),
            Load::Ready(None) => message("Lyrics not available", theme::secondary_text()),
            Load::Ready(Some(lyrics)) => self.lines(lyrics, cx),
            Load::Failed(reason) => failure(
                reason,
                cx.listener(|this, _, _, cx| this.load(Duration::ZERO, cx)),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, VisualTestContext, test::TestWindowExt};
    use ytmu_core::{AudioSource, CatalogError, PlayerEvent};

    use super::*;
    use crate::fakes::{Command, Fakes, track};

    /// 40 lines, one every 10 seconds.
    fn lyrics() -> Lyrics {
        let line = |index: u64| LyricLine {
            text: format!("Line {index}"),
            start: Some(Duration::from_secs(index * 10)),
        };
        Lyrics {
            lines: (0..40).map(line).collect(),
            source: None,
        }
    }

    /// The lyrics of track "a", which is playing.
    fn playing<'a>(
        fakes: &Fakes,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<LyricsView>,
        Entity<PlayerModel>,
        &'a mut VisualTestContext,
    ) {
        cx.update(theme::init);
        let (catalog, player) = (fakes.catalog(), fakes.player_model(cx));
        player.update(cx, |player, cx| player.play(track("a"), cx));
        fakes.finish_lookup("a", Ok(AudioSource::new("a")));
        cx.run_until_parked();
        fakes.send(PlayerEvent::Started {
            duration: Some(Duration::from_secs(400)),
        });
        let (view, cx) = cx.add_window_view(|_, cx| LyricsView::new(catalog, player.clone(), cx));
        cx.run_until_parked();
        (view, player, cx)
    }

    fn current_line(view: &Entity<LyricsView>, cx: &VisualTestContext) -> Option<usize> {
        view.read_with(cx, |view, _| view.current_line)
    }

    #[gpui_kit::test]
    fn follows_the_music(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (view, _player, cx) = playing(&fakes, cx);
        fakes.finish_lyrics("a", Ok(Some(lyrics())));
        cx.run_until_parked();
        assert_eq!(current_line(&view, cx), Some(0));

        fakes.send(PlayerEvent::Position(Duration::from_secs(205)));
        cx.run_until_parked();
        assert_eq!(current_line(&view, cx), Some(20));

        // Once it has moved there, the line is in the middle.
        cx.update(|window, cx| window.render_frame(cx));
        std::thread::sleep(GLIDE_TIME);
        view.update(cx, |_, cx| cx.notify());
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let line = window.find(("lyric", 20_usize)).bounds().center().y;
            let middle = window.viewport_size().height / 2.;
            assert!((line - middle).abs() < px(2.), "{line} is not {middle}");
        });
    }

    #[gpui_kit::test]
    fn clicking_a_line_jumps_to_it(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (view, _player, cx) = playing(&fakes, cx);
        fakes.finish_lyrics("a", Ok(Some(lyrics())));
        cx.run_until_parked();

        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(("lyric", 2_usize), cx);
        });
        cx.run_until_parked();

        assert_eq!(fakes.last_command(), Command::Seek(Duration::from_secs(20)));
        assert_eq!(current_line(&view, cx), Some(2));
    }

    #[gpui_kit::test]
    fn another_track_gets_its_own_lyrics(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (view, player, cx) = playing(&fakes, cx);

        player.update(cx, |player, cx| player.play(track("b"), cx));
        cx.run_until_parked();
        fakes.finish_lyrics("a", Ok(Some(lyrics()))); // too late
        cx.executor().advance_clock(SKIP_PAUSE);
        cx.run_until_parked();
        view.read_with(cx, |view, _| assert!(matches!(view.lyrics, Load::Waiting)));

        fakes.finish_lyrics("b", Ok(None));
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert!(matches!(view.lyrics, Load::Ready(None)));
        });
    }

    #[gpui_kit::test]
    fn loading_can_be_tried_again(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (view, _player, cx) = playing(&fakes, cx);
        fakes.finish_lyrics("a", Err(CatalogError::Connection("offline".into())));
        cx.run_until_parked();

        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("try-again", cx);
        });
        fakes.finish_lyrics("a", Ok(Some(lyrics())));
        cx.run_until_parked();

        assert_eq!(current_line(&view, cx), Some(0));
    }
}
