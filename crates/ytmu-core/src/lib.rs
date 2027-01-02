//! What ytmu is about, independent of any UI, website or media library.

mod catalog;
mod lyrics;
mod media_controls;
mod playback;
mod player;
mod queue;
mod shelf;
mod track;

pub use catalog::{CatalogError, MusicCatalog};
pub use lyrics::{LyricLine, Lyrics};
pub use media_controls::{MediaCommand, MediaControls, MediaStatus, NowPlaying};
pub use playback::{Playback, PlaybackState};
pub use player::{AudioPlayer, AudioSource, PlayerError, PlayerEvent, Volume};
pub use queue::{Queue, Repeat};
pub use shelf::{Collection, CollectionId, Shelf, ShelfItem};
pub use track::{Track, TrackId};
