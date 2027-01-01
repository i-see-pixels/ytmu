use std::time::Duration;

use gpui_kit::{
    AppContext, Context, Entity, IntoElement, Render, SharedString, Subscription, TestSupportExt,
    Window,
    assets::IconName,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        slider::{Slider, SliderEvent, SliderState},
    },
    div,
    prelude::*,
    px,
};
use ytmu_core::{PlaybackState, Volume};

use crate::PlayerModel;

/// The bar along the bottom: what is playing, and the controls for it.
pub struct PlayerBar {
    player: Entity<PlayerModel>,
    seek_slider: Entity<SliderState>,
    volume_slider: Entity<SliderState>,
    /// Where the user is dragging the seek slider to. Until they let go, the
    /// slider follows the mouse instead of the music.
    dragging_to: Option<Duration>,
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
            _subscriptions: subscriptions,
        }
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
        if let SliderEvent::Change(value) = event {
            // Converting to `u8` also keeps the number within 0 to 255.
            let volume = Volume::new(value.end().round() as u8);
            self.player
                .update(cx, |player, cx| player.set_volume(volume, cx));
        }
    }

    fn play_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let playback = self.player.read(cx).playback();
        let busy = matches!(
            playback.state(),
            PlaybackState::Resolving | PlaybackState::Buffering
        );
        let (icon, label) = match playback.state() {
            PlaybackState::Playing => (IconName::Pause, "Pause"),
            _ => (IconName::Play, "Play"),
        };

        Button::new("play-pause")
            .primary()
            .large()
            .icon(Icon::new(icon))
            .accessibility_label(label)
            .loading(busy)
            .disabled(playback.track().is_none())
            .on_click(cx.listener(|this, _, _, cx| {
                this.player.update(cx, |player, cx| player.toggle(cx));
            }))
    }

    fn track_info(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let playback = self.player.read(cx).playback();
        let title = playback
            .track()
            .map_or("Nothing playing".into(), |track| track.title.clone());
        let detail = match playback.state() {
            PlaybackState::Resolving => "Finding audio…".into(),
            PlaybackState::Buffering => "Starting…".into(),
            _ => playback
                .track()
                .map(|track| track.artist.clone())
                .unwrap_or_default(),
        };

        div()
            .w(px(220.))
            .flex_none()
            .child(div().truncate().child(title))
            .child(
                div()
                    .truncate()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(detail),
            )
    }

    fn seek_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let playback = self.player.read(cx).playback();
        let position = self.dragging_to.unwrap_or(playback.position());
        let duration = playback.duration().unwrap_or_default();
        let time = |time| {
            div()
                .w(px(56.))
                .flex_none()
                .text_sm()
                .text_center()
                .child(format_time(time))
        };

        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap_2()
            .text_color(cx.theme().muted_foreground)
            .child(time(position))
            .child(
                div().flex_1().child(
                    Slider::new(&self.seek_slider)
                        .accessibility_label("Position")
                        .disabled(!playback.can_seek()),
                ),
            )
            .child(time(duration))
    }

    /// Takes the place of the seek bar, which has no use after a failure.
    fn error_message(&self, reason: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .id("player-error")
            .test_support()
            .flex_1()
            .min_w_0()
            .text_sm()
            .line_clamp(2)
            .text_color(cx.theme().danger)
            .child(SharedString::from(reason))
    }

    fn volume_control(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(130.))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .text_color(cx.theme().muted_foreground)
            .child(Icon::new(IconName::Volume2))
            .child(
                div()
                    .flex_1()
                    .child(Slider::new(&self.volume_slider).accessibility_label("Volume")),
            )
    }
}

impl Render for PlayerBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let middle = match self.player.read(cx).playback().state() {
            PlaybackState::Failed(reason) => {
                let reason = reason.clone();
                self.error_message(&reason, cx).into_any_element()
            }
            _ => self.seek_bar(cx).into_any_element(),
        };

        div()
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap_4()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(self.play_button(cx))
            .child(self.track_info(cx))
            .child(middle)
            .child(self.volume_control(cx))
    }
}

/// Formats as `m:ss`, or `h:mm:ss` from one hour.
fn format_time(time: Duration) -> SharedString {
    let total = time.as_secs();
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}").into()
    } else {
        format!("{minutes}:{seconds:02}").into()
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, VisualTestContext, test::TestWindowExt};
    use ytmu_core::{AudioSource, PlayerError, PlayerEvent};

    use super::*;
    use crate::fakes::{Command, Fakes, track};

    const LENGTH: Duration = Duration::from_secs(200);

    /// A bar in a window, with a 200 second track playing.
    fn playing_bar<'a>(
        fakes: &Fakes,
        cx: &'a mut TestAppContext,
    ) -> (Entity<PlayerBar>, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let player = fakes.model(cx);
        let (bar, cx) = cx.add_window_view(|window, cx| PlayerBar::new(player.clone(), window, cx));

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
    fn a_failure_is_shown_instead_of_the_seek_bar(cx: &mut TestAppContext) {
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

    #[test]
    fn formats_times() {
        assert_eq!(format_time(Duration::from_secs(5)), "0:05");
        assert_eq!(format_time(Duration::from_secs(205)), "3:25");
        assert_eq!(format_time(Duration::from_secs(3_725)), "1:02:05");
    }
}
