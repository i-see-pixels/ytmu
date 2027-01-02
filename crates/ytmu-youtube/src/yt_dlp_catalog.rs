use std::{
    io,
    path::PathBuf,
    sync::{Mutex, PoisonError},
    time::{Duration, SystemTime},
};

use async_channel::Receiver;
use async_trait::async_trait;
use serde::{Deserialize, de::DeserializeOwned};
use ytmu_core::{
    AudioSource, CatalogError, Collection, CollectionId, LyricLine, Lyrics, MusicCatalog, Shelf,
    ShelfItem, Track, TrackId,
};

use crate::{
    helper::{Failure, FailureKind, Helper, Outcome, Request},
    process::background_command,
};

/// Built into the program, so there is no extra file to find at run time.
const HELPER_SCRIPT: &str = include_str!("helper.py");

/// A [`MusicCatalog`] that searches with ytmusicapi and finds audio with yt-dlp,
/// both running in one Python process.
pub struct YtDlpCatalog {
    python: PathBuf,
    script: &'static str,
    helper: Mutex<Option<Helper>>,
}

impl YtDlpCatalog {
    /// Starts the helper. `python` must have the packages in
    /// `requirements.txt`.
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
        Helper::start(background_command(&self.python).args(["-I", "-c", self.script])).map_err(
            |error| {
                let python = self.python.display();
                CatalogError::Setup(format!("could not run Python at {python}: {error}"))
            },
        )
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

    async fn request<T: DeserializeOwned>(&self, request: Request<'_>) -> Result<T, CatalogError> {
        let outcome = self.send(request)?;

        match outcome.recv().await {
            Ok(Outcome::Ok(value)) => serde_json::from_value(value).map_err(|error| {
                CatalogError::Internal(format!("unexpected reply from the helper: {error}"))
            }),
            Ok(Outcome::Error(failure)) => Err(failure.into()),
            Err(_closed) => Err(CatalogError::Internal("the yt-dlp helper stopped".into())),
        }
    }
}

#[async_trait]
impl MusicCatalog for YtDlpCatalog {
    async fn search(&self, query: &str) -> Result<Vec<Track>, CatalogError> {
        let songs: Vec<Song> = self.request(Request::Search { query }).await?;
        Ok(songs.into_iter().map(Track::from).collect())
    }

    async fn home(&self) -> Result<Vec<Shelf>, CatalogError> {
        let shelves: Vec<FoundShelf> = self.request(Request::Home).await?;
        Ok(shelves.into_iter().map(Shelf::from).collect())
    }

    async fn tracks(&self, id: &CollectionId) -> Result<Vec<Track>, CatalogError> {
        let request = Request::Tracks {
            collection: id.as_str(),
        };
        let songs: Vec<Song> = self.request(request).await?;
        Ok(songs.into_iter().map(Track::from).collect())
    }

    async fn similar(&self, id: &TrackId) -> Result<Vec<Track>, CatalogError> {
        let request = Request::Similar { track: id.as_str() };
        let songs: Vec<Song> = self.request(request).await?;
        Ok(songs.into_iter().map(Track::from).collect())
    }

    async fn lyrics(&self, id: &TrackId) -> Result<Option<Lyrics>, CatalogError> {
        let request = Request::Lyrics { track: id.as_str() };
        let lyrics: Option<FoundLyrics> = self.request(request).await?;
        Ok(lyrics.map(Lyrics::from))
    }

    async fn resolve(&self, id: &TrackId) -> Result<AudioSource, CatalogError> {
        let request = Request::Resolve { track: id.as_str() };
        let stream: Stream = self.request(request).await?;
        let expires = stream.expires.map(Duration::from_secs);
        Ok(
            AudioSource::new(stream.url)
                .expiring(expires.map(|time| SystemTime::UNIX_EPOCH + time)),
        )
    }
}

#[derive(Deserialize)]
struct Stream {
    url: String,
    /// In seconds since 1970.
    expires: Option<u64>,
}

#[derive(Deserialize)]
struct Song {
    id: String,
    title: String,
    artists: Vec<String>,
    album: Option<String>,
    duration: Option<u64>,
    artwork_url: Option<String>,
    large_artwork_url: Option<String>,
}

