//! Starts ytmu: creates the parts of the app and opens the window.

use gpui_kit::{App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use ytmu_ui::AppView;

fn main() {
    gpui_kit::application().run(|cx: &mut App| {
        let options = window_options(cx);
        let window = cx.open_window(options, |_window, cx| cx.new(|_cx| AppView::new()));

        // Opening a window is asynchronous, so wait for the result in a task.
        cx.spawn(async move |cx| {
            if let Err(error) = window.await {
                eprintln!("ytmu: could not open the window: {error:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

fn window_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(960.), px(640.)), cx);

    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("ytmu".into()),
            ..Default::default()
        }),
        app_id: Some("ytmu".into()),
        ..Default::default()
    }
}
