//! What a window over the game shows at a moment, as it fades in and out or turns from one
//! picture into another. No window here.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use crate::subtitle::Picture;

/// A picture and its top left corner on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shot {
    pub picture: Rc<Picture>,
    pub at: (i32, i32),
}

/// How long it takes to come, to go and to turn into another picture.
#[derive(Clone, Copy, Debug)]
pub struct Times {
    pub appear: Duration,
    pub vanish: Duration,
    pub turn: Duration,
}

/// What the window is to show now.
#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub shot: Shot,
    /// How solid the whole window is.
    pub alpha: u8,
    /// The picture is not the one last given: else only `alpha` may differ.
    pub redraw: bool,
    /// Not at rest yet: ask again soon.
    pub moving: bool,
}

/// One window's picture over time. At first it shows nothing.
#[derive(Clone, Default)]
pub struct Layer {
    /// Coming or here; else going or gone.
    coming: bool,
    /// How solid it was when it last began to come or go, and when that was.
    from: u8,
    since: Option<Instant>,
    content: Option<Shot>,
    /// The picture being turned from, and since when.
    turning: Option<(Shot, Instant)>,
    /// The picture last given.
    drawn: Option<Shot>,
}

/// How much of `lasts` has passed since `since`, at most all of it.
fn passed(since: Instant, lasts: Duration, now: Instant) -> f64 {
    let elapsed = now.saturating_duration_since(since);
    (elapsed.as_secs_f64() / lasts.as_secs_f64().max(f64::EPSILON)).min(1.0)
}

impl Layer {
    fn alpha(&self, times: Times, now: Instant) -> u8 {
        let (to, lasts) = if self.coming {
            (255.0, times.appear)
        } else {
            (0.0, times.vanish)
        };
        let from = f64::from(self.from);
        let share = self.since.map_or(1.0, |since| passed(since, lasts, now));
        (from + (to - from) * share).round() as u8
    }

    /// Forgets what it showed, for a window hidden at once.
    pub fn put_away(&mut self) {
        *self = Self::default();
    }

    /// What to show at `now`, `target` being what is wanted: None once there is nothing.
    /// With `turn` a new picture is mixed in over a time, else it takes the old one's place.
    pub fn step(
        &mut self,
        target: Option<Shot>,
        turn: bool,
        times: Times,
        now: Instant,
    ) -> Option<Frame> {
        let alpha = self.alpha(times, now);
        if target.is_some() != self.coming {
            (self.coming, self.from, self.since) = (target.is_some(), alpha, Some(now));
            self.turning = None;
        }
        if let Some(target) = target {
            if self.content.as_ref() != Some(&target) {
                let old = self.drawn.clone().filter(|_| turn && alpha > 0);
                self.turning = old.map(|old| (old, now));
                self.content = Some(target);
            }
        }
        let alpha = self.alpha(times, now);
        if !self.coming && alpha == 0 {
            self.put_away();
            return None;
        }
        let content = self.content.clone()?;
        let turning = self.turning.as_ref().and_then(|(old, since)| {
            let share = passed(*since, times.turn, now);
            (share < 1.0).then(|| mix(old, &content, share))
        });
        if turning.is_none() {
            self.turning = None;
        }
        let shot = turning.unwrap_or(content);
        let redraw = self.drawn.as_ref() != Some(&shot);
        self.drawn = Some(shot.clone());
        let rest = if self.coming { 255 } else { 0 };
        Some(Frame {
            shot,
            alpha,
            redraw,
            moving: self.turning.is_some() || alpha != rest,
        })
    }
}