impl From<Song> for Track {
    fn from(song: Song) -> Self {
        Self {
            id: TrackId::new(song.id),
            title: song.title,
            artist: join_names(&song.artists),
            album: song.album,
            duration: song.duration.map(Duration::from_secs),
            artwork_url: song.artwork_url,
            large_artwork_url: song.large_artwork_url,
        }
    }
}

#[derive(Deserialize)]
struct FoundShelf {
    title: String,
    items: Vec<FoundItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum FoundItem {
    Song(Song),
    Collection(FoundCollection),
}

#[derive(Deserialize)]
struct FoundCollection {
    id: String,
    title: String,
    description: String,
    artwork_url: Option<String>,
}

impl From<FoundShelf> for Shelf {
    fn from(shelf: FoundShelf) -> Self {
        let items = shelf.items.into_iter().map(|item| match item {
            FoundItem::Song(song) => ShelfItem::Track(song.into()),
            FoundItem::Collection(found) => ShelfItem::Collection(Collection {
                id: CollectionId::new(found.id),
                title: found.title,
                description: found.description,
                artwork_url: found.artwork_url,
            }),
        });
        Self {
            title: shelf.title,
            items: items.collect(),
        }
    }
}

#[derive(Deserialize)]
struct FoundLyrics {
    lines: Vec<FoundLine>,
    source: Option<String>,
}

#[derive(Deserialize)]
struct FoundLine {
    text: String,
    /// In milliseconds.
    start: Option<u64>,
}

impl From<FoundLyrics> for Lyrics {
    fn from(lyrics: FoundLyrics) -> Self {
        let lines = lyrics.lines.into_iter().map(|line| LyricLine {
            text: line.text,
            start: line.start.map(Duration::from_millis),
        });
        Self {
            lines: lines.collect(),
            source: lyrics.source,
        }
    }
}

/// Joins names the way YouTube Music does: "A, B & C".
fn join_names(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [name] => name.clone(),
        [first @ .., last] => format!("{} & {last}", first.join(", ")),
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
    use crate::tools::{SYSTEM_PYTHON, python_in};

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

    const FINDS_A_SONG: &str = r#"
import json, sys
for line in sys.stdin:
    r = json.loads(line)
    song = {"id": "abc", "title": r["query"], "artists": ["A", "B", "C"],
            "album": None, "duration": 205, "artwork_url": "https://art",
            "large_artwork_url": "https://large-art"}
    print(json.dumps({"id": r["id"], "ok": [song]}), flush=True)
"#;

    const FINDS_LYRICS: &str = r#"
import json, sys
for line in sys.stdin:
    r = json.loads(line)
    lines = [{"text": "La la", "start": 1500}, {"text": "", "start": None}]
    found = {"lines": lines, "source": None} if r["track"] == "song" else None
    print(json.dumps({"id": r["id"], "ok": found}), flush=True)
"#;

    fn catalog(script: &'static str) -> YtDlpCatalog {
        YtDlpCatalog::with_script(SYSTEM_PYTHON, script).expect("Python should start")
    }

    fn real_catalog() -> YtDlpCatalog {
        let python = python_in(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.venv").as_ref());
        YtDlpCatalog::new(python).unwrap()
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
    fn search_results_become_tracks() {
        let catalog = catalog(FINDS_A_SONG);

        let tracks = block_on(catalog.search("carefree")).unwrap();

        assert_eq!(
            tracks,
            [Track {
                id: TrackId::new("abc"),
                title: "carefree".into(),
                artist: "A, B & C".into(),
                album: None,
                duration: Some(Duration::from_secs(205)),
                artwork_url: Some("https://art".into()),
                large_artwork_url: Some("https://large-art".into()),
            }]
        );
    }

    #[test]
    fn a_track_can_have_lyrics_or_none() {
        let catalog = catalog(FINDS_LYRICS);
        let lyrics = |id| block_on(catalog.lyrics(&TrackId::new(id))).unwrap();

        let found = lyrics("song").expect("lyrics");
        assert_eq!(found.lines[0].text, "La la");
        assert_eq!(found.lines[0].start, Some(Duration::from_millis(1500)));
        assert_eq!(found.lines[1].start, None);
        assert_eq!(lyrics("instrumental"), None);
    }

    #[test]
    fn a_reply_of_the_wrong_shape_is_an_error() {
        let result = resolve(&catalog(FINDS_A_SONG), "a song list, not a stream");

        assert!(matches!(result, Err(CatalogError::Internal(_))));
    }

    #[test]
    fn reports_missing_python() {
        let result = YtDlpCatalog::new("/does/not/exist/python");

        assert!(matches!(result, Err(CatalogError::Setup(_))));
    }

    #[test]
    #[ignore = "needs the internet and the project's .venv"]
    fn real_search_finds_songs_with_details() {
        let catalog = real_catalog();

        let tracks = block_on(catalog.search("daft punk get lucky")).unwrap();

        let first = tracks.first().expect("at least one song");
        assert!(first.title.contains("Get Lucky"), "{first:?}");
        assert!(first.artist.contains("Daft Punk"), "{first:?}");
        assert!(first.duration.is_some() && first.artwork_url.is_some());
    }

    #[test]
    #[ignore = "needs the internet and the project's .venv"]
    fn real_recommendations_are_other_songs_with_details() {
        let get_lucky = TrackId::new("4D7u5KF7SP8");

        let tracks = block_on(real_catalog().similar(&get_lucky)).unwrap();

        let others: Vec<_> = tracks.iter().filter(|t| t.id != get_lucky).collect();
        assert!(others.len() >= 10, "{others:?}");
        for track in others {
            assert!(!track.artist.is_empty(), "{track:?}");
            assert!(track.duration.is_some() && track.artwork_url.is_some());
        }
    }

    #[test]
    #[ignore = "needs the internet and the project's .venv"]
    fn real_home_page_leads_to_tracks() {
        let catalog = real_catalog();

        let shelves = block_on(catalog.home()).unwrap();

        assert!(shelves.len() >= 3, "{shelves:?}");
        let mut items = shelves.iter().flat_map(|shelf| &shelf.items);
        let collection = items.find_map(|item| match item {
            ShelfItem::Collection(collection) => Some(collection),
            ShelfItem::Track(_) => None,
        });
        let collection = collection.expect("an album or playlist");
        assert!(collection.artwork_url.is_some(), "{collection:?}");

        let tracks = block_on(catalog.tracks(&collection.id)).unwrap();
        assert!(tracks.len() >= 3, "{tracks:?}");
        assert!(tracks.iter().all(|track| track.duration.is_some()));
    }

    #[test]
    #[ignore = "needs the internet and the project's .venv"]
    fn real_lyrics_have_times_and_can_be_missing() {
        let catalog = real_catalog();
        let (hello, instrumental) = (TrackId::new("Ei8UnOPJX7w"), TrackId::new("PP8IDd0eO6M"));

        let (found, missing) = block_on(zip(catalog.lyrics(&hello), catalog.lyrics(&instrumental)));

        let lines = found.unwrap().expect("lyrics").lines;
        assert!(lines.len() > 10, "{lines:?}");
        assert!(lines.iter().all(|line| line.start.is_some()), "{lines:?}");
        assert_eq!(missing, Ok(None));
    }

    /// Uses the real helper and the real site:
    /// `cargo test -p ytmu-youtube -- --ignored`
    #[test]
    #[ignore = "needs the internet and the project's .venv"]
    fn real_helper_finds_audio_and_reports_bad_tracks() {
        let catalog = real_catalog();
        let (good, bad) = (TrackId::new("sMcWOaJFuw0"), TrackId::new("aaaaaaaaaaa"));

        let (found, missing) = block_on(zip(catalog.resolve(&good), catalog.resolve(&bad)));

        let found = found.unwrap();
        assert!(found.location().starts_with("https://"));
        let in_an_hour = SystemTime::now() + Duration::from_secs(3600);
        assert!(found.expires().is_some_and(|expires| expires > in_an_hour));
        assert_eq!(
            missing,
            Err(CatalogError::Unavailable(
                "This video is unavailable".into()
            ))
        );
    }
}
