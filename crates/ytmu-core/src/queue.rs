use std::collections::HashSet;

use crate::{Track, TrackId};

/// The tracks to play, in order, and which of them is the current one.
///
/// Tracks the user chose come first, then recommended ones.
///
/// Tracks stay in the queue after they have played, so that going back works.
#[derive(Debug, Default)]
pub struct Queue {
    tracks: Vec<Track>,
    /// Always a valid index, except while the queue is empty.
    current: usize,
    /// How many tracks come before the recommended ones.
    chosen: usize,
}

impl Queue {
    /// Replaces everything with one track.
    pub fn restart(&mut self, track: Track) {
        self.replace(vec![track]);
    }

    /// Replaces everything with these tracks, all chosen by the user.
    pub fn replace(&mut self, tracks: Vec<Track>) {
        *self = Self {
            current: 0,
            chosen: tracks.len(),
            tracks,
        };
    }

    /// Adds a track the user chose, before the recommended ones that are still
    /// to come. Returns its index.
    pub fn add(&mut self, track: Track) -> usize {
        let after_current = (self.current + 1).min(self.tracks.len());
        let index = self.chosen.max(after_current);
        self.tracks.insert(index, track);
        self.chosen = index + 1;
        index
    }

    /// Adds recommended tracks at the end, leaving out those already here.
    pub fn recommend(&mut self, tracks: Vec<Track>) {
        let mut known: HashSet<TrackId> = self.tracks.iter().map(|t| t.id.clone()).collect();
        let new = tracks.into_iter().filter(|t| known.insert(t.id.clone()));
        self.tracks.extend(new);
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// Where the recommended tracks start. Equals the length if there are none.
    pub fn recommended_index(&self) -> usize {
        self.chosen
    }

    pub fn current_index(&self) -> usize {
        self.current
    }

    pub fn next(&self) -> Option<&Track> {
        self.tracks.get(self.current + 1)
    }

    /// Makes another track the current one. Returns `None`, and changes
    /// nothing, if there is no such track.
    pub fn select(&mut self, index: usize) -> Option<&Track> {
        let track = self.tracks.get(index)?;
        self.current = index;
        Some(track)
    }

    pub fn go_forward(&mut self) -> Option<&Track> {
        self.select(self.current + 1)
    }

    pub fn go_back(&mut self) -> Option<&Track> {
        self.select(self.current.checked_sub(1)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> Track {
        Track {
            id: TrackId::new(id),
            title: id.into(),
            artist: String::new(),
            album: None,
            duration: None,
            artwork_url: None,
        }
    }

    fn queue(start: usize) -> Queue {
        let mut queue = Queue::default();
        queue.restart(track("a"));
        queue.add(track("b"));
        queue.add(track("c"));
        queue.select(start);
        queue
    }

    #[test]
    fn moves_both_ways_and_stops_at_the_ends() {
        let mut queue = queue(1);

        assert_eq!(queue.next(), Some(&track("c")));
        assert_eq!(queue.go_forward(), Some(&track("c")));
        assert_eq!(queue.go_forward(), None);
        assert_eq!(queue.go_back(), Some(&track("b")));
        assert_eq!(queue.go_back(), Some(&track("a")));
        assert_eq!(queue.go_back(), None);
        assert_eq!(queue.current_index(), 0);
    }

    fn ids(queue: &Queue) -> Vec<&str> {
        queue.tracks().iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn chosen_tracks_play_before_recommended_ones() {
        let mut queue = Queue::default();
        queue.restart(track("a"));
        queue.recommend(vec![track("a"), track("x"), track("y"), track("z")]);
        assert_eq!(ids(&queue), ["a", "x", "y", "z"]);

        queue.add(track("b"));
        queue.add(track("c"));
        assert_eq!(ids(&queue), ["a", "b", "c", "x", "y", "z"]);
        assert_eq!(queue.recommended_index(), 3);

        // While a recommended track plays, added ones come right after it.
        queue.select(4);
        assert_eq!(queue.add(track("d")), 5);
        assert_eq!(ids(&queue), ["a", "b", "c", "x", "y", "d", "z"]);
        assert_eq!(queue.recommended_index(), 6);
    }

    #[test]
    fn an_album_replaces_the_queue() {
        let mut queue = queue(2);

        queue.replace(vec![track("x"), track("y")]);
        queue.recommend(vec![track("z")]);

        assert_eq!(ids(&queue), ["x", "y", "z"]);
        assert_eq!(queue.current_index(), 0);
        assert_eq!(queue.recommended_index(), 2);
    }

    #[test]
    fn an_empty_queue_has_nowhere_to_go() {
        let mut queue = Queue::default();

        assert_eq!(queue.next(), None);
        assert_eq!(queue.go_forward(), None);
        assert_eq!(queue.go_back(), None);
    }

    #[test]
    fn adding_to_an_empty_queue_works() {
        let mut queue = Queue::default();

        assert_eq!(queue.add(track("a")), 0);
        assert_eq!(ids(&queue), ["a"]);
    }
}
