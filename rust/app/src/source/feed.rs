//! Videos read beside the game: what each feed has told, and what the voice is to do about it.

use std::collections::BTreeMap;

use lumina_core::sentences::{sentences, Timed};
use lumina_feed::{Event, Reply, Track};

use crate::{
    speech::{Order, Reading},
    translator::Request,
};

/// A change of position beyond these is the user moving about in the video, not playing it.
const BACK: f64 = 1.0;
const AHEAD: f64 = 5.0;
/// Of the sentence moved into, the share of its time that must be left for it to be read: less
/// is what came before, and reading it would only crowd the next.
const LEFT: f64 = 1.0 / 3.0;

/// The language the voice reads, and the one the app translates into it.
const READ: &str = "vi";
const TRANSLATED: &str = "en";

/// Sentences asked to be translated before the video gets to them: few, as the game's lines
/// wait behind them.
const AHEAD_ASKED: usize = 4;

/// The translation's keys of videos, apart from those of the game's entries.
const KEY: &str = "video/";
/// The area a video's scene is kept under, which no window has.
const SCENE: usize = usize::MAX;

/// A sentence's words for the voice.
enum Vietnamese {
    Unasked,
    Asked,
    Said(String),
    /// Passed over: English is not read.
    Failed,
}

#[derive(Default)]
struct Feed {
    connection: u64,
    /// To speak to its page; set when it joins.
    reply: Option<Reply>,
    /// The video now told of.
    video: String,
    /// Of that video; none if there is nothing to read.
    sentences: Vec<Timed>,
    /// One for each sentence.
    vietnamese: Vec<Vietnamese>,
    /// Tells this track's translations from those of another.
    serial: u64,
    /// Where the video was when last heard of; None before that.
    position: Option<f64>,
    /// The first sentence not yet said.
    next: usize,
    /// The sentence the video was moved into: it is read at the pace of the whole of it.
    landed: Option<usize>,
    /// The voice was told to wait for the video.
    held: bool,
    /// Lines that failed are to be asked again.
    retry: bool,
    /// The video is being read aloud.
    read: bool,
    /// Its page shows the sentences.
    show: bool,
    /// One for each sentence: the page has been given it.
    sent: Vec<bool>,
}

#[derive(Default)]
pub struct Feeds {
    joined: BTreeMap<String, Feed>,
    /// The voice did not load: every page is to say so.
    failed: bool,
    /// Tracks told so far.
    tracks: u64,
    /// Lines to be translated, not yet taken.
    wanted: Vec<Request>,
}

impl Feeds {
    /// Takes what a feed tells; gives what the voice is to be told.
    pub fn heard(&mut self, event: Event) -> Vec<Order> {
        match event {
            Event::Joined {
                name,
                connection,
                reply,
            } => {
                if self.failed {
                    reply.voice(false);
                }
                let feed = Feed {
                    connection,
                    reply: Some(reply),
                    ..Feed::default()
                };
                self.joined.insert(name, feed);
                silence()
            }
            Event::Track { name, track } => self.start(&name, Some(track)),
            Event::Gone { name } => self.start(&name, None),
            Event::Left { name, connection } => {
                // An older connection closing says nothing of the newer one.
                if self
                    .joined
                    .get(&name)
                    .is_none_or(|feed| feed.connection != connection)
                {
                    return Vec::new();
                }
                self.joined.remove(&name);
                silence()
            }
            Event::Clock {
                name,
                position,
                playing,
                rate,
                read,
                show,
            } => {
                let Some(feed) = self.joined.get_mut(&name) else {
                    return Vec::new();
                };
                // Asked for anew, the page is given them all again.
                if show && !feed.show {
                    feed.sent.iter_mut().for_each(|sent| *sent = false);
                }
                feed.show = show;
                let orders = feed.clock(position, playing, rate, read);
                if std::mem::take(&mut feed.retry) {
                    self.wanted.push(Request::Retry);
                }
                self.wanted.extend(feed.ask());
                feed.send_lines();
                orders
            }
            Event::Volume { value, .. } => vec![Order::VideoVolume(value)],
        }
    }

