//! What the tracker tells about subtitles.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The text to show, sent once.
    New,
    /// The subtitle has left; the text is voted over all its readings.
    Done,
}

/// (kind, text, seconds): when shown for `New`, when it started for `Done`.
pub type Emitted = (Kind, String, f64);

/// When one reading was ready, how long it took and when its picture was taken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    pub ready: f64,
    pub cost: f64,
    pub position: f64,
}

/// How the shown text was settled on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decided {
    Agreed,
    /// Time ran out.
    Waited,
    /// The subtitle went first.
    Left,
}

/// Everything measured about one subtitle.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// (text, confidence) of every reading, in order.
    pub readings: Vec<(String, f32)>,
    pub timings: Vec<Timing>,
    pub shown_text: String,
    /// When the text was settled on and could be passed on.
    pub shown_ready: f64,
    pub decided: Decided,
    pub final_text: Option<String>,
    /// Readings there were when the text was settled on.
    pub at_show: usize,
    /// Seconds it was on screen, once it has left.
    pub duration: Option<f64>,
}

impl Record {
    /// Time of the first picture the subtitle was read in.
    pub fn position(&self) -> f64 {
        self.timings.first().map_or(0.0, |timing| timing.position)
    }

    pub fn confirm_seconds(&self) -> f64 {
        self.shown_ready - self.timings.first().map_or(0.0, |timing| timing.ready)
    }

    pub fn first_read_seconds(&self) -> f64 {
        self.timings.first().map_or(0.0, |timing| timing.cost)
    }

    /// Each different text that was read, most frequent first.
    pub fn variants(&self) -> Vec<(String, usize)> {
        let mut found = count(self.readings.iter().map(|(text, _)| text.as_str()));
        found.sort_by_key(|&(_, times)| std::cmp::Reverse(times));
        found
            .into_iter()
            .map(|(text, times)| (text.to_string(), times))
            .collect()
    }
}

/// How often each text occurs, in the order first seen.
pub(super) fn count<'a>(texts: impl Iterator<Item = &'a str>) -> Vec<(&'a str, usize)> {
    let mut found: Vec<(&str, usize)> = Vec::new();
    for text in texts {
        match found.iter_mut().find(|(seen, _)| *seen == text) {
            Some((_, times)) => *times += 1,
            None => found.push((text, 1)),
        }
    }
    found
}
