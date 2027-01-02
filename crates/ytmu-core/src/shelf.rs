use crate::Track;

/// A row of suggestions on the home page, such as "New releases".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shelf {
    pub title: String,
    pub items: Vec<ShelfItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShelfItem {
    Track(Track),
    Collection(Collection),
}

/// An album or a playlist, without its tracks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    pub id: CollectionId,
    pub title: String,
    /// Such as who made it, or who is on it. Can be empty.
    pub description: String,
    pub artwork_url: Option<String>,
}

/// Identifies an album or a playlist within its catalog.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CollectionId(String);

impl CollectionId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
