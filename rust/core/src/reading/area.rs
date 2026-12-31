//! Whether a band is worth reading now, and reading it.

use std::collections::VecDeque;

use super::{
    mask::{average, same_mask, strokes, text_mask, Mask, MASK_WIDTH},
    tracker::{Kind, Record, Timing, Tracker},
};
use crate::language::Language;
use crate::{
    image::{dilate_5x5, Bgr},
    ocr::{reader::TextReader, Quad},
    regions::View,
    Result,
};

/// Seconds between reads of a band without text that has not visibly changed.
const REFRESH_SECONDS: f64 = 0.5;
/// A settled subtitle is read again when its own strokes change, and otherwise this often.
const SETTLED_REFRESH: f64 = 2.0;
/// Without a subtitle, a changing band is read at most this often.
const IDLE_GAP: f64 = 0.25;
/// Share of a line's strokes that must still be there for it to count as unchanged, and how
/// many strokes (mask pixels) are needed to judge by them.
const KEPT_STROKES: f64 = 0.85;
const MIN_STROKES: usize = 200;
/// Strokes in the same place in STILL_FRAMES frames running do not belong to moving scenery;
/// this many of them that the last read did not see may be a new subtitle.
const NEW_STROKES: usize = 150;
const STILL_FRAMES: usize = 3;
/// Frames of one subtitle are averaged: the text stays, moving scenery and grain fade out.
const COMBINE_FRAMES: usize = 7;
const MIN_COMBINE: usize = 3;

/// The band of the last read, the lines found in it and their strokes.
struct LastRead {
    mask: Mask,
    at: f64,
    has_text: bool,
    still: Option<Vec<bool>>,
    boxes: Vec<[usize; 4]>,
    core: Option<Vec<bool>>,
    band: Bgr,
}

/// Change detection, averaging and tracking for one scan area.
#[derive(Default)]
pub struct Area {
    tracker: Tracker,
    last: Option<LastRead>,
    recent: VecDeque<(f64, Bgr)>,
    masks: VecDeque<Mask>,
    /// Strokes in the same place in the last STILL_FRAMES frames.
    still: Option<Vec<bool>>,
    combined_last: bool,
}

fn set(bits: &[bool]) -> usize {
    bits.iter().filter(|&&bit| bit).count()
}

fn both<'a>(first: &'a [bool], second: &'a [bool]) -> impl Iterator<Item = bool> + 'a {
    first.iter().zip(second).map(|(&a, &b)| a && b)
}

fn same_size(a: &Bgr, b: &Bgr) -> bool {
    (a.width, a.height) == (b.width, b.height)
}

impl Area {
    /// The language of the reader, for the rules that differ between languages.
    pub fn speak(&mut self, language: Language) {
        self.tracker.speak(language);
    }

    pub fn take_reports(&mut self) -> Vec<(Kind, Record)> {
        self.tracker.take_reports()
    }

    /// Close the open subtitle; its reports are taken as usual.
    pub fn close(&mut self, moment: f64) {
        self.tracker.flush(moment, None);
    }

    /// True if strokes stand still where the last read had none.
    fn appeared(&self) -> bool {
        let read = self.last.as_ref().and_then(|last| last.still.as_ref());
        match (&self.still, read) {
            (Some(still), Some(read)) if still.len() == read.len() => {
                let seen = dilate_5x5(read, MASK_WIDTH);
                still
                    .iter()
                    .zip(&seen)
                    .filter(|(&now, &was)| now && !was)
                    .count()
                    >= NEW_STROKES
            }
            _ => true,
        }
    }

    /// True if the band is worth reading now.
    fn due(&self, band: &Bgr, mask: &Mask, moment: f64) -> bool {
        let tracker = &self.tracker;
        let Some(last) = &self.last else {
            return true;
        };
        if tracker.pending() || tracker.blanks() == 1 {
            return true;
        }
        let since = moment - last.at;
        let changed = || since >= IDLE_GAP && !same_mask(mask, &last.mask);
        if !(last.has_text && tracker.has_readings()) {
            return since >= REFRESH_SECONDS || (since >= IDLE_GAP && self.appeared());
        }
        if since >= SETTLED_REFRESH {
            return true;
        }
        match &last.core {
            Some(core) if same_size(band, &last.band) => {
                let kept = both(&strokes(band, &last.boxes), core)
                    .filter(|&bit| bit)
                    .count();
                (kept as f64) < KEPT_STROKES * set(core) as f64
            }
            _ => changed(),
        }
    }

