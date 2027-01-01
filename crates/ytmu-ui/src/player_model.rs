use std::{sync::Arc, time::Duration};

use async_channel::Receiver;
use gpui_kit::{AppContext, Context, Task};
use ytmu_core::{
    AudioPlayer, AudioSource, CatalogError, MusicCatalog, Playback, PlaybackState, PlayerError,
    PlayerEvent, Track, Volume,
};

const INITIAL_VOLUME: u8 = 50;

/// Carries out what the user asks for, and tells views when something changed.
///
/// Views observe this entity. They never talk to the catalog or player directly.
pub struct PlayerModel {
    catalog: Arc<dyn MusicCatalog>,
    player: Box<dyn AudioPlayer>,
    playback: Playback,
    volume: Volume,
    /// The lookup in progress. Replacing or dropping a task cancels it, so an
    /// older lookup can never override a newer one.
    lookup: Option<Task<()>>,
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
                let updated = this.update(cx, |this, cx| {
                    this.playback.apply(event);
                    cx.notify();
                });
                if updated.is_err() {
                    return; // The model is gone.
                }
            }
        });

        let volume = Volume::new(INITIAL_VOLUME);
        report(player.set_volume(volume));

        Self {
            catalog,
            player,
            playback: Playback::default(),
            volume,
            lookup: None,
            _player_events: player_events,
        }
    }

    pub fn playback(&self) -> &Playback {
        &self.playback
    }

    pub fn volume(&self) -> Volume {
        self.volume
    }

    /// Plays a track, replacing the current one.
    pub fn play(&mut self, track: Track, cx: &mut Context<Self>) {
        report(self.player.stop());

        // Looking up a track takes seconds, so keep it off the UI thread.
        let found = cx.background_spawn({
            let catalog = Arc::clone(&self.catalog);
            let id = track.id.clone();
            async move { catalog.resolve(&id).await }
        });
        self.lookup = Some(cx.spawn(async move |this, cx| {
            let result = found.await;
            // An error means the model is gone, so nobody needs the result.
            let _ = this.update(cx, |this, cx| this.lookup_finished(result, cx));
        }));

        self.playback.begin(track);
        cx.notify();
    }

    /// Pauses or resumes. If the track has ended or failed, plays it again.
    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        match self.playback.state() {
            PlaybackState::Playing => self.set_paused(true, cx),
            PlaybackState::Paused => self.set_paused(false, cx),
            PlaybackState::Idle | PlaybackState::Failed(_) => {
                if let Some(track) = self.playback.track().cloned() {
                    self.play(track, cx);
                }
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
            cx.notify();
        }
    }

    fn set_paused(&mut self, paused: bool, cx: &mut Context<Self>) {
        if report(self.player.set_paused(paused)) {
            self.playback.set_paused(paused);
            cx.notify();
        }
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
            Err(error) => self.playback.fail(error.to_string()),
        }
        cx.notify();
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
    use gpui_kit::TestAppContext;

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
}
