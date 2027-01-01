//! What ytmu is about, independent of any UI, website or media library.

mod catalog;
mod player;

pub use catalog::{CatalogError, MusicCatalog, TrackId};
pub use player::{AudioPlayer, AudioSource, PlayerError, PlayerEvent, Volume};