    /// What the lines just read look like, for `due` to compare with.
    fn core(&self, band: &Bgr, boxes: &[[usize; 4]]) -> Option<Vec<bool>> {
        if boxes.is_empty() {
            return None;
        }
        let mut core = strokes(band, boxes);
        if let Some(last) = self
            .last
            .as_ref()
            .filter(|last| same_size(band, &last.band))
        {
            // Strokes also there at the read before: bright scenery has moved on since.
            let stayed: Vec<bool> = both(&core, &strokes(&last.band, boxes)).collect();
            if set(&stayed) as f64 >= 0.5 * set(&core) as f64 {
                core = stayed;
            }
        }
        (set(&core) >= MIN_STROKES).then_some(core)
    }

    fn remember_mask(&mut self, mask: Mask) {
        // The area was changed.
        if self
            .masks
            .back()
            .is_some_and(|last| last.bits.len() != mask.bits.len())
        {
            self.masks.clear();
        }
        self.masks.push_back(mask);
        if self.masks.len() > STILL_FRAMES {
            self.masks.pop_front();
        }
        self.still = (self.masks.len() == STILL_FRAMES).then(|| {
            let mut still = self.masks[0].bits.clone();
            for mask in self.masks.iter().skip(1) {
                still
                    .iter_mut()
                    .zip(&mask.bits)
                    .for_each(|(all, &bit)| *all &= bit);
            }
            still
        });
    }

    /// Read the band if it may have changed; `now` gives the time since the start.
    pub fn look(
        &mut self,
        band: &Bgr,
        view: &View,
        moment: f64,
        reader: &mut dyn TextReader,
        now: &mut dyn FnMut() -> f64,
    ) -> Result<()> {
        let [left, top, width, height] = view.own;
        let mask = text_mask(&band.crop(left, top, width, height));
        self.remember_mask(mask.clone());
        self.recent.push_back((moment, band.clone()));
        if self.recent.len() > COMBINE_FRAMES {
            self.recent.pop_front();
        }
        if !self.due(band, &mask, moment) {
            if self.last.as_ref().is_some_and(|last| last.has_text) {
                self.tracker.touch(moment);
            }
            return Ok(());
        }
        let since = self.tracker.stable_since();
        let frames: Vec<&Bgr> = self
            .recent
            .iter()
            .filter(|(at, frame)| since.is_some_and(|since| *at >= since) && same_size(frame, band))
            .map(|(_, frame)| frame)
            .collect();
        // Every other read at most is of averaged frames. It leaves `last` alone, so that
        // the screen itself is read right after.
        let combined = !self.combined_last && frames.len() >= MIN_COMBINE;
        let averaged = combined.then(|| average(&frames));
        self.combined_last = combined;

        let began = now();
        let keep = |quad: &Quad| view.keeps(quad);
        let keep: Option<&dyn Fn(&Quad) -> bool> = if view.shares() { Some(&keep) } else { None };
        let lines = reader.read(averaged.as_ref().unwrap_or(band), keep)?;
        let ready = now();

        let text = lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let score = lines
            .iter()
            .map(|line| line.score)
            .reduce(f32::min)
            .unwrap_or(0.0);
        if !combined {
            let boxes: Vec<_> = if text.is_empty() {
                Vec::new()
            } else {
                lines.iter().map(|line| line.bounds).collect()
            };
            let core = self.core(band, &boxes);
            self.last = Some(LastRead {
                mask,
                at: moment,
                has_text: !text.is_empty(),
                still: self.still.clone(),
                boxes,
                core,
                band: band.clone(),
            });
        }
        let timing = Timing {
            ready,
            cost: ready - began,
            position: moment,
        };
        self.tracker
            .feed(moment, &text, score, combined, Some(timing));
        Ok(())
    }
}
