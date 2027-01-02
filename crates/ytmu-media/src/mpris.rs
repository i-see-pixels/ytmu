//! Media controls for Linux, through MPRIS: a D-Bus interface that desktops
//! use to find and control media players.

use std::{fmt::Write, process, thread, time::Duration};

use async_channel::{Receiver, Sender};
use futures_lite::future;
use mpris_server::{Metadata, PlaybackStatus, Player, Time, TrackId, zbus};
use ytmu_core::{MediaCommand, MediaControls, MediaStatus, NowPlaying, Track, Volume};

/// A change in position larger than this is a jump, not just music playing.
const JUMP: Duration = Duration::from_secs(1);

pub struct Mpris {
    updates: Sender<NowPlaying>,
}

impl MediaControls for Mpris {
    fn update(&self, now_playing: NowPlaying) {
        // Fails if MPRIS isn't available, which has been logged already.
        let _ = self.updates.try_send(now_playing);
    }
}

impl Mpris {
    /// Connects to the desktop on a thread of its own, which ends when the
    /// returned value is dropped.
    pub fn start() -> (Self, Receiver<MediaCommand>) {
        let (updates, new_updates) = async_channel::unbounded();
        let (commands, new_commands) = async_channel::unbounded();

        let thread = thread::Builder::new().name("mpris".into()).spawn(move || {
            if let Err(error) = future::block_on(serve(new_updates, commands)) {
                eprintln!("ytmu: media keys are not available: {error}");
            }
        });
        if let Err(error) = thread {
            eprintln!("ytmu: media keys are not available: {error}");
        }
        (Self { updates }, new_commands)
    }
}

/// Answers the desktop, and passes on updates until there can't be any more.
async fn serve(updates: Receiver<NowPlaying>, commands: Sender<MediaCommand>) -> zbus::Result<()> {
    // The process ID keeps the name unique if ytmu is started twice.
    let player = Player::builder(&format!("ytmu.instance{}", process::id()))
        .identity("ytmu")
        .desktop_entry("ytmu") // for its icon
        .can_raise(true)
        .can_quit(true)
        .can_control(true)
        .build()
        .await?;
    forward_commands(&player, &commands);

    let show_updates = async {
        let mut position = Duration::ZERO;
        while let Ok(mut now_playing) = updates.recv().await {
            // Only the latest matters.
            while let Ok(newer) = updates.try_recv() {
                now_playing = newer;
            }
            show(&player, &now_playing, position).await?;
            position = now_playing.position;
        }
        Ok(())
    };
    let answer = async {
        player.run().await;
        Ok(())
    };
    future::or(show_updates, answer).await
}

fn forward_commands(player: &Player, commands: &Sender<MediaCommand>) {
    let send = |command| {
        let commands = commands.clone();
        move |_: &Player| {
            let _ = commands.try_send(command);
        }
    };
    player.connect_play(send(MediaCommand::Play));
    player.connect_pause(send(MediaCommand::Pause));
    player.connect_play_pause(send(MediaCommand::Toggle));
    player.connect_stop(send(MediaCommand::Stop));
    player.connect_next(send(MediaCommand::Next));
    player.connect_previous(send(MediaCommand::Previous));
    player.connect_raise(send(MediaCommand::Raise));
    player.connect_quit(send(MediaCommand::Quit));

    player.connect_seek({
        let commands = commands.clone();
        move |player, by| {
            let target = to_duration(player.position().saturating_add(by));
            // MPRIS: seeking past the end acts like "next".
            let past_end = player
                .metadata()
                .length()
                .is_some_and(|l| to_duration(l) < target);
            let _ = commands.try_send(match past_end {
                true => MediaCommand::Next,
                false => MediaCommand::SeekTo(target),
            });
        }
    });
    player.connect_set_position({
        let commands = commands.clone();
        move |player, track, position| {
            // The track may have changed since the desktop sent this.
            if player.metadata().trackid().as_ref() == Some(track) && !position.is_negative() {
                let _ = commands.try_send(MediaCommand::SeekTo(to_duration(position)));
            }
        }
    });
    player.connect_set_volume({
        let commands = commands.clone();
        move |_, volume| {
            // Converting to `u8` also keeps the number within 0 to 255.
            let volume = Volume::new((volume * 100.).round() as u8);
            let _ = commands.try_send(MediaCommand::SetVolume(volume));
        }
    });
}

