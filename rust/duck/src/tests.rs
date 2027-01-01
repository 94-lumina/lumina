use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use super::*;

#[derive(Clone)]
struct Fake {
    volume: Rc<Cell<f32>>,
    alive: Rc<Cell<bool>>,
    id: &'static str,
}

impl Session for Fake {
    fn id(&self) -> String {
        self.id.into()
    }
    fn volume(&self) -> Option<f32> {
        self.alive.get().then(|| self.volume.get())
    }
    fn set_volume(&self, volume: f32) {
        self.volume.set(volume);
    }
}

#[derive(Clone)]
struct Sounds(Fake);

impl Mixer for Sounds {
    type Session = Fake;
    fn sessions(&mut self, game: &Game) -> Vec<Fake> {
        let found = game.program == "game.exe" && self.0.alive.get();
        found.then(|| self.0.clone()).into_iter().collect()
    }
}

#[derive(Clone, Default)]
struct Memory(Rc<RefCell<Option<Value>>>);

impl Memory {
    fn exists(&self) -> bool {
        self.0.borrow().is_some()
    }
}

impl Notes for Memory {
    fn read(&self) -> Option<Value> {
        self.0.borrow().clone()
    }
    fn write(&mut self, noted: Option<Value>) -> Result<(), String> {
        *self.0.borrow_mut() = noted;
        Ok(())
    }
}

fn game_sound(volume: f32) -> Fake {
    Fake {
        volume: Rc::new(Cell::new(volume)),
        alive: Rc::new(Cell::new(true)),
        id: "one",
    }
}

/// A ducker for the game, lowering to 25 %, and a clock.
struct Run {
    ducker: Ducker<Sounds, Memory>,
    sound: Fake,
    now: Instant,
}

impl Run {
    fn new(notes: &Memory, volume: f32) -> Self {
        let sound = game_sound(volume);
        let mut ducker = Ducker::new(Sounds(sound.clone()), notes.clone());
        ducker.set_level(Some(0.25));
        ducker.set_game(Some(Game {
            window: 1,
            program: "game.exe".into(),
        }));
        Self {
            ducker,
            sound,
            now: Instant::now(),
        }
    }

    /// Ticks every 20 ms for so long.
    fn pass(&mut self, milliseconds: u64, speaking: bool) {
        for _ in 0..milliseconds / 20 {
            self.now += Duration::from_millis(20);
            self.ducker.tick(self.now, speaking).unwrap();
        }
    }

