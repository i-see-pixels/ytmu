//! Translates mpv's events into the ones the rest of ytmu understands.

use std::time::Duration;

use libmpv2::{
    Error, Format, Mpv,
    events::{Event, PropertyData},
    mpv_end_file_reason, mpv_error,
};
use ytmu_core::{PlayerError, PlayerEvent};

const POSITION: &str = "time-pos";
const POSITION_INTERVAL: Duration = Duration::from_millis(250);

/// Runs until mpv shuts down or nobody is listening any more.
pub(crate) fn forward_events(mpv: &Mpv, sender: &async_channel::Sender<PlayerEvent>) {
    let mut translator = Translator::default();

    loop {
        // A negative timeout waits until there is an event.
        let event = match mpv.wait_event(-1.0) {
            None => continue,
            Some(Ok(Event::Shutdown)) => return,
            Some(Ok(event)) => translator.translate(event, || duration(mpv)),
            Some(Err(error)) => Some(PlayerEvent::Failed(PlayerError::Playback(describe(&error)))),
        };

        if let Some(event) = event
            && sender.send_blocking(event).is_err()
        {
            return;
        }
    }
}

pub(crate) fn observe_position(mpv: &Mpv) -> libmpv2::Result<()> {
    mpv.observe_property(POSITION, Format::Double, 0)
}

pub(crate) fn describe(error: &Error) -> String {
    match error {
        Error::Raw(mpv_error::LoadingFailed) => "it could not be opened".into(),
        Error::Raw(mpv_error::NothingToPlay) => "it contains no audio".into(),
        Error::Raw(mpv_error::UnknownFormat) => "its format is not supported".into(),
        Error::Raw(mpv_error::AoInitFailed) => "no audio output is available".into(),
        Error::Raw(code) => format!("mpv error {code}"),
        other => other.to_string(),
    }
}

fn duration(mpv: &Mpv) -> Option<Duration> {
    let seconds = mpv.get_property::<f64>("duration").ok()?;
    Duration::try_from_secs_f64(seconds).ok()
}

#[derive(Default)]
struct Translator {
    /// mpv sends `PlaybackRestart` after every seek too, so remember whether
    /// this one is the real start.
    starting: bool,
    last_position: Option<Duration>,
}

impl Translator {
    fn translate(
        &mut self,
        event: Event<'_>,
        duration: impl FnOnce() -> Option<Duration>,
    ) -> Option<PlayerEvent> {
        match event {
            Event::StartFile => {
                self.starting = true;
                self.last_position = None;
                None
            }
            Event::PlaybackRestart if self.starting => {
                self.starting = false;
                Some(PlayerEvent::Started {
                    duration: duration(),
                })
            }
            Event::PropertyChange {
                name: POSITION,
                change: PropertyData::Double(seconds),
                ..
            } if !self.starting => self.position_changed(seconds),
            Event::EndFile(mpv_end_file_reason::Eof) => Some(PlayerEvent::Ended),
            _ => None,
        }
    }

    /// mpv reports the position many times per second. Pass on only changes
    /// that are big enough to see.
    fn position_changed(&mut self, seconds: f64) -> Option<PlayerEvent> {
        let position = Duration::try_from_secs_f64(seconds).ok()?;

        if let Some(last) = self.last_position
            && position.abs_diff(last) < POSITION_INTERVAL
        {
            return None;
        }

        self.last_position = Some(position);
        Some(PlayerEvent::Position(position))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn position(seconds: f64) -> Event<'static> {
        Event::PropertyChange {
            name: POSITION,
            change: PropertyData::Double(seconds),
            reply_userdata: 0,
        }
    }

    #[test]
    fn a_seek_is_not_reported_as_a_new_start() {
        let mut translator = Translator::default();
        let duration = Some(Duration::from_secs(60));

        translator.translate(Event::StartFile, || None);
        assert_eq!(
            translator.translate(Event::PlaybackRestart, || duration),
            Some(PlayerEvent::Started { duration })
        );
        assert_eq!(
            translator.translate(Event::PlaybackRestart, || duration),
            None
        );
    }

    #[test]
    fn small_position_changes_are_skipped() {
        let mut translator = Translator::default();
        let mut send = |seconds| translator.translate(position(seconds), || None);

        assert_eq!(
            send(1.0),
            Some(PlayerEvent::Position(Duration::from_secs(1)))
        );
        assert_eq!(send(1.1), None);
        assert_eq!(
            send(1.5),
            Some(PlayerEvent::Position(Duration::from_millis(1500)))
        );
        assert_eq!(
            send(0.0),
            Some(PlayerEvent::Position(Duration::ZERO)),
            "seeking backwards must be reported"
        );
    }
}
