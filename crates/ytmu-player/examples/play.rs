//! Plays one audio file: `cargo run -p ytmu-player --example play -- song.mp3`

use std::{env, error::Error};

use ytmu_core::{AudioPlayer, AudioSource, PlayerEvent, Volume};
use ytmu_player::MpvPlayer;

fn main() -> Result<(), Box<dyn Error>> {
    let path = env::args().nth(1).ok_or("usage: play <audio file>")?;

    let (player, events) = MpvPlayer::new()?;
    player.set_volume(Volume::new(50))?;
    player.load(&AudioSource::new(path))?;

    while let Ok(event) = events.recv_blocking() {
        match event {
            PlayerEvent::Started { duration } => println!("started, duration {duration:.1?}"),
            PlayerEvent::Position(at) => println!("  {:.1}s", at.as_secs_f64()),
            PlayerEvent::Ended => break,
            PlayerEvent::Failed(error) => return Err(error.into()),
        }
    }

    println!("finished");
    Ok(())
}
