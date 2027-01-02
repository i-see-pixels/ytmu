use std::{sync::Arc, time::Duration};

use async_channel::Receiver;
use gpui_kit::{AppContext, Context, Task};
use ytmu_core::{
    AudioPlayer, AudioSource, CatalogError, MusicCatalog, Playback, PlaybackState, PlayerError,
    PlayerEvent, Queue, Repeat, Track, TrackId, Volume,
};

use crate::lookups::Lookups;

const INITIAL_VOLUME: u8 = 50;
/// How long to wait before looking up a track the user skipped to, so that
/// skipping past several doesn't look up each of them.
const SKIP_PAUSE: Duration = Duration::from_millis(300);
/// How long the reason is shown before moving on from a track that can't play.
const FAILURE_PAUSE: Duration = Duration::from_secs(3);
/// After this many failures in a row, something bigger is wrong, so stop.
const MAX_FAILURES: u32 = 3;
/// Later in a track than this, "previous" means its start.
const RESTART_AFTER: Duration = Duration::from_secs(3);

/// Carries out what the user asks for, and tells views when something changed.
///
/// Views observe this entity. They never talk to the catalog or player directly.
pub struct PlayerModel {
    catalog: Arc<dyn MusicCatalog>,
    player: Box<dyn AudioPlayer>,
    playback: Playback,
    queue: Queue,
    volume: Volume,
    /// What to go back to, while muted with the mute button.
    volume_before_mute: Option<Volume>,
    lookups: Lookups,
    /// What happens next without the user: playing the current track once it is
    /// found, or moving on after a failure. Replacing or dropping a task cancels
    /// it, so an older step can never override a newer one.
    next_step: Option<Task<()>>,
    /// Whether the current source was found some time ago, so it may not work
    /// any more.
    source_is_old: bool,
    failures: u32,
    /// The request for more tracks in progress.
    recommendations: Option<Task<()>>,
    /// A track the user is likely to choose.
    suggestion: Option<TrackId>,
    /// The early lookup in progress. There is never more than one, as each
    /// takes seconds of CPU time.
    early_lookup: Option<Task<()>>,
    _player_events: Task<()>,
}

