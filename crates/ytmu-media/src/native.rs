//! Windows' media overlay and macOS' Now Playing, both through souvlaki.

use std::{cell::RefCell, ffi::c_void, time::Duration};

use async_channel::{Receiver, Sender};
use souvlaki::{MediaControlEvent, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig};
use ytmu_core::{MediaCommand, MediaControls, MediaStatus, NowPlaying};

/// The player reports its position many times a second. The system shows whole
/// seconds, so it only hears about changes that it can show.
const POSITION_STEP: Duration = Duration::from_secs(1);

pub(crate) struct Native {
    // `update` takes `&self`, but souvlaki needs `&mut`.
    state: RefCell<State>,
}

struct State {
    /// `None` if the system refused them.
    controls: Option<souvlaki::MediaControls>,
    shown: Option<NowPlaying>,
}

impl Native {
    /// `window` is ytmu's window handle. Only Windows needs it.
    pub fn start(window: Option<*mut c_void>) -> (Self, Receiver<MediaCommand>) {
        let (sender, commands) = async_channel::unbounded();
        let controls = if cfg!(windows) && window.is_none() {
            eprintln!("ytmu: no media controls, as the window has no handle");
            None // souvlaki would panic
        } else {
            connect(window, sender)
                .inspect_err(|error| eprintln!("ytmu: no media controls: {error:?}"))
                .ok()
        };
        let state = RefCell::new(State {
            controls,
            shown: None,
        });
        (Self { state }, commands)
    }
}

fn connect(
    window: Option<*mut c_void>,
    commands: Sender<MediaCommand>,
) -> Result<souvlaki::MediaControls, souvlaki::Error> {
    let mut controls = souvlaki::MediaControls::new(PlatformConfig {
        display_name: "ytmu",
        dbus_name: "ytmu",
        hwnd: window,
    })?;
    controls.attach(move |event| {
        if let Some(command) = to_command(event) {
            // Fails only while ytmu is closing.
            let _ = commands.try_send(command);
        }
    })?;
    Ok(controls)
}

fn to_command(event: MediaControlEvent) -> Option<MediaCommand> {
    Some(match event {
        MediaControlEvent::Play => MediaCommand::Play,
        MediaControlEvent::Pause => MediaCommand::Pause,
        MediaControlEvent::Toggle => MediaCommand::Toggle,
        MediaControlEvent::Next => MediaCommand::Next,
        MediaControlEvent::Previous => MediaCommand::Previous,
        MediaControlEvent::Stop => MediaCommand::Stop,
        MediaControlEvent::SetPosition(MediaPosition(position)) => MediaCommand::SeekTo(position),
        MediaControlEvent::Raise => MediaCommand::Raise,
        MediaControlEvent::Quit => MediaCommand::Quit,
        _ => return None, // such as shuffle, which only the window offers
    })
}

impl MediaControls for Native {
    fn update(&self, now: NowPlaying) {
        let State { controls, shown } = &mut *self.state.borrow_mut();
        let Some(controls) = controls else {
            return;
        };
        let changes = Changes::between(shown.as_ref(), &now);
        if changes == Changes::default() {
            return;
        }
        if let Err(error) = show(controls, &now, changes) {
            eprintln!("ytmu: could not update the media controls: {error:?}");
        }
        *shown = Some(now);
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Changes {
    track: bool,
    playback: bool,
}

impl Changes {
    fn between(shown: Option<&NowPlaying>, now: &NowPlaying) -> Self {
        let Some(shown) = shown else {
            return Self {
                track: true,
                playback: true,
            };
        };
        let track = shown.track != now.track || shown.duration != now.duration;
        Self {
            track,
            // macOS forgets the position when it gets a new track.
            playback: track
                || shown.status != now.status
                || shown.position.abs_diff(now.position) >= POSITION_STEP,
        }
    }
}

fn show(
    controls: &mut souvlaki::MediaControls,
    now: &NowPlaying,
    changes: Changes,
) -> Result<(), souvlaki::Error> {
    if changes.track {
        let track = now.track.as_ref();
        controls.set_metadata(MediaMetadata {
            title: track.map(|track| track.title.as_str()),
            artist: track.map(|track| track.artist.as_str()),
            album: track.and_then(|track| track.album.as_deref()),
            cover_url: track.and_then(|track| track.artwork_url.as_deref()),
            duration: now.duration,
        })?;
    }
    if changes.playback {
        let progress = Some(MediaPosition(now.position));
        controls.set_playback(match now.status {
            MediaStatus::Stopped => MediaPlayback::Stopped,
            MediaStatus::Paused => MediaPlayback::Paused { progress },
            MediaStatus::Playing => MediaPlayback::Playing { progress },
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use ytmu_core::Volume;

    use super::*;

    fn playing_at(milliseconds: u64) -> NowPlaying {
        NowPlaying {
            track: None,
            status: MediaStatus::Playing,
            position: Duration::from_millis(milliseconds),
            duration: None,
            volume: Volume::new(50),
            has_next: false,
        }
    }

    #[test]
    fn only_visible_changes_are_sent() {
        let shown = playing_at(5_000);
        let changes = |now: &NowPlaying| {
            let Changes { track, playback } = Changes::between(Some(&shown), now);
            (track, playback)
        };

        assert_eq!(changes(&playing_at(5_200)), (false, false));
        assert_eq!(changes(&playing_at(6_000)), (false, true));
        assert_eq!(changes(&playing_at(0)), (false, true));

        let paused = NowPlaying {
            status: MediaStatus::Paused,
            ..shown.clone()
        };
        assert_eq!(changes(&paused), (false, true));

        let longer = NowPlaying {
            duration: Some(Duration::from_secs(60)),
            ..shown.clone()
        };
        assert_eq!(changes(&longer), (true, true));
    }
}