    /// What the voice's thread has to say to the pages.
    pub fn reading(&mut self, report: Reading) {
        if let Reading::Ready(ready) = report {
            self.failed = !ready;
        }
        for reply in self.joined.values().filter_map(|feed| feed.reply.as_ref()) {
            match report {
                Reading::Ready(ready) => reply.voice(ready),
                Reading::Lower(level) => reply.lower(level),
            }
        }
    }

    /// The lines to be translated since last asked.
    pub fn wanted(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.wanted)
    }

    /// Whether a translation's key is a video's.
    pub fn is_ours(key: &str) -> bool {
        key.starts_with(KEY)
    }

    /// A sentence's translation, or none. Says what has now come to its turn.
    pub fn translated(&mut self, key: &str, translation: Option<String>) -> Vec<Order> {
        let named = key.strip_prefix(KEY).and_then(|key| key.split_once('/'));
        let Some((Ok(serial), Ok(at))) =
            named.map(|(serial, at)| (serial.parse::<u64>(), at.parse::<usize>()))
        else {
            return Vec::new();
        };
        let Some(feed) = self.joined.values_mut().find(|feed| feed.serial == serial) else {
            return Vec::new();
        };
        let Some(vietnamese) = feed.vietnamese.get_mut(at) else {
            return Vec::new();
        };
        if let Some(reply) = &feed.reply {
            reply.translation(translation.is_some());
        }
        *vietnamese = translation.map_or(Vietnamese::Failed, Vietnamese::Said);
        feed.send_lines();
        feed.due()
    }

    fn start(&mut self, name: &str, track: Option<Track>) -> Vec<Order> {
        let Some(feed) = self.joined.get_mut(name) else {
            return Vec::new();
        };
        let translate = track
            .as_ref()
            .is_some_and(|track| track.language.starts_with(TRANSLATED));
        feed.video = track
            .as_ref()
            .map(|track| track.video.clone())
            .unwrap_or_default();
        let lines: Vec<Timed> = track
            .filter(|track| translate || track.language.starts_with(READ))
            .into_iter()
            .flat_map(|track| track.lines)
            .map(|line| Timed {
                start: line.start,
                length: line.length,
                text: line.text,
            })
            .collect();
        feed.sentences = sentences(&lines);
        feed.vietnamese = feed
            .sentences
            .iter()
            .map(|sentence| {
                if translate {
                    Vietnamese::Unasked
                } else {
                    Vietnamese::Said(sentence.text.clone())
                }
            })
            .collect();
        if translate {
            self.wanted.push(Request::Retry);
        }
        self.tracks += 1;
        feed.serial = self.tracks;
        feed.position = None;
        feed.next = 0;
        feed.landed = None;
        feed.sent = vec![false; feed.sentences.len()];
        silence()
    }
}

/// Stops the video's voice. A voice left waiting for a pause that is gone is let go too.
fn silence() -> Vec<Order> {
    vec![Order::SilenceVideo, Order::HoldVideo(false)]
}

