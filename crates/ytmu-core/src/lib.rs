//! What ytmu is about, independent of any UI, website or media library.

mod player;

pub use player::{AudioPlayer, AudioSource, PlayerError, PlayerEvent, Volume};
