use std::time::Duration;

use ytmu_core::Track;

/// Formats as `m:ss`, or `h:mm:ss` from one hour.
pub fn format_time(time: Duration) -> String {
    let total = time.as_secs();
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// "Artist • Album • 3:25", leaving out what isn't known.
pub fn describe(track: &Track) -> String {
    join([Some(credits(track)), track.duration.map(format_time)])
}

/// "Artist • Album", for places that already show the length.
pub fn credits(track: &Track) -> String {
    join([Some(track.artist.clone()), track.album.clone()])
}

fn join(parts: [Option<String>; 2]) -> String {
    let known = parts.into_iter().flatten().filter(|part| !part.is_empty());
    known.collect::<Vec<_>>().join(" • ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::track;

    #[test]
    fn formats_times() {
        assert_eq!(format_time(Duration::from_secs(5)), "0:05");
        assert_eq!(format_time(Duration::from_secs(205)), "3:25");
        assert_eq!(format_time(Duration::from_secs(3_725)), "1:02:05");
    }

    #[test]
    fn describes_only_what_is_known() {
        let mut track = track("a");
        assert_eq!(describe(&track), "Someone");

        track.album = Some("An Album".into());
        track.duration = Some(Duration::from_secs(205));
        assert_eq!(describe(&track), "Someone • An Album • 3:25");
    }
}
