use gpui_kit::{
    Context, IntoElement, Render, SharedString, TestSupportExt, Window, div, prelude::*, rgb,
};

/// The root view: fills the window and will hold every other view.
pub struct AppView {
    message: SharedString,
}

impl AppView {
    pub fn new() -> Self {
        Self {
            message: "Nothing playing yet".into(),
        }
    }
}

impl Default for AppView {
    fn default() -> Self {
        Self::new()
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("app-view")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .bg(rgb(0x121212))
            .text_color(rgb(0xf5f5f5))
            .child(div().text_3xl().child("ytmu"))
            .child(div().text_color(rgb(0xa0a0a0)).child(self.message.clone()))
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, test::TestWindowExt};

    use super::AppView;

    #[gpui_kit::test]
    fn fills_the_window(cx: &mut TestAppContext) {
        let (_view, cx) = cx.add_window_view(|_window, _cx| AppView::new());

        cx.update(|window, cx| {
            window.render_frame(cx);
            let view = window.find("app-view");
            assert_eq!(view.bounds().size, window.viewport_size());
        });
    }
}
