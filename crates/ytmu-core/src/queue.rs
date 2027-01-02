use std::collections::HashSet;

use crate::{Track, TrackId};

/// What happens when the music would otherwise move on or stop.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    /// After the last track, the first one follows.
    All,
    /// The same track plays again, until the user chooses another one.
    One,
}

impl Repeat {
    /// The setting that follows when the user keeps clicking the button.
    pub fn following(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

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
    repeat: Repeat,
    /// How to undo the shuffling. None while the queue is in its own order.
    shuffled: Option<Shuffled>,
}

/// What the queue was like before it was shuffled.
#[derive(Debug, Default)]
struct Shuffled {
    /// For each track, its index in the original order.
    places: Vec<usize>,
    chosen: usize,
}

impl Queue {
    /// Replaces everything with one track.
    pub fn restart(&mut self, track: Track) {
        self.replace(vec![track], 0);
    }

    /// Replaces everything with these tracks, all chosen by the user, and makes
    /// the one at `current` the current one. If shuffling is on, the others
    /// follow in a random order.
    pub fn replace(&mut self, tracks: Vec<Track>, current: usize) {
        let shuffle = self.is_shuffled();
        *self = Self {
            current: current.min(tracks.len().saturating_sub(1)),
            chosen: tracks.len(),
            tracks,
            repeat: self.repeat,
            shuffled: None,
        };
        if shuffle {
            self.shuffle();
        }
    }

    /// Adds a track the user chose, before the recommended ones that are still
    /// to come. Returns its index.
    pub fn add(&mut self, track: Track) -> usize {
        let after_current = (self.current + 1).min(self.tracks.len());
        let index = self.chosen.max(after_current);

        if let Some(shuffled) = &mut self.shuffled {
            // It also gets a place in the original order, by the same rule.
            let current = shuffled.places.get(self.current).copied();
            let place = shuffled.chosen.max(current.map_or(0, |place| place + 1));
            for other in &mut shuffled.places {
                *other += usize::from(*other >= place);
            }
            shuffled.chosen = place + 1;
            shuffled.places.insert(index, place);
        }
        self.tracks.insert(index, track);
        self.chosen = index + 1;
        index
    }

    /// Adds recommended tracks at the end, leaving out those already here.
    pub fn recommend(&mut self, tracks: Vec<Track>) {
        let mut known: HashSet<TrackId> = self.tracks.iter().map(|t| t.id.clone()).collect();
        let new = tracks.into_iter().filter(|t| known.insert(t.id.clone()));
        self.tracks.extend(new);
        if let Some(shuffled) = &mut self.shuffled {
            // They had no other order before.
            shuffled
                .places
                .extend(shuffled.places.len()..self.tracks.len());
        }
    }

    pub fn is_shuffled(&self) -> bool {
        self.shuffled.is_some()
    }

    /// Plays everything but the current track in a random order after it, or
    /// goes back to the original order. The current track stays the same.
    pub fn toggle_shuffle(&mut self) {
        match self.shuffled.take() {
            Some(shuffled) => self.restore(shuffled),
            None => self.shuffle(),
        }
    }

    fn shuffle(&mut self) {
        let original_chosen = self.chosen;
        let mut tracks: Vec<_> = self.tracks.drain(..).enumerate().collect();
        if !tracks.is_empty() {
            tracks[..=self.current].rotate_right(1); // the current one goes first
            if self.current >= original_chosen {
                self.chosen += 1; // it was recommended, but leads the queue now
            }
            self.current = 0;
            // Recommended tracks still come last.
            fastrand::shuffle(&mut tracks[1..self.chosen]);
            fastrand::shuffle(&mut tracks[self.chosen..]);
        }

        let (places, tracks) = tracks.into_iter().unzip();
        self.tracks = tracks;
        self.shuffled = Some(Shuffled {
            places,
            chosen: original_chosen,
        });
    }

    fn restore(&mut self, shuffled: Shuffled) {
        self.current = shuffled.places.get(self.current).copied().unwrap_or(0);
        self.chosen = shuffled.chosen;
        let mut tracks: Vec<_> = shuffled
            .places
            .into_iter()
            .zip(self.tracks.drain(..))
            .collect();
        tracks.sort_by_key(|(place, _)| *place);
        self.tracks = tracks.into_iter().map(|(_, track)| track).collect();
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.repeat = repeat;
    }

    /// Whether the current track is the last one.
    pub fn is_at_end(&self) -> bool {
        self.current + 1 >= self.tracks.len()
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
        self.tracks.get(self.next_index())
    }

