# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

`ytmu` is a desktop music player for YouTube in Rust. It is **audio only: it never shows video**. It is built on [GPUI](https://gpui.rs) (Zed's GPU-accelerated UI framework). Targets are Linux, macOS and Windows. **Linux comes first**, but platform-specific code must stay isolated so the other two can be added later.

**Status (2027-01-02):** steps 1 to 8 of the build order in `docs/DESIGN.md` are done, and step 9 (Windows and macOS) is written but not yet tried on a real computer. The user can test Windows, but has no Mac. Steps 10 to 12 (home, album and playlist pages, the Now Playing page with lyrics, repeat and shuffle) are done too; ideas for later are listed there. The app shows YouTube Music's home page, albums and playlists, searches its songs and plays the one you click, with play/pause, seek, volume and a queue that continues with YouTube Music's recommendations, and media keys work on Linux, and it can be packaged as a `.deb`.

## Working with the user

This is also a learning project: the user wants to understand how Rust applications are built, and asked to be guided while building it.

- Build in small increments that each compile and run. Don't generate large parts of the app in one go.
- Before each increment, say what is being built and why it's designed that way. Afterwards, point to the lines that show the Rust or GPUI concept involved (ownership, traits, `Entity`, async tasks, ...).
- When a design pattern is introduced, name it and say what problem it solves here. Don't add patterns the code doesn't need yet.
- Explain non-obvious compiler errors instead of silently fixing them.

## Commands

The first build takes about 6 minutes; after that, rebuilding our own crates takes seconds.

```bash
python3 -m venv .venv && .venv/bin/pip install -r requirements.txt  # once: ytmusicapi, yt-dlp and Deno

cargo run                                       # run the app (uses .venv; set YTMU_PYTHON to use another Python)
cargo run -p ytmu-player --example play -- <file>  # hear the player without the UI
cargo run --example play_track                     # find and play a YouTube track (needs .venv)
cargo check --workspace                         # fast type check
cargo test --workspace                          # all tests
cargo test -p <crate> <test_name>               # a single test
cargo test -p ytmu-youtube -- --ignored         # the tests that use the real site, and one that installs the tools
cargo test -p ytmu-media -- --ignored           # the test that needs a desktop session
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
packaging/linux/build-deb.sh                    # build target/ytmu_*.deb (first time: over 10 minutes)
```

On Windows (PowerShell, with Rust and the Visual Studio C++ build tools):

```powershell
py -m venv .venv; .venv\Scripts\pip install -r requirements.txt  # once
packaging\windows\get-libraries.ps1    # once: libmpv and uv, into target\windows
cargo run
packaging\windows\build-zip.ps1        # build target\ytmu-*-windows-x64.zip
```

On macOS: `brew install mpv dylibbundler`, then `cargo run` or `packaging/macos/build-app.sh`. `.github/workflows/build.yml` tests, builds and starts the app on all three systems on every push to `main`, so Linux is also checked when developing on Windows. It doesn't run the tests that use YouTube, which often blocks such servers.

GPUI tracks the latest stable Rust and guarantees no MSRV; if it stops compiling after an upgrade, try `rustup update stable` first.

Linux build packages (Ubuntu/Debian; the build works with these, though some may not be needed):

```bash
sudo apt install build-essential pkg-config cmake clang libfontconfig-dev libwayland-dev \
  libx11-xcb-dev libxkbcommon-x11-dev libssl-dev libvulkan1 libmpv-dev
```

## Architecture (agreed, partly built)

Read `docs/DESIGN.md` before structural work: it has the crate layout, interfaces, playback flow, build order and the measurements behind them. In short: a Cargo workspace using ports and adapters, where `ytmu-ui`, `ytmu-youtube` (ytmusicapi, yt-dlp), `ytmu-player` (libmpv) and `ytmu-media` (media keys) depend only on `ytmu-core`, and the `ytmu` binary wires them together.

- `ytmusicapi` (search) and `yt-dlp` (streams) run inside a long-running Python helper owned by `ytmu-youtube`, speaking JSON lines over stdin/stdout. Starting it per request nearly doubles lookup time.
- Finding a stream still takes about 5 s, mostly CPU, so it always runs in the background. Only the next queued track and the top search result are looked up early, one at a time; `lookups.rs` in `ytmu-ui` remembers what was found.
- On Windows, start helper programs with `background_command` in `process.rs`, or a console window appears.
- Release builds ignore `.venv`: `tools.rs` installs the packages in `~/.local/share/ytmu` and updates them weekly. To try that in a debug build that the driver can control, add `--config 'profile.dev.package.ytmu.debug-assertions=false'`.
- When lookups start failing, update first: `.venv/bin/pip install -U -r requirements.txt`. YouTube changes often.
- yt-dlp needs Deno. Ubuntu's QuickJS works but takes over 40 s per lookup.
- YouTube extraction breaks often. yt-dlp's formats stay inside `ytmu-youtube`; an `AudioSource` may pass to the player, but views never use it.

Agreed with the user: yt-dlp + Deno, libmpv (`libmpv2` crate), and `gpui-kit`. The player bar, track rows, queue and layout are hand-written; sliders, buttons and text inputs come from `gpui-kit`.

## Visual design

The app should look almost like YouTube Music, without its logo, name or font. Before changing a view, read `docs/UI_DESIGN.md`. Take colours and sizes from `crates/ytmu-ui/src/theme.rs`; when one changes, update both.

## GPUI notes

Checked against the `gpui` 0.3.0 source. GPUI is pre-1.0 with breaking releases, and most online examples predate this version, so check the API in `~/.cargo/registry/src/*/gpui-*/` (including its `examples/`) rather than relying on memory.

- We depend only on `gpui-kit`, which re-exports GPUI: write `gpui_kit::...`, and start the app with `gpui_kit::application()`. Tests that render components must call `gpui_kit::init` first. Use `ytmu_ui::Assets`, which adds our icons to gpui-kit's `AllAssets`: with gpui-kit's default `Assets`, many icons (such as volume) are silently blank.
- `open_window` returns a `Task`, not a `Result`. Dropping it early cancels the window.
- State lives in `Entity<T>`; after changing it, call `cx.notify()` to trigger a re-render.
- Never block the foreground thread: do network, subprocess and decoding work in background tasks. A `Task` is cancelled when dropped, so store it or detach it.
- UI tests use `#[gpui_kit::test]` with `TestAppContext`, and the `test-support` feature in dev-dependencies. Give an element an `.id(..)` and `.test_support()` so tests can `find` it; see `TESTING.md` in the `gpui-kit` crate source.
- GNOME on Wayland, which the user has, doesn't draw title bars, so `title_bar.rs` makes the top row one. Running without `WAYLAND_DISPLAY` tests X11 instead, where the desktop draws one: check window changes on both. `gnome-shell --headless` in a `dbus-run-session` gives a hidden Wayland desktop.
- Every scroll area needs `.restrict_scroll_to_axis()`: without it, GPUI turns a sideways swipe on a trackpad into vertical scrolling.
- `ytmu-ui` tests use the fake catalog and player in `fakes.rs`. To check the real app, build with `--features gpui-kit/driver` and set `GPUI_KIT_DRIVER=stdin`; it then takes commands such as `click id:play-pause`, `key a b enter` or `find id:track-0` (see `src/driver.rs` in `gpui-kit`). Its `screenshot` command doesn't work on Linux.
