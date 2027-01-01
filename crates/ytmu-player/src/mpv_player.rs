use std::{
    sync::Arc,
    thread::{self, JoinHandle},
    time::Duration,
};

use async_channel::Receiver;
use libmpv2::Mpv;
use ytmu_core::{AudioPlayer, AudioSource, PlayerError, PlayerEvent, Volume};

use crate::events::{describe, forward_events, observe_position};

/// An [`AudioPlayer`] backed by libmpv. Dropping it stops the sound.
pub struct MpvPlayer {
    mpv: Arc<Mpv>,
    event_thread: Option<JoinHandle<()>>,
}

impl MpvPlayer {
    /// Starts mpv, and returns the channel its events arrive on.
    pub fn new() -> Result<(Self, Receiver<PlayerEvent>), PlayerError> {
        Self::with_output(None)
    }

    /// `output` is the name of an mpv audio output. `None` lets mpv choose.
    fn with_output(output: Option<&str>) -> Result<(Self, Receiver<PlayerEvent>), PlayerError> {
        let mpv = Mpv::with_initializer(|options| {
            // Never decode or show video, including embedded cover art.
            options.set_option("vid", "no")?;
            if let Some(output) = output {
                options.set_option("ao", output)?;
            }
            Ok(())
        })
        .map_err(init_error)?;
        observe_position(&mpv).map_err(init_error)?;

        let mpv = Arc::new(mpv);
        let (sender, receiver) = async_channel::unbounded();

        let event_thread = thread::Builder::new()
            .name("mpv-events".into())
            .spawn({
                let mpv = Arc::clone(&mpv);
                move || forward_events(&mpv, &sender)
            })
            .map_err(|error| PlayerError::Init(error.to_string()))?;

        let player = Self {
            mpv,
            event_thread: Some(event_thread),
        };
        Ok((player, receiver))
    }

    fn command(&self, name: &str, args: &[&str]) -> Result<(), PlayerError> {
        self.mpv.command(name, args).map_err(command_error)
    }
}

impl AudioPlayer for MpvPlayer {
    fn load(&self, source: &AudioSource) -> Result<(), PlayerError> {
        self.command("loadfile", &[source.location()])?;
        // mpv stays paused across files, but loading something means "play it".
        self.set_paused(false)
    }

    fn stop(&self) -> Result<(), PlayerError> {
        self.command("stop", &[])
    }

    fn set_paused(&self, paused: bool) -> Result<(), PlayerError> {
        self.mpv
            .set_property("pause", paused)
            .map_err(command_error)
    }

    fn seek(&self, to: Duration) -> Result<(), PlayerError> {
        self.command("seek", &[&to.as_secs_f64().to_string(), "absolute"])
    }

    fn set_volume(&self, volume: Volume) -> Result<(), PlayerError> {
        self.mpv
            .set_property("volume", i64::from(volume.percent()))
            .map_err(command_error)
    }
}

impl Drop for MpvPlayer {
    fn drop(&mut self) {
        // "quit" makes mpv send `Shutdown`, which ends the event thread. If it
        // fails, don't wait for a thread that may never finish.
        if self.mpv.command("quit", &[]).is_ok()
            && let Some(thread) = self.event_thread.take()
        {
            // An error here means the thread panicked, which was already printed.
            let _ = thread.join();
        }
    }
}

fn init_error(error: libmpv2::Error) -> PlayerError {
    PlayerError::Init(describe(&error))
}

fn command_error(error: libmpv2::Error) -> PlayerError {
    PlayerError::Command(describe(&error))
}

#[cfg(test)]
mod tests {
    use std::{io::Write, time::Instant};

    use async_channel::TryRecvError;
    use tempfile::NamedTempFile;

    use super::*;

    const TIMEOUT: Duration = Duration::from_secs(5);
    const SAMPLE_RATE: u32 = 8_000;

    /// A real mpv whose sound goes nowhere.
    fn silent_player() -> (MpvPlayer, Receiver<PlayerEvent>) {
        MpvPlayer::with_output(Some("null")).expect("mpv should start")
    }

