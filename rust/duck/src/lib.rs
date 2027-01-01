//! Lowers the sound of the game while a line is read, and puts it back.
//!
//! Windows keeps the volume a program was given, beyond the life of that program and of this
//! one. So what is to be put back is noted before anything is lowered.

mod windows_mixer;

use std::time::{Duration, Instant};

pub use serde_json::Value;

pub use windows_mixer::WindowsMixer;

/// How long the way down or up takes.
const FADE: Duration = Duration::from_millis(200);

/// How long after the last line the sound stays low, so that it does not jump between lines.
const HOLD: Duration = Duration::from_secs(1);

/// A difference in volume that is not one.
const SAME: f32 = 0.005;

/// The window being read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub window: isize,
    /// The file name of its program, empty if Windows does not tell.
    pub program: String,
}

/// One program's sound on one output, as in Windows' volume mixer.
pub trait Session {
    /// The same for the same program on the same output, also after both have been closed:
    /// what Windows keeps the volume by.
    fn id(&self) -> String;
    /// None once the program is gone.
    fn volume(&self) -> Option<f32>;
    fn set_volume(&self, volume: f32);
}

pub trait Mixer {
    type Session: Session;
    /// The sounds of the game's program.
    fn sessions(&mut self, game: &Game) -> Vec<Self::Session>;
}

/// A sound that is lowered, as noted.
struct Noted {
    program: String,
    id: String,
    before: f32,
    level: f32,
}

/// Where what is to be put back is written, to outlive the program.
pub trait Notes {
    fn read(&self) -> Option<Value>;
    /// None: nothing is to be put back.
    fn write(&mut self, noted: Option<Value>) -> Result<(), String>;
}

struct Held<S> {
    session: S,
    id: String,
    before: f32,
    /// What it was last set to: anything else was set by the user.
    set: f32,
}

pub struct Ducker<M: Mixer, N: Notes> {
    mixer: M,
    notes: N,
    game: Option<Game>,
    /// What is left of the game's volume; None leaves it alone.
    level: Option<f32>,
    held: Vec<Held<M::Session>>,
    /// Of what it was before, what the game has now.
    factor: f32,
    quiet_since: Option<Instant>,
    ticked: Option<Instant>,
    /// The game was looked for since speaking began.
    looked: bool,
    /// Lowered sounds of a program since closed: their notes are still needed.
    lost: Vec<String>,
}

impl<M: Mixer, N: Notes> Ducker<M, N> {
    pub fn new(mixer: M, notes: N) -> Self {
        let mut ducker = Self {
            mixer,
            notes,
            game: None,
            level: None,
            held: Vec::new(),
            factor: 1.0,
            quiet_since: None,
            ticked: None,
            looked: false,
            lost: Vec::new(),
        };
        ducker.recover();
        ducker
    }

    pub fn set_level(&mut self, level: Option<f32>) {
        self.level = level.map(|level| level.clamp(0.0, 1.0));
        if self.level.is_none() {
            self.release();
        }
    }

    pub fn set_game(&mut self, game: Option<Game>) {
        self.release();
        self.game = game;
        self.looked = false;
        self.recover();
    }

    /// The game's sound is not as it was.
    pub fn busy(&self) -> bool {
        !self.held.is_empty()
    }

    /// Call it often while a line is read and while `busy`.
    pub fn tick(&mut self, now: Instant, speaking: bool) -> Result<(), String> {
        let passed = self.ticked.map_or(Duration::ZERO, |then| now - then);
        self.ticked = Some(now);
        if speaking {
            self.quiet_since = None;
            if self.held.is_empty() && !self.looked {
                self.looked = true;
                self.take()?;
            }
        } else {
            self.looked = false;
            self.quiet_since.get_or_insert(now);
        }
        let Some(level) = self.level.filter(|_| !self.held.is_empty()) else {
            return Ok(());
        };
        let low = self.quiet_since.is_none_or(|since| now - since < HOLD);
        let target = if low { level } else { 1.0 };
        // A long gap, as while a line is made, is not to turn the fade into a jump.
        let passed = passed.min(Duration::from_millis(50));
        let step = (1.0 - level) * passed.as_secs_f32() / FADE.as_secs_f32();
        self.factor = if self.factor > target {
            (self.factor - step).max(target)
        } else {
            (self.factor + step).min(target)
        };
        let factor = self.factor;
        let lost = &mut self.lost;
        let mut left = Vec::new();
        self.held.retain_mut(|held| match held.session.volume() {
            None => {
                lost.push(held.id.clone());
                false
            }
            Some(now) if (now - held.set).abs() > SAME => {
                left.push(held.id.clone());
                false
            }
            Some(_) => {
                held.set = held.before * factor;
                held.session.set_volume(held.set);
                true
            }
        });
        // What the user set is theirs: nothing to put back.
        self.drop_notes(&left);
        if self.held.is_empty() || (!low && factor >= 1.0) {
            self.forget();
        }
        Ok(())
    }

