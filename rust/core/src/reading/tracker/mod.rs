//! Turns a stream of readings into one subtitle at a time.

use std::collections::HashSet;

use super::vote::{continues, same_text, squash, vote_text};
use crate::{
    language::Language,
    ocr::text::{bare_words, unmarked},
};

mod record;
#[cfg(test)]
mod tests;

use record::count;
pub use record::{Decided, Emitted, Kind, Record, Timing};

/// Text is shown once, when AGREEING readings say exactly the same and SHOW_AFTER seconds
/// have passed. Readings that keep differing are collected for up to DECIDE_AFTER.
const SHOW_AFTER: f64 = 0.7;
/// Readings that have all been the same need less, EARLY_SETTLE since the text last grew.
const EARLY_AFTER: f64 = 0.3;
const EARLY_SETTLE: f64 = 0.25;
const AGREEING: usize = 2;
const DECIDE_AFTER: f64 = 1.5;
/// Fewer readings than this is a glimpse (a fading or passing shape), not a subtitle.
const MIN_READINGS: usize = 3;
/// Text still getting longer (typed out by the game) is not shown; it must have kept its
/// length this long. A character or two of difference is reading noise.
const SETTLE_SECONDS: f64 = 0.4;
const GROWTH_CHARS: usize = 2;
/// This many readings in a row of the same new letters, never seen before in this subtitle,
/// are the next subtitle taking over; noise comes and goes.
const CHANGE_READINGS: usize = 3;
/// The subtitle is considered gone after this long without text.
const GONE_SECONDS: f64 = 0.4;
/// The same text back within this long is the same subtitle: faint text goes unread.
const REPEAT_SECONDS: f64 = 1.5;

/// What tells the next line from this one: not its marks, which single readings get wrong.
fn letters(text: &str) -> String {
    unmarked(&bare_words(text).concat())
}

#[derive(Clone)]
struct Reading {
    moment: f64,
    text: String,
    score: f32,
    timing: Timing,
}

/// What is known of the subtitle on screen; emptied when it is closed.
#[derive(Default)]
struct Current {
    readings: Vec<(String, f32)>,
    timings: Vec<Timing>,
    shown: Option<String>,
    record: Option<Record>,
    started: f64,
    read_until: f64,
    blanks: usize,
    longest: usize,
    grew_at: f64,
    /// A reading unlike the current subtitle, waiting to be seen again.
    stranger: Option<Reading>,
    repeat: bool,
    /// Letters and digits of each reading of the screen itself, to notice a change.
    letters: Vec<String>,
    /// (index among the readings, read_until before it, reading) of a possible next subtitle.
    change: Vec<(usize, f64, Reading)>,
}

#[derive(Default)]
pub struct Tracker {
    current: Current,
    last_seen: f64,
    /// Text and last reading time of the subtitle closed last.
    previous: Option<(String, f64)>,
    reports: Vec<(Kind, Record)>,
    language: Language,
}

impl Tracker {
    /// The language of the readings, for the rules that differ between languages.
    pub fn speak(&mut self, language: Language) {
        self.language = language;
    }

    /// True while a subtitle has been read but not shown yet, or may be changing.
    pub fn pending(&self) -> bool {
        let current = &self.current;
        let unsure =
            current.shown.is_none() || current.stranger.is_some() || !current.change.is_empty();
        !current.readings.is_empty() && unsure
    }

    pub fn has_readings(&self) -> bool {
        !self.current.readings.is_empty()
    }

    /// Empty readings in a row.
    pub fn blanks(&self) -> usize {
        self.current.blanks
    }

    /// The picture still shows what was read last, so it need not be read.
    pub fn touch(&mut self, moment: f64) {
        self.last_seen = moment;
        let current = &mut self.current;
        if !current.readings.is_empty() && current.stranger.is_none() && current.change.is_empty() {
            current.read_until = moment;
        }
    }

    /// From when on the pictures show the current subtitle whole.
    pub fn stable_since(&self) -> Option<f64> {
        let current = &self.current;
        let steady =
            !current.readings.is_empty() && current.blanks == 0 && current.stranger.is_none();
        steady.then_some(current.grew_at)
    }

    pub fn take_reports(&mut self) -> Vec<(Kind, Record)> {
        std::mem::take(&mut self.reports)
    }

