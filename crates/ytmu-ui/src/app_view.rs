use gpui_kit::{
    AppContext, Context, Entity, IntoElement, Render, TestSupportExt, Window,
    component::{ActiveTheme, button::Button},
    div,
    prelude::*,
};
use ytmu_core::{Track, TrackId};

use crate::{PlayerBar, PlayerModel};

/// The root view: fills the window and holds every other view.
pub struct AppView {
    player: Entity<PlayerModel>,
    player_bar: Entity<PlayerBar>,
}

impl AppView {
    pub fn new(player: Entity<PlayerModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            player_bar: cx.new(|cx| PlayerBar::new(player.clone(), window, cx)),
            player,
        }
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
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .child(div().text_3xl().child("ytmu"))
                    // Temporary, until search exists (step 5).
                    .child(
                        Button::new("play-sample")
                            .label("Play “Carefree”")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.player
                                    .update(cx, |player, cx| player.play(sample_track(), cx));
                            })),
                    ),
            )
            .child(self.player_bar.clone())
    }
}

fn sample_track() -> Track {
    Track {
        id: TrackId::new("sMcWOaJFuw0"),
        title: "Carefree".into(),
        artist: "Kevin MacLeod".into(),
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, test::TestWindowExt};
    use ytmu_core::PlaybackState;

    use super::AppView;
    use crate::fakes::Fakes;

    #[gpui_kit::test]
    fn fills_the_window_and_plays_the_sample(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let player = Fakes::new().model(cx);
        let (_view, cx) = cx.add_window_view(|window, cx| AppView::new(player.clone(), window, cx));

        cx.update(|window, cx| {
            window.render_frame(cx);
            let view = window.find("app-view");
            assert_eq!(view.bounds().size, window.viewport_size());

            window.click("play-sample", cx);
        });

        player.read_with(cx, |player, _| {
            assert_eq!(player.playback().state(), &PlaybackState::Resolving);
        });
    }
}
