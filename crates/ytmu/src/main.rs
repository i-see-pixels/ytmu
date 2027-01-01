//! Starts ytmu: creates the parts of the app, connects them, and opens the
//! window. This is the only place that knows which catalog and player are used.

use std::{env, error::Error, path::PathBuf, process::ExitCode, sync::Arc};

use gpui_kit::{
    App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions,
    component::{Theme, ThemeMode},
    px, size,
};
use ytmu_player::MpvPlayer;
use ytmu_ui::{AppView, PlayerModel};
use ytmu_youtube::YtDlpCatalog;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ytmu: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let catalog = Arc::new(YtDlpCatalog::new(python())?);
    let (player, events) = MpvPlayer::new()?;

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);

            let player = cx.new(|cx| PlayerModel::new(catalog, Box::new(player), events, cx));
            let window = gpui_kit::open_window(window_options(cx), cx, |window, cx| {
                cx.new(|cx| AppView::new(player, window, cx))
            });

            // Opening a window is asynchronous, so wait for the result in a task.
            cx.spawn(async move |cx| {
                if let Err(error) = window.await {
                    eprintln!("ytmu: could not open the window: {error:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    Ok(())
}

/// The Python that has yt-dlp installed: `YTMU_PYTHON` if set, otherwise the
/// project's `.venv`.
fn python() -> PathBuf {
    env::var_os("YTMU_PYTHON").map_or_else(|| ".venv/bin/python".into(), PathBuf::from)
}

fn window_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(960.), px(640.)), cx);

    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(720.), px(400.))),
        titlebar: Some(TitlebarOptions {
            title: Some("ytmu".into()),
            ..Default::default()
        }),
        app_id: Some("ytmu".into()),
        ..Default::default()
    }
}
