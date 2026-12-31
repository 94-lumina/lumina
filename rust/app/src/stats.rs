//! What reading costs, told in app.log once a minute, to see where to save.

use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use lumina_core::language::Language;
use lumina_core::{
    image::Bgr,
    ocr::{
        reader::{Engines, Line, TextReader},
        Quad,
    },
    Result,
};

use crate::{log, paths};

#[derive(Default)]
pub struct Totals {
    looks: u32,
    reads: u32,
    reading: Duration,
    searches: u32,
    searching: Duration,
    lines: u32,
    recognizing: Duration,
}

impl Totals {
    pub fn look(&mut self) {
        self.looks += 1;
    }

    /// One read of an area, which holds the searches and lines below.
    pub fn read(&mut self, took: Duration) {
        self.reads += 1;
        self.reading += took;
    }

    /// One run of the detector.
    pub fn search(&mut self, took: Duration) {
        self.searches += 1;
        self.searching += took;
    }

    /// One run of the recognizer.
    pub fn line(&mut self, took: Duration) {
        self.lines += 1;
        self.recognizing += took;
    }

    /// The line for the `period` just over, in which the process used `busy` processor time,
    /// and a fresh count; None if nothing was read.
    pub fn report(&mut self, period: Duration, busy: Duration) -> Option<String> {
        let all = std::mem::take(self);
        if all.reads == 0 {
            return None;
        }
        let ms = |time: Duration| time.as_millis();
        let rest = all.reading.saturating_sub(all.searching + all.recognizing);
        Some(format!(
            "stats {:.0} s: {:.2} cores, {} looks, {} reads {} ms \
             ({} searches {} ms, {} lines {} ms, rest {} ms)",
            period.as_secs_f64(),
            busy.as_secs_f64() / period.as_secs_f64(),
            all.looks,
            all.reads,
            ms(all.reading),
            all.searches,
            ms(all.searching),
            all.lines,
            ms(all.recognizing),
            ms(rest)
        ))
    }
}

/// The count of the reader's thread.
pub type Count = Rc<RefCell<Totals>>;

/// Tells in app.log, once a `PERIOD`, what was read and at what cost.
pub struct Meter {
    count: Count,
    since: Instant,
    used: Duration,
    looked: Instant,
}

const PERIOD: Duration = Duration::from_secs(60);
/// Looks further apart than this had no window to read between them.
const PAUSE: Duration = Duration::from_secs(5);

impl Meter {
    pub fn new(count: Count) -> Self {
        // What warming up took is not the period's.
        count.take();
        Self {
            count,
            since: Instant::now(),
            used: lumina_capture::processor_time(),
            looked: Instant::now(),
        }
    }

    /// Called before each picture is taken.
    pub fn look(&mut self) {
        let (now, used) = (Instant::now(), lumina_capture::processor_time());
        if let Some(line) = self.look_at(now, used) {
            log::write(&paths::log(), &line);
        }
    }

    /// A look at `now`, by when the process has used `used`; the line of a period just over.
    fn look_at(&mut self, now: Instant, used: Duration) -> Option<String> {
        if now.saturating_duration_since(self.looked) > PAUSE {
            self.count.take();
            (self.since, self.used) = (now, used);
        }
        self.looked = now;
        let period = now.saturating_duration_since(self.since);
        let mut line = None;
        if period >= PERIOD {
            let busy = used.saturating_sub(self.used);
            line = self.count.borrow_mut().report(period, busy);
            (self.since, self.used) = (now, used);
        }
        self.count.borrow_mut().look();
        line
    }
}

/// The models, or the reader over them, with the time they take counted.
pub struct Timed<T> {
    inner: T,
    count: Count,
}

impl<T> Timed<T> {
    pub fn new(inner: T, count: Count) -> Self {
        Self { inner, count }
    }
}

impl<E: Engines> Engines for Timed<E> {
    fn language(&self) -> Language {
        self.inner.language()
    }