/// `old` turning into `new`, `share` of the way, over the area of both.
pub fn mix(old: &Shot, new: &Shot, share: f64) -> Shot {
    if share >= 1.0 {
        return new.clone();
    }
    let right = |shot: &Shot| shot.at.0 + shot.picture.width;
    let bottom = |shot: &Shot| shot.at.1 + shot.picture.height;
    let at = (old.at.0.min(new.at.0), old.at.1.min(new.at.1));
    let width = right(old).max(right(new)) - at.0;
    let height = bottom(old).max(bottom(new)) - at.1;
    let mut pixels = vec![0.0_f64; (width * height * 4).max(0) as usize];
    for (shot, weight) in [(old, 1.0 - share), (new, share)] {
        let row = (shot.picture.width * 4).max(0) as usize;
        if row == 0 {
            continue;
        }
        for (y, line) in shot.picture.pixels.chunks(row).enumerate() {
            let down = (shot.at.1 - at.1) as usize + y;
            let start = (down * width as usize + (shot.at.0 - at.0) as usize) * 4;
            for (under, &value) in pixels[start..start + row].iter_mut().zip(line) {
                *under += f64::from(value) * weight;
            }
        }
    }
    let picture = Picture {
        width,
        height,
        pixels: pixels
            .into_iter()
            .map(|value| value.round() as u8)
            .collect(),
    };
    Shot {
        picture: Rc::new(picture),
        at,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn picture(width: i32, height: i32, value: u8) -> Rc<Picture> {
        Rc::new(Picture {
            width,
            height,
            pixels: vec![value; (width * height * 4) as usize],
        })
    }

    fn shot(value: u8) -> Shot {
        Shot {
            picture: picture(2, 2, value),
            at: (10, 20),
        }
    }

    const TIMES: Times = Times {
        appear: Duration::from_millis(100),
        vanish: Duration::from_millis(150),
        turn: Duration::from_millis(100),
    };

    fn after(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn it_fades_in_by_the_share_of_the_time_and_then_rests() {
        let (mut layer, start) = (Layer::default(), Instant::now());
        let first = layer.step(Some(shot(200)), false, TIMES, start).unwrap();
        assert_eq!((first.alpha, first.redraw, first.moving), (0, true, true));
        let half = layer
            .step(Some(shot(200)), false, TIMES, after(start, 50))
            .unwrap();
        // The picture is the same: only how clear it is changes.
        assert!((120..136).contains(&half.alpha) && !half.redraw && half.moving);
        let full = layer
            .step(Some(shot(200)), false, TIMES, after(start, 100))
            .unwrap();
        assert_eq!((full.alpha, full.moving), (255, false));
        assert_eq!(full.shot, shot(200));
    }

    #[test]
    fn it_fades_out_keeping_what_it_showed_and_then_is_gone() {
        let (mut layer, start) = (Layer::default(), Instant::now());
        layer.step(Some(shot(200)), false, TIMES, start);
        layer.step(Some(shot(200)), false, TIMES, after(start, 100));
        let leaving = after(start, 200);
        assert_eq!(layer.step(None, false, TIMES, leaving).unwrap().alpha, 255);
        let half = layer.step(None, false, TIMES, after(leaving, 75)).unwrap();
        assert!((120..136).contains(&half.alpha) && half.shot == shot(200));
        assert_eq!(layer.step(None, false, TIMES, after(leaving, 150)), None);
        assert_eq!(layer.step(None, false, TIMES, after(leaving, 500)), None);
    }

    #[test]
    fn turned_back_midway_it_goes_on_from_where_it_was() {
        let (mut layer, start) = (Layer::default(), Instant::now());
        layer.step(Some(shot(200)), false, TIMES, start);
        let back = layer.step(None, false, TIMES, after(start, 50)).unwrap();
        assert!((120..136).contains(&back.alpha), "{}", back.alpha);
        let again = layer
            .step(Some(shot(200)), false, TIMES, after(start, 50))
            .unwrap();
        assert_eq!(again.alpha, back.alpha);
    }

    #[test]
    fn one_picture_takes_the_place_of_another_at_once_unless_it_is_to_turn() {
        let (mut layer, start) = (Layer::default(), Instant::now());
        layer.step(Some(shot(200)), false, TIMES, start);
        layer.step(Some(shot(200)), false, TIMES, after(start, 100));
        let other = layer
            .step(Some(shot(40)), false, TIMES, after(start, 200))
            .unwrap();
        assert_eq!(
            (other.shot, other.redraw, other.moving),
            (shot(40), true, false)
        );
        let start = after(start, 300);
        let turning = layer.step(Some(shot(200)), true, TIMES, start).unwrap();
        assert_eq!(turning.shot.picture.pixels[0], 40);
        let half = layer
            .step(Some(shot(200)), true, TIMES, after(start, 50))
            .unwrap();
        assert_eq!(half.shot.picture.pixels[0], 120);
        assert!(half.redraw && half.moving && half.alpha == 255);
        let done = layer
            .step(Some(shot(200)), true, TIMES, after(start, 100))
            .unwrap();
        assert_eq!((done.shot, done.moving), (shot(200), false));
    }

    #[test]
    fn put_away_it_fades_in_again() {
        let (mut layer, start) = (Layer::default(), Instant::now());
        layer.step(Some(shot(200)), false, TIMES, start);
        layer.put_away();
        let again = layer
            .step(Some(shot(200)), false, TIMES, after(start, 500))
            .unwrap();
        assert_eq!((again.alpha, again.redraw), (0, true));
    }

    #[test]
    fn pictures_of_different_places_are_mixed_over_the_area_of_both() {
        let small = Shot {
            picture: picture(1, 1, 200),
            at: (11, 21),
        };
        let large = Shot {
            picture: picture(3, 2, 100),
            at: (10, 20),
        };
        let mixed = mix(&small, &large, 0.5);
        assert_eq!(mixed.at, (10, 20));
        assert_eq!((mixed.picture.width, mixed.picture.height), (3, 2));
        let at = |x: usize, y: usize| mixed.picture.pixels[(y * 3 + x) * 4];
        // Where only the large one lies, and where both do.
        assert_eq!((at(0, 0), at(1, 1)), (50, 150));
        assert_eq!(mix(&small, &large, 1.0), large);
    }
}
