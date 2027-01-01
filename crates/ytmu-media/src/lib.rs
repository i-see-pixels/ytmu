//! Connects ytmu to the system's media keys and media controls.

use async_channel::Receiver;
use ytmu_core::{MediaCommand, MediaControls};

#[cfg(target_os = "linux")]
mod mpris;

/// Starts the media controls of this system, and returns the channel their
/// commands arrive on.
///
/// Music plays fine without them, so problems are only logged.
#[cfg(target_os = "linux")]
pub fn start() -> (Box<dyn MediaControls>, Receiver<MediaCommand>) {
    let (controls, commands) = mpris::Mpris::start();
    (Box::new(controls), commands)
}

/// Not supported on this system yet: shows nothing and sends no commands.
#[cfg(not(target_os = "linux"))]
pub fn start() -> (Box<dyn MediaControls>, Receiver<MediaCommand>) {
    struct Unsupported;

    impl MediaControls for Unsupported {
        fn update(&self, _: ytmu_core::NowPlaying) {}
    }

    (Box::new(Unsupported), async_channel::unbounded().1)
}