    /// Makes another track the current one. Returns `None`, and changes
    /// nothing, if there is no such track.
    pub fn select(&mut self, index: usize) -> Option<&Track> {
        let track = self.tracks.get(index)?;
        self.current = index;
        Some(track)
    }

    pub fn go_forward(&mut self) -> Option<&Track> {
        self.select(self.next_index())
    }

    /// Can be past the end, where there is no track.
    fn next_index(&self) -> usize {
        match self.repeat {
            Repeat::All if self.is_at_end() => 0,
            _ => self.current + 1,
        }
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
            large_artwork_url: None,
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

        queue.replace(vec![track("x"), track("y")], 0);
        queue.recommend(vec![track("z")]);

        assert_eq!(ids(&queue), ["x", "y", "z"]);
        assert_eq!(queue.current_index(), 0);
        assert_eq!(queue.recommended_index(), 2);
    }

    #[test]
    fn repeating_everything_starts_again_after_the_last_track() {
        let mut queue = queue(2);
        assert_eq!(queue.next(), None);

        queue.set_repeat(Repeat::All);
        assert_eq!(queue.go_forward(), Some(&track("a")));

        // The setting outlives the tracks.
        queue.restart(track("x"));
        assert_eq!(queue.next(), Some(&track("x")));
    }

    #[test]
    fn shuffling_keeps_the_current_track_and_loses_none() {
        let mut queue = queue(1);
        queue.recommend(vec![track("x"), track("y"), track("z")]);

        queue.toggle_shuffle();

        assert_eq!(queue.current_index(), 0);
        assert_eq!(queue.recommended_index(), 3);
        assert_eq!(ids(&queue)[0], "b");
        let mut groups = [ids(&queue)[1..3].to_vec(), ids(&queue)[3..].to_vec()];
        groups.iter_mut().for_each(|group| group.sort_unstable());
        assert_eq!(groups, [vec!["a", "c"], vec!["x", "y", "z"]]);
    }

    #[test]
    fn a_recommended_track_can_be_current_while_shuffling() {
        let mut queue = queue(0);
        queue.recommend(vec![track("x"), track("y")]);
        queue.select(4);

        queue.toggle_shuffle();

        assert_eq!(ids(&queue)[0], "y");
        assert_eq!(ids(&queue)[4], "x");
        assert_eq!(queue.recommended_index(), 4);
    }

    #[test]
    fn switching_shuffle_off_brings_back_the_original_order() {
        // Each time in another random order.
        for current in 0..6 {
            let mut queue = queue(0);
            queue.recommend(vec![track("x"), track("y"), track("z")]);
            queue.select(current);

            queue.toggle_shuffle();
            assert!(queue.is_shuffled());
            queue.select(2);
            let playing = ids(&queue)[2].to_owned();
            queue.toggle_shuffle();

            assert!(!queue.is_shuffled());
            assert_eq!(ids(&queue), ["a", "b", "c", "x", "y", "z"]);
            assert_eq!(queue.recommended_index(), 3);
            assert_eq!(ids(&queue)[queue.current_index()], playing);
        }
    }

    #[test]
    fn tracks_added_while_shuffled_have_a_place_afterwards() {
        let mut queue = queue(1);
        queue.recommend(vec![track("x")]);
        queue.toggle_shuffle();

        queue.add(track("d"));
        assert_eq!(ids(&queue)[3], "d");
        queue.recommend(vec![track("y")]);
        queue.toggle_shuffle();

        assert_eq!(ids(&queue), ["a", "b", "c", "d", "x", "y"]);
        assert_eq!(queue.recommended_index(), 4);
        assert_eq!(queue.current_index(), 1);
    }

    #[test]
    fn an_album_started_while_shuffle_is_on_is_shuffled_too() {
        let mut queue = Queue::default();
        queue.toggle_shuffle();

        queue.replace(vec![track("a"), track("b"), track("c")], 1);
        assert_eq!(ids(&queue)[0], "b");
        assert_eq!(queue.current_index(), 0);

        queue.toggle_shuffle();
        assert_eq!(ids(&queue), ["a", "b", "c"]);
        assert_eq!(queue.current_index(), 1);
    }

    #[test]
    fn an_empty_queue_has_nowhere_to_go() {
        let mut queue = Queue::default();

        assert_eq!(queue.next(), None);
        assert_eq!(queue.go_forward(), None);
        assert_eq!(queue.go_back(), None);

        queue.set_repeat(Repeat::All);
        queue.toggle_shuffle();
        assert_eq!(queue.go_forward(), None);
    }

    #[test]
    fn adding_to_an_empty_queue_works() {
        let mut queue = Queue::default();

        assert_eq!(queue.add(track("a")), 0);
        assert_eq!(ids(&queue), ["a"]);
    }
}
