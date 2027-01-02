# ytmu: high-level design

Status: agreed, 2027-01-01. Steps 1 to 8 of the build order are done.

ytmu is a native, audio-only YouTube music player: search, play, queue. The first version has no login, library sync or downloads. How it should look is in [UI_DESIGN.md](UI_DESIGN.md).

## What the prototype showed

Throwaway Python scripts tested search → `yt-dlp` → libmpv on Ubuntu 26.04 (Wi-Fi at about 1 MB/s).

| Step | New process per request | `yt-dlp` kept running |
|---|---|---|
| Search, 5 results | 3.3-3.9 s | 1.1 s |
| Find a stream, Deno 2.9.10 | 9.3-9.8 s | 5.1-5.3 s (first one 6.5 s) |
| Find a stream, QuickJS 2025-04-26 | 41-44 s | not tested |

The "kept running" figures also include unpacking `yt-dlp` and skipping manifests it doesn't need. Once the URL is known, audio starts in 0.4-1.1 s, and seeking takes 0.4 s.

About 3.5 s of each lookup is Deno solving YouTube's JavaScript from scratch. That is CPU time, so a faster network won't remove it. Alternative YouTube clients (`android_vr`, `web_music`, `web_embedded`, `tv`) returned no playable audio.

**The design must hide a lookup of about 5 seconds.**

## Technology

| Need | Choice | Reason |
|---|---|---|
| Search, recommendations | `ytmusicapi`, in the same Python helper | Searches YouTube Music's songs, so results have artist, album, length and artwork, and no live streams. 0.4-0.8 s, against 1.4 s for `yt-dlp`, which returned re-uploads and live radio |
| Streams | `yt-dlp` + Deno, in a long-running Python helper | Works today; follows YouTube's changes; can be updated without rebuilding ytmu |
| Audio | libmpv via the `libmpv2` crate | Streaming, Opus and seeking proven here; the Rust binding plays local files |
| Media keys on Linux | MPRIS via the `mpris-server` crate | The standard that desktops use. `souvlaki` also covers macOS and Windows, but on Linux it wakes up 100 times a second and always claims there is a next track |
| UI | `gpui-kit` | Text input, sliders and virtual lists are ready-made; the player bar, track rows, queue and layout are hand-written. The first window uses only the GPUI part |

## Crates

Solid arrows are compile-time dependencies. Dotted arrows are external tools used at run time.

```mermaid
flowchart TD
    app["<b>ytmu</b><br/>binary: creates adapters, opens window"]
    ui["<b>ytmu-ui</b><br/>views, PlayerModel, SearchModel"]
    youtube["<b>ytmu-youtube</b><br/>implements MusicCatalog"]
    player["<b>ytmu-player</b><br/>implements AudioPlayer"]
    media["<b>ytmu-media</b><br/>implements MediaControls"]
    core["<b>ytmu-core</b><br/>Track, Queue, playback state, traits"]

    app --> ui
    app --> youtube
    app --> player
    app --> media
    ui --> core
    youtube --> core
    player --> core
    media --> core

    helper(["Python helper<br/>ytmusicapi, yt-dlp + Deno"])
    mpv(["libmpv"])
    yt(["YouTube"])
    speakers(["Speakers"])
    desktop(["Desktop and media keys"])

    youtube -. "JSON lines over stdin/stdout" .-> helper
    helper -. "search, stream URL" .-> yt
    player -. "C library" .-> mpv
    mpv -. "fetches audio" .-> yt
    mpv -.-> speakers
    media -. "MPRIS, or souvlaki on Windows and macOS" .-> desktop
```

| Crate | Owns | Must not know about |
|---|---|---|
| `ytmu-core` | `Track`, `Queue`, playback state, the traits below | GPUI, yt-dlp, mpv |
| `ytmu-youtube` | The helper script and its process, parsing its replies | GPUI, mpv |
| `ytmu-player` | The mpv handle and its event thread | GPUI, YouTube |
| `ytmu-media` | The system's media controls. `mpris.rs` is for Linux, and `native.rs` for Windows and macOS | GPUI, mpv, YouTube |
| `ytmu-ui` | Views, the `PlayerModel` and `SearchModel` entities, and remembering streams | Which adapters are in use |
| `ytmu` | Creating the adapters and opening the window | Everything else |

The prefix avoids a clash with Rust's built-in `core` crate. Storage gets its own crate when there is something to store.

## The Python helper

A small Python script that ytmu starts once and keeps running, so its libraries are loaded only once. It contains no app logic.

