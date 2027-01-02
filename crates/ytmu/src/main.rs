//! Starts ytmu: creates the parts of the app, connects them, and opens the
//! window. This is the only place that knows which catalog and player are used.

// Without this, Windows opens a console next to the window. In a debug build, that
// is where messages appear.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod http;
#[cfg(target_os = "macos")]
mod menu;

use std::{
    env,
    error::Error,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
};

use gpui_kit::{
    App, AppContext, Bounds, Context, QuitMode, TitlebarOptions, Window, WindowBounds,
    WindowOptions, px, size,
};
use ytmu_core::{CatalogError, MusicCatalog};
use ytmu_player::MpvPlayer;
use ytmu_ui::{AppView, PlayerModel, SearchModel, StartView};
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
    let (player, events) = MpvPlayer::new()?;

    // Called when the catalog is ready, to put the app in the window.
    let open = move |catalog: Arc<dyn MusicCatalog>, window: &mut Window, cx: &mut App| {
        let search = cx.new(|_| SearchModel::new(Arc::clone(&catalog)));
        let player =
            cx.new(|cx| PlayerModel::new(Arc::clone(&catalog), Box::new(player), events, cx));
        let (media_controls, media_commands) = ytmu_media::start(window);
        ytmu_ui::connect_media_controls(&player, media_controls, media_commands, cx);
        cx.new(|cx| AppView::new(catalog, search, player, window, cx))
            .into()
    };

    gpui_kit::application()
        .with_assets(ytmu_ui::Assets)
        .with_http_client(Arc::new(ImageClient::new()))
        // On macOS too, where apps usually stay open without a window.
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            ytmu_ui::init(cx);
            #[cfg(target_os = "macos")]
            menu::init(cx);

            let window = gpui_kit::open_window(window_options(cx), cx, |window, cx| {
                cx.new(|cx| {
                    let open = |catalog, window: &mut Window, cx: &mut Context<StartView>| {
                        open(catalog, window, cx)
                    };
                    StartView::new(Arc::new(connect), open, window, cx)
                })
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

/// Starts the catalog, after installing what it needs if necessary.
fn connect() -> Result<Arc<dyn MusicCatalog>, CatalogError> {
    Ok(Arc::new(YtDlpCatalog::new(python()?)?))
}

/// The Python that has yt-dlp: `YTMU_PYTHON` if set, then the project's `.venv`
/// during development, and otherwise one that ytmu installs for this user.
fn python() -> Result<PathBuf, CatalogError> {
    if let Some(python) = env::var_os("YTMU_PYTHON") {
        return Ok(python.into());
    }

    let project = ytmu_youtube::python_in(Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../.venv"
    )));
    if cfg!(debug_assertions) && project.exists() {
        return Ok(project);
    }

    let data = dirs::data_local_dir()
        .ok_or_else(|| CatalogError::Setup("there is no folder for user data".into()))?;
    ytmu_youtube::install_tools(&data.join("ytmu"), bundled_uv().as_deref())
}

/// The uv program that is shipped next to ytmu on systems that don't come with
/// Python.
fn bundled_uv() -> Option<PathBuf> {
    if cfg!(target_os = "linux") {
        return None;
    }
    let ytmu = env::current_exe().ok()?;
    Some(ytmu.with_file_name(format!("uv{}", env::consts::EXE_SUFFIX)))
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
