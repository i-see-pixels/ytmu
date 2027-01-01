use async_trait::async_trait;

use crate::{AudioSource, Track, TrackId};

/// Finds music, and the audio that belongs to it.
#[async_trait]
pub trait MusicCatalog: Send + Sync {
    /// Finds songs matching what the user typed, best match first.
    async fn search(&self, query: &str) -> Result<Vec<Track>, CatalogError>;

    /// Recommends songs to play after this one. Can include the song itself.
    async fn similar(&self, id: &TrackId) -> Result<Vec<Track>, CatalogError>;

    /// Finds playable audio for a track. This can take several seconds.
    async fn resolve(&self, id: &TrackId) -> Result<AudioSource, CatalogError>;
}

/// Grouped by what the user can do about them.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CatalogError {
    /// Try another track.
    #[error("this track is not available: {0}")]
    Unavailable(String),
    /// Check the connection.
    #[error("the music service could not be reached: {0}")]
    Connection(String),
    /// Install or update something.
    #[error("a required tool is missing: {0}")]
    Setup(String),
    /// Try again.
    #[error("looking up music failed unexpectedly: {0}")]
    Internal(String),
}
