use std::time::Duration;

use gpui_kit::{
    AppContext, Context, Div, Entity, EventEmitter, IntoElement, MouseButton, Pixels, Render,
    Subscription, TestSupportExt, Window,
    component::{
        Disableable, Icon, Sizable, StyledExt,
        button::{Button, ButtonVariants},
        slider::{Slider, SliderEvent, SliderState},
        window_corner_radii,
    },
    div,
    prelude::*,
    px,
};
use ytmu_core::{PlaybackState, Volume};

use crate::{
    PlayerModel,
    artwork::artwork,
    assets::OwnIcon,
    bar_command::BarCommand,
    format::{credits, format_time},
    spinner::Spinner,
    theme,
};

/// Both sides have the same width, so that the track is centred in the window.
const SIDE_WIDTH: Pixels = px(260.);
const SLIDER_HEIGHT: Pixels = px(24.);

/// Sent when the user clicks the bar, or the arrow at its right. The bar doesn't
/// know where the page is shown; whoever arranges the window does.
pub struct ToggleNowPlaying;

impl EventEmitter<ToggleNowPlaying> for PlayerBar {}

/// The bar along the bottom: what is playing, and the controls for it.
pub struct PlayerBar {
    player: Entity<PlayerModel>,
    seek_slider: Entity<SliderState>,
    volume_slider: Entity<SliderState>,
    /// Where the user is dragging the seek slider to. Until they let go, the
    /// slider follows the mouse instead of the music.
    dragging_to: Option<Duration>,
    volume_hovered: bool,
    dragging_volume: bool,
    /// Whether the Now Playing page is open.
    expanded: bool,
    _subscriptions: [Subscription; 3],
}

impl PlayerBar {
    pub fn new(player: Entity<PlayerModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let volume = f32::from(player.read(cx).volume().percent());
        let seek_slider = cx.new(|_| SliderState::new());
        let volume_slider = cx.new(|_| SliderState::new().default_value(volume));

        let subscriptions = [
            cx.observe_in(&player, window, |this, _, window, cx| {
                this.sync_seek_slider(window, cx);
                this.sync_volume_slider(window, cx);
                cx.notify();
            }),
            cx.subscribe(&seek_slider, Self::on_seek_slider),
            cx.subscribe(&volume_slider, Self::on_volume_slider),
        ];

        Self {
            player,
            seek_slider,
            volume_slider,
            dragging_to: None,
            volume_hovered: false,
            dragging_volume: false,
            expanded: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn player(&self) -> &Entity<PlayerModel> {
        &self.player
    }

    pub fn is_expanded(&self) -> bool {
        self.expanded
    }

    pub fn set_expanded(&mut self, expanded: bool, cx: &mut Context<Self>) {
        self.expanded = expanded;
        cx.notify();
    }

    fn sync_seek_slider(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let playback = self.player.read(cx).playback();
        if !playback.can_seek() {
            // The track changed or ended, so a drag no longer means anything.
            self.dragging_to = None;
        }
        if self.dragging_to.is_some() {
            return;
        }

        let position = playback.position().as_secs_f32();
        let duration = playback.duration().unwrap_or_default().as_secs_f32();
        self.seek_slider.update(cx, |slider, cx| {
            slider.set_max(duration.max(1.0), window, cx);
            slider.set_value(position, window, cx);
        });
    }

    /// Media keys and the desktop can change the volume too.
    fn sync_volume_slider(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let volume = f32::from(self.player.read(cx).volume().percent());
        self.volume_slider.update(cx, |slider, cx| {
            // While dragging, the slider is only a fraction of a percent off.
            if (slider.value().end() - volume).abs() >= 1. {
                slider.set_value(volume, window, cx);
            }
        });
    }

    fn on_seek_slider(
        &mut self,
        _: Entity<SliderState>,
        event: &SliderEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            SliderEvent::Change(value) => {
                self.dragging_to = Some(Duration::from_secs_f32(value.end().max(0.0)));
                cx.notify();
            }
            SliderEvent::Release(_) => {
                if let Some(target) = self.dragging_to.take() {
                    self.player.update(cx, |player, cx| player.seek(target, cx));
                }
            }
        }
    }

    fn on_volume_slider(
        &mut self,
        _: Entity<SliderState>,
        event: &SliderEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            SliderEvent::Change(value) => {
                self.dragging_volume = true;
                // Converting to `u8` also keeps the number within 0 to 255.
                let volume = Volume::new(value.end().round() as u8);
                self.player
                    .update(cx, |player, cx| player.set_volume(volume, cx));
            }
            SliderEvent::Release(_) => {
                self.dragging_volume = false;
                cx.notify();
            }
        }
    }