impl Feed {
    fn clock(&mut self, position: f64, playing: bool, rate: f64, read: bool) -> Vec<Order> {
        if self.sentences.is_empty() {
            return Vec::new();
        }
        let upto = self
            .sentences
            .partition_point(|sentence| sentence.start <= position);
        let moved = self
            .position
            .is_none_or(|was| position < was - BACK || position > was + AHEAD)
            // Switched on, reading starts where the video is, as after a move.
            || read != self.read;
        let stopped = self.read && !read;
        self.read = read;
        if moved {
            // The viewer may be back for a line that could not be translated.
            for vietnamese in &mut self.vietnamese[upto.saturating_sub(1)..] {
                if matches!(vietnamese, Vietnamese::Failed) {
                    *vietnamese = Vietnamese::Unasked;
                    self.retry = true;
                }
            }
        }
        if !read {
            self.next = upto;
            self.position = Some(position);
            self.held = false;
            return if stopped { silence() } else { Vec::new() };
        }
        let mut orders = vec![Order::VideoClock { position, rate }];
        if moved {
            // Only the sentence of that moment, not all that were passed over.
            orders.push(Order::SilenceVideo);
            let current = |sentence: &Timed| position < sentence.start + sentence.length;
            let at = self.sentences[..upto].iter().rposition(current);
            let enough = |&at: &usize| {
                let (start, until) = (self.sentences[at].start, self.until(at));
                until - position >= (until - start) * LEFT
            };
            self.landed = at.filter(enough);
            self.next = match at {
                Some(at) => self.landed.unwrap_or(at + 1),
                None => upto,
            };
        }
        // Said after a move too: the order that stopped the last video let the voice go.
        if self.held == playing || (moved && !playing) {
            self.held = !playing;
            orders.push(Order::HoldVideo(self.held));
        }
        self.position = Some(position);
        orders.extend(self.due());
        orders
    }

    /// The second by which a sentence is to end: where the next one starts; the last, as long
    /// as it is shown.
    fn until(&self, at: usize) -> f64 {
        let sentence = &self.sentences[at];
        let shown = sentence.start + sentence.length;
        self.sentences.get(at + 1).map_or(shown, |next| next.start)
    }

    /// The sentences the video has come to, in order, as far as their words are there.
    fn due(&mut self) -> Vec<Order> {
        let mut orders = Vec::new();
        let Some(position) = self.position else {
            return orders;
        };
        while let Some(sentence) = self.sentences.get(self.next) {
            if sentence.start > position {
                break;
            }
            match &self.vietnamese[self.next] {
                Vietnamese::Said(words) => {
                    let until = self.until(self.next);
                    let whole = self.landed == Some(self.next);
                    let least = if whole { until - sentence.start } else { 0.0 };
                    orders.push(Order::SayVideo(words.clone(), until, least));
                }
                Vietnamese::Failed => {}
                Vietnamese::Unasked | Vietnamese::Asked => break,
            }
            self.next += 1;
        }
        orders
    }

    /// Gives the page that shows them the sentences whose words are there and it has not.
    fn send_lines(&mut self) {
        let Some(reply) = self.reply.as_ref().filter(|_| self.show) else {
            return;
        };
        let mut lines = Vec::new();
        for (at, sentence) in self.sentences.iter().enumerate() {
            let Vietnamese::Said(words) = &self.vietnamese[at] else {
                continue;
            };
            if std::mem::replace(&mut self.sent[at], true) || words.is_empty() {
                continue;
            }
            let shown = sentence.start + sentence.length;
            let next = self.sentences.get(at + 1);
            let end = next.map_or(shown, |next| next.start.min(shown));
            lines.push((sentence.start, end, words.as_str()));
        }
        if !lines.is_empty() {
            reply.lines(&self.video, &lines);
        }
    }

    /// The sentences not yet said, up to a few ahead of the video, that are to be translated.
    fn ask(&mut self) -> Vec<Request> {
        let Some(position) = self.position else {
            return Vec::new();
        };
        let upto = self
            .sentences
            .partition_point(|sentence| sentence.start <= position);
        let end = (upto + AHEAD_ASKED).min(self.sentences.len());
        let mut requests = Vec::new();
        // The one being spoken too, which a page may show without its being read.
        for at in self.next.min(upto.saturating_sub(1))..end {
            if matches!(self.vietnamese[at], Vietnamese::Unasked) {
                self.vietnamese[at] = Vietnamese::Asked;
                requests.push(Request::Line {
                    key: format!("{KEY}{}/{at}", self.serial),
                    area: SCENE,
                    position: self.sentences[at].start,
                    text: self.sentences[at].text.clone(),
                    // The profile's way of speaking and its names are the game's.
                    style: lumina_translate::STYLES[0].into(),
                    names: Vec::new(),
                });
            }
        }
        requests
    }
}

