//! Installs the Python packages that the helper needs, and keeps them current.
//!
//! They are not part of ytmu itself, because YouTube changes more often than
//! ytmu is released, and only an up-to-date yt-dlp keeps working.

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

use ytmu_core::CatalogError;

use crate::process::background_command;

const REQUIREMENTS: &str = include_str!("../../../requirements.txt");
/// The version that uv downloads.
const PYTHON_VERSION: &str = "3.13";
/// The name of the Python that is installed on this system, if there is one.
pub(crate) const SYSTEM_PYTHON: &str = if cfg!(windows) { "python" } else { "python3" };
const UPDATE_INTERVAL: Duration = Duration::from_secs(7 * 24 * 60 * 60);

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Nothing,
    Update,
    Install,
}

/// Creates Python environments and installs packages in them.
#[derive(Clone, Copy)]
enum Installer<'a> {
    /// The system's own Python. On Linux there always is one.
    Python,
    /// The uv program at this path, which brings its own Python.
    Uv(&'a Path),
}

/// Makes sure the tools are in this folder, and returns the Python to run.
///
/// `uv` is the uv program to install them with. Without it, the system needs to
/// have Python.
///
/// The first time, this downloads them, which takes about a minute. Later it
/// returns at once, except for a short weekly update.
pub fn install_tools(folder: &Path, uv: Option<&Path>) -> Result<PathBuf, CatalogError> {
    let installer = uv.map_or(Installer::Python, Installer::Uv);
    let failed = |error: io::Error| {
        CatalogError::Setup(format!("could not use {}: {error}", folder.display()))
    };
    fs::create_dir_all(folder).map_err(failed)?;
    // If ytmu is started twice, the second one waits for the first.
    let lock = File::create(folder.join("lock")).map_err(failed)?;
    lock.lock().map_err(failed)?;

    let environment = folder.join("python");
    let python = python_in(&environment);
    let record = folder.join("installed.txt");

    let installed = fs::read_to_string(&record).ok();
    let age = fs::metadata(&record)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok());

    match next_step(installed.as_deref(), contents(&python).as_deref(), age) {
        Step::Nothing => {}
        Step::Update => match installer.install_packages(&python, folder) {
            Ok(()) => write_record(&python, &record).map_err(failed)?,
            // The current version may still work, so try again next time.
            Err(error) => eprintln!("ytmu: could not update: {error}"),
        },
        Step::Install => {
            // Without a record, a half-finished installation is started over.
            let _ = fs::remove_file(&record);
            installer.create_environment(&environment, folder)?;
            installer.install_packages(&python, folder)?;
            write_record(&python, &record).map_err(failed)?;
        }
    }
    Ok(python)
}

/// Compares what was installed with what should be.
fn next_step(installed: Option<&str>, wanted: Option<&str>, age: Option<Duration>) -> Step {
    if wanted.is_none() || installed != wanted {
        Step::Install
    } else if age.is_none_or(|age| age > UPDATE_INTERVAL) {
        Step::Update
    } else {
        Step::Nothing
    }
}

/// Describes a complete installation. Packages belong to one Python version, so
/// a system upgrade to a newer one means installing them again. `None` if this
/// Python doesn't exist.
fn contents(python: &Path) -> Option<String> {
    let version = fs::canonicalize(python).ok()?; // such as /usr/bin/python3.14
    Some(format!("{}\n{REQUIREMENTS}", version.display()))
}

fn write_record(python: &Path, record: &Path) -> io::Result<()> {
    let contents = contents(python).ok_or(io::ErrorKind::NotFound)?;
    fs::write(record, contents)
}

/// Where a Python environment has its Python.
pub fn python_in(environment: &Path) -> PathBuf {
    environment.join(if cfg!(windows) {
        "Scripts/python.exe"
    } else {
        "bin/python"
    })
}

