//! The lines waiting to be read: in order, the game's before a video's, hurrying while one
//! waits.

use std::collections::VecDeque;

use crate::spoken;

/// Whose line it is. Each is heard in a channel of its own, so a video's can be held midway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Game,
    Video,
}

/// Where lines are heard.
pub trait Output {
    /// Makes the line's sound and starts it. `time` is the seconds a video leaves it.
    fn start(&mut self, line: &str, lane: Lane, time: Option<f64>) -> Result<(), String>;
    /// A line of this lane is not over; a held one counts too.
    fn on(&self, lane: Lane) -> bool;
    /// Stops the video's line where it is, or lets it go on.
    fn hold(&mut self, on: bool);
    /// Faster while asked, from where it is.
    fn hurry(&mut self, on: bool);
    fn stop(&mut self, lane: Lane);
}

#[derive(Default)]
pub struct Queue {
    game: VecDeque<String>,
    /// Each with the second of the video it is to end by, if known, and the least seconds of
    /// the video it has however near that is.
    video: VecDeque<(String, Option<(f64, f64)>)>,
    /// Where the video was last, and how fast it plays.
    position: f64,
    rate: f64,
    /// The video is paused: nothing of it is heard until it goes on.
    held: bool,
}

impl Queue {
    /// Takes a subtitle; what of it is read waits its turn.
    pub fn say(&mut self, line: &str, lane: Lane) {
        let words = spoken(line);
        if words.is_empty() {
            return;
        }
        match lane {
            Lane::Game => self.game.push_back(words),
            Lane::Video => self.video.push_back((words, None)),
        }
    }

    /// Takes a video's sentence that is to end by the second `until` of the video, and has
    /// `least` seconds of it even if fewer are left.
    pub fn say_by(&mut self, line: &str, until: f64, least: f64) {
        let words = spoken(line);
        if !words.is_empty() {
            self.video.push_back((words, Some((until, least))));
        }
    }

    pub fn clock(&mut self, position: f64, rate: f64) {
        self.position = position;
        self.rate = rate;
    }

    pub fn hold(&mut self, on: bool) {
        self.held = on;
    }

    /// Starts the next line when the last has ended. The game's goes first: a video's line being
    /// said is finished, and no other of it starts before. Call it often while `busy`.
    pub fn step(&mut self, output: &mut impl Output) -> Result<(), String> {
        // A held line must not go on over a game's.
        output.hold(self.held || output.on(Lane::Game));
        let video_free = self.held || !output.on(Lane::Video);
        if !output.on(Lane::Game) && video_free {
            if let Some(line) = self.game.pop_front() {
                output.start(&line, Lane::Game, None)?;
            } else if !self.held
                && !output.on(Lane::Video)
                && let Some((line, by)) = self.video.pop_front()
            {
                // A video that has not told its rate plays at its own.
                let rate = if self.rate > 0.0 { self.rate } else { 1.0 };
                let time = by.map(|(until, least)| (until - self.position).max(least) / rate);
                output.start(&line, Lane::Video, time)?;
            }
        }
        output.hurry(self.busy());
        Ok(())
    }

    /// Something is still to be started or hurried.
    pub fn busy(&self) -> bool {
        !self.game.is_empty() || (!self.held && !self.video.is_empty())
    }

    /// Drops what of the lane waits and what of it is being heard.
    pub fn clear(&mut self, lane: Lane, output: &mut impl Output) {
        match lane {
            Lane::Game => self.game.clear(),
            Lane::Video => self.video.clear(),
        }
        output.stop(lane);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        started: Vec<String>,
        playing: Option<Lane>,
        /// A held video line, set aside while it is held.
        video: bool,
        held: bool,
        hurried: bool,
        stopped: usize,
        times: Vec<Option<f64>>,
    }

    impl Fake {
        /// The line being heard ends.
        fn ends(&mut self) {
            if self.playing.take() == Some(Lane::Video) {
                self.video = false;
            }
        }
    }

    impl Output for Fake {
        fn start(&mut self, line: &str, lane: Lane, time: Option<f64>) -> Result<(), String> {
            if line == "bad" {
                return Err("cannot say it".into());
            }
            self.started.push(line.into());
            self.times.push(time);
            self.playing = Some(lane);
            self.video |= lane == Lane::Video;
            Ok(())
        }
        fn on(&self, lane: Lane) -> bool {
            match lane {
                Lane::Game => self.playing == Some(Lane::Game),
                Lane::Video => self.video,
            }
        }
        fn hold(&mut self, on: bool) {
            self.held = on;
        }
        fn hurry(&mut self, on: bool) {
            self.hurried = on;
        }
        fn stop(&mut self, lane: Lane) {
            self.stopped += 1;
            if lane == Lane::Video {
                self.video = false;
            }
            if self.playing == Some(lane) {
                self.playing = None;
            }
        }
    }

    #[test]
    fn lines_are_heard_in_order_and_hurried_only_while_one_waits() {
        let (mut queue, mut out) = (Queue::default(), Fake::default());
        queue.say("một", Lane::Game);
        queue.step(&mut out).unwrap();
        assert_eq!((out.started.len(), out.hurried), (1, false));
        queue.say("hai", Lane::Game);
        queue.step(&mut out).unwrap();
        assert_eq!((out.started.len(), out.hurried), (1, true));
        out.ends();
        queue.step(&mut out).unwrap();
        assert_eq!(out.started, ["một", "hai"]);
        assert!(!out.hurried && !queue.busy());
    }