#[cfg(test)]
mod tests {
    use lumina_feed::{Line, Reply};

    use super::*;

    fn feeds(language: &str) -> Feeds {
        let mut feeds = Feeds::default();
        feeds.heard(Event::Joined {
            name: "YouTube".into(),
            connection: 0,
            reply: Reply::new().0,
        });
        feeds.heard(track(language));
        feeds
    }

    fn track(language: &str) -> Event {
        let line = |start: f64| Line {
            start,
            length: 3.0,
            text: format!("at {start}."),
        };
        Event::Track {
            name: "YouTube".into(),
            track: Track {
                video: "v".into(),
                title: "A video".into(),
                language: language.into(),
                lines: [1.0, 3.0, 10.0, 20.0, 30.0].map(line).to_vec(),
            },
        }
    }

    /// What the voice is told to do; the clock handed on each time is left out.
    fn at(feeds: &mut Feeds, position: f64, playing: bool) -> Vec<Order> {
        let mut orders = clocked(feeds, position, playing, 1.0);
        orders.retain(|order| !matches!(order, Order::VideoClock { .. }));
        orders
    }

    fn clocked(feeds: &mut Feeds, position: f64, playing: bool, rate: f64) -> Vec<Order> {
        feeds.heard(Event::Clock {
            name: "YouTube".into(),
            position,
            playing,
            rate,
            read: true,
            show: false,
        })
    }

    /// A clock of a page that wants this of the app.
    fn wanting(feeds: &mut Feeds, position: f64, read: bool, show: bool) -> Vec<Order> {
        feeds.heard(Event::Clock {
            name: "YouTube".into(),
            position,
            playing: true,
            rate: 1.0,
            read,
            show,
        })
    }

    /// A video, and [start, end, text] of its sentences.
    type Batch = (String, Vec<(f64, f64, String)>);

    /// Each batch of sentences sent to the page.
    fn sent(said: &std::sync::mpsc::Receiver<String>) -> Vec<Batch> {
        let lines = |text: String| {
            let message: serde_json::Value = serde_json::from_str(&text).unwrap();
            (message["type"] == "lines").then(|| {
                let line = |line: &serde_json::Value| {
                    let second = |key: &str| line[key].as_f64().unwrap();
                    let text = line["text"].as_str().unwrap().to_string();
                    (second("start"), second("end"), text)
                };
                let video = message["video"].as_str().unwrap().to_string();
                let lines = message["lines"].as_array().unwrap();
                (video, lines.iter().map(line).collect())
            })
        };
        said.try_iter().filter_map(lines).collect()
    }

    fn heard_by(language: &str) -> (Feeds, std::sync::mpsc::Receiver<String>) {
        let mut feeds = Feeds::default();
        let (reply, said) = Reply::new();
        feeds.heard(Event::Joined {
            name: "YouTube".into(),
            connection: 0,
            reply,
        });
        feeds.heard(track(language));
        (feeds, said)
    }

    #[test]
    fn subtitles_asked_for_are_sent_once_and_nothing_is_read() {
        let (mut feeds, said) = heard_by("vi");
        assert!(wanting(&mut feeds, 1.2, false, true).is_empty());
        let batches = sent(&said);
        assert_eq!(batches.len(), 1);
        let (video, lines) = &batches[0];
        assert_eq!((video.as_str(), lines.len()), ("v", 5));
        // Each ends where the next starts, or when it has been shown.
        assert_eq!(lines[0], (1.0, 3.0, "at 1.".to_string()));
        assert_eq!(lines[1], (3.0, 6.0, "at 3.".to_string()));
        assert!(wanting(&mut feeds, 3.5, false, true).is_empty());
        assert!(sent(&said).is_empty());
        // Put away and asked for again.
        wanting(&mut feeds, 4.0, false, false);
        wanting(&mut feeds, 4.2, false, true);
        assert_eq!(sent(&said)[0].1.len(), 5);
    }