    fn volume(&self) -> f32 {
        self.sound.volume.get()
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.001
}

#[test]
fn the_game_is_lowered_gently_and_comes_back_after_a_pause() {
    let notes = Memory::default();
    let mut run = Run::new(&notes, 0.8);
    run.pass(100, true);
    assert!(run.volume() < 0.8 && run.volume() > 0.2, "{}", run.volume());
    assert!(notes.exists(), "what to put back is written down");
    run.pass(400, true);
    assert!(near(run.volume(), 0.2), "a quarter of what it was");
    // Still low in the pause between two lines.
    run.pass(800, false);
    assert!(near(run.volume(), 0.2));
    run.pass(800, false);
    assert!(near(run.volume(), 0.8), "{}", run.volume());
    assert!(!run.ducker.busy() && !notes.exists());
}

#[test]
fn nothing_is_touched_when_not_asked_for() {
    let notes = Memory::default();
    let mut run = Run::new(&notes, 0.8);
    run.ducker.set_level(None);
    run.pass(500, true);
    assert!(near(run.volume(), 0.8) && !notes.exists());
}

#[test]
fn released_it_is_back_at_once() {
    let notes = Memory::default();
    let mut run = Run::new(&notes, 0.8);
    run.pass(500, true);
    run.ducker.release();
    assert!(near(run.volume(), 0.8) && !run.ducker.busy() && !notes.exists());
}

#[test]
fn what_the_user_sets_meanwhile_is_left_alone() {
    let notes = Memory::default();
    let mut run = Run::new(&notes, 0.8);
    run.pass(500, true);
    run.sound.volume.set(0.5);
    run.pass(2000, false);
    assert!(near(run.volume(), 0.5) && !run.ducker.busy() && !notes.exists());
}

#[test]
fn what_was_left_low_is_put_back_by_the_next_run() {
    let notes = Memory::default();
    let mut run = Run::new(&notes, 0.8);
    run.pass(500, true);
    // The app dies here; Windows keeps the program's volume.
    let mut next = Run::new(&notes, run.volume());
    assert!(near(next.volume(), 0.8), "{}", next.volume());
    assert!(!notes.exists());
    next.pass(500, true);
    assert!(near(next.volume(), 0.2));
}

#[test]
fn a_game_that_was_closed_while_low_is_put_back_when_it_is_there_again() {
    let notes = Memory::default();
    let mut run = Run::new(&notes, 0.8);
    run.pass(500, true);
    run.sound.alive.set(false);
    run.pass(2000, false);
    assert!(!run.ducker.busy() && notes.exists());
    run.sound.alive.set(true);
    run.ducker.set_game(Some(Game {
        window: 2,
        program: "game.exe".into(),
    }));
    assert!(near(run.volume(), 0.8) && !notes.exists());
}

/// The same program heard on two outputs, each at a volume of its own.
struct Two(Fake, Fake);

impl Mixer for Two {
    type Session = Fake;
    fn sessions(&mut self, _game: &Game) -> Vec<Fake> {
        vec![self.0.clone(), self.1.clone()]
    }
}

#[test]
fn each_of_several_sounds_is_put_back_to_its_own_after_a_run_that_ended() {
    let notes = Memory::default();
    let (loud, mut soft) = (game_sound(1.0), game_sound(0.4));
    soft.id = "two";
    let mut ducker = Ducker::new(Two(loud.clone(), soft.clone()), notes.clone());
    ducker.set_level(Some(0.25));
    ducker.set_game(Some(Game {
        window: 1,
        program: "game.exe".into(),
    }));
    let start = Instant::now();
    for tick in 0..30 {
        ducker
            .tick(start + Duration::from_millis(20 * tick), true)
            .unwrap();
    }
    assert!(near(loud.volume.get(), 0.25) && near(soft.volume.get(), 0.1));
    // The app dies here.
    Ducker::new(Two(loud.clone(), soft.clone()), notes.clone());
    assert!(near(loud.volume.get(), 1.0), "{}", loud.volume.get());
    assert!(near(soft.volume.get(), 0.4), "{}", soft.volume.get());
}

#[test]
fn a_run_that_ended_half_way_down_still_puts_each_sound_back_to_its_own() {
    let notes = Memory::default();
    let (loud, mut soft) = (game_sound(1.0), game_sound(0.8));
    soft.id = "two";
    let mut ducker = Ducker::new(Two(loud.clone(), soft.clone()), notes.clone());
    ducker.set_level(Some(0.25));
    ducker.set_game(Some(Game {
        window: 1,
        program: "game.exe".into(),
    }));
    let start = Instant::now();
    for tick in 0..3 {
        ducker
            .tick(start + Duration::from_millis(20 * tick), true)
            .unwrap();
    }
    // The soft one is now louder than it would be at the loud one's low.
    assert!(soft.volume.get() < 0.8 && soft.volume.get() > 0.25);
    Ducker::new(Two(loud.clone(), soft.clone()), notes.clone());
    assert!(near(loud.volume.get(), 1.0), "{}", loud.volume.get());
    assert!(near(soft.volume.get(), 0.8), "{}", soft.volume.get());
}

/// Two games, each with a sound of its own.
struct Games(Fake, Fake);

impl Mixer for Games {
    type Session = Fake;
    fn sessions(&mut self, game: &Game) -> Vec<Fake> {
        let sound = match game.program.as_str() {
            "one.exe" => &self.0,
            _ => &self.1,
        };
        let alive = sound.alive.get();
        alive.then(|| sound.clone()).into_iter().collect()
    }
}

#[test]
fn lowering_another_game_does_not_forget_the_one_closed_while_low() {
    let notes = Memory::default();
    let (first, mut second) = (game_sound(0.8), game_sound(0.6));
    second.id = "two";
    let mut ducker = Ducker::new(Games(first.clone(), second.clone()), notes.clone());
    ducker.set_level(Some(0.25));
    let game = |program: &str| {
        Some(Game {
            window: 1,
            program: program.into(),
        })
    };
    let start = Instant::now();
    let pass = |ducker: &mut Ducker<Games, Memory>, from: u64| {
        for tick in from..from + 30 {
            ducker
                .tick(start + Duration::from_millis(20 * tick), true)
                .unwrap();
        }
    };
    ducker.set_game(game("one.exe"));
    pass(&mut ducker, 0);
    first.alive.set(false);
    ducker.set_game(game("two.exe"));
    pass(&mut ducker, 100);
    ducker.release();
    assert!(near(second.volume.get(), 0.6) && notes.exists());
    first.alive.set(true);
    ducker.set_game(game("one.exe"));
    assert!(near(first.volume.get(), 0.8), "{}", first.volume.get());
    assert!(!notes.exists());
}