    #[test]
    fn no_line_is_dropped_however_many_wait() {
        let (mut queue, mut out) = (Queue::default(), Fake::default());
        queue.say("một", Lane::Game);
        queue.step(&mut out).unwrap();
        for line in ["hai", "ba", "bốn", "năm"] {
            queue.say(line, Lane::Game);
        }
        while queue.busy() {
            assert!(out.hurried || out.started.len() == 1);
            out.ends();
            queue.step(&mut out).unwrap();
        }
        assert_eq!(out.started, ["một", "hai", "ba", "bốn", "năm"]);
    }

    #[test]
    fn a_caption_does_not_wait_its_turn() {
        let mut queue = Queue::default();
        queue.say("(Cười lớn.)", Lane::Game);
        assert!(!queue.busy());
    }

    #[test]
    fn a_line_that_fails_leaves_the_next_to_be_heard() {
        let (mut queue, mut out) = (Queue::default(), Fake::default());
        queue.say("bad", Lane::Game);
        queue.say("hai", Lane::Game);
        assert_eq!(queue.step(&mut out), Err("cannot say it".into()));
        queue.step(&mut out).unwrap();
        assert_eq!(out.started, ["hai"]);
    }

    #[test]
    fn clearing_stops_what_is_heard_and_drops_what_waits() {
        let (mut queue, mut out) = (Queue::default(), Fake::default());
        queue.say("một", Lane::Game);
        queue.step(&mut out).unwrap();
        queue.say("hai", Lane::Game);
        queue.clear(Lane::Game, &mut out);
        queue.step(&mut out).unwrap();
        assert_eq!((out.stopped, out.started.len()), (1, 1));
    }

    #[test]
    fn a_game_line_waits_only_for_the_video_line_being_said() {
        let (mut queue, mut out) = (Queue::default(), Fake::default());
        queue.say("phim một", Lane::Video);
        queue.say("phim hai", Lane::Video);
        queue.step(&mut out).unwrap();
        queue.say("game", Lane::Game);
        queue.step(&mut out).unwrap();
        assert_eq!(out.started, ["phim một"]);
        assert!(out.hurried);
        out.ends();
        queue.step(&mut out).unwrap();
        out.ends();
        queue.step(&mut out).unwrap();
        assert_eq!(out.started, ["phim một", "game", "phim hai"]);
    }

    #[test]
    fn a_held_video_keeps_its_line_and_lets_the_game_speak() {
        let (mut queue, mut out) = (Queue::default(), Fake::default());
        queue.say("phim một", Lane::Video);
        queue.say("phim hai", Lane::Video);
        queue.step(&mut out).unwrap();
        queue.hold(true);
        queue.step(&mut out).unwrap();
        assert!(out.held && !queue.busy());
        queue.say("game", Lane::Game);
        queue.step(&mut out).unwrap();
        assert_eq!(out.started, ["phim một", "game"]);
        // The video goes on while the game speaks: its line stays held until that ends.
        queue.hold(false);
        queue.step(&mut out).unwrap();
        assert!(out.held);
        out.ends();
        queue.step(&mut out).unwrap();
        assert!(!out.held);
        assert_eq!(out.started.len(), 2, "the held line is not yet over");
    }

    #[test]
    fn a_video_line_has_the_time_the_video_leaves_it_when_it_starts() {
        let (mut queue, mut out) = (Queue::default(), Fake::default());
        queue.clock(10.0, 2.0);
        queue.say_by("phim một", 16.0, 0.0);
        queue.say_by("phim hai", 20.0, 0.0);
        queue.step(&mut out).unwrap();
        // The video has gone on meanwhile.
        queue.clock(18.0, 1.0);
        out.ends();
        queue.step(&mut out).unwrap();
        queue.say("game", Lane::Game);
        out.ends();
        queue.step(&mut out).unwrap();
        assert_eq!(out.times, [Some(3.0), Some(2.0), None]);
    }

    #[test]
    fn a_video_line_has_at_least_the_time_asked_for() {
        let (mut queue, mut out) = (Queue::default(), Fake::default());
        queue.clock(14.0, 2.0);
        // Landed in: 2 seconds of the video are left of it, of 6 in all.
        queue.say_by("phim một", 16.0, 6.0);
        queue.step(&mut out).unwrap();
        out.ends();
        queue.say_by("phim hai", 30.0, 6.0);
        queue.step(&mut out).unwrap();
        assert_eq!(out.times, [Some(3.0), Some(8.0)]);
    }

    #[test]
    fn clearing_the_video_leaves_the_game() {
        let (mut queue, mut out) = (Queue::default(), Fake::default());
        queue.say("game", Lane::Game);
        queue.say("phim", Lane::Video);
        queue.step(&mut out).unwrap();
        queue.clear(Lane::Video, &mut out);
        assert!(out.on(Lane::Game) && !queue.busy());
    }
}