impl Installer<'_> {
    fn create_environment(self, environment: &Path, folder: &Path) -> Result<(), CatalogError> {
        let mut command = match self {
            Self::Python => {
                let mut python = background_command(SYSTEM_PYTHON);
                python.args(["-I", "-m", "venv"]);
                python
            }
            Self::Uv(program) => {
                let mut uv = uv_command(program, folder);
                uv.args(["venv", "--managed-python", "--python", PYTHON_VERSION]);
                uv
            }
        };
        run(command.arg("--clear").arg(environment))
    }

    fn install_packages(self, python: &Path, folder: &Path) -> Result<(), CatalogError> {
        let requirements = folder.join("requirements.txt");
        fs::write(&requirements, REQUIREMENTS)
            .map_err(|error| CatalogError::Setup(error.to_string()))?;

        let mut command = match self {
            Self::Python => {
                let mut pip = background_command(python);
                pip.args(["-I", "-m", "pip", "install", "--quiet"])
                    // Fail quickly when offline.
                    .args(["--retries", "1", "--timeout", "15"])
                    .args(["--disable-pip-version-check", "--no-input"]);
                pip
            }
            Self::Uv(program) => {
                let mut uv = uv_command(program, folder);
                uv.args(["pip", "install", "--python"]).arg(python);
                uv
            }
        };
        run(command.args(["--upgrade", "-r"]).arg(requirements))
    }
}

/// uv, set up to keep everything in this folder and ignore the user's own uv
/// settings.
fn uv_command(program: &Path, folder: &Path) -> Command {
    let mut uv = background_command(program);
    uv.args(["--no-config", "--no-cache", "--quiet"])
        .env("UV_PYTHON_INSTALL_DIR", folder.join("cpython"))
        // Fail quickly when offline.
        .env("UV_HTTP_RETRIES", "1")
        .env("UV_HTTP_TIMEOUT", "15");
    uv
}

fn run(command: &mut Command) -> Result<(), CatalogError> {
    let output = command.output().map_err(|error| {
        let program = command.get_program().display();
        CatalogError::Setup(format!("could not run {program}: {error}"))
    })?;
    if output.status.success() {
        return Ok(());
    }

    eprintln!("{}", String::from_utf8_lossy(&output.stderr));
    Err(CatalogError::Setup(
        "yt-dlp could not be installed. Check your internet connection and free disk space, \
         then try again."
            .into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Option<Duration> = Some(Duration::from_secs(3600));
    const MONTH: Option<Duration> = Some(Duration::from_secs(30 * 24 * 3600));

    #[test]
    fn installs_when_something_is_missing_or_different() {
        assert_eq!(next_step(None, None, None), Step::Install);
        // Interrupted before the record was written.
        assert_eq!(next_step(None, Some("3.14"), None), Step::Install);
        // The system has a new Python.
        assert_eq!(next_step(Some("3.14"), Some("3.15"), HOUR), Step::Install);
        // Python was removed.
        assert_eq!(next_step(Some("3.14"), None, HOUR), Step::Install);
    }

    #[test]
    fn updates_only_now_and_then() {
        assert_eq!(next_step(Some("3.14"), Some("3.14"), HOUR), Step::Nothing);
        assert_eq!(next_step(Some("3.14"), Some("3.14"), MONTH), Step::Update);
    }

    fn check_fresh_installation(uv: Option<&Path>) {
        let folder = tempfile::tempdir().unwrap();

        let python = install_tools(folder.path(), uv).unwrap();
        run(Command::new(&python).args(["-I", "-c", "import yt_dlp, ytmusicapi, deno"])).unwrap();

        let started = std::time::Instant::now();
        install_tools(folder.path(), uv).unwrap();
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    #[ignore = "downloads about 60 MB"]
    fn a_fresh_installation_works_and_is_kept() {
        check_fresh_installation(None);
    }

    #[test]
    #[ignore = "downloads about 90 MB, and needs the path of uv in YTMU_TEST_UV"]
    fn a_fresh_installation_with_uv_works_and_is_kept() {
        let uv = std::env::var_os("YTMU_TEST_UV").expect("YTMU_TEST_UV should be set");
        check_fresh_installation(Some(uv.as_ref()));
    }
}