/// Each of these tells the desktop only if the value is different.
async fn show(player: &Player, now: &NowPlaying, previous: Duration) -> zbus::Result<()> {
    let has_track = now.track.is_some();
    let metadata = describe(now);
    let same_track = player.metadata().trackid() == metadata.trackid();

    player.set_metadata(metadata).await?;
    player.set_position(to_time(now.position));
    player
        .set_playback_status(match now.status {
            MediaStatus::Stopped => PlaybackStatus::Stopped,
            MediaStatus::Paused => PlaybackStatus::Paused,
            MediaStatus::Playing => PlaybackStatus::Playing,
        })
        .await?;
    player
        .set_volume(f64::from(now.volume.percent()) / 100.)
        .await?;
    player.set_can_play(has_track).await?;
    player.set_can_pause(has_track).await?;
    player.set_can_go_previous(has_track).await?;
    player.set_can_go_next(now.has_next).await?;
    player.set_can_seek(now.duration.is_some()).await?;

    // The desktop counts along by itself, so it only hears about jumps.
    if same_track && now.position.abs_diff(previous) > JUMP {
        player.seeked(to_time(now.position)).await?;
    }
    Ok(())
}

fn describe(now: &NowPlaying) -> Metadata {
    let mut metadata = Metadata::new();
    if let Some(track) = &now.track {
        metadata.set_trackid(Some(track_id(track)));
        metadata.set_title(Some(&track.title));
        metadata.set_artist(Some([&track.artist]));
        metadata.set_album(track.album.as_ref());
        metadata.set_art_url(track.artwork_url.as_ref());
        metadata.set_length(now.duration.map(to_time));
    }
    metadata
}

/// MPRIS wants a D-Bus path, which can't contain every character of our IDs.
fn track_id(track: &Track) -> TrackId {
    let mut path = String::from("/ytmu/track/");
    for byte in track.id.as_str().bytes() {
        let _ = write!(path, "{byte:02x}"); // writing to a `String` can't fail
    }
    TrackId::try_from(path).unwrap_or(TrackId::NO_TRACK)
}

fn to_time(duration: Duration) -> Time {
    Time::from_micros(i64::try_from(duration.as_micros()).unwrap_or(i64::MAX))
}

/// Negative times become zero.
fn to_duration(time: Time) -> Duration {
    Duration::from_micros(u64::try_from(time.as_micros()).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now_playing() -> NowPlaying {
        NowPlaying {
            track: Some(Track {
                id: ytmu_core::TrackId::new("a-_Z"),
                title: "A Song".into(),
                artist: "Someone".into(),
                album: None,
                duration: None,
                artwork_url: Some("https://art".into()),
                large_artwork_url: None,
            }),
            status: MediaStatus::Playing,
            position: Duration::from_secs(5),
            duration: Some(Duration::from_secs(200)),
            volume: Volume::new(50),
            has_next: false,
        }
    }

    #[test]
    fn describes_the_track() {
        let metadata = describe(&now_playing());

        assert_eq!(metadata.trackid().unwrap().as_str(), "/ytmu/track/612d5f5a");
        assert_eq!(metadata.title(), Some("A Song"));
        assert_eq!(metadata.length(), Some(Time::from_secs(200)));
        assert_eq!(metadata.album(), None);
    }

    #[test]
    fn times_before_the_start_become_zero() {
        assert_eq!(to_duration(Time::from_secs(-5)), Duration::ZERO);
        assert_eq!(to_duration(Time::from_millis(1500)).as_millis(), 1500);
    }

    /// Acts as the desktop would.
    #[test]
    #[ignore = "needs a desktop session"]
    fn a_desktop_sees_the_track_and_controls_it() {
        let (controls, commands) = Mpris::start();
        controls.update(now_playing());

        future::block_on(async {
            let desktop = zbus::Connection::session().await.unwrap();
            let player = zbus::Proxy::new(
                &desktop,
                format!("org.mpris.MediaPlayer2.ytmu.instance{}", process::id()),
                "/org/mpris/MediaPlayer2",
                "org.mpris.MediaPlayer2.Player",
            )
            .await
            .unwrap();

            let mut status = String::new();
            for _ in 0..100 {
                status = player
                    .get_property("PlaybackStatus")
                    .await
                    .unwrap_or_default();
                if status == "Playing" {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(status, "Playing");
            assert!(!player.get_property::<bool>("CanGoNext").await.unwrap());

            player.call_method("PlayPause", &()).await.unwrap();
            assert_eq!(commands.recv().await, Ok(MediaCommand::Toggle));

            player
                .call_method("Seek", &(10_000_000_i64,))
                .await
                .unwrap();
            let target = Duration::from_secs(15);
            assert_eq!(commands.recv().await, Ok(MediaCommand::SeekTo(target)));
        });
    }
}