- **Protocol:** one JSON object per line. Each request has an ID that its reply repeats, so replies can arrive in any order. `yt-dlp`'s own logging goes to stderr so it can't corrupt replies.
- **Workers:** two for searches and recommendations, so they never wait behind a slow lookup, and three for lookups, each with its own `yt-dlp` instance. ytmu looks up at most one track early at a time, which leaves one for the track the user chose and one in case they change their mind.
- **Lifetime:** it starts with the app, in the background, and exits when its stdin closes, so it can't outlive ytmu. If it crashes, pending requests fail and it is restarted on the next request.

- **Installation:** `tools.rs` installs the packages in `requirements.txt` for each user, in `~/.local/share/ytmu` (`%LOCALAPPDATA%\ytmu` on Windows, `~/Library/Application Support/ytmu` on macOS), on the first start (about 45 s). It updates them at most once a week, before the helper starts, and carries on with the old ones if that fails. They aren't part of the ytmu package, because YouTube changes more often than ytmu is released, and Ubuntu's own yt-dlp is months old. Meanwhile `StartView` fills the window. Development builds use the project's `.venv` instead. Linux uses the system's Python. Windows and macOS may have none, so there ytmu comes with [uv](https://docs.astral.sh/uv/), a single program that downloads Python as well.

Rust code sees none of this: it sits behind `MusicCatalog`.

## Interfaces

A sketch; exact signatures are settled when they are built.

```rust
#[async_trait]                  // lets the UI hold any catalog as `dyn MusicCatalog`
trait MusicCatalog {            // implemented by ytmu-youtube
    async fn search(&self, query: &str) -> Result<Vec<Track>, CatalogError>;
    async fn home(&self) -> Result<Vec<Shelf>, CatalogError>;
    async fn tracks(&self, id: &CollectionId) -> Result<Vec<Track>, CatalogError>;  // of an album or playlist
    async fn similar(&self, id: &TrackId) -> Result<Vec<Track>, CatalogError>;
    async fn lyrics(&self, id: &TrackId) -> Result<Option<Lyrics>, CatalogError>;
    async fn resolve(&self, id: &TrackId) -> Result<AudioSource, CatalogError>;
}

trait AudioPlayer {             // implemented by ytmu-player
    fn load(&self, source: &AudioSource) -> Result<(), PlayerError>;
    fn stop(&self) -> Result<(), PlayerError>;
    fn set_paused(&self, paused: bool) -> Result<(), PlayerError>;
    fn seek(&self, to: Duration) -> Result<(), PlayerError>;
    fn set_volume(&self, volume: Volume) -> Result<(), PlayerError>;
}                               // plus a channel of PlayerEvent: Started, Position, Ended, Failed

trait MediaControls {           // implemented by ytmu-media
    fn update(&self, now_playing: NowPlaying);
}                               // plus a channel of MediaCommand: Play, Pause, Next, SeekTo, ...
```

`AudioSource` passes from catalog to player; views never use it. It holds a location (streams play at the same speed without yt-dlp's suggested headers) and and when it expires, which YouTube puts in the stream's address.

## Playing a track

```mermaid
sequenceDiagram
    actor User
    participant View as View (UI thread)
    participant Model as PlayerModel (UI thread)
    participant Catalog as MusicCatalog (background task)
    participant Player as AudioPlayer (mpv thread)

    User->>View: clicks a track
    View->>Model: play(track)
    Model->>View: Resolving, redraw at once
    Model->>Catalog: resolve(track id)
    Note over Catalog: about 5 s, or instant if cached
    Catalog-->>Model: AudioSource
    alt a newer track was clicked meanwhile
        Model->>Model: lookup was cancelled, nothing happens
    else still the current request
        Model->>Player: load(source)
        Model->>View: Buffering, redraw
        Player-->>Model: Started (event channel)
        Model->>View: Playing, redraw
        Model->>Catalog: resolve next track in queue
        loop while playing
            Player-->>Model: Position
            Model->>View: redraw progress
        end
    end
```

State is one enum, so impossible combinations can't be represented:

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Resolving: play track
    Resolving --> Buffering: stream found
    Buffering --> Playing: audio started
    Playing --> Paused: pause
    Paused --> Playing: resume
    Playing --> Resolving: track ended, next in queue
    Playing --> Idle: queue finished
    Resolving --> Failed: lookup error
    Buffering --> Failed: stream error
    Playing --> Failed: stream error
    Buffering --> Resolving: remembered stream no longer works
    Failed --> Resolving: retry, or next track after 3 s
```

Not drawn: clicking another track goes to `Resolving` from any state.

Rules:

1. **The UI thread never waits.** yt-dlp runs in background tasks; mpv events arrive on their own thread and reach the UI through a channel.
2. **The latest click wins.** Searches work the same way: a new one replaces the task of the old one. Starting a new lookup drops the previous task, which cancels it, and stops the current sound. `Playback` ignores player events that don't fit its state, such as late ones from the previous track.
3. **Look up early.** Resolve the next queued track when one starts, and the top search result when results appear. One at a time, and never more than that: each lookup costs about 5 s of CPU.
4. **Reuse streams.** `Lookups` keeps sources in memory until 10 minutes before they expire (about 6 hours). If a remembered one doesn't start, resolve it again once.
5. **Don't repeat work.** If a clicked track is already being looked up early, wait for that lookup instead of starting another. Skipping waits 0.3 s before a lookup, so skipping past tracks doesn't look them up.
6. **The music continues.** The queue holds the tracks the user chose, then recommended ones. When its last track starts, ytmu adds the songs YouTube Music itself would play next (`similar`, about 0.7 s for 50), leaving out those already queued. Tracks the user adds go before the recommended ones.

A track that was looked up early starts in about 0.1 s. Any other still takes about 5-9 s, so show that clearly. Keeping the JavaScript solver loaded as well might remove much of the 3.5 s, but it is untested and means customising `yt-dlp`. Leave it until the wait proves to be a problem.

## Errors

Each adapter has its own error type and maps tool output to cases the UI can act on: offline, track unavailable, Python, yt-dlp or Deno missing, helper crashed, yt-dlp out of date. An unavailable track shows its error for 3 s and the queue moves on, stopping after three failures in a row. Errors that affect every track, such as being offline, stop at once.

## Testing

- `ytmu-core`: plain unit tests for the queue and state changes.
- `ytmu-youtube`: parse saved helper replies, and run against a fake helper to cover crashes and out-of-order replies, with no network. Three tests use the real site and are ignored by default.
- `ytmu-player`: play a generated tone to mpv's `null` output.
- `ytmu-media`: plain unit tests, and one ignored-by-default test that controls it over the real desktop bus.
- `ytmu-ui`: `#[gpui_kit::test]` with fake catalog and player.

## Build order

Each step runs on its own.

1. Workspace and one GPUI window. **Done.**
2. `ytmu-core`, and libmpv playing a local file from Rust. **Done.**
3. `ytmu-youtube` with the helper; play one hardcoded track. **Done.**
4. Player bar: play/pause, seek, volume. **Done.**
5. Search and results, styled after YouTube Music. **Done.**
6. Queue, early lookups and remembered streams. **Done.**
7. Media keys on Linux (MPRIS). **Done.**
8. Packaging for Linux: a `.deb` with a menu entry and icon. **Done.**
9. macOS and Windows. **Written; not yet tried on a real computer.** GitHub Actions (`.github/workflows/build.yml`) does this for all three systems: it runs the tests, builds the app, starts it and takes a screenshot.
10. Home page, and pages for albums and playlists. **Done.**
11. Now Playing page, with large artwork, the queue and lyrics that follow the music. **Done.**
12. Repeat and shuffle. **Done.**

Ideas for later, from YouTube Music, in the suggested order: artist pages, search for albums and artists, and search suggestions; Explore (new releases, charts, moods); starting a radio from a song; a library of liked songs and history on this computer; keyboard shortcuts. Their data loads without an account. Signing in to YouTube is left out, because it means handling the user's login cookies.

## Risks

- **YouTube changes break lookups.** Keep yt-dlp updatable separately from ytmu. Its use may also conflict with YouTube's terms.
- **Lookup time depends on the computer.** The same lookups took 5 s and later 9 s on one laptop, because its CPU was running slower.
- **Slow DNS delays the start.** On one network, IPv6 name lookups intermittently hung for 15 s, which delayed mpv (and `curl`) by the same time. ytmu shows "Starting…" meanwhile. `RES_OPTIONS=no-aaaa` skips those lookups on Linux, but isn't set by ytmu because it would break IPv6-only networks.
- **Live streams don't play.** They need the HLS manifests that are skipped for speed. Song search never returns them, so they can't be picked.
- **Unsigned apps.** Windows and macOS warn about downloaded programs from unknown developers. Avoiding that takes a paid certificate or Apple account.
- **Nobody tests macOS by hand.** We have no Mac, so only what GitHub Actions checks is known to work. The app is for Apple silicon only, and needs the macOS version it was built on or newer, because it contains Homebrew's libraries. Some of those are under the GPL.
- **One package per release.** The `.deb` is linked to the library versions of the Ubuntu or Debian release it was built on. Flatpak would avoid that, but is more work.
- **Licences.** Check libmpv's build licence the `libmpv2` crate (LGPL-2.1) and `mpris-server` (MPL-2.0) before distributing.