    /// Previous, play or pause, next, and the time.
    fn controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.player.read(cx);
        let playback = player.playback();
        let (has_track, has_next) = (playback.track().is_some(), player.queue().next().is_some());
        let busy = matches!(
            playback.state(),
            PlaybackState::Resolving | PlaybackState::Buffering
        );
        let (icon, label) = match playback.state() {
            PlaybackState::Playing => (OwnIcon::Pause, "Pause"),
            _ => (OwnIcon::Play, "Play"),
        };
        let position = self.dragging_to.unwrap_or(playback.position());
        let time = playback
            .duration()
            .map(|duration| format!("{} / {}", format_time(position), format_time(duration)));

        div()
            .w(SIDE_WIDTH)
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .child(
                own_clicks()
                    .child(
                        skip_button("previous", OwnIcon::Previous, "Previous")
                            .disabled(!has_track)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.player.update(cx, |player, cx| player.previous(cx));
                            })),
                    )
                    .child(
                        Button::new("play-pause")
                            .ghost()
                            .with_size(px(48.))
                            .map(|button| match busy {
                                true => button.child(Spinner::player_bar()),
                                false => button.icon(Icon::new(icon)),
                            })
                            .accessibility_label(label)
                            .disabled(busy || !has_track)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.player.update(cx, |player, cx| player.toggle(cx));
                            })),
                    )
                    .child(
                        skip_button("next", OwnIcon::Next, "Next")
                            .disabled(!has_next)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.player.update(cx, |player, cx| player.next(cx));
                            })),
                    ),
            )
            .children(time.map(|time| {
                div()
                    .text_size(theme::CAPTION_TEXT)
                    .text_color(theme::muted_text())
                    .child(time)
            }))
    }

    fn track_info(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let playback = self.player.read(cx).playback();
        let detail = div().truncate();

        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .justify_center()
            .gap_4()
            .children(playback.track().map(|track| {
                let detail = match playback.state() {
                    PlaybackState::Failed(reason) => detail
                        .id("player-error")
                        .test_support()
                        .text_color(theme::error())
                        .child(reason.clone())
                        .into_any_element(),
                    _ => detail
                        .text_color(theme::secondary_text())
                        .child(credits(track))
                        .into_any_element(),
                };
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(artwork(track, theme::PLAYER_ARTWORK))
                    .child(
                        div()
                            .min_w_0()
                            .child(div().truncate().font_medium().child(track.title.clone()))
                            .child(detail),
                    )
            }))
    }

    /// The buttons at the right. What they do is up to [`BarCommand`].
    fn options(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div().w(SIDE_WIDTH).flex_none().flex().justify_end().child(
            own_clicks()
                .gap_1()
                .child(self.volume(cx))
                .child(self.side_button(BarCommand::ChangeRepeat, cx))
                .child(self.side_button(BarCommand::ToggleShuffle, cx))
                .child(self.side_button(BarCommand::ToggleNowPlaying, cx)),
        )
    }

    fn side_button(&self, command: BarCommand, cx: &mut Context<Self>) -> Button {
        let look = command.look(self, cx);
        let icon = Icon::default()
            .path(look.icon)
            .when(!look.is_on, |icon| icon.text_color(theme::faint_text()));

        Button::new(command.id())
            .ghost()
            .with_size(px(32.)) // which makes the icon 24 px
            .icon(icon)
            .accessibility_label(look.label)
            .tooltip(look.label)
            .disabled(!look.is_enabled)
            .on_click(cx.listener(move |this, _, _, cx| command.run(this, cx)))
    }

    /// A mute button. The slider opens beside it while the mouse is over either.
    fn volume(&self, cx: &mut Context<Self>) -> impl IntoElement {
        // A drag may leave the slider, which shouldn't take it away.
        let open = self.volume_hovered || self.dragging_volume;

        div()
            .id("volume")
            .test_support()
            .flex()
            .items_center()
            .gap_3()
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.volume_hovered = *hovered;
                cx.notify();
            }))
            .when(open, |volume| {
                volume.child(
                    div().id("volume-slider").test_support().w(px(100.)).child(
                        Slider::new(&self.volume_slider)
                            .accessibility_label("Volume")
                            .bg(theme::text())
                            .text_color(theme::text()),
                    ),
                )
            })
            .child(self.side_button(BarCommand::ToggleMute, cx))
    }

    /// Runs along the top edge of the bar, half above it and half below.
    fn progress(&self) -> impl IntoElement {
        own_clicks()
            .block()
            .absolute()
            .top(-SLIDER_HEIGHT / 2.)
            .left_0()
            .right_0()
            .child(
                Slider::new(&self.seek_slider)
                    .accessibility_label("Position")
                    .bg(theme::brand())
                    .text_color(theme::brand()),
            )
    }
}

