use std::time::Duration;

/// The words of a song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lyrics {
    pub lines: Vec<LyricLine>,
    /// Who provided them, such as "Source: Musixmatch".
    pub source: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricLine {
    /// Empty between verses.
    pub text: String,
    /// When it is sung. Not known for every song.
    pub start: Option<Duration>,
}

impl Lyrics {
    /// The line being sung at this moment. None before the first one, and for
    /// lyrics without times.
    pub fn line_at(&self, position: Duration) -> Option<usize> {
        self.lines
            .iter()
            .rposition(|line| line.start.is_some_and(|start| start <= position))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lyrics(starts: [Option<u64>; 3]) -> Lyrics {
        let line = |start: Option<u64>| LyricLine {
            text: "La la la".into(),
            start: start.map(Duration::from_secs),
        };
        Lyrics {
            lines: starts.map(line).into(),
            source: None,
        }
    }

    #[test]
    fn a_line_lasts_until_the_next_one() {
        let lyrics = lyrics([Some(5), Some(10), Some(15)]);
        let at = |seconds| lyrics.line_at(Duration::from_secs(seconds));

        assert_eq!(at(4), None);
        assert_eq!(at(5), Some(0));
        assert_eq!(at(9), Some(0));
        assert_eq!(at(10), Some(1));
        assert_eq!(at(500), Some(2));
    }

    #[test]
    fn lyrics_without_times_have_no_current_line() {
        assert_eq!(lyrics([None; 3]).line_at(Duration::from_secs(5)), None);
    }
}
