# ytmu: visual design

ytmu should look and feel close to YouTube Music's dark desktop site. This file is the reference for that. `crates/ytmu-ui/src/theme.rs` holds the same values in code; change both together, and don't write colours or sizes directly in views.

**Source:** measured on music.youtube.com on 2027-01-02, signed out, in a window about 1236 px wide. Values marked † are our own choice, because they couldn't be measured or we differ on purpose.

## Where we differ on purpose

- **No YouTube branding.** ytmu uses its own name and mark, never YouTube's logo or wordmark.
- **No YouTube Sans.** That font is not ours to ship. Large headings use Roboto Bold.
- **No controls that do nothing.** Explore, Library, sign-in, cast and filter chips appear only once they work.
- **No video or ads.**

## Colour

White text on near-black. Layers are made by adding translucent white, not with new greys. Red is used for progress and our mark, and nothing else.

| Role | Value | Used for |
|---|---|---|
| Background | `#030303` | Window, sidebar, content |
| Player bar | `#212121` | Bottom bar, menus |
| Text | `#ffffff` | Titles, icons |
| Secondary text | white 70% | Artist, album, length |
| Muted text | `#aaaaaa` | Playback time, spinner |
| Placeholder | white 50% | Empty search box |
| Hover, selected | white 10% | Rows, sidebar items, chips |
| Search box | white 15% | Fill and border |
| Divider | white 10% | Between rows |
| Sidebar divider | white 15% | Right edge of the sidebar |
| Progress | `#ff0000` | Played part of the track |
| Progress track | red 20%† | Rest of the track. White 10% on their site; `gpui-kit`'s slider derives it from the fill |
| Error | `#ff4e45` | Error text |
| Artwork overlay | black 60% | Behind icons on artwork |

## Type

Roboto, included with the app (Apache 2.0).

| Style | Size / line height | Weight | Used for |
|---|---|---|---|
| Display | 24 / 29 | Bold | Page headings (28 px on their home page) |
| Navigation | 16 / 24 | Regular, Medium when selected | Sidebar items, search text |
| Title | 14 / 17 | Medium | Track titles |
| Body | 14 / 17 | Regular | Artist, album, chips |
| Caption | 12 / 14 | Regular | Playback time |

Text stays on one line and ends with "…" when it doesn't fit.

## Layout

```
┌────────────┬──────────────────────────────────────────┐
│ mark       │  [ search box ]                          │ 64
│            ├──────────────────────────────────────────┤
│ sidebar    │  Songs                                   │
│            │  ▣ Title                                 │
│ 240        │    Artist • Album • 3:25                 │ scrolls
┝━━━━━━━━━━━━┷━━━━━━━━━━━━━━━━━━━━━ progress ━━━━━━━━━━━┤
│ ⏮ ▶ ⏭ 1:44 / 3:25   ▣ Title / Artist   vol ⟳ ⤨ ▲     │ 72
└───────────────────────────────────────────────────────┘
```

| Element | Size |
|---|---|
| Sidebar width | 240 |
| Top bar height | 64 |
| Player bar height | 72 |
| Content width | pages at most 1400†, lists of tracks at most 860 |
| Corner radius | 8 (search box†, sidebar items, chips), 4 (artwork) |

## Components

**Title bar†:** on desktops that don't draw one, such as GNOME on Wayland, the top row with the logo and the search box is the title bar: dragging it moves the window, and a double click maximises it. The window buttons are GNOME's: 24 px circles, white 10% (15% under the mouse, 30% pressed), 13 apart and 12 from the edge, in the order set in the desktop. Window corners have a radius of 15.

**Sidebar item:** 48 high, 8 from the sidebar's edges, 16 inner padding. 24 px icon, then the label 20 px after it.

**Search box:** 480 × 42. Search icon, text, and a clear button once there is text. Searches on Enter.

**Pages:** home, search, and one per album or playlist. Each has 48 px margins and is at most 1400 px wide†, so its left edge lines up with the search box. A back arrow in the left margin appears once there is somewhere to go back to; the mouse's back button does the same.

**Home:** rows with a 24 px bold heading and two arrows at the right that move the row sideways. A swipe on a trackpad moves either the row or the page, never both. Songs are in columns of four, 300 px wide†, with 48 px artwork. Albums and playlists are cards, 168 px wide†: cover, then title and description of at most two lines each.

**Album or playlist page:** a 200 px† cover beside the title (32 px bold), description, "12 songs • 48 min" and a white Play button, above the track rows. Choosing a track queues the rest of the list after it.

**Now Playing page:** opens with a click anywhere on the player bar except its controls, and takes the place of the other pages until it is closed the same way, with Back, or by opening another page. Left: the artwork, as large as fits up to 640 px†, 32 from the edges. Right, 40% of the width†: two tabs, 48 high, with a 2 px white line under the selected one. The first is the queue.

**Lyrics:** 20 px bold†, in lines 28 high with 16 between them. The line being sung is white and the others are white 50%. It glides to the middle in 400 ms†. After the user scrolls, the lyrics stay where they are for 4 s†. Clicking a line jumps there. Lyrics without times are plain 16 px text. Below them is who provided them.

**Track row:** 80 high with a divider below. 56 px artwork, 16 px gap, then title over "Artist • Album • Length". The whole row is clickable†: hovering lightens it and shows a play icon over the artwork. The current track keeps an icon over its artwork, and clicking it pauses or resumes. Rows can also be reached with Tab and chosen with Enter. Under the mouse, a button at the right adds the track to the queue, and turns into a check mark for 1.5 s.

**Queue ("Up next"):** the first tab of the Now Playing page. As in YouTube Music, it isn't shown anywhere else. Rows are 56 high† with 32 px artwork, title over artist, and the length at the right. The current track has the hover colour and an icon over its artwork. "Similar songs", in secondary text, separates recommended tracks from the ones the user chose.

**Player bar:** the progress line runs along its top edge, across the whole window. Left: previous, play (48 px†) and next (36 px), then "position / length". Centre: 40 px† artwork, title over "Artist • Album". Right: volume, repeat, shuffle, and a solid triangle that opens and closes the Now Playing page (pointing up while it is closed), with 24 px icons. This order is from YouTube Music's own code. Repeat goes from off to all to one. Shuffle is a switch†, where YouTube Music shuffles again on every click: switching it off brings back the original order. Buttons that are off, including a muted volume, are white 50%†; the others are white. Clicking the volume button mutes, and its icon shows the level. A 100 px† slider opens at its left while the mouse is over either, and during a drag.

**Spinner:** an arc that turns while it grows from 10° to 280° and shrinks back. Growing and shrinking take 667 ms each, eased with `cubic-bezier(0.4, 0, 0.2, 1)`, and move the arc on by 135°. The whole spinner also turns steadily, once every 1568 ms. Drawn in `spinner.rs`.

| Where | Size | Line |
|---|---|---|
| Player bar, in place of the play icon | 16 | 3 |
| Track row, over the artwork | 24 | 2 |
| Page | 28 | 3 |

**Start screen†:** while ytmu installs its tools, the window shows only the page spinner and a line of secondary text, centred. It appears after 0.5 s, so a normal start doesn't flash. If it fails, the error and a "Try again" button take its place.

**Messages:** empty, loading and error states are centred in the content area in secondary text. Errors use the error colour.

## Not built yet

Measured now for later steps:

- **Chips:** 32 high, radius 8, white 10%, 12 inner padding. Selected: white with `#030303` text.
- **Album cards:** square artwork, title 16 px below it, then a secondary line.
- **Pill buttons:** 36 high, fully rounded. Primary is white with `#030303` text; secondary has a white 20–30% outline.
