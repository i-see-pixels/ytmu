use std::{ffi::OsStr, process::Command};

/// Like [`Command::new`], for programs that work in the background.
///
/// On Windows, a program without a window would otherwise open a console.
pub(crate) fn background_command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut, reason = "only changed on Windows")]
    let mut command = Command::new(program);

    #[cfg(windows)]
    {
        use std::{
            io,
            os::windows::{io::AsRawHandle, process::CommandExt},
            process::Stdio,
        };

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);

        // Started from the Start menu, ytmu has no stderr to share, and Python
        // needs one.
        if io::stderr().as_raw_handle().is_null() {
            command.stderr(Stdio::null());
        }
    }
    command
}