    #[test]
    fn english_to_be_shown_is_translated_and_sent_as_it_comes() {
        let (mut feeds, said) = heard_by("en");
        wanting(&mut feeds, 1.2, false, true);
        let lines = asked(&mut feeds);
        assert_eq!(lines[0].1, "at 1.", "the one being spoken too");
        assert!(sent(&said).is_empty(), "no English in its place");
        assert!(answered(&mut feeds, &lines[0], "một").is_empty());
        assert_eq!(sent(&said)[0].1, [(1.0, 3.0, "một".to_string())]);
    }

    #[test]
    fn reading_switched_off_stops_the_voice_and_on_again_says_only_what_is_there() {
        let (mut feeds, _said) = heard_by("vi");
        wanting(&mut feeds, 1.2, true, true);
        assert_eq!(wanting(&mut feeds, 1.5, false, true), silence());
        assert!(wanting(&mut feeds, 11.0, false, true).is_empty());
        let mut orders = wanting(&mut feeds, 11.2, true, true);
        orders.retain(|order| matches!(order, Order::SayVideo(..)));
        assert_eq!(orders, [landed("at 10.")]);
    }

    /// A sentence of the made-up track: each has until the next one starts.
    fn say(text: &str) -> Order {
        let until = match text {
            "at 1." => 3.0,
            "at 3." => 10.0,
            "at 10." => 20.0,
            "at 20." => 30.0,
            _ => 33.0,
        };
        Order::SayVideo(text.into(), until, 0.0)
    }

    /// The same sentence when the video was moved into it: it has the time of the whole of it.
    fn landed(text: &str) -> Order {
        let Order::SayVideo(text, until, _) = say(text) else {
            unreachable!("a sentence");
        };
        let start: f64 = text[3..text.len() - 1].parse().unwrap();
        Order::SayVideo(text, until, until - start)
    }

    #[test]
    fn the_voice_is_given_the_videos_clock_before_its_sentences() {
        let mut feeds = feeds("vi");
        let clock = Order::VideoClock {
            position: 1.2,
            rate: 1.5,
        };
        assert_eq!(clocked(&mut feeds, 1.2, true, 1.5)[0], clock);
    }

