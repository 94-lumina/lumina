//! Takes the newest picture, lets each area look at it, reports.

use super::{
    area::Area,
    tracker::{Kind, Record},
};
use crate::{
    image::Bgr,
    ocr::reader::{Line, TextReader},
    regions::{view, Region, View, MAX_AREAS},
    Error, Result,
};

#[cfg(test)]
mod tests;

/// Whole pictures of what is being read.
pub trait FrameSource {
    /// The newest one, or None while there is nothing to see.
    fn frame(&mut self) -> Option<Bgr>;
}

pub trait Clock {
    /// Seconds, from any fixed start.
    fn now(&mut self) -> f64;
    fn sleep(&mut self, seconds: f64);
}

/// What the loop is told before each picture.
#[derive(Clone, Debug)]
pub struct Control {
    pub running: bool,
    /// None for an area that is off; at most `MAX_AREAS`.
    pub areas: Vec<Option<Region>>,
    /// A region to read from the next picture, once, apart from the areas.
    pub once: Option<Region>,
}

/// News from the loop.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// About one subtitle of an area.
    Subtitle {
        kind: Kind,
        /// The area's place in `Control::areas`.
        area: usize,
        record: Record,
    },
    /// What a region asked for in `Control::once` holds, without tracking or averaging.
    Once { lines: Vec<Line> },
}

/// Reads until `control`, given the seconds since the start, says to stop. Always takes
/// the newest picture, so a slow machine skips pictures instead of lagging behind.
pub fn run(
    source: &mut dyn FrameSource,
    reader: &mut dyn TextReader,
    clock: &mut dyn Clock,
    fps: f64,
    control: &mut dyn FnMut(f64) -> Control,
    report: &mut dyn FnMut(Event),
) -> Result<()> {
    let started = clock.now();
    let mut areas: Vec<Area> = Vec::new();
    let mut moment = 0.0;
    let outcome = loop {
        let tick = clock.now();
        let told = control(tick - started);
        if !told.running {
            break Ok(());
        }
        if told.areas.len() > MAX_AREAS {
            break Err(Error::TooManyAreas);
        }
        moment = tick - started;
        let mut now = || clock.now() - started;
        if let Err(error) = look(source, reader, &mut now, &told, moment, &mut areas, report) {
            break Err(error);
        }
        let spent = clock.now() - tick;
        clock.sleep((1.0 / fps - spent).max(0.0));
    };
    for (index, area) in areas.iter_mut().enumerate() {
        close(area, index, moment, report);
    }
    outcome
}

fn look(
    source: &mut dyn FrameSource,
    reader: &mut dyn TextReader,
    now: &mut dyn FnMut() -> f64,
    told: &Control,
    moment: f64,
    areas: &mut Vec<Area>,
    report: &mut dyn FnMut(Event),
) -> Result<()> {
    // Areas no longer in the list are over.
    for (index, area) in areas.iter_mut().enumerate().skip(told.areas.len()) {
        close(area, index, moment, report);
    }
    areas.resize_with(told.areas.len(), Area::default);
    for area in areas.iter_mut() {
        area.speak(reader.language());
    }
    // All areas are cut from one picture before any of them is read.
    let picture = source.frame();
    let cuts: Vec<_> = (0..areas.len())
        .map(|index| cut(picture.as_ref()?, index, &told.areas))
        .collect();
    for (index, (area, cut)) in areas.iter_mut().zip(cuts).enumerate() {
        match cut {
            Some((band, view)) => {
                area.look(&band, &view, moment, reader, now)?;
                send(area, index, report);
            }
            None => close(area, index, moment, report),
        }
    }
    if let Some(region) = told.once {
        let band = picture
            .as_ref()
            .and_then(|picture| cut(picture, 0, &[Some(region)]));
        let lines = match band {
            Some((band, _)) => reader.read(&band, None)?,
            None => Vec::new(),
        };
        report(Event::Once { lines });
    }
    Ok(())
}

/// The pixels area `index` looks at and how they are to be read.
fn cut(picture: &Bgr, index: usize, areas: &[Option<Region>]) -> Option<(Bgr, View)> {
    let view = view(index, areas, (picture.width, picture.height))?;
    let [left, top, width, height] = view.rect;
    Some((picture.crop(left, top, width, height), view))
}

fn send(area: &mut Area, index: usize, report: &mut dyn FnMut(Event)) {
    for (kind, record) in area.take_reports() {
        report(Event::Subtitle {
            kind,
            area: index,
            record,
        });
    }
}

/// Closes the open subtitle and forgets what the area looked like.
fn close(area: &mut Area, index: usize, moment: f64, report: &mut dyn FnMut(Event)) {
    area.close(moment);
    send(area, index, report);
    *area = Area::default();
}