    fn report(&mut self, kind: Kind) {
        // A copy: the tracker goes on collecting readings.
        if let Some(record) = &self.current.record {
            let mut record = record.clone();
            record.readings = self.current.readings.clone();
            record.timings = self.current.timings.clone();
            self.reports.push((kind, record));
        }
    }

    fn record(&self, text: String, shown_ready: f64, decided: Decided) -> Record {
        Record {
            readings: Vec::new(),
            timings: Vec::new(),
            shown_text: text,
            shown_ready,
            decided,
            final_text: None,
            at_show: self.current.readings.len(),
            duration: None,
        }
    }

    /// Close the subtitle currently on screen, if any.
    pub fn flush(&mut self, moment: f64, ready: Option<f64>) -> Vec<Emitted> {
        let mut events = Vec::new();
        if self.current.shown.is_some() || self.current.readings.len() >= MIN_READINGS {
            let text = vote_text(&self.current.readings, self.language);
            let unshown = self.current.shown.is_none();
            let repeat = if unshown {
                self.repeats(&text)
            } else {
                self.current.repeat
            };
            if !repeat {
                if unshown {
                    events.push((Kind::New, text.clone(), moment));
                    let record = self.record(text.clone(), ready.unwrap_or(moment), Decided::Left);
                    self.current.record = Some(record);
                    self.report(Kind::New);
                }
                events.push((Kind::Done, text.clone(), self.current.started));
                let duration = self.current.read_until - self.current.started;
                if let Some(record) = &mut self.current.record {
                    record.final_text = Some(text.clone());
                    record.duration = Some(duration);
                }
                self.report(Kind::Done);
            }
            self.previous = Some((text, self.current.read_until));
        }
        self.current = Current::default();
        events
    }

    /// True if this is the subtitle closed a moment ago, read again.
    fn repeats(&self, text: &str) -> bool {
        self.previous
            .as_ref()
            .is_some_and(|(previous, read_until)| {
                // Much more text than before is not a repeat: what was closed was only a part.
                let length = |text: &str| squash(text).chars().count();
                let grown =
                    length(text) > length(previous) + GROWTH_CHARS && !same_text(previous, text);
                self.current.started - read_until <= REPEAT_SECONDS
                    && continues(previous, text)
                    && !grown
            })
    }

    fn belongs(&self, text: &str) -> bool {
        let readings = &self.current.readings;
        readings.last().is_some_and(|(last, _)| {
            continues(last, text) || continues(&vote_text(readings, self.language), text)
        })
    }

    /// Take one reading; `combined` marks a reading of several pictures averaged.
    ///
    /// Averaged pictures lag behind the screen, so such a reading only adds its vote to the
    /// current subtitle: it never starts, ends or prolongs one.
    pub fn feed(
        &mut self,
        moment: f64,
        text: &str,
        score: f32,
        combined: bool,
        timing: Option<Timing>,
    ) -> Vec<Emitted> {
        let timing = timing.unwrap_or(Timing {
            ready: moment,
            cost: 0.0,
            position: moment,
        });
        if combined {
            if text.is_empty() || !self.belongs(text) {
                return Vec::new();
            }
            self.current.readings.push((text.to_string(), score));
            self.current.timings.push(timing);
            return self.show(moment);
        }
        if text.is_empty() {
            let current = &mut self.current;
            current.blanks += 1;
            current.stranger = None;
            current.change.clear();
            let gone = !current.readings.is_empty()
                && current.blanks >= 2
                && moment - self.last_seen > GONE_SECONDS;
            return if gone {
                self.flush(moment, Some(timing.ready))
            } else {
                Vec::new()
            };
        }
        self.current.blanks = 0;
        self.last_seen = moment;
        let mut events = Vec::new();
        let reading = Reading {
            moment,
            text: text.to_string(),
            score,
            timing,
        };
        let mut new = vec![reading.clone()];
        if !self.current.readings.is_empty() && !self.belongs(text) {
            let stranger = self.current.stranger.replace(reading);
            // One garbled reading must not end a subtitle: a change has to be read twice.
            match stranger {
                Some(stranger) if continues(&stranger.text, text) => {
                    events = self.flush(moment, Some(timing.ready));
                    new.insert(0, stranger);
                }
                _ => return self.show(moment),
            }
        }
        self.current.stranger = None;
        for reading in new {
            let before = self.current.read_until;
            self.add(&reading);
            self.watch_for_change(reading, before);
        }
        if self.current.change.len() >= CHANGE_READINGS {
            events.extend(self.take_over(moment, timing.ready));
        }
        events.extend(self.show(moment));
        events
    }