    /// Puts the sound back at once.
    pub fn release(&mut self) {
        if self.held.is_empty() {
            return;
        }
        for held in &self.held {
            match held.session.volume() {
                None => self.lost.push(held.id.clone()),
                Some(now) if (now - held.set).abs() > SAME => {}
                Some(_) => held.session.set_volume(held.before),
            }
        }
        self.forget();
    }

    /// Nothing is lowered any more.
    fn forget(&mut self) {
        let lost = std::mem::take(&mut self.lost);
        let back: Vec<String> = self
            .held
            .drain(..)
            .map(|held| held.id)
            .filter(|id| !lost.contains(id))
            .collect();
        self.drop_notes(&back);
        self.factor = 1.0;
        self.looked = false;
    }

    /// Takes hold of the game's sounds, having written down what they were.
    fn take(&mut self) -> Result<(), String> {
        let (Some(level), Some(game)) = (self.level, self.game.clone()) else {
            return Ok(());
        };
        self.recover();
        let held: Vec<Held<M::Session>> = self
            .mixer
            .sessions(&game)
            .into_iter()
            .filter_map(|session| {
                let before = session.volume()?;
                Some(Held {
                    id: session.id(),
                    session,
                    before,
                    set: before,
                })
            })
            .collect();
        if held.is_empty() {
            return Ok(());
        }
        let mut noted = self.noted();
        noted.retain(|note| held.iter().all(|held| held.id != note.id));
        noted.extend(held.iter().map(|held| Noted {
            program: game.program.clone(),
            id: held.id.clone(),
            before: held.before,
            level,
        }));
        self.note(&noted)
            .map_err(|error| format!("Không giảm được âm game: {error}"))?;
        self.held = held;
        self.factor = 1.0;
        Ok(())
    }

    /// Puts back what an earlier run, or a program since closed, was left at.
    fn recover(&mut self) {
        let noted = self.noted();
        let mut programs: Vec<&str> = noted.iter().map(|note| note.program.as_str()).collect();
        programs.sort_unstable();
        programs.dedup();
        let mut found = Vec::new();
        for program in programs {
            let game = Game {
                window: 0,
                program: program.to_string(),
            };
            for session in self.mixer.sessions(&game) {
                let id = session.id();
                let (Some(now), Some(note)) =
                    (session.volume(), noted.iter().find(|note| note.id == id))
                else {
                    continue;
                };
                // Only what lies in the range it could have been left in.
                if now >= note.before * note.level - SAME && now < note.before {
                    session.set_volume(note.before);
                }
                found.push(id);
            }
        }
        self.drop_notes(&found);
    }

    fn noted(&self) -> Vec<Noted> {
        let kept = self.notes.read();
        let list = kept.as_ref().and_then(Value::as_array);
        list.into_iter().flatten().filter_map(parsed).collect()
    }

    fn note(&mut self, noted: &[Noted]) -> Result<(), String> {
        let list = noted.iter().map(|note| {
            serde_json::json!({
                "program": note.program,
                "id": note.id,
                "before": note.before,
                "level": note.level,
            })
        });
        let list: Vec<Value> = list.collect();
        self.notes
            .write((!list.is_empty()).then_some(Value::Array(list)))
    }

    fn drop_notes(&mut self, ids: &[String]) {
        let mut noted = self.noted();
        let many = noted.len();
        noted.retain(|note| !ids.contains(&note.id));
        if noted.len() < many {
            // A note left behind only puts back what is as it was.
            let _ = self.note(&noted);
        }
    }
}

fn parsed(note: &Value) -> Option<Noted> {
    let text = |key| Some(note.get(key)?.as_str()?.to_string());
    let number = |key| Some(note.get(key)?.as_f64()? as f32);
    Some(Noted {
        program: text("program")?,
        id: text("id")?,
        before: number("before")?,
        level: number("level")?,
    })
}

#[cfg(test)]
mod tests;
