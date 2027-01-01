//! One subtitle as the interface shows it: its row and measurements.

use lumina_core::reading::tracker::{Decided, Record};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Variant {
    pub text: String,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// The same for the report that shows a subtitle and the one that ends it.
    pub key: String,
    /// 0 is the first area.
    pub area: usize,
    /// Seconds since the app started when it was first read.
    pub position: f64,
    /// The recorded text if it has left, else the shown one.
    pub text: String,
    pub shown_text: String,
    /// In Vietnamese, if it was translated; empty when it holds nothing said.
    pub translation: Option<String>,
    pub done: bool,
    /// How it was read from the screen; None for a line that was not.
    #[serde(flatten)]
    pub measured: Option<Measured>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Measured {
    pub confirm_seconds: f64,
    pub first_read_seconds: f64,
    pub duration: Option<f64>,
    pub decided: &'static str,
    pub at_show: usize,
    pub readings: usize,
    pub matching: usize,
    pub score_min: f32,
    pub score_mean: f32,
    pub cost_mean: f64,
    pub cost_total: f64,
    pub characters: usize,
    pub words: usize,
    pub first_reading: String,
    /// What else was read, most frequent first.
    pub others: Vec<Variant>,
}

/// `base` is when this run of the loop started, in seconds since the app did.
pub fn entry(area: usize, base: f64, record: &Record) -> Entry {
    let text = record.final_text.as_ref().unwrap_or(&record.shown_text);
    let same: Vec<f32> = record
        .readings
        .iter()
        .filter(|(reading, _)| reading == text)
        .map(|&(_, score)| score)
        .collect();
    // A voted text may be none of the readings.
    let scores = if same.is_empty() { &[0.0][..] } else { &same };
    let cost_total: f64 = record.timings.iter().map(|timing| timing.cost).sum();
    let first_ready = record.timings.first().map_or(0.0, |timing| timing.ready);
    Entry {
        key: format!("{area}:{:.6}", base + first_ready),
        area,
        position: base + record.position(),
        text: text.clone(),
        shown_text: record.shown_text.clone(),
        translation: None,
        done: record.final_text.is_some(),
        measured: Some(Measured {
            confirm_seconds: record.confirm_seconds(),
            first_read_seconds: record.first_read_seconds(),
            duration: record.duration,
            decided: match record.decided {
                Decided::Agreed => "agreed",
                Decided::Waited => "waited",
                Decided::Left => "left",
            },
            at_show: record.at_show,
            readings: record.readings.len(),
            matching: same.len(),
            score_min: scores.iter().copied().fold(f32::INFINITY, f32::min),
            score_mean: scores.iter().sum::<f32>() / scores.len() as f32,
            cost_mean: cost_total / record.timings.len().max(1) as f64,
            cost_total,
            characters: text.chars().count(),
            words: text.split_whitespace().count(),
            first_reading: record
                .readings
                .first()
                .map(|(reading, _)| reading.clone())
                .unwrap_or_default(),
            others: record
                .variants()
                .into_iter()
                .filter(|(reading, _)| reading != text)
                .map(|(text, count)| Variant { text, count })
                .collect(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use lumina_core::reading::tracker::Timing;

    use super::*;

    fn record() -> Record {
        let timing = |ready, cost, position| Timing {
            ready,
            cost,
            position,
        };
        Record {
            readings: vec![
                ("Go now.".into(), 0.9),
                ("Go naw.".into(), 0.85),
                ("Go now.".into(), 0.96),
            ],
            timings: vec![
                timing(1.2, 0.2, 1.0),
                timing(1.4, 0.1, 1.3),
                timing(1.6, 0.1, 1.5),
            ],
            shown_text: "Go now.".into(),
            shown_ready: 1.6,
            decided: Decided::Agreed,
            final_text: None,
            at_show: 3,
            duration: None,
        }
    }

    #[test]
    fn a_shown_subtitle_carries_its_measurements() {
        let out = entry(1, 10.0, &record());
        let read = out.measured.clone().unwrap();
        assert_eq!((out.area, out.position, out.done), (1, 11.0, false));
        assert_eq!(out.text, "Go now.");
        assert_eq!((read.readings, read.matching, read.at_show), (3, 2, 3));
        assert!(read.score_min == 0.9 && (read.score_mean - 0.93).abs() < 1e-6);
        assert!((read.confirm_seconds - 0.4).abs() < 1e-9);
        assert!((read.cost_mean - 0.4 / 3.0).abs() < 1e-9 && (read.cost_total - 0.4).abs() < 1e-9);
        assert_eq!((read.characters, read.words), (7, 2));
        assert_eq!(read.decided, "agreed");
        assert_eq!(
            read.others,
            [Variant {
                text: "Go naw.".into(),
                count: 1
            }]
        );
    }

    #[test]
    fn the_final_report_has_the_same_key_and_the_corrected_text() {
        let mut after = record();
        after.final_text = Some("Go naw.".into());
        after.duration = Some(2.5);
        let (shown, done) = (entry(0, 10.0, &record()), entry(0, 10.0, &after));
        assert_eq!(shown.key, done.key);
        assert_eq!(
            (
                done.text.as_str(),
                done.done,
                done.measured.unwrap().duration
            ),
            ("Go naw.", true, Some(2.5))
        );
        assert_eq!(done.shown_text, "Go now.");
        assert_ne!(shown.key, entry(1, 10.0, &record()).key);
        assert_ne!(shown.key, entry(0, 20.0, &record()).key);
    }
}