    #[test]
    fn a_video_line_being_heard_lowers_the_pages_sound() {
        let mut feeds = Feeds::default();
        let (reply, said) = Reply::new();
        feeds.heard(Event::Joined {
            name: "YouTube".into(),
            connection: 0,
            reply,
        });
        feeds.reading(Reading::Lower(Some(0.5)));
        let message = said.try_recv().unwrap();
        assert!(message.contains(r#""type":"lower""#), "{message}");
        assert!(message.contains(r#""level":0.5"#), "{message}");
        feeds.reading(Reading::Lower(None));
        assert!(said.try_recv().unwrap().contains(r#""level":null"#));
    }

    #[test]
    fn each_sentence_is_said_once_when_the_video_gets_to_it() {
        let mut feeds = feeds("vi");
        assert_eq!(at(&mut feeds, 0.0, true), [Order::SilenceVideo]);
        assert_eq!(at(&mut feeds, 1.2, true), [say("at 1.")]);
        assert!(at(&mut feeds, 1.7, true).is_empty());
        assert!(
            at(&mut feeds, 1.6, true).is_empty(),
            "the clock may shake a little"
        );
        assert_eq!(at(&mut feeds, 3.5, true), [say("at 3.")]);
        assert!(at(&mut feeds, 8.0, true).is_empty());
        assert_eq!(at(&mut feeds, 10.1, true), [say("at 10.")]);
    }

    #[test]
    fn a_pause_holds_the_voice_and_a_move_drops_what_it_had() {
        let mut feeds = feeds("vi");
        at(&mut feeds, 1.2, true);
        assert_eq!(at(&mut feeds, 1.2, false), [Order::HoldVideo(true)]);
        assert!(at(&mut feeds, 1.2, false).is_empty());
        assert_eq!(at(&mut feeds, 1.5, true), [Order::HoldVideo(false)]);
        assert_eq!(
            at(&mut feeds, 21.0, true),
            [Order::SilenceVideo, landed("at 20.")]
        );
        assert_eq!(at(&mut feeds, 15.0, true), [Order::SilenceVideo], "between");
        // Moved about while paused: what is there is said once it plays.
        assert_eq!(
            at(&mut feeds, 31.0, false),
            [
                Order::SilenceVideo,
                Order::HoldVideo(true),
                landed("at 30.")
            ]
        );
    }

    #[test]
    fn a_move_to_the_end_of_a_sentence_passes_it_over() {
        let mut feeds = feeds("vi");
        at(&mut feeds, 21.0, true);
        // A quarter of the sentence is left: the next one is not to be crowded for it.
        assert_eq!(at(&mut feeds, 2.5, true), [Order::SilenceVideo]);
        assert_eq!(at(&mut feeds, 3.1, true), [say("at 3.")]);
    }

    #[test]
    fn a_sentence_landed_in_keeps_its_whole_time_when_translated_late() {
        let mut feeds = feeds("en");
        at(&mut feeds, 1.2, true);
        let lines = asked(&mut feeds);
        assert_eq!(
            answered(&mut feeds, &lines[0], "một"),
            [Order::SayVideo("một".into(), 3.0, 2.0)]
        );
        // The next one is come to by playing.
        at(&mut feeds, 3.5, true);
        assert_eq!(
            answered(&mut feeds, &lines[1], "hai"),
            [Order::SayVideo("hai".into(), 10.0, 0.0)]
        );
    }

    #[test]
    fn a_voice_that_does_not_load_is_told_to_every_page_also_a_later_one() {
        let mut feeds = Feeds::default();
        let join = |feeds: &mut Feeds, name: &str| {
            let (reply, said) = Reply::new();
            feeds.heard(Event::Joined {
                name: name.into(),
                connection: 0,
                reply,
            });
            said
        };
        let first = join(&mut feeds, "first");
        assert!(first.try_recv().is_err(), "nothing is wrong yet");
        feeds.reading(Reading::Ready(false));
        let later = join(&mut feeds, "later");
        // The order of the keys is the library's.
        let told = |said: &std::sync::mpsc::Receiver<String>, ready: &str| {
            let message = said.try_recv().unwrap();
            assert!(message.contains(r#""type":"voice""#), "{message}");
            assert!(message.contains(ready), "{message}");
        };
        told(&first, r#""ready":false"#);
        told(&later, r#""ready":false"#);
        feeds.reading(Reading::Ready(true));
        told(&first, r#""ready":true"#);
    }

    #[test]
    fn lines_neither_vietnamese_nor_english_are_left_alone() {
        let mut feeds = feeds("fr");
        assert!(at(&mut feeds, 1.2, true).is_empty());
        assert!(feeds.wanted().is_empty());
    }

    /// (key, text) of each line asked to be translated.
    fn asked(feeds: &mut Feeds) -> Vec<(String, String)> {
        let line = |request| match request {
            Request::Line {
                key,
                text,
                style,
                names,
                ..
            } => {
                assert_eq!((style.as_str(), names.len()), ("neutral", 0));
                (key, text)
            }
            Request::Forget => panic!("the game's scene is not the video's to end"),
            Request::Retry => unreachable!("left out above"),
        };
        let wanted = feeds.wanted().into_iter();
        wanted
            .filter(|it| *it != Request::Retry)
            .map(line)
            .collect()
    }

    fn answered(feeds: &mut Feeds, line: &(String, String), vietnamese: &str) -> Vec<Order> {
        feeds.translated(&line.0, Some(vietnamese.into()))
    }

    #[test]
    fn english_lines_are_translated_a_few_ahead_and_each_only_once() {
        let mut feeds = feeds("en");
        assert!(at(&mut feeds, 0.0, true).contains(&Order::SilenceVideo));
        let first = asked(&mut feeds);
        let texts: Vec<&str> = first.iter().map(|line| line.1.as_str()).collect();
        assert_eq!(texts, ["at 1.", "at 3.", "at 10.", "at 20."]);
        assert!(at(&mut feeds, 1.2, true).is_empty(), "not yet translated");
        assert_eq!(asked(&mut feeds)[0].1, "at 30.");
        assert!(at(&mut feeds, 1.7, true).is_empty());
        assert!(asked(&mut feeds).is_empty());
    }

    #[test]
    fn translations_are_said_in_the_videos_order_when_their_time_has_come() {
        let mut feeds = feeds("en");
        at(&mut feeds, 0.0, true);
        let lines = asked(&mut feeds);
        assert!(
            answered(&mut feeds, &lines[0], "một").is_empty(),
            "too soon"
        );
        assert_eq!(
            at(&mut feeds, 1.2, true),
            [Order::SayVideo("một".into(), 3.0, 0.0)]
        );
        at(&mut feeds, 5.0, true);
        at(&mut feeds, 9.0, true);
        at(&mut feeds, 10.5, true);
        assert!(
            answered(&mut feeds, &lines[2], "ba").is_empty(),
            "out of turn"
        );
        assert_eq!(
            answered(&mut feeds, &lines[1], "hai"),
            [
                Order::SayVideo("hai".into(), 10.0, 0.0),
                Order::SayVideo("ba".into(), 20.0, 0.0)
            ]
        );
    }

    #[test]
    fn a_line_that_cannot_be_translated_is_passed_over_and_the_page_is_told() {
        let mut feeds = Feeds::default();
        let (reply, said) = Reply::new();
        feeds.heard(Event::Joined {
            name: "YouTube".into(),
            connection: 0,
            reply,
        });
        feeds.heard(track("en"));
        at(&mut feeds, 0.0, true);
        let lines = asked(&mut feeds);
        at(&mut feeds, 3.5, true);
        answered(&mut feeds, &lines[1], "hai");
        assert_eq!(
            feeds.translated(&lines[0].0, None),
            [Order::SayVideo("hai".into(), 10.0, 0.0)]
        );
        let told: Vec<String> = said.try_iter().collect();
        assert!(told.last().unwrap().contains(r#""type":"translation""#));
        assert!(told.last().unwrap().contains(r#""ready":false"#));
    }

    #[test]
    fn a_line_that_failed_is_asked_again_after_a_move_with_a_new_try_of_the_model() {
        let mut feeds = feeds("en");
        assert_eq!(feeds.wanted(), [Request::Retry], "a new video, a new try");
        at(&mut feeds, 1.2, true);
        let lines = asked(&mut feeds);
        feeds.translated(&lines[0].0, None);
        at(&mut feeds, 12.0, true);
        asked(&mut feeds);
        at(&mut feeds, 1.2, true);
        let again = feeds.wanted();
        assert_eq!(again[0], Request::Retry);
        assert!(matches!(&again[1], Request::Line { text, .. } if text == "at 1."));
        assert_eq!(again.len(), 2, "what is on its way is not asked twice");
    }

    #[test]
    fn a_translation_of_a_video_left_is_not_said() {
        let mut feeds = feeds("en");
        at(&mut feeds, 1.2, true);
        let lines = asked(&mut feeds);
        feeds.heard(track("en"));
        at(&mut feeds, 1.2, true);
        assert!(answered(&mut feeds, &lines[0], "một").is_empty());
        assert!(feeds.translated("video/none", Some("x".into())).is_empty());
    }

    #[test]
    fn a_video_left_is_silent_and_an_older_connection_changes_nothing() {
        let mut feeds = feeds("vi");
        let left = |connection| Event::Left {
            name: "YouTube".into(),
            connection,
        };
        assert!(feeds.heard(left(7)).is_empty());
        let gone = Event::Gone {
            name: "YouTube".into(),
        };
        assert_eq!(feeds.heard(gone), silence());
        assert!(at(&mut feeds, 1.2, true).is_empty());
        assert_eq!(feeds.heard(left(0)), silence());
    }
}
