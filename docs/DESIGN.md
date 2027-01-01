# ytmu: high-level design

Status: proposed, 2027-01-01. No Rust code exists yet.

ytmu is a native, audio-only YouTube music player: search, play, queue. The first version has no login, library sync or downloads.

## What the prototype showed

A throwaway Python script tested search → `yt-dlp` → libmpv on Ubuntu 26.04 (Wi-Fi at about 1 MB/s).

| Step | Time |
|---|---|
| Search, 5 results | 3.3-3.9 s |
| Find a stream, QuickJS 2025-04-26 | 41-44 s |
| Find a stream, Deno 2.9.10 | 9.3-9.8 s |
| Find a stream, Deno, `yt-dlp` unpacked, manifests skipped | 6.5 s (one run) |
| Audio starts once the URL is known | 0.4-1.1 s |
| Seek | 0.4 s |

Most of the lookup is CPU time spent on YouTube's JavaScript, so a faster network won't remove it. Alternative YouTube clients (`android_vr`, `web_music`, `web_embedded`, `tv`) returned no playable audio.

**The design must hide a 6-10 second lookup.**

## Technology

| Need | Choice | Reason |
|---|---|---|
| Search and streams | `yt-dlp` + Deno, as subprocesses | Works today; follows YouTube's changes; can be updated without rebuilding ytmu |
| Audio | libmpv via the `libmpv2` crate | Streaming, Opus and seeking proven here. The Rust binding is not yet tested |
| UI | `gpui-kit` | Text input, sliders and virtual lists are ready-made; the first views are hand-written for learning |

## Crates

Solid arrows are compile-time dependencies. Dotted arrows are external tools used at run time.

```mermaid
flowchart TD
    app["<b>ytmu</b><br/>binary: creates adapters, opens window"]
    ui["<b>ytmu-ui</b><br/>views, PlayerModel"]
    youtube["<b>ytmu-youtube</b><br/>implements MusicCatalog"]
    player["<b>ytmu-player</b><br/>implements AudioPlayer"]
    core["<b>ytmu-core</b><br/>Track, Queue, playback state, traits"]

    app --> ui
    app --> youtube
    app --> player
    ui --> core
    youtube --> core
    player --> core

    ytdlp(["yt-dlp + Deno"])
    mpv(["libmpv"])
    yt(["YouTube"])
    speakers(["Speakers"])

    youtube -. subprocess .-> ytdlp
    ytdlp -. "search, stream URL" .-> yt
    player -. "C library" .-> mpv
    mpv -. "fetches audio" .-> yt
    mpv -.-> speakers
```

| Crate | Owns | Must not know about |
|---|---|---|
| `ytmu-core` | `Track`, `Queue`, playback state, the traits below | GPUI, yt-dlp, mpv |
| `ytmu-youtube` | Running yt-dlp, parsing its JSON, caching streams | GPUI, mpv |
| `ytmu-player` | The mpv handle and its event thread | GPUI, YouTube |
| `ytmu-ui` | Views and the `PlayerModel` entity | Which adapters are in use |
| `ytmu` | Creating the adapters and opening the window | Everything else |

The prefix avoids a clash with Rust's built-in `core` crate. Storage gets its own crate when there is something to store.

## Interfaces

A sketch; exact signatures are settled when they are built.

```rust
trait MusicCatalog {            // implemented by ytmu-youtube
    async fn search(&self, query: &str) -> Result<Vec<Track>, CatalogError>;
    async fn resolve(&self, id: &TrackId) -> Result<AudioSource, CatalogError>;
}

trait AudioPlayer {             // implemented by ytmu-player
    fn load(&self, source: AudioSource) -> Result<(), PlayerError>;
    fn set_paused(&self, paused: bool) -> Result<(), PlayerError>;
    fn seek(&self, to: Duration) -> Result<(), PlayerError>;
    fn set_volume(&self, volume: Volume) -> Result<(), PlayerError>;
}                               // plus a channel of PlayerEvent: Started, Position, Ended, Failed
```

`AudioSource` (URL, headers, expiry) passes from catalog to player; views never use it.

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
    Note over Catalog: 6-10 s, or instant if cached
    Catalog-->>Model: AudioSource
    alt a newer track was clicked meanwhile
        Model->>Model: ignore this result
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
    Failed --> Resolving: skip to next track
    Failed --> Idle: queue finished or 3 failures in a row
```

Not drawn: clicking another track goes to `Resolving` from any state.

Rules:

1. **The UI thread never waits.** yt-dlp runs in background tasks; mpv events arrive on their own thread and reach the UI through a channel.
2. **The latest click wins.** Each play request has an ID, and results for older requests are ignored.
3. **Look ahead.** When a track starts, resolve the next one in the queue, so moving on is near-instant.
4. **Reuse streams.** Cache sources in memory until shortly before they expire (about 6 hours). If one fails early, resolve again once.
5. **Limit lookups.** Run at most two at a time, since each uses a CPU core for seconds. A clicked track goes before look-ahead.

A first click on a track that isn't cached still waits 6-10 seconds. Show that clearly. If it's too slow in use, try keeping a yt-dlp process running to avoid repeated startup and solving work.

## Errors

Each adapter has its own error type and maps tool output to cases the UI can act on: offline, track unavailable, yt-dlp or Deno missing, yt-dlp out of date. An unplayable track shows its error and the queue moves on, stopping after three failures in a row.

## Testing

- `ytmu-core`: plain unit tests for the queue and state changes.
- `ytmu-youtube`: parse saved yt-dlp JSON, with no network. One ignored-by-default test uses the real site.
- `ytmu-player`: play a generated tone to mpv's `null` output.
- `ytmu-ui`: `#[gpui::test]` with fake catalog and player.

## Build order

Each step runs on its own.

1. Workspace and one GPUI window.
2. `ytmu-core`, and libmpv playing a local file from Rust. Proves the binding.
3. `ytmu-youtube`; play one hardcoded track.
4. Player bar: play/pause, seek, volume.
5. Search and results.
6. Queue, look-ahead and stream cache.
7. Media keys (MPRIS on Linux), then packaging, then macOS and Windows.

## Risks

- **YouTube changes break lookups.** Keep yt-dlp updatable separately from ytmu. Its use may also conflict with YouTube's terms.
- **Shipping size.** Deno's download is 43 MB. Start by using installed copies of the tools; decide on bundling at packaging time.
- **Licences.** Check libmpv's build licence and the `libmpv2` crate (LGPL-2.1) before distributing.
