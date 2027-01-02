use std::time::{Duration, SystemTime};

/// Plays one piece of audio at a time.
///
/// Methods only *request* a change and return quickly. What actually happens is
/// reported as [`PlayerEvent`]s, on a channel the implementation provides.
pub trait AudioPlayer {
    /// Replaces whatever is playing and starts as soon as enough is loaded.
    fn load(&self, source: &AudioSource) -> Result<(), PlayerError>;
    /// Ends playback and forgets the audio. This is not reported as `Ended`.
    fn stop(&self) -> Result<(), PlayerError>;
    fn set_paused(&self, paused: bool) -> Result<(), PlayerError>;
    /// Jumps to a position measured from the start. Fails if nothing is loaded.
    fn seek(&self, to: Duration) -> Result<(), PlayerError>;
    fn set_volume(&self, volume: Volume) -> Result<(), PlayerError>;
}

/// Where audio comes from: a file path or a URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioSource {
    location: String,
    expires: Option<SystemTime>,
}

impl AudioSource {
    pub fn new(location: impl Into<String>) -> Self {
        Self {
            location: location.into(),
            expires: None,
        }
    }

    /// Marks the source as unusable from a certain moment.
    pub fn expiring(self, expires: impl Into<Option<SystemTime>>) -> Self {
        Self {
            expires: expires.into(),
            ..self
        }
    }

    pub fn location(&self) -> &str {
        &self.location
    }

    /// `None` if it stays usable.
    pub fn expires(&self) -> Option<SystemTime> {
        self.expires
    }
}

/// A volume from 0 to 100. Larger values can't be created.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Volume(u8);

impl Volume {
    pub const MUTED: Self = Self(0);
    pub const MAX: Self = Self(100);

    /// Values above 100 become 100.
    pub fn new(percent: u8) -> Self {
        Self(percent.min(Self::MAX.0))
    }

    pub fn percent(self) -> u8 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerEvent {
    /// Sound has started. Live streams have no duration.
    Started { duration: Option<Duration> },
    /// Sent a few times per second while playing, and after a seek.
    Position(Duration),
    /// The audio played to its end.
    Ended,
    /// The audio could not be played, or stopped because of an error.
    Failed(PlayerError),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlayerError {
    #[error("the audio player could not start: {0}")]
    Init(String),
    #[error("the audio player rejected a command: {0}")]
    Command(String),
    #[error("the audio could not be played: {0}")]
    Playback(String),
}

#[cfg(test)]
mod tests {
    use super::Volume;

    #[test]
    fn volume_is_limited_to_100() {
        assert_eq!(Volume::new(35).percent(), 35);
        assert_eq!(Volume::new(250), Volume::MAX);
    }
}
