use std::time::Duration;

use crate::{PlayerEvent, Track};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackState {
    /// Nothing is playing, or the track has ended.
    Idle,
    /// Finding the audio for the track.
    Resolving,
    /// The audio was found and is starting.
    Buffering,
    Playing,
    Paused,
    Failed(String),
}

/// What is playing, and the rules for how that changes.
///
/// This only keeps track; it doesn't find or play anything itself.
#[derive(Debug)]
pub struct Playback {
    state: PlaybackState,
    track: Option<Track>,
    position: Duration,
    duration: Option<Duration>,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            state: PlaybackState::Idle,
            track: None,
            position: Duration::ZERO,
            duration: None,
        }
    }
}

impl Playback {
    pub fn state(&self) -> &PlaybackState {
        &self.state
    }

    /// The current track. It is kept after it ends or fails, so that it can be
    /// played again.
    pub fn track(&self) -> Option<&Track> {
        self.track.as_ref()
    }

    pub fn position(&self) -> Duration {
        self.position
    }

    /// Unknown until the track starts, and for live streams.
    pub fn duration(&self) -> Option<Duration> {
        self.duration
    }

    pub fn can_seek(&self) -> bool {
        self.is_active() && self.duration.is_some()
    }

    pub fn begin(&mut self, track: Track) {
        *self = Self {
            state: PlaybackState::Resolving,
            track: Some(track),
            ..Self::default()
        };
    }

    pub fn source_found(&mut self) {
        self.state = PlaybackState::Buffering;
    }

    pub fn fail(&mut self, reason: impl Into<String>) {
        self.state = PlaybackState::Failed(reason.into());
    }

    pub fn set_paused(&mut self, paused: bool) {
        if self.is_active() {
            self.state = if paused {
                PlaybackState::Paused
            } else {
                PlaybackState::Playing
            };
        }
    }

    pub fn set_position(&mut self, position: Duration) {
        if self.is_active() {
            self.position = position;
        }
    }

    /// Applies what the player reports.
    ///
    /// Events travel through a channel, so some can arrive after the user has
    /// already chosen another track. Those don't fit the state and are ignored.
    pub fn apply(&mut self, event: PlayerEvent) {
        match (&self.state, event) {
            (PlaybackState::Buffering, PlayerEvent::Started { duration }) => {
                self.state = PlaybackState::Playing;
                self.duration = duration;
            }
            (_, PlayerEvent::Position(position)) => self.set_position(position),
            (PlaybackState::Playing | PlaybackState::Paused, PlayerEvent::Ended) => {
                self.state = PlaybackState::Idle;
                self.position = Duration::ZERO;
            }
            (
                PlaybackState::Buffering | PlaybackState::Playing | PlaybackState::Paused,
                PlayerEvent::Failed(error),
            ) => self.fail(error.to_string()),
            _ => {}
        }
    }

    fn is_active(&self) -> bool {
        matches!(self.state, PlaybackState::Playing | PlaybackState::Paused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PlayerError, TrackId};

    const LENGTH: Duration = Duration::from_secs(200);

    fn track(title: &str) -> Track {
        Track {
            id: TrackId::new(title),
            title: title.into(),
            artist: "Someone".into(),
            album: None,
            duration: None,
            artwork_url: None,
            large_artwork_url: None,
        }
    }

    fn playing() -> Playback {
        let mut playback = Playback::default();
        playback.begin(track("first"));
        playback.source_found();
        playback.apply(PlayerEvent::Started {
            duration: Some(LENGTH),
        });
        playback
    }

    #[test]
    fn follows_a_track_from_lookup_to_end() {
        let mut playback = Playback::default();
        assert_eq!(playback.state(), &PlaybackState::Idle);

        playback.begin(track("first"));
        assert_eq!(playback.state(), &PlaybackState::Resolving);
        playback.source_found();
        assert_eq!(playback.state(), &PlaybackState::Buffering);
        assert!(!playback.can_seek());

        playback.apply(PlayerEvent::Started {
            duration: Some(LENGTH),
        });
        assert_eq!(playback.state(), &PlaybackState::Playing);
        assert!(playback.can_seek());

        playback.apply(PlayerEvent::Ended);
        assert_eq!(playback.state(), &PlaybackState::Idle);
        assert_eq!(playback.track(), Some(&track("first")));
    }

    #[test]
    fn late_events_from_the_previous_track_are_ignored() {
        let mut playback = playing();
        playback.begin(track("second"));

        playback.apply(PlayerEvent::Position(Duration::from_secs(90)));
        playback.apply(PlayerEvent::Ended);
        playback.apply(PlayerEvent::Failed(PlayerError::Playback("old".into())));

        assert_eq!(playback.state(), &PlaybackState::Resolving);
        assert_eq!(playback.position(), Duration::ZERO);
        assert_eq!(playback.duration(), None);
    }

    #[test]
    fn pausing_only_affects_a_track_that_has_started() {
        let mut playback = playing();
        playback.set_paused(true);
        assert_eq!(playback.state(), &PlaybackState::Paused);

        playback.begin(track("second"));
        playback.set_paused(true);
        assert_eq!(playback.state(), &PlaybackState::Resolving);
    }
}
