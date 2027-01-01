//! Starts ytmu: creates the parts of the app, connects them, and opens the
//! window. This is the only place that knows which catalog and player are used.

mod http;

use std::{env, error::Error, path::PathBuf, process::ExitCode, sync::Arc};

use gpui_kit::{App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use ytmu_player::MpvPlayer;
use ytmu_ui::{AppView, PlayerModel, SearchModel};
use ytmu_youtube::YtDlpCatalog;

use crate::http::ImageClient;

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
    let (media_controls, media_commands) = ytmu_media::start();

    gpui_kit::application()
        .with_assets(ytmu_ui::Assets)
        .with_http_client(Arc::new(ImageClient::new()))
        .run(move |cx: &mut App| {
            ytmu_ui::init(cx);

            let search = cx.new(|_| SearchModel::new(catalog.clone()));
            let player = cx.new(|cx| PlayerModel::new(catalog, Box::new(player), events, cx));
            ytmu_ui::connect_media_controls(&player, media_controls, media_commands, cx);
            let window = gpui_kit::open_window(window_options(cx), cx, |window, cx| {
                cx.new(|cx| AppView::new(search, player, window, cx))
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
    let bounds = Bounds::centered(None, size(px(1200.), px(760.)), cx);

    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(800.), px(480.))),
        titlebar: Some(TitlebarOptions {
            title: Some("ytmu".into()),
            ..Default::default()
        }),
        app_id: Some("ytmu".into()),
        ..Default::default()
    }
}
