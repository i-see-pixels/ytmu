use std::{sync::Arc, time::Duration};

use gpui_kit::{
    AnyView, AppContext, Context, IntoElement, Render, Task, TestSupportExt, Window,
    component::{
        button::{Button, ButtonVariants},
        window_corner_radii,
    },
    div,
    prelude::*,
    px,
};
use ytmu_core::{CatalogError, MusicCatalog};

use crate::{spinner::Spinner, theme, title_bar::title_bar};

/// Usually everything is ready sooner than this, and then a message would only
/// flash by.
const MESSAGE_DELAY: Duration = Duration::from_millis(500);

/// Gets the catalog ready. Can take a minute, so it runs in the background.
pub type Connect = Arc<dyn Fn() -> Result<Arc<dyn MusicCatalog>, CatalogError> + Send + Sync>;
/// Creates the view to show once the catalog is ready.
type Open = Box<dyn FnOnce(Arc<dyn MusicCatalog>, &mut Window, &mut Context<StartView>) -> AnyView>;

enum State {
    Waiting { show_message: bool },
    Failed(String),
    Ready(AnyView),
}

/// What the window shows first. It makes way for the real app when the catalog
/// is ready.
pub struct StartView {
    connect: Connect,
    /// Taken when it is used, as that happens only once.
    open: Option<Open>,
    state: State,
    _tasks: [Task<()>; 2],
}

impl StartView {
    pub fn new(
        connect: Connect,
        open: impl FnOnce(Arc<dyn MusicCatalog>, &mut Window, &mut Context<Self>) -> AnyView + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            _tasks: Self::start(&connect, window, cx),
            connect,
            open: Some(Box::new(open)),
            state: State::Waiting {
                show_message: false,
            },
        }
    }

    fn start(connect: &Connect, window: &mut Window, cx: &mut Context<Self>) -> [Task<()>; 2] {
        let connect = Arc::clone(connect);
        let connected = cx.background_spawn(async move { connect() });
        [
            cx.spawn_in(window, async move |this, cx| {
                let result = connected.await;
                // An error means the window is gone.
                let _ = this.update_in(cx, |this, window, cx| this.finish(result, window, cx));
            }),
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(MESSAGE_DELAY).await;
                let _ = this.update(cx, |this, cx| {
                    if let State::Waiting { show_message } = &mut this.state {
                        *show_message = true;
                        cx.notify();
                    }
                });
            }),
        ]
    }

    fn finish(
        &mut self,
        result: Result<Arc<dyn MusicCatalog>, CatalogError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(catalog) => {
                if let Some(open) = self.open.take() {
                    self.state = State::Ready(open(catalog, window, cx));
                }
            }
            Err(error) => self.state = State::Failed(error.to_string()),
        }
        cx.notify();
    }

    fn retry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state = State::Waiting { show_message: true };
        self._tasks = Self::start(&self.connect, window, cx);
        cx.notify();
    }
}

impl Render for StartView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let message = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4();

        let message = match &self.state {
            State::Ready(view) => return view.clone().into_any_element(),
            State::Waiting {
                show_message: false,
            } => message.into_any_element(),
            State::Waiting { show_message: true } => message
                .child(Spinner::page())
                .child("Getting ready. The first time, this takes about a minute.")
                .into_any_element(),
            State::Failed(reason) => message
                .child(
                    div()
                        .id("start-error")
                        .test_support()
                        .max_w(px(480.))
                        .text_center()
                        .text_color(theme::error())
                        .child(reason.clone()),
                )
                .child(
                    Button::new("retry")
                        .primary()
                        .label("Try again")
                        .on_click(cx.listener(|this, _, window, cx| this.retry(window, cx))),
                )
                .into_any_element(),
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .rounded(window_corner_radii(window, cx).top_left)
            .bg(theme::background())
            .font_family(theme::FONT)
            .text_size(theme::BODY_TEXT)
            .text_color(theme::secondary_text())
            .child(title_bar(div(), window, cx))
            .child(message)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use gpui_kit::{TestAppContext, test::TestWindowExt};

    use super::*;
    use crate::{AppView, fakes::Fakes};

    #[gpui_kit::test]
    fn a_failure_can_be_retried_and_then_the_app_opens(cx: &mut TestAppContext) {
        cx.update(theme::init);
        let fakes = Fakes::new();
        let (search, player) = (fakes.search_model(cx), fakes.player_model(cx));
        let online = Arc::new(AtomicBool::new(false));
        let connect: Connect = Arc::new({
            let (online, catalog) = (Arc::clone(&online), fakes.catalog());
            move || match online.load(Ordering::Relaxed) {
                true => Ok(Arc::clone(&catalog)),
                false => Err(CatalogError::Setup("offline".into())),
            }
        });

        let (_view, cx) = cx.add_window_view(|window, cx| {
            let open = move |catalog, window: &mut Window, cx: &mut Context<StartView>| {
                cx.new(|cx| AppView::new(catalog, search, player, window, cx))
                    .into()
            };
            StartView::new(connect, open, window, cx)
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("start-error").is_some());
            assert!(window.try_find("app-view").is_none());
        });

        online.store(true, Ordering::Relaxed);
        cx.update(|window, cx| window.click("retry", cx));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("app-view").is_some());
        });
    }
}
