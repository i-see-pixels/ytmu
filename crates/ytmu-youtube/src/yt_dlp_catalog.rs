use std::{
    io,
    path::PathBuf,
    process::Command,
    sync::{Mutex, PoisonError},
};

use async_channel::Receiver;
use async_trait::async_trait;
use ytmu_core::{AudioSource, CatalogError, MusicCatalog, TrackId};

use crate::helper::{Failure, FailureKind, Helper, Outcome, Request};

/// Built into the program, so there is no extra file to find at run time.
const HELPER_SCRIPT: &str = include_str!("helper.py");

/// A [`MusicCatalog`] that asks yt-dlp, running in a Python process.
pub struct YtDlpCatalog {
    python: PathBuf,
    script: &'static str,
    helper: Mutex<Option<Helper>>,
}

impl YtDlpCatalog {
    /// Starts the helper. `python` must be able to import `yt_dlp`.
    ///
    /// This returns before yt-dlp is loaded, so problems with yt-dlp itself
    /// are reported by the first request.
    pub fn new(python: impl Into<PathBuf>) -> Result<Self, CatalogError> {
        Self::with_script(python, HELPER_SCRIPT)
    }

    fn with_script(python: impl Into<PathBuf>, script: &'static str) -> Result<Self, CatalogError> {
        let catalog = Self {
            python: python.into(),
            script,
            helper: Mutex::new(None),
        };
        let helper = catalog.start_helper()?;
        *catalog
            .helper
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(helper);
        Ok(catalog)
    }

    fn start_helper(&self) -> Result<Helper, CatalogError> {
        // -I: ignore Python settings and modules from the user's environment.
        Helper::start(Command::new(&self.python).args(["-I", "-c", self.script])).map_err(|error| {
            let python = self.python.display();
            CatalogError::Setup(format!("could not run Python at {python}: {error}"))
        })
    }

    /// Sends a request, first replacing the helper if it has stopped.
    fn send(&self, request: Request<'_>) -> Result<Receiver<Outcome>, CatalogError> {
        let mut slot = self.helper.lock().unwrap_or_else(PoisonError::into_inner);

        let helper = match slot.take() {
            Some(helper) if !helper.has_stopped() => slot.insert(helper),
            _ => slot.insert(self.start_helper()?),
        };
        helper.send(request).map_err(|error: io::Error| {
            CatalogError::Internal(format!("the yt-dlp helper stopped: {error}"))
        })
    }
}

#[async_trait]
impl MusicCatalog for YtDlpCatalog {
    async fn resolve(&self, id: &TrackId) -> Result<AudioSource, CatalogError> {
        let outcome = self.send(Request::Resolve { track: id.as_str() })?;

        match outcome.recv().await {
            Ok(Outcome::Ok(stream)) => Ok(AudioSource::new(stream.url)),
            Ok(Outcome::Error(failure)) => Err(failure.into()),
            Err(_closed) => Err(CatalogError::Internal("the yt-dlp helper stopped".into())),
        }
    }
}

impl From<Failure> for CatalogError {
    fn from(Failure { kind, message }: Failure) -> Self {
        match kind {
            FailureKind::Unavailable => Self::Unavailable(message),
            FailureKind::Connection => Self::Connection(message),
            FailureKind::Setup => Self::Setup(message),
            FailureKind::Internal => Self::Internal(message),
        }
    }
}

#[cfg(test)]
mod tests {
    use futures_lite::future::{block_on, zip};

    use super::*;

    /// Waits for two requests, then answers the second one first.
    const REVERSES_REPLIES: &str = r#"
import json, sys
requests = [json.loads(sys.stdin.readline()) for _ in range(2)]
for r in reversed(requests):
    print(json.dumps({"id": r["id"], "ok": {"url": "audio for " + r["track"]}}), flush=True)
sys.stdin.read()
"#;

    /// What happens depends on the track that is asked for.
    const MISBEHAVES: &str = r#"
import json, sys
for line in sys.stdin:
    r = json.loads(line)
    if r["track"] == "crash":
        sys.exit(1)
    if r["track"] == "garbage":
        print("this is not JSON", flush=True)
    elif r["track"] == "blocked":
        error = {"kind": "unavailable", "message": "blocked in your country"}
        print(json.dumps({"id": r["id"], "error": error}), flush=True)
    else:
        print(json.dumps({"id": r["id"], "ok": {"url": "fine"}}), flush=True)
"#;

    fn catalog(script: &'static str) -> YtDlpCatalog {
        YtDlpCatalog::with_script("python3", script).expect("python3 should start")
    }

    fn resolve(catalog: &YtDlpCatalog, id: &str) -> Result<AudioSource, CatalogError> {
        block_on(catalog.resolve(&TrackId::new(id)))
    }

    #[test]
    fn replies_reach_the_right_request_in_any_order() {
        let catalog = catalog(REVERSES_REPLIES);
        let (first, second) = (TrackId::new("first"), TrackId::new("second"));

        let results = block_on(zip(catalog.resolve(&first), catalog.resolve(&second)));

        assert_eq!(results.0, Ok(AudioSource::new("audio for first")));
        assert_eq!(results.1, Ok(AudioSource::new("audio for second")));
    }

    #[test]
    fn recovers_after_the_helper_crashes() {
        let catalog = catalog(MISBEHAVES);

        let crashed = resolve(&catalog, "crash");

        assert!(matches!(crashed, Err(CatalogError::Internal(_))));
        assert_eq!(resolve(&catalog, "ok"), Ok(AudioSource::new("fine")));
    }

    #[test]
    fn an_unreadable_reply_fails_instead_of_hanging() {
        let catalog = catalog(MISBEHAVES);

        let garbage = resolve(&catalog, "garbage");

        assert!(matches!(garbage, Err(CatalogError::Internal(_))));
        assert_eq!(resolve(&catalog, "ok"), Ok(AudioSource::new("fine")));
    }

    #[test]
    fn reports_why_a_track_is_unavailable() {
        assert_eq!(
            resolve(&catalog(MISBEHAVES), "blocked"),
            Err(CatalogError::Unavailable("blocked in your country".into()))
        );
    }

    #[test]
    fn reports_missing_python() {
        let result = YtDlpCatalog::new("/does/not/exist/python");

        assert!(matches!(result, Err(CatalogError::Setup(_))));
    }

    /// Uses the real helper and the real site:
    /// `cargo test -p ytmu-youtube -- --ignored`
    #[test]
    #[ignore = "needs the internet and the project's .venv"]
    fn real_helper_finds_audio_and_reports_bad_tracks() {
        let python = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.venv/bin/python");
        let catalog = YtDlpCatalog::new(python).unwrap();
        let (good, bad) = (TrackId::new("sMcWOaJFuw0"), TrackId::new("aaaaaaaaaaa"));

        let (found, missing) = block_on(zip(catalog.resolve(&good), catalog.resolve(&bad)));

        assert!(found.unwrap().location().starts_with("https://"));
        assert_eq!(
            missing,
            Err(CatalogError::Unavailable(
                "This video is unavailable".into()
            ))
        );
    }
}