/// Holds controls, whose clicks shouldn't reach the bar behind them.
fn own_clicks() -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .cursor_default()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

fn skip_button(id: &'static str, icon: OwnIcon, label: &'static str) -> Button {
    Button::new(id)
        .ghost()
        .with_size(px(36.))
        .icon(Icon::new(icon))
        .accessibility_label(label)
}

impl Render for PlayerBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let corners = window_corner_radii(window, cx);
        let playback = self.player.read(cx).playback();
        let (can_seek, has_track) = (playback.can_seek(), playback.track().is_some());

        div()
            .id("player-bar")
            .relative()
            .w_full()
            .h(theme::PLAYER_BAR_HEIGHT)
            .flex_none()
            .flex()
            .items_center()
            .gap_4()
            .px_4()
            .bg(theme::player_bar())
            .rounded_bl(corners.bottom_left)
            .rounded_br(corners.bottom_right)
            .child(self.controls(cx))
            .child(self.track_info(cx))
            .child(self.options(cx))
            .when(can_seek, |bar| bar.child(self.progress()))
            .when(has_track, |bar| {
                bar.cursor_pointer()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ToggleNowPlaying)))
            })
            .test_support()
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, VisualTestContext, test::TestWindowExt};
    use ytmu_core::{AudioSource, PlayerError, PlayerEvent};

    use super::*;
    use crate::fakes::{Command, Fakes, track};

    const LENGTH: Duration = Duration::from_secs(200);

    /// Places the bar as in the app, leaving room for the slider on its edge.
    struct BarAtBottom(Entity<PlayerBar>);

    impl Render for BarAtBottom {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .flex()
                .flex_col()
                .justify_end()
                .child(self.0.clone())
        }
    }

    /// A bar in a window, with a 200 second track playing.
    fn playing_bar<'a>(
        fakes: &Fakes,
        cx: &'a mut TestAppContext,
    ) -> (Entity<PlayerBar>, &'a mut VisualTestContext) {
        cx.update(theme::init);
        let player = fakes.player_model(cx);
        let (window, cx) = cx.add_window_view(|window, cx| {
            BarAtBottom(cx.new(|cx| PlayerBar::new(player.clone(), window, cx)))
        });
        let bar = window.read_with(cx, |window, _| window.0.clone());

        player.update(cx, |player, cx| player.play(track("a"), cx));
        fakes.finish_lookup("a", Ok(AudioSource::new("a")));
        cx.run_until_parked();
        fakes.send(PlayerEvent::Started {
            duration: Some(LENGTH),
        });
        cx.run_until_parked();
        (bar, cx)
    }

    #[gpui_kit::test]
    fn the_button_pauses_and_resumes(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (_bar, cx) = playing_bar(&fakes, cx);

        cx.update(|window, cx| window.click("play-pause", cx));
        assert_eq!(fakes.last_command(), Command::SetPaused(true));

        cx.run_until_parked();
        cx.update(|window, cx| window.click("play-pause", cx));
        assert_eq!(fakes.last_command(), Command::SetPaused(false));
    }

    #[gpui_kit::test]
    fn clicking_the_seek_slider_jumps_there(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (bar, cx) = playing_bar(&fakes, cx);

        cx.update(|window, cx| {
            let slider = bar.read(cx).seek_slider.entity_id();
            window.click(("slider", slider), cx); // clicks the middle
        });

        let Command::Seek(target) = fakes.last_command() else {
            panic!("expected a seek, got {:?}", fakes.last_command());
        };
        assert!(target.abs_diff(LENGTH / 2) < Duration::from_secs(5));
    }

    #[gpui_kit::test]
    fn the_music_does_not_move_the_slider_during_a_drag(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (bar, cx) = playing_bar(&fakes, cx);
        let slider = bar.read_with(cx, |bar, _| bar.seek_slider.clone());

        slider.update(cx, |_, cx| cx.emit(SliderEvent::Change(150.0.into())));
        fakes.send(PlayerEvent::Position(Duration::from_secs(10)));
        cx.run_until_parked();
        slider.read_with(cx, |slider, _| assert_ne!(slider.value().end(), 10.0));

        slider.update(cx, |_, cx| cx.emit(SliderEvent::Release(150.0.into())));
        cx.run_until_parked();
        assert_eq!(
            fakes.last_command(),
            Command::Seek(Duration::from_secs(150))
        );

        fakes.send(PlayerEvent::Position(Duration::from_secs(151)));
        cx.run_until_parked();
        slider.read_with(cx, |slider, _| assert_eq!(slider.value().end(), 151.0));
    }

    #[gpui_kit::test]
    fn a_failure_is_shown(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (_bar, cx) = playing_bar(&fakes, cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("player-error").is_none());
        });

        fakes.send(PlayerEvent::Failed(PlayerError::Playback("lost".into())));
        cx.run_until_parked();

        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("player-error").is_some());
        });
    }

    #[gpui_kit::test]
    fn the_volume_slider_follows_other_controls(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (bar, cx) = playing_bar(&fakes, cx);

        bar.update(cx, |bar, cx| {
            bar.player
                .update(cx, |player, cx| player.set_volume(Volume::new(20), cx));
        });
        cx.run_until_parked();

        bar.read_with(cx, |bar, cx| {
            assert_eq!(bar.volume_slider.read(cx).value().end(), 20.);
        });
    }

    #[gpui_kit::test]
    fn the_volume_slider_opens_under_the_mouse(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (bar, cx) = playing_bar(&fakes, cx);
        let slider = bar.read_with(cx, |bar, _| bar.volume_slider.clone());
        let is_open = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.try_find("volume-slider").is_some()
            })
        };
        assert!(!is_open(cx));

        cx.update(|window, cx| window.hover("mute", cx));
        assert!(is_open(cx));
        cx.update(|window, cx| window.hover("volume-slider", cx));
        assert!(is_open(cx));

        // It stays while the user drags, even when the mouse leaves it.
        slider.update(cx, |_, cx| cx.emit(SliderEvent::Change(70.0.into())));
        cx.update(|window, cx| window.hover("play-pause", cx));
        assert!(is_open(cx));
        slider.update(cx, |_, cx| cx.emit(SliderEvent::Release(70.0.into())));
        assert!(!is_open(cx));
    }

    #[gpui_kit::test]
    fn muting_remembers_the_volume(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (bar, cx) = playing_bar(&fakes, cx);
        let player = bar.read_with(cx, |bar, _| bar.player.clone());
        player.update(cx, |player, cx| player.set_volume(Volume::new(80), cx));

        cx.update(|window, cx| window.click("mute", cx));
        assert_eq!(fakes.last_command(), Command::SetVolume(Volume::MUTED));
        cx.run_until_parked();
        cx.update(|window, cx| window.click("mute", cx));
        assert_eq!(fakes.last_command(), Command::SetVolume(Volume::new(80)));

        // Turned down by hand, there is nothing to go back to.
        player.update(cx, |player, cx| player.set_volume(Volume::MUTED, cx));
        cx.run_until_parked();
        cx.update(|window, cx| window.click("mute", cx));
        assert_eq!(fakes.last_command(), Command::SetVolume(Volume::new(50)));
    }

    #[gpui_kit::test]
    fn side_buttons_switch_on_and_off(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let (bar, cx) = playing_bar(&fakes, cx);

        for (command, clicks) in [
            (BarCommand::ToggleMute, 2),
            (BarCommand::ToggleShuffle, 2),
            (BarCommand::ChangeRepeat, 3),
        ] {
            let is_on =
                |cx: &VisualTestContext| bar.read_with(cx, |bar, cx| command.look(bar, cx).is_on);
            let at_first = is_on(cx);
            for click in 1..=clicks {
                cx.update(|window, cx| {
                    window.render_frame(cx);
                    window.click(command.id(), cx);
                });
                let back_again = click == clicks;
                assert_eq!(is_on(cx) == at_first, back_again, "{command:?}");
            }
        }
    }
}
