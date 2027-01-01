use async_channel::Receiver;
use gpui_kit::{App, Entity};
use ytmu_core::{MediaCommand, MediaControls, MediaStatus, NowPlaying, PlaybackState};

use crate::PlayerModel;

/// Lets the system's media controls follow and control the player, for as long
/// as the app runs.
pub fn connect_media_controls(
    player: &Entity<PlayerModel>,
    controls: Box<dyn MediaControls>,
    commands: Receiver<MediaCommand>,
    cx: &mut App,
) {
    controls.update(now_playing(player.read(cx)));
    cx.observe(player, move |player, cx| {
        controls.update(now_playing(player.read(cx)));
    })
    .detach();

    let player = player.downgrade();
    cx.spawn(async move |cx| {
        while let Ok(command) = commands.recv().await {
            let Some(player) = player.upgrade() else {
                return;
            };
            cx.update(|cx| carry_out(command, &player, cx));
        }
    })
    .detach();
}

fn now_playing(player: &PlayerModel) -> NowPlaying {
    let playback = player.playback();
    let track = playback.track();

    NowPlaying {
        status: match playback.state() {
            PlaybackState::Idle | PlaybackState::Failed(_) => MediaStatus::Stopped,
            PlaybackState::Paused => MediaStatus::Paused,
            // Also while loading, so that the desktop doesn't flicker between
            // two tracks.
            PlaybackState::Resolving | PlaybackState::Buffering | PlaybackState::Playing => {
                MediaStatus::Playing
            }
        },
        position: playback.position(),
        duration: playback
            .duration()
            .or_else(|| track.and_then(|track| track.duration)),
        track: track.cloned(),
        volume: player.volume(),
        has_next: player.queue().next().is_some(),
    }
}

fn carry_out(command: MediaCommand, player: &Entity<PlayerModel>, cx: &mut App) {
    player.update(cx, |player, cx| {
        let is_playing = player.playback().state() == &PlaybackState::Playing;
        match command {
            MediaCommand::Toggle => player.toggle(cx),
            MediaCommand::Play if !is_playing => player.toggle(cx),
            MediaCommand::Pause if is_playing => player.toggle(cx),
            MediaCommand::Stop => {
                if is_playing {
                    player.toggle(cx);
                }
                player.seek(Default::default(), cx);
            }
            MediaCommand::Next => player.next(cx),
            MediaCommand::Previous => player.previous(cx),
            MediaCommand::SeekTo(position) => player.seek(position, cx),
            MediaCommand::SetVolume(volume) => player.set_volume(volume, cx),
            MediaCommand::Raise => {
                for window in cx.windows() {
                    // Fails only if the window has just closed.
                    let _ = window.update(cx, |_, window, _| window.activate_window());
                }
            }
            MediaCommand::Quit => cx.quit(),
            MediaCommand::Play | MediaCommand::Pause => {} // already so
        }
    });
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc, time::Duration};

    use async_channel::Sender;
    use gpui_kit::TestAppContext;
    use ytmu_core::{AudioSource, PlayerEvent, Volume};

    use super::*;
    use crate::fakes::{Command, Fakes, track};

    struct Recorder(Rc<RefCell<Option<NowPlaying>>>);

    impl MediaControls for Recorder {
        fn update(&self, now_playing: NowPlaying) {
            self.0.replace(Some(now_playing));
        }
    }

    struct Session {
        commands: Sender<MediaCommand>,
        shown: Rc<RefCell<Option<NowPlaying>>>,
        /// In the real app, the views keep it alive.
        _player: Entity<PlayerModel>,
    }

    /// Plays track "a" with media controls connected.
    fn playing(fakes: &Fakes, cx: &mut TestAppContext) -> Session {
        let player = fakes.player_model(cx);
        let shown = Rc::default();
        let (commands, receiver) = async_channel::unbounded();
        cx.update(|cx| {
            let controls = Box::new(Recorder(Rc::clone(&shown)));
            connect_media_controls(&player, controls, receiver, cx);
            player.update(cx, |player, cx| player.play(track("a"), cx));
        });
        fakes.finish_lookup("a", Ok(AudioSource::new("a")));
        cx.run_until_parked();
        fakes.send(PlayerEvent::Started {
            duration: Some(Duration::from_secs(200)),
        });
        cx.run_until_parked();
        Session {
            commands,
            shown,
            _player: player,
        }
    }

    #[gpui_kit::test]
    fn shows_what_is_playing(cx: &mut TestAppContext) {
        let session = playing(&Fakes::new(), cx);

        let shown = session.shown.borrow().clone().unwrap();
        assert_eq!(shown.track, Some(track("a")));
        assert_eq!(shown.status, MediaStatus::Playing);
        assert_eq!(shown.duration, Some(Duration::from_secs(200)));
    }

    #[gpui_kit::test]
    fn commands_reach_the_player(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let session = playing(&fakes, cx);
        let send = |command| {
            session.commands.try_send(command).unwrap();
            cx.run_until_parked();
        };

        send(MediaCommand::Pause);
        assert_eq!(fakes.last_command(), Command::SetPaused(true));
        send(MediaCommand::Pause); // already paused, so it must not resume
        assert_eq!(fakes.last_command(), Command::SetPaused(true));
        send(MediaCommand::Play);
        assert_eq!(fakes.last_command(), Command::SetPaused(false));

        let target = Duration::from_secs(90);
        send(MediaCommand::SeekTo(target));
        assert_eq!(fakes.last_command(), Command::Seek(target));

        send(MediaCommand::SetVolume(Volume::new(20)));
        assert_eq!(fakes.last_command(), Command::SetVolume(Volume::new(20)));
        let shown = session.shown.borrow().clone().unwrap();
        assert_eq!(shown.volume, Volume::new(20));
    }
}