    /// Note a reading that may be the first ones of a nearly identical next line.
    fn watch_for_change(&mut self, reading: Reading, read_until: f64) {
        let current = &mut self.current;
        let now = letters(&reading.text);
        let index = current.readings.len() - 1;
        current.letters.push(now.clone());
        let earlier = &current.letters[..current.letters.len() - 1];
        if current
            .change
            .first()
            .is_some_and(|first| letters(&first.2.text) == now)
        {
            current.change.push((index, read_until, reading));
            return;
        }
        current.change.clear();
        let Some(last) = earlier.last() else {
            return;
        };
        if earlier.contains(&now) {
            return;
        }
        // Ties go to the letters seen first.
        let (steady, times) = count(earlier.iter().map(String::as_str))
            .into_iter()
            .reduce(|best, next| if next.1 > best.1 { next } else { best })
            .unwrap_or_default();
        // Text being typed out or fading in.
        let grown = now.starts_with(steady) || steady.starts_with(now.as_str());
        if times >= CHANGE_READINGS && last == steady && !grown {
            current.change.push((index, read_until, reading));
        }
    }

    /// Close the subtitle before the change and start the next one with its readings.
    fn take_over(&mut self, moment: f64, ready: f64) -> Vec<Emitted> {
        let change = std::mem::take(&mut self.current.change);
        let taken: HashSet<usize> = change.iter().map(|&(index, _, _)| index).collect();
        let mut index = 0;
        self.current.readings.retain(|_| {
            index += 1;
            !taken.contains(&(index - 1))
        });
        index = 0;
        self.current.timings.retain(|_| {
            index += 1;
            !taken.contains(&(index - 1))
        });
        if let Some(first) = change.first() {
            self.current.read_until = first.1;
        }
        let events = self.flush(moment, Some(ready));
        self.previous = None; // the next line is nearly the same, yet no repetition
        for (_, _, reading) in change {
            self.add(&reading);
            self.current.letters.push(letters(&reading.text));
        }
        events
    }

    fn add(&mut self, reading: &Reading) {
        let current = &mut self.current;
        if current.readings.is_empty() {
            current.started = reading.moment;
        }
        current.readings.push((reading.text.clone(), reading.score));
        current.timings.push(reading.timing);
        current.read_until = reading.moment;
        let length = squash(&reading.text).chars().count();
        if length >= current.longest + GROWTH_CHARS {
            (current.longest, current.grew_at) = (length, reading.moment);
        }
    }

    fn show(&mut self, moment: f64) -> Vec<Emitted> {
        let current = &self.current;
        let waited = moment - current.started;
        let unanimous = count(current.readings.iter().map(|(text, _)| text.as_str())).len() == 1;
        let (after, settle) = if unanimous {
            (EARLY_AFTER, EARLY_SETTLE)
        } else {
            (SHOW_AFTER, SETTLE_SECONDS)
        };
        if current.shown.is_some() || waited < after || moment - current.grew_at < settle {
            return Vec::new();
        }
        let voted = vote_text(&current.readings, self.language);
        let agreeing = current
            .readings
            .iter()
            .filter(|(text, _)| *text == voted)
            .count();
        // A reading said all of it and more: the line may still be coming in.
        let unfinished = current.readings.iter().any(|(text, _)| {
            text.starts_with(&voted) && text.chars().count() > voted.chars().count() + GROWTH_CHARS
        });
        if (agreeing < AGREEING || unfinished) && waited < DECIDE_AFTER {
            return Vec::new();
        }
        let shown_ready = current.timings.last().map_or(moment, |timing| timing.ready);
        self.current.shown = Some(voted.clone());
        self.current.repeat = self.repeats(&voted);
        if self.current.repeat {
            return Vec::new();
        }
        let decided = if agreeing >= AGREEING {
            Decided::Agreed
        } else {
            Decided::Waited
        };
        self.current.record = Some(self.record(voted.clone(), shown_ready, decided));
        self.report(Kind::New);
        vec![(Kind::New, voted, moment)]
    }
}
