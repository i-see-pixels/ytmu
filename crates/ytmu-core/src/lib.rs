//! What ytmu is about, independent of any UI, website or media library.

mod catalog;
mod playback;
mod player;
mod queue;
mod track;

pub use catalog::{CatalogError, MusicCatalog};
pub use playback::{Playback, PlaybackState};
pub use player::{AudioPlayer, AudioSource, PlayerError, PlayerEvent, Volume};
pub use queue::Queue;
pub use track::{Track, TrackId};