impl PlayerModel {
    pub fn new(
        catalog: Arc<dyn MusicCatalog>,
        player: Box<dyn AudioPlayer>,
        events: Receiver<PlayerEvent>,
        cx: &mut Context<Self>,
    ) -> Self {
        let player_events = cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this
                    .update(cx, |this, cx| this.on_player_event(event, cx))
                    .is_err()
                {
                    return; // The model is gone.
                }
            }
        });

        let volume = Volume::new(INITIAL_VOLUME);
        report(player.set_volume(volume));

        Self {
            lookups: Lookups::new(Arc::clone(&catalog)),
            catalog,
            player,
            playback: Playback::default(),
            queue: Queue::default(),
            volume,
            volume_before_mute: None,
            next_step: None,
            source_is_old: false,
            failures: 0,
            recommendations: None,
            suggestion: None,
            early_lookup: None,
            _player_events: player_events,
        }
    }

    pub fn playback(&self) -> &Playback {
        &self.playback
    }

    pub fn queue(&self) -> &Queue {
        &self.queue
    }

    pub fn volume(&self) -> Volume {
        self.volume
    }

    /// Plays a track, and then similar ones. They replace the queue.
    pub fn play(&mut self, track: Track, cx: &mut Context<Self>) {
        self.recommendations = None; // They were for the old queue.
        self.queue.restart(track);
        self.play_from_queue(0, cx);
    }

    /// Plays these tracks in order, starting with the one at `index`. They
    /// replace the queue.
    pub fn play_all(&mut self, tracks: Vec<Track>, index: usize, cx: &mut Context<Self>) {
        self.recommendations = None;
        self.queue.replace(tracks, index);
        self.play_from_queue(self.queue.current_index(), cx);
    }

    /// Whether this is the track in the player bar.
    pub fn is_current(&self, track: &Track) -> bool {
        self.playback.track().map(|track| &track.id) == Some(&track.id)
    }

    /// Plays a track that is already in the queue.
    pub fn play_from_queue(&mut self, index: usize, cx: &mut Context<Self>) {
        self.failures = 0;
        if let Some(track) = self.queue.select(index).cloned() {
            self.start(track, Duration::ZERO, cx);
        }
    }

    /// Queues a track before the recommended ones, and plays it if nothing else
    /// is playing.
    pub fn add_to_queue(&mut self, track: Track, cx: &mut Context<Self>) {
        let index = self.queue.add(track);
        if self.playback.state() == &PlaybackState::Idle {
            self.play_from_queue(index, cx);
        } else {
            self.look_ahead(cx);
            cx.notify();
        }
    }

    pub fn next(&mut self, cx: &mut Context<Self>) {
        self.failures = 0;
        if let Some(track) = self.queue.go_forward().cloned() {
            self.start(track, SKIP_PAUSE, cx);
        }
    }

    /// Goes back to the start of the track, or to the previous one if this one
    /// has only just started.
    pub fn previous(&mut self, cx: &mut Context<Self>) {
        self.failures = 0;
        if self.playback.position() > RESTART_AFTER {
            self.seek(Duration::ZERO, cx);
        } else if let Some(track) = self.queue.go_back().cloned() {
            self.start(track, SKIP_PAUSE, cx);
        } else {
            self.seek(Duration::ZERO, cx);
        }
    }

    /// Puts the rest of the queue in a random order, or back in its own.
    pub fn toggle_shuffle(&mut self, cx: &mut Context<Self>) {
        self.queue.toggle_shuffle();
        self.continue_queue(cx); // the current track may be the last one now
        self.look_ahead(cx);
        cx.notify();
    }

    /// Switches between repeating nothing, the queue, and the current track.
    pub fn change_repeat(&mut self, cx: &mut Context<Self>) {
        self.queue.set_repeat(self.queue.repeat().following());
        self.continue_queue(cx);
        self.look_ahead(cx);
        cx.notify();
    }

    /// Names a track the user is likely to choose, to find its audio early.
    pub fn suggest(&mut self, id: TrackId, cx: &mut Context<Self>) {
        self.suggestion = Some(id);
        self.look_ahead(cx);
    }

    /// Pauses or resumes. If the track has ended or failed, plays it again.
    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        match self.playback.state() {
            PlaybackState::Playing => self.set_paused(true, cx),
            PlaybackState::Paused => self.set_paused(false, cx),
            PlaybackState::Idle | PlaybackState::Failed(_) => {
                self.play_from_queue(self.queue.current_index(), cx);
            }
            PlaybackState::Resolving | PlaybackState::Buffering => {}
        }
    }

    pub fn seek(&mut self, to: Duration, cx: &mut Context<Self>) {
        if self.playback.can_seek() && report(self.player.seek(to)) {
            self.playback.set_position(to);
            cx.notify();
        }
    }

    pub fn set_volume(&mut self, volume: Volume, cx: &mut Context<Self>) {
        if report(self.player.set_volume(volume)) {
            self.volume = volume;
            self.volume_before_mute = None;
            cx.notify();
        }
    }

    /// Silences the sound, or brings it back as loud as it was.
    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        if self.volume == Volume::MUTED {
            // `None` if the user turned the volume all the way down instead.
            let volume = self.volume_before_mute;
            self.set_volume(volume.unwrap_or(Volume::new(INITIAL_VOLUME)), cx);
        } else {
            let volume = self.volume;
            self.set_volume(Volume::MUTED, cx);
            self.volume_before_mute = Some(volume);
        }
    }

    fn set_paused(&mut self, paused: bool, cx: &mut Context<Self>) {
        if report(self.player.set_paused(paused)) {
            self.playback.set_paused(paused);
            cx.notify();
        }
    }

    /// Replaces what is playing. A track whose audio isn't known yet is looked
    /// up after the given pause.
    fn start(&mut self, track: Track, pause: Duration, cx: &mut Context<Self>) {
        report(self.player.stop());

        let id = track.id.clone();
        self.source_is_old = self.lookups.is_ready(&id);
        let pause = Some(pause).filter(|pause| !pause.is_zero() && !self.source_is_old);

        self.next_step = Some(cx.spawn(async move |this, cx| {
            if let Some(pause) = pause {
                cx.background_executor().timer(pause).await;
            }
            // An error means the model is gone, so nobody needs the result.
            let Ok(lookup) = this.update(cx, |this, cx| this.lookups.get(&id, cx)) else {
                return;
            };
            let result = lookup.await;
            let _ = this.update(cx, |this, cx| this.lookup_finished(result, cx));
        }));

        self.playback.begin(track);
        self.continue_queue(cx);
        cx.notify();
    }

    fn lookup_finished(
        &mut self,
        result: Result<AudioSource, CatalogError>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(source) => match self.player.load(&source) {
                Ok(()) => self.playback.source_found(),
                Err(error) => self.playback.fail(error.to_string()),
            },
            Err(error) => {
                self.playback.fail(error.to_string());
                // Other errors, such as being offline, affect every track.
                if let CatalogError::Unavailable(_) = error {
                    self.move_on_after_failure(cx);
                }
            }
        }
        cx.notify();
    }

    fn on_player_event(&mut self, event: PlayerEvent, cx: &mut Context<Self>) {
        let before = self.playback.state().clone();
        self.playback.apply(event);
        cx.notify();

        // `Playback` ignores events that no longer matter, so only react if the
        // state really changed.
        if self.playback.state() == &before {
            return;
        }
        match self.playback.state() {
            PlaybackState::Playing => {
                self.failures = 0;
                self.continue_queue(cx);
                self.look_ahead(cx);
            }
            PlaybackState::Idle => match self.queue.repeat() {
                Repeat::One => self.play_from_queue(self.queue.current_index(), cx),
                Repeat::Off | Repeat::All => self.play_next(cx),
            },
            PlaybackState::Failed(_) => {
                if before == PlaybackState::Buffering && self.source_is_old {
                    self.look_up_again(cx);
                } else {
                    self.move_on_after_failure(cx);
                }
            }
            _ => {}
        }
    }

    /// Continues with the next track, if there is one.
    fn play_next(&mut self, cx: &mut Context<Self>) {
        if let Some(track) = self.queue.go_forward().cloned() {
            self.start(track, Duration::ZERO, cx);
        }
    }

    /// A remembered source can stop working, for example when the computer
    /// joins another network. A new one may still play.
    fn look_up_again(&mut self, cx: &mut Context<Self>) {
        if let Some(track) = self.playback.track().cloned() {
            self.lookups.forget(&track.id);
            self.start(track, Duration::ZERO, cx);
        }
    }

    fn move_on_after_failure(&mut self, cx: &mut Context<Self>) {
        self.failures += 1;
        if self.failures < MAX_FAILURES {
            self.next_step = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(FAILURE_PAUSE).await;
                let _ = this.update(cx, |this, cx| this.play_next(cx));
            }));
        }
    }

    /// When the last track in the queue is reached, adds similar ones, so that
    /// the music doesn't stop.
    fn continue_queue(&mut self, cx: &mut Context<Self>) {
        // A queue that starts again needs no more tracks, unless it would repeat
        // a single one.
        let starts_again = self.queue.repeat() == Repeat::All && self.queue.tracks().len() > 1;
        if !self.queue.is_at_end() || starts_again || self.recommendations.is_some() {
            return;
        }
        let Some(id) = self.playback.track().map(|track| track.id.clone()) else {
            return;
        };

        let found = cx.background_spawn({
            let catalog = Arc::clone(&self.catalog);
            async move { catalog.similar(&id).await }
        });
        self.recommendations = Some(cx.spawn(async move |this, cx| {
            let result = found.await;
            let _ = this.update(cx, |this, cx| {
                this.recommendations = None;
                match result {
                    Ok(tracks) => this.queue.recommend(tracks),
                    // The current track still plays, so don't interrupt it.
                    Err(error) => eprintln!("ytmu: no recommendations: {error}"),
                }
                this.look_ahead(cx);
                cx.notify();
            });
        }));
    }

    /// Finds audio that is likely to be needed soon: first for the next track,
    /// then for the suggestion.
    fn look_ahead(&mut self, cx: &mut Context<Self>) {
        if self.early_lookup.is_some() {
            return; // It calls this again when it is done.
        }

        let has_started = matches!(
            self.playback.state(),
            PlaybackState::Playing | PlaybackState::Paused
        );
        let next = self.queue.next().map(|track| &track.id);
        let candidates = [next.filter(|_| has_started), self.suggestion.as_ref()];
        let Some(id) = candidates
            .into_iter()
            .flatten()
            .find(|id| self.lookups.is_wanted(id))
            .cloned()
        else {
            return;
        };

        let lookup = self.lookups.get(&id, cx);
        self.early_lookup = Some(cx.spawn(async move |this, cx| {
            // If it failed, that is reported when the track is played.
            let _ = lookup.await;
            let _ = this.update(cx, |this, cx| {
                this.early_lookup = None;
                this.look_ahead(cx);
            });
        }));
    }
}

