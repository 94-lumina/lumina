//! The lines waiting to be read: in order, hurrying while one waits.

use std::collections::VecDeque;

use crate::spoken;

/// Where lines are heard.
pub trait Output {
    /// Makes the line's sound and starts it.
    fn start(&mut self, line: &str) -> Result<(), String>;
    fn playing(&self) -> bool;
    /// Faster while asked, from where it is.
    fn hurry(&mut self, on: bool);
    fn stop(&mut self);
}

#[derive(Default)]
pub struct Queue {
    waiting: VecDeque<String>,
}

impl Queue {
    /// Takes a subtitle; what of it is read waits its turn.
    pub fn say(&mut self, line: &str) {
        let words = spoken(line);
        if words.is_empty() {
            return;
        }
        self.waiting.push_back(words);
    }

    /// Starts the next line when the last has ended. Call it often while `busy`.
    pub fn step(&mut self, output: &mut impl Output) -> Result<(), String> {
        if !output.playing()
            && let Some(line) = self.waiting.pop_front()
        {
            output.start(&line)?;
        }
        output.hurry(!self.waiting.is_empty());
        Ok(())
    }

    /// Something is still to be started or hurried.
    pub fn busy(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Drops what waits and what is being heard.
    pub fn clear(&mut self, output: &mut impl Output) {
        self.waiting.clear();
        output.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        started: Vec<String>,
        playing: bool,
        hurried: bool,
        stopped: usize,
    }

    impl Output for Fake {
        fn start(&mut self, line: &str) -> Result<(), String> {
            if line == "bad" {
                return Err("cannot say it".into());
            }
            self.started.push(line.into());
            self.playing = true;
            Ok(())
        }
        fn playing(&self) -> bool {
            self.playing
        }
        fn hurry(&mut self, on: bool) {
            self.hurried = on;
        }
        fn stop(&mut self) {
            self.stopped += 1;
            self.playing = false;
        }
    }

    #[test]
    fn lines_are_heard_in_order_and_hurried_only_while_one_waits() {
        let (mut queue, mut out) = (Queue::default(), Fake::default());
        queue.say("một");
        queue.step(&mut out).unwrap();
        assert_eq!((out.started.len(), out.hurried), (1, false));
        queue.say("hai");
        queue.step(&mut out).unwrap();
        assert_eq!((out.started.len(), out.hurried), (1, true));
        out.playing = false;
        queue.step(&mut out).unwrap();
        assert_eq!(out.started, ["một", "hai"]);
        assert!(!out.hurried && !queue.busy());
    }

    #[test]
    fn no_line_is_dropped_however_many_wait() {
        let (mut queue, mut out) = (Queue::default(), Fake::default());
        queue.say("một");
        queue.step(&mut out).unwrap();
        for line in ["hai", "ba", "bốn", "năm"] {
            queue.say(line);
        }
        while queue.busy() {
            assert!(out.hurried || out.started.len() == 1);
            out.playing = false;
            queue.step(&mut out).unwrap();
        }
        assert_eq!(out.started, ["một", "hai", "ba", "bốn", "năm"]);
    }

    #[test]
    fn a_caption_does_not_wait_its_turn() {
        let mut queue = Queue::default();
        queue.say("(Cười lớn.)");
        assert!(!queue.busy());
    }

    #[test]
    fn a_line_that_fails_leaves_the_next_to_be_heard() {
        let (mut queue, mut out) = (Queue::default(), Fake::default());
        queue.say("bad");
        queue.say("hai");
        assert_eq!(queue.step(&mut out), Err("cannot say it".into()));
        queue.step(&mut out).unwrap();
        assert_eq!(out.started, ["hai"]);
    }

    #[test]
    fn clearing_stops_what_is_heard_and_drops_what_waits() {
        let (mut queue, mut out) = (Queue::default(), Fake::default());
        queue.say("một");
        queue.step(&mut out).unwrap();
        queue.say("hai");
        queue.clear(&mut out);
        queue.step(&mut out).unwrap();
        assert_eq!((out.stopped, out.started.len()), (1, 1));
    }
}
