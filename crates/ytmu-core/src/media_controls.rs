use std::time::Duration;

use crate::{Track, Volume};

/// The system's own controls for whatever is playing: media keys, headset
/// buttons, and the player shown by the desktop.
///
/// What the user does with them arrives as [`MediaCommand`]s, on a channel the
/// implementation provides.
pub trait MediaControls {
    /// Shows this to the user. Cheap enough to call for every change.
    fn update(&self, now_playing: NowPlaying);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NowPlaying {
    pub track: Option<Track>,
    pub status: MediaStatus,
    pub position: Duration,
    /// Unknown for live streams.
    pub duration: Option<Duration>,
    pub volume: Volume,
    pub has_next: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaStatus {
    Stopped,
    Paused,
    Playing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    Play,
    Pause,
    Toggle,
    Stop,
    Next,
    Previous,
    SeekTo(Duration),
    SetVolume(Volume),
    /// Bring the window to the front.
    Raise,
    Quit,
}