/// Logs a failed command, and returns whether it succeeded. These failures
/// don't stop the music, so they aren't worth interrupting the user for.
fn report(result: Result<(), PlayerError>) -> bool {
    if let Err(error) = &result {
        eprintln!("ytmu: {error}");
    }
    result.is_ok()
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Entity, TestAppContext};

    use super::*;
    use crate::fakes::{Command, Fakes, track};

    #[gpui_kit::test]
    fn plays_a_track_once_it_is_found(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);

        model.update(cx, |model, cx| model.play(track("a"), cx));
        model.read_with(cx, |model, _| {
            assert_eq!(model.playback().state(), &PlaybackState::Resolving);
        });

        fakes.finish_lookup("a", Ok(AudioSource::new("audio a")));
        cx.run_until_parked();
        assert_eq!(fakes.last_command(), Command::Load("audio a".into()));

        fakes.send(PlayerEvent::Started { duration: None });
        cx.run_until_parked();
        model.read_with(cx, |model, _| {
            assert_eq!(model.playback().state(), &PlaybackState::Playing);
        });
    }

    #[gpui_kit::test]
    fn the_latest_choice_wins_when_lookups_finish_out_of_order(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);

        model.update(cx, |model, cx| model.play(track("slow"), cx));
        cx.run_until_parked();
        model.update(cx, |model, cx| model.play(track("fast"), cx));
        cx.run_until_parked();
        fakes.finish_lookup("fast", Ok(AudioSource::new("fast")));
        cx.run_until_parked();
        fakes.finish_lookup("slow", Ok(AudioSource::new("slow")));
        cx.run_until_parked();

        assert_eq!(fakes.loaded(), ["fast"]);
    }

    #[gpui_kit::test]
    fn a_failed_lookup_is_shown_and_can_be_retried(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);
        model.update(cx, |model, cx| model.play(track("a"), cx));

        fakes.finish_lookup("a", Err(CatalogError::Connection("offline".into())));
        cx.run_until_parked();
        model.read_with(cx, |model, _| {
            assert!(matches!(
                model.playback().state(),
                PlaybackState::Failed(reason) if reason.contains("offline")
            ));
        });

        model.update(cx, |model, cx| model.toggle(cx));
        model.read_with(cx, |model, _| {
            assert_eq!(model.playback().state(), &PlaybackState::Resolving);
        });
    }
    /// Queues all of these, and plays the first one.
    fn play_all(model: &Entity<PlayerModel>, ids: &[&str], cx: &mut TestAppContext) {
        model.update(cx, |model, cx| {
            model.play(track(ids[0]), cx);
            for id in &ids[1..] {
                model.add_to_queue(track(id), cx);
            }
        });
    }

    /// Finds the audio of a track that was asked for, and starts it.
    fn start(fakes: &Fakes, id: &str, cx: &mut TestAppContext) {
        fakes.finish_lookup(id, Ok(AudioSource::new(id)));
        cx.run_until_parked();
        fakes.send(PlayerEvent::Started { duration: None });
        cx.run_until_parked();
    }

    fn unavailable() -> Result<AudioSource, CatalogError> {
        Err(CatalogError::Unavailable("private".into()))
    }

    #[gpui_kit::test]
    fn the_next_track_is_found_early_and_follows(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);
        play_all(&model, &["a", "b", "c"], cx);
        cx.run_until_parked();
        assert_eq!(fakes.looked_up(), ["a"]);

        start(&fakes, "a", cx);
        assert_eq!(fakes.looked_up(), ["a", "b"]);
        fakes.finish_lookup("b", Ok(AudioSource::new("b")));
        cx.run_until_parked();

        fakes.send(PlayerEvent::Ended);
        cx.run_until_parked();

        assert_eq!(fakes.loaded(), ["a", "b"]);
        assert_eq!(fakes.looked_up(), ["a", "b"]);
    }

    #[gpui_kit::test]
    fn choosing_a_track_joins_its_early_lookup(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);
        model.update(cx, |model, cx| model.suggest(TrackId::new("a"), cx));
        cx.run_until_parked();

        model.update(cx, |model, cx| model.play(track("a"), cx));
        start(&fakes, "a", cx);

        assert_eq!(fakes.looked_up(), ["a"]);
        assert_eq!(fakes.loaded(), ["a"]);
    }

    #[gpui_kit::test]
    fn skipping_past_tracks_does_not_look_them_up(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);
        play_all(&model, &["a", "b", "c"], cx);
        cx.run_until_parked();

        model.update(cx, |model, cx| model.next(cx));
        cx.run_until_parked();
        model.update(cx, |model, cx| model.next(cx));
        cx.executor().advance_clock(SKIP_PAUSE);
        cx.run_until_parked();

        assert_eq!(fakes.looked_up(), ["a", "c"]);
    }

    #[gpui_kit::test]
    fn previous_restarts_a_track_that_is_under_way(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);
        play_all(&model, &["a", "b", "c"], cx);
        model.update(cx, |model, cx| model.play_from_queue(1, cx));
        cx.run_until_parked();
        fakes.finish_lookup("b", Ok(AudioSource::new("b")));
        cx.run_until_parked();
        fakes.send(PlayerEvent::Started {
            duration: Some(Duration::from_secs(200)),
        });
        fakes.send(PlayerEvent::Position(Duration::from_secs(60)));
        cx.run_until_parked();

        model.update(cx, |model, cx| model.previous(cx));
        assert_eq!(fakes.last_command(), Command::Seek(Duration::ZERO));

        model.update(cx, |model, cx| model.previous(cx));
        model.read_with(cx, |model, _| {
            assert_eq!(model.playback().track(), Some(&track("a")));
        });
    }

    #[gpui_kit::test]
    fn unavailable_tracks_are_skipped_until_too_many_fail(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);
        play_all(&model, &["a", "b", "c", "d"], cx);

        for id in ["a", "b", "c"] {
            fakes.finish_lookup(id, unavailable());
            cx.run_until_parked();
            model.read_with(cx, |model, _| {
                let state = model.playback().state();
                assert!(matches!(state, PlaybackState::Failed(_)), "{state:?}");
            });
            cx.executor().advance_clock(FAILURE_PAUSE);
            cx.run_until_parked();
        }

        assert_eq!(fakes.looked_up(), ["a", "b", "c"]);
    }

    #[gpui_kit::test]
    fn a_remembered_source_that_stopped_working_is_replaced_once(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);
        model.update(cx, |model, cx| model.suggest(TrackId::new("a"), cx));
        fakes.finish_lookup("a", Ok(AudioSource::new("old")));
        cx.run_until_parked();
        model.update(cx, |model, cx| model.play(track("a"), cx));
        cx.run_until_parked();

        let broken = || PlayerEvent::Failed(PlayerError::Playback("403".into()));
        fakes.send(broken());
        cx.run_until_parked();
        fakes.finish_lookup("a", Ok(AudioSource::new("new")));
        cx.run_until_parked();
        assert_eq!(fakes.loaded(), ["old", "new"]);

        fakes.send(broken());
        cx.run_until_parked();
        assert_eq!(fakes.looked_up(), ["a", "a"]);
    }

    #[gpui_kit::test]
    fn adding_to_an_idle_queue_plays_the_track(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);

        model.update(cx, |model, cx| model.add_to_queue(track("a"), cx));
        cx.run_until_parked();
        model.update(cx, |model, cx| model.add_to_queue(track("b"), cx));
        start(&fakes, "a", cx);

        assert_eq!(fakes.loaded(), ["a"]);
        assert_eq!(fakes.looked_up(), ["a", "b"]);
    }

    fn queued(model: &Entity<PlayerModel>, cx: &TestAppContext) -> Vec<Track> {
        model.read_with(cx, |model, _| model.queue().tracks().to_vec())
    }

    #[gpui_kit::test]
    fn similar_tracks_follow_and_are_extended_at_the_end(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);
        model.update(cx, |model, cx| model.play(track("a"), cx));
        start(&fakes, "a", cx);

        fakes.finish_similar("a", Ok(vec![track("a"), track("b")]));
        cx.run_until_parked();
        assert_eq!(queued(&model, cx), ["a", "b"].map(track));
        assert_eq!(fakes.looked_up(), ["a", "b"]);

        fakes.send(PlayerEvent::Ended);
        cx.run_until_parked();
        fakes.finish_similar("b", Ok(vec![track("a"), track("c")]));
        cx.run_until_parked();
        assert_eq!(queued(&model, cx), ["a", "b", "c"].map(track));
    }

    #[gpui_kit::test]
    fn recommendations_for_a_replaced_queue_are_dropped(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);
        model.update(cx, |model, cx| model.play(track("a"), cx));
        cx.run_until_parked();
        model.update(cx, |model, cx| model.play(track("b"), cx));
        cx.run_until_parked();

        fakes.finish_similar("a", Ok(vec![track("x")]));
        cx.run_until_parked();

        assert_eq!(queued(&model, cx), [track("b")]);
    }

    #[gpui_kit::test]
    fn failed_recommendations_do_not_stop_the_music(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);
        model.update(cx, |model, cx| model.play(track("a"), cx));

        let offline = CatalogError::Connection("offline".into());
        fakes.finish_similar("a", Err(offline));
        start(&fakes, "a", cx);

        model.read_with(cx, |model, _| {
            assert_eq!(model.playback().state(), &PlaybackState::Playing);
        });
    }

    #[gpui_kit::test]
    fn repeating_one_track_plays_it_again(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);
        play_all(&model, &["a", "b"], cx);
        model.update(cx, |model, cx| {
            model.change_repeat(cx);
            model.change_repeat(cx);
            assert_eq!(model.queue().repeat(), Repeat::One);
        });
        start(&fakes, "a", cx);

        fakes.send(PlayerEvent::Ended);
        cx.run_until_parked();
        assert_eq!(fakes.loaded(), ["a", "a"]);

        // The user can still move on.
        fakes.finish_lookup("b", Ok(AudioSource::new("b")));
        model.update(cx, |model, cx| model.next(cx));
        cx.executor().advance_clock(SKIP_PAUSE);
        cx.run_until_parked();
        assert_eq!(fakes.loaded(), ["a", "a", "b"]);
    }

    #[gpui_kit::test]
    fn repeating_the_queue_starts_it_again(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.player_model(cx);
        model.update(cx, |model, cx| {
            model.change_repeat(cx);
            model.play_all(vec![track("a"), track("b")], 0, cx);
        });
        start(&fakes, "a", cx);
        fakes.send(PlayerEvent::Ended);
        cx.run_until_parked();
        start(&fakes, "b", cx);
        fakes.send(PlayerEvent::Ended);
        cx.run_until_parked();

        assert_eq!(fakes.loaded(), ["a", "b", "a"]);
        model.read_with(cx, |model, _| assert_eq!(model.queue().current_index(), 0));
    }
}