    fn find(&mut self, image: &Bgr) -> Result<Vec<Quad>> {
        let began = Instant::now();
        let found = self.inner.find(image);
        self.count.borrow_mut().search(began.elapsed());
        found
    }

    fn recognize(&mut self, line: &Bgr) -> Result<(String, f32)> {
        let began = Instant::now();
        let heard = self.inner.recognize(line);
        self.count.borrow_mut().line(began.elapsed());
        heard
    }
}

impl<R: TextReader> TextReader for Timed<R> {
    fn language(&self) -> Language {
        self.inner.language()
    }

    fn read(&mut self, image: &Bgr, keep: Option<&dyn Fn(&Quad) -> bool>) -> Result<Vec<Line>> {
        let began = Instant::now();
        let lines = self.inner.read(image, keep);
        // Borrowed only now: the read itself counts its searches and lines.
        self.count.borrow_mut().read(began.elapsed());
        lines
    }
}

#[cfg(test)]
mod tests {
    use lumina_core::ocr::reader::Reader;

    use super::*;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn a_period_is_summed_up_and_the_count_starts_again() {
        let mut totals = Totals::default();
        for _ in 0..480 {
            totals.look();
        }
        for _ in 0..2 {
            totals.search(ms(14));
            totals.line(ms(28));
            totals.line(ms(30));
            totals.read(ms(90));
        }
        let line = totals.report(ms(60_000), ms(12_600)).unwrap();
        assert_eq!(
            line,
            "stats 60 s: 0.21 cores, 480 looks, 2 reads 180 ms \
             (2 searches 28 ms, 4 lines 116 ms, rest 36 ms)"
        );
        assert_eq!(totals.report(ms(60_000), ms(100)), None);
    }

    struct Models;

    impl Engines for Models {
        fn find(&mut self, _: &Bgr) -> Result<Vec<Quad>> {
            Ok(vec![[[0.0, 0.0], [90.0, 0.0], [90.0, 30.0], [0.0, 30.0]]])
        }

        fn recognize(&mut self, _: &Bgr) -> Result<(String, f32)> {
            Ok(("Go now.".into(), 0.999))
        }
    }

    #[test]
    fn a_read_counts_itself_its_search_and_its_lines() {
        let count = Count::default();
        let reader = Reader::new(Timed::new(Models, count.clone()));
        let mut reader = Timed::new(reader, count.clone());
        // Something beyond the box's end, so that it is read wider too.
        let mut picture = Bgr::filled(200, 60, 0);
        for row in 10..14 {
            picture.data[(row * 200 + 92) * 3..(row * 200 + 96) * 3].fill(255);
        }
        TextReader::read(&mut reader, &picture, None).unwrap();
        let line = count.borrow_mut().report(ms(1000), ms(0)).unwrap();
        // The tight box and the wider one.
        assert!(
            line.contains("1 reads") && line.contains("(1 searches"),
            "{line}"
        );
        assert!(line.contains("2 lines"), "{line}");
    }

    /// No window is watched for a while: that time is nobody's cost.
    #[test]
    fn a_pause_in_the_looking_is_no_part_of_a_period() {
        let count = Count::default();
        let mut meter = Meter::new(count.clone());
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        meter.look_at(at(0), ms(0));
        count.borrow_mut().read(ms(10));
        // Ten minutes without a window, then a minute of reading that used 6 s.
        let used = |seconds: u64| Duration::from_secs(seconds);
        assert_eq!(meter.look_at(at(600), used(1)), None);
        count.borrow_mut().read(ms(10));
        for second in 601..660 {
            assert_eq!(meter.look_at(at(second), used(1)), None);
        }
        let line = meter.look_at(at(660), used(7)).unwrap();
        assert!(line.starts_with("stats 60 s: 0.10 cores"), "{line}");
    }

    #[test]
    fn a_period_without_reading_says_nothing() {
        let mut totals = Totals::default();
        totals.look();
        assert_eq!(totals.report(ms(60_000), ms(100)), None);
    }
}
