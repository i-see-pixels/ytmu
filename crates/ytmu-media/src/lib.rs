//! Connects ytmu to the system's media keys and media controls.

use async_channel::Receiver;
use raw_window_handle::HasWindowHandle;
use ytmu_core::{MediaCommand, MediaControls};

#[cfg(target_os = "linux")]
mod mpris;
#[cfg(not(target_os = "linux"))]
mod native;

/// Starts the media controls of this system, and returns the channel their
/// commands arrive on. Windows connects them to a window.
///
/// Music plays fine without them, so problems are only logged.
#[cfg(target_os = "linux")]
pub fn start(_window: &impl HasWindowHandle) -> (Box<dyn MediaControls>, Receiver<MediaCommand>) {
    let (controls, commands) = mpris::Mpris::start();
    (Box::new(controls), commands)
}

#[cfg(not(target_os = "linux"))]
pub fn start(window: &impl HasWindowHandle) -> (Box<dyn MediaControls>, Receiver<MediaCommand>) {
    use raw_window_handle::RawWindowHandle;

    let handle = match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => Some(handle.hwnd.get() as *mut _),
        _ => None,
    };
    let (controls, commands) = native::Native::start(handle);
    (Box::new(controls), commands)
}
