//! Plays one YouTube track without the UI: `cargo run --example play_track`
//!
//! Pass a video ID to play something else. Needs the project's `.venv`.

use std::{env, error::Error, time::Instant};

use futures_lite::future::block_on;
use ytmu_core::{AudioPlayer, MusicCatalog, PlayerEvent, TrackId, Volume};
use ytmu_player::MpvPlayer;
use ytmu_youtube::YtDlpCatalog;

/// "Carefree" by Kevin MacLeod.
const DEFAULT_TRACK: &str = "sMcWOaJFuw0";

fn main() -> Result<(), Box<dyn Error>> {
    let id = TrackId::new(env::args().nth(1).unwrap_or(DEFAULT_TRACK.into()));

    let catalog = YtDlpCatalog::new(ytmu_youtube::python_in(".venv".as_ref()))?;
    let (player, events) = MpvPlayer::new()?;
    player.set_volume(Volume::new(50))?;

    println!("looking up {}...", id.as_str());
    let started = Instant::now();
    let source = block_on(catalog.resolve(&id))?;
    println!("found after {:.1?}", started.elapsed());

    player.load(&source)?;
    while let Ok(event) = events.recv_blocking() {
        match event {
            PlayerEvent::Started { duration } => {
                println!(
                    "playing after {:.1?}, duration {duration:.0?}",
                    started.elapsed()
                );
            }
            PlayerEvent::Position(at) => println!("  {:.1}s", at.as_secs_f64()),
            PlayerEvent::Ended => break,
            PlayerEvent::Failed(error) => return Err(error.into()),
        }
    }
    Ok(())
}