    /// Writes a mono, 16-bit WAV file containing a 440 Hz tone.
    fn tone(length: Duration) -> (NamedTempFile, AudioSource) {
        let samples = (length.as_secs_f64() * f64::from(SAMPLE_RATE)) as u32;
        let data_len = samples * 2;

        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + data_len).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16_u32.to_le_bytes());
        wav.extend(1_u16.to_le_bytes()); // PCM
        wav.extend(1_u16.to_le_bytes()); // channels
        wav.extend(SAMPLE_RATE.to_le_bytes());
        wav.extend((SAMPLE_RATE * 2).to_le_bytes()); // bytes per second
        wav.extend(2_u16.to_le_bytes()); // bytes per sample
        wav.extend(16_u16.to_le_bytes()); // bits per sample
        wav.extend(b"data");
        wav.extend(data_len.to_le_bytes());
        for n in 0..samples {
            let phase = f64::from(n) * 440.0 * std::f64::consts::TAU / f64::from(SAMPLE_RATE);
            wav.extend(((phase.sin() * 8_000.0) as i16).to_le_bytes());
        }

        let mut file = NamedTempFile::with_suffix(".wav").expect("temp file");
        file.write_all(&wav).expect("write tone");
        let source = AudioSource::new(file.path().to_str().expect("UTF-8 path"));
        (file, source)
    }

    /// Returns the first event that matches, failing the test if none arrives.
    fn wait_for(
        events: &Receiver<PlayerEvent>,
        matches: impl Fn(&PlayerEvent) -> bool,
    ) -> PlayerEvent {
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            match events.try_recv() {
                Ok(event) if matches(&event) => return event,
                Ok(_) => {}
                Err(TryRecvError::Empty) => thread::sleep(Duration::from_millis(5)),
                Err(TryRecvError::Closed) => panic!("the event channel closed"),
            }
        }
        panic!("no matching event within {TIMEOUT:?}");
    }

    fn is_started(event: &PlayerEvent) -> bool {
        matches!(event, PlayerEvent::Started { .. })
    }

    #[test]
    fn plays_a_file_to_its_end() {
        let (player, events) = silent_player();
        let length = Duration::from_millis(500);
        let (_file, source) = tone(length);

        player.load(&source).unwrap();

        assert_eq!(
            wait_for(&events, is_started),
            PlayerEvent::Started {
                duration: Some(length)
            }
        );
        wait_for(&events, |event| *event == PlayerEvent::Ended);
    }

    #[test]
    fn seeks_and_pauses() {
        let (player, events) = silent_player();
        let (_file, source) = tone(Duration::from_secs(20));
        player.load(&source).unwrap();
        wait_for(&events, is_started);

        let target = Duration::from_secs(10);
        player.seek(target).unwrap();
        wait_for(
            &events,
            |event| matches!(event, PlayerEvent::Position(at) if *at >= target),
        );

        player.set_paused(true).unwrap();
        thread::sleep(Duration::from_millis(200)); // let queued events arrive
        while events.try_recv().is_ok() {}
        thread::sleep(Duration::from_millis(600));
        assert_eq!(events.try_recv(), Err(TryRecvError::Empty));
    }

    #[test]
    fn loading_after_a_pause_plays() {
        let (player, events) = silent_player();
        let (_file, source) = tone(Duration::from_millis(300));
        player.set_paused(true).unwrap();

        player.load(&source).unwrap();

        wait_for(&events, |event| *event == PlayerEvent::Ended);
    }

    #[test]
    fn stopping_is_not_reported_as_the_end() {
        let (player, events) = silent_player();
        let (_file, source) = tone(Duration::from_millis(500));
        player.load(&source).unwrap();
        wait_for(&events, is_started);

        player.stop().unwrap();

        thread::sleep(Duration::from_millis(800)); // longer than the tone
        while let Ok(event) = events.try_recv() {
            assert!(matches!(event, PlayerEvent::Position(_)), "{event:?}");
        }
    }

    #[test]
    fn reports_a_missing_file() {
        let (player, events) = silent_player();

        player
            .load(&AudioSource::new("/does/not/exist.opus"))
            .unwrap();

        let event = wait_for(&events, |event| matches!(event, PlayerEvent::Failed(_)));
        assert_eq!(
            event,
            PlayerEvent::Failed(PlayerError::Playback("it could not be opened".into()))
        );
    }

    #[test]
    fn dropping_the_player_closes_the_channel() {
        let (player, events) = silent_player();

        drop(player);

        while events.try_recv().is_ok() {}
        assert!(events.is_closed());
    }
}
