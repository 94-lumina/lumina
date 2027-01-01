//! Playing made speech faster without raising its pitch: pieces of it are skipped, each
//! join crossfaded where the two sides are most alike (WSOLA).

/// Samples handed out at a time, 15 ms: a few pitch periods of a voice.
pub const BLOCK: usize = 360;
/// How far from its ideal place a join is looked for, 10 ms: a period of a low voice.
const SEARCH: usize = 240;

pub struct Stretcher {
    samples: Vec<f32>,
    /// Where the sound goes on if nothing is skipped.
    natural: usize,
    /// Where it would go on at exactly the speed asked for.
    ideal: f64,
}

impl Stretcher {
    pub fn new(samples: Vec<f32>) -> Self {
        Self {
            samples,
            natural: 0,
            ideal: 0.0,
        }
    }

    /// The next piece of sound, at `factor` times the speed it was made at; None at the end.
    pub fn next_block(&mut self, factor: f64) -> Option<Vec<f32>> {
        let length = self.samples.len();
        if self.natural >= length || self.ideal >= length as f64 {
            return None;
        }
        let place = if factor == 1.0 {
            self.natural
        } else {
            self.best_place()
        };
        let sample = |at: usize| self.samples.get(at).copied().unwrap_or(0.0);
        // From where the sound would go on, over to the place chosen.
        let block = (0..BLOCK.min(length - self.natural.min(place)))
            .map(|i| {
                let share = i as f32 / BLOCK as f32;
                let (old, new) = (sample(self.natural + i), sample(place + i));
                old + (new - old) * share
            })
            .collect();
        let from = if factor == 1.0 {
            place as f64
        } else {
            self.ideal
        };
        self.ideal = from + BLOCK as f64 * factor;
        self.natural = place + BLOCK;
        Some(block)
    }

    /// The start near the ideal one whose sound is most like what would have followed.
    fn best_place(&self) -> usize {
        let ideal = self.ideal.round() as usize;
        let after = &self.samples[self.natural..];
        let likeness = |place: &usize| {
            let there = &self.samples[*place..];
            let products = after.iter().zip(there).take(BLOCK).map(|(a, b)| a * b);
            let dot: f32 = products.sum();
            let energy: f32 = there.iter().take(BLOCK).map(|b| b * b).sum();
            dot / energy.sqrt().max(f32::EPSILON)
        };
        let last = self.samples.len() - 1;
        (ideal.saturating_sub(SEARCH)..=(ideal + SEARCH).min(last))
            // Nearly the ideal place wins a tie, as in silence.
            .max_by(|a, b| {
                likeness(a)
                    .total_cmp(&likeness(b))
                    .then(b.abs_diff(ideal).cmp(&a.abs_diff(ideal)))
            })
            .unwrap_or(ideal.min(last))
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;

    const RATE: f32 = 24_000.0;

    /// A second of a 200 Hz tone.
    fn tone() -> Vec<f32> {
        (0..24_000)
            .map(|i| (TAU * 200.0 * i as f32 / RATE).sin())
            .collect()
    }

    fn played(factor: f64) -> Vec<f32> {
        let mut stretcher = Stretcher::new(tone());
        std::iter::from_fn(|| stretcher.next_block(factor))
            .flatten()
            .collect()
    }

    fn pitch(sound: &[f32]) -> f32 {
        let rising = sound.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0);
        rising.count() as f32 / (sound.len() as f32 / RATE)
    }

    #[test]
    fn at_its_own_speed_the_sound_is_unchanged() {
        assert_eq!(played(1.0), tone());
    }

    #[test]
    fn faster_is_shorter_and_no_higher() {
        let sound = played(1.4);
        let expected = 24_000.0 / 1.4;
        assert!(
            (sound.len() as f32 - expected).abs() < 2.0 * BLOCK as f32,
            "{}",
            sound.len()
        );
        assert!((pitch(&sound) - 200.0).abs() < 6.0, "{}", pitch(&sound));
        assert!(sound.iter().all(|sample| sample.abs() <= 1.001));
    }

    #[test]
    fn nothing_made_is_nothing_played() {
        assert_eq!(Stretcher::new(Vec::new()).next_block(1.4), None);
    }
}
