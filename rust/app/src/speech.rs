//! The voice's thread: reads the lines it is handed, as the choices say. The game's lines and a
//! video's share the one voice, the game's first.

use std::{
    num::NonZero,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError},
        Arc,
    },
    time::{Duration, Instant},
};

use lumina_core::{profiles::Speech, sentences::fit};
use lumina_duck::{Ducker, Game, Notes, WindowsMixer};
use lumina_speech::{
    queue::{Lane, Output, Queue},
    stretch::Stretcher,
    usual_speed, without_fillers, Tts, SAMPLE_RATE, VOICES,
};
use rodio::{ChannelCount, DeviceSinkBuilder, MixerDeviceSink, Player, SampleRate, Source};

/// How often it is looked whether a line has ended, while another waits.
const WATCH: Duration = Duration::from_millis(20);

/// How much faster a line is heard while another waits.
const HURRY: f64 = 1.4;

/// The fastest a video's sentence is made to fit its time, as a speed of the voice.
const TOP_SPEED: f64 = 1.8;

const RATE: SampleRate = match NonZero::new(SAMPLE_RATE) {
    Some(rate) => rate,
    None => panic!("a sample rate of zero"),
};

/// What the voice's thread is told.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// A newly shown subtitle of the game.
    Say(String),
    /// A sentence a video has come to, the second of the video it is to end by, and the least
    /// seconds of it the sentence has. Read whatever the game's switch says: the video has its
    /// own.
    SayVideo(String, f64, f64),
    /// Where the video is, and how fast it plays.
    VideoClock {
        position: f64,
        rate: f64,
    },
    /// The video is paused, or goes on.
    HoldVideo(bool),
    /// Stop the video's sentence, and forget those that wait.
    SilenceVideo,
    VideoVolume(f32),
    Choose(Speech),
    /// Stop the game's line, and forget those that wait.
    Silence,
    /// The window now read, whose sound may be lowered.
    Game(Option<Game>),
    /// The program is ending.
    Quit,
}

/// What the voice's thread has to say to the videos' pages.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reading {
    /// False when the voice does not load; true again once it is to be tried anew.
    Ready(bool),
    /// The share of its sound a video is to keep while its line is read; None for all of it.
    Lower(Option<f32>),
}

/// A voice and where it is heard.
pub trait Voice: Output {
    fn choose(&mut self, speech: &Speech) -> Result<(), String>;
    fn video_volume(&mut self, volume: f32);
}

/// The game's sound, lowered while a line is read.
pub trait Lower {
    /// What is left of it then; None leaves it alone.
    fn choose(&mut self, level: Option<f32>);
    fn game(&mut self, game: Option<Game>);
    fn tick(&mut self, speaking: bool) -> Result<(), String>;
    /// Puts it back at once.
    fn release(&mut self);
    /// It is not yet as it was.
    fn busy(&self) -> bool;
}

impl<N: Notes> Lower for Ducker<WindowsMixer, N> {
    fn choose(&mut self, level: Option<f32>) {
        self.set_level(level);
    }

    fn game(&mut self, game: Option<Game>) {
        self.set_game(game);
    }

    fn tick(&mut self, speaking: bool) -> Result<(), String> {
        Ducker::tick(self, Instant::now(), speaking)
    }

    fn release(&mut self) {
        Ducker::release(self);
    }

    fn busy(&self) -> bool {
        Ducker::busy(self)
    }
}

/// Takes orders until told to quit or the senders are gone. The voice is loaded for the first line, so that it
/// costs nothing to someone who is never read to.
pub fn speak<V: Voice>(
    orders: Receiver<Order>,
    mut load: impl FnMut(&Speech) -> Result<V, String>,
    mut game: impl Lower,
    tell: impl Fn(String),
    report: impl Fn(Reading),
) {
    let mut queue = Queue::default();
    let mut speech = Speech::default();
    let mut voice: Option<V> = None;
    // Not tried again, and not told again, until switched off and on.
    let mut failed = false;
    let mut video_volume = None;
    let mut held = false;
    // The last told to the pages.
    let mut lowered = None;
    loop {
        let heard = voice
            .as_ref()
            .is_some_and(|voice| voice.on(Lane::Game) || (!held && voice.on(Lane::Video)));
        // Lowered, the pages are still to be told when to raise it again.
        let order = if queue.busy() || heard || lowered.is_some() || game.busy() {
            match orders.recv_timeout(WATCH) {
                Ok(order) => Some(order),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match orders.recv() {
                Ok(order) => Some(order),
                Err(_) => break,
            }
        };
        match order {
            Some(order @ (Order::Say(_) | Order::SayVideo(..))) => {
                if voice.is_none() && !failed {
                    match load(&speech) {
                        Ok(mut loaded) => {
                            if let Some(volume) = video_volume {
                                loaded.video_volume(volume);
                            }
                            voice = Some(loaded);
                        }
                        Err(error) => {
                            failed = true;
                            tell(error);
                            report(Reading::Ready(false));
                        }
                    }
                }
                let (line, until) = match order {
                    Order::Say(line) => (line, None),
                    Order::SayVideo(line, until, least) => (line, Some((until, least))),
                    _ => unreachable!("matched above"),
                };
                if voice.is_some() {
                    let line = if speech.skip_fillers {
                        without_fillers(&line, &speech.fillers)
                    } else {
                        line
                    };
                    match until {
                        Some((until, least)) => queue.say_by(&line, until, least),
                        None => queue.say(&line, Lane::Game),
                    }
                }
            }
            Some(Order::VideoClock { position, rate }) => queue.clock(position, rate),
            Some(Order::HoldVideo(on)) => {
                held = on;
                queue.hold(on);
            }
            Some(Order::SilenceVideo) => {
                if let Some(voice) = &mut voice {
                    queue.clear(Lane::Video, voice);
                }
            }
            Some(Order::VideoVolume(volume)) => {
                video_volume = Some(volume);
                if let Some(voice) = &mut voice {
                    voice.video_volume(volume);
                }
            }
            Some(Order::Choose(chosen)) => {
                speech = chosen;
                game.choose((speech.on && speech.duck).then_some(speech.duck_level));
                if !speech.on && std::mem::take(&mut failed) {
                    report(Reading::Ready(true));
                }
                if let Some(voice) = &mut voice {
                    if !speech.on {
                        queue.clear(Lane::Game, voice);
                    }
                    if let Err(error) = voice.choose(&speech) {
                        tell(error);
                    }
                }
            }
            Some(Order::Silence) => {
                if let Some(voice) = &mut voice {
                    queue.clear(Lane::Game, voice);
                }
                game.release();
            }
            Some(Order::Game(watched)) => game.game(watched),
            Some(Order::Quit) => break,
            None => {}
        }
        if let Some(voice) = &mut voice {
            if let Err(error) = queue.step(voice) {
                tell(error);
            }
        }
        // The game's sound is lowered for its own lines only.
        let speaking = voice.as_ref().is_some_and(|voice| voice.on(Lane::Game));
        if let Err(error) = game.tick(speaking) {
            tell(error);
        }
        let heard_of_video = voice
            .as_ref()
            .is_some_and(|voice| !held && !speaking && voice.on(Lane::Video));
        let lower = (speech.duck && heard_of_video).then_some(speech.duck_level);
        if lower != lowered {
            lowered = lower;
            report(Reading::Lower(lower));
        }
    }
    game.release();
}

/// ViVut, played on the computer's usual output.
pub struct Spoken {
    tts: Tts,
    voice: String,
    speed: f32,
    /// Read by the sound while it plays.
    hurry: Arc<AtomicBool>,
    /// One for each lane.
    player: Player,
    video: Player,
    /// Kept open for as long as there is a player.
    _output: MixerDeviceSink,
}

impl Spoken {
    pub fn load(assets: &Path, speech: &Speech) -> Result<Self, String> {
        let failed = |error: &dyn std::fmt::Display| format!("Không dùng được giọng đọc: {error}");
        let voice = known(&speech.voice);
        let tts = Tts::load(assets, voice).map_err(|error| failed(&error))?;
        let mut output = DeviceSinkBuilder::open_default_sink().map_err(|error| failed(&error))?;
        output.log_on_drop(false);
        let player = Player::connect_new(output.mixer());
        player.set_volume(speech.volume);
        let video = Player::connect_new(output.mixer());
        Ok(Self {
            tts,
            voice: voice.into(),
            speed: speed_of(speech),
            hurry: Arc::default(),
            player,
            video,
            _output: output,
        })
    }
}

/// The speed the chosen voice is to be made at.
pub fn speed_of(speech: &Speech) -> f32 {
    let voice = known(&speech.voice);
    let chosen = speech.speeds.get(voice).copied();
    chosen.unwrap_or_else(|| usual_speed(voice))
}

/// The voice of that name, or the first if there is none.
fn known(voice: &str) -> &str {
    if VOICES.contains(&voice) {
        voice
    } else {
        VOICES[0]
    }
}

impl Voice for Spoken {
    fn choose(&mut self, speech: &Speech) -> Result<(), String> {
        self.speed = speed_of(speech);
        self.player.set_volume(speech.volume);
        let voice = known(&speech.voice);
        if voice != self.voice {
            self.tts
                .set_voice(voice)
                .map_err(|error| format!("Không đổi được giọng đọc: {error}"))?;
            self.voice = voice.into();
        }
        Ok(())
    }

    fn video_volume(&mut self, volume: f32) {
        self.video.set_volume(volume);
    }
}

impl Spoken {
    fn of(&self, lane: Lane) -> &Player {
        match lane {
            Lane::Game => &self.player,
            Lane::Video => &self.video,
        }
    }
}

impl Output for Spoken {
    fn start(&mut self, line: &str, lane: Lane, time: Option<f64>) -> Result<(), String> {
        let samples = self
            .tts
            .synthesize(line, self.speed)
            .map_err(|error| format!("Không đọc được một câu: {error}"))?;
        if !samples.is_empty() {
            let least = time.map_or(1.0, |time| {
                let length = samples.len() as f64 / f64::from(SAMPLE_RATE);
                fit(length, time, TOP_SPEED / f64::from(self.speed))
            });
            self.of(lane).append(Hurried {
                least,
                stretcher: Stretcher::new(samples),
                hurry: self.hurry.clone(),
                block: Vec::new().into_iter(),
            });
        }
        Ok(())
    }

    fn on(&self, lane: Lane) -> bool {
        !self.of(lane).empty()
    }

    fn hold(&mut self, on: bool) {
        if on {
            self.video.pause();
        } else {
            self.video.play();
        }
    }

    fn hurry(&mut self, on: bool) {
        self.hurry.store(on, Ordering::Relaxed);
    }

    fn stop(&mut self, lane: Lane) {
        self.of(lane).stop();
    }
}

/// A line's sound, made faster block by block while that is asked for.
struct Hurried {
    /// What the line's time asks, whether or not another waits.
    least: f64,
    stretcher: Stretcher,
    hurry: Arc<AtomicBool>,
    block: std::vec::IntoIter<f32>,
}

impl Iterator for Hurried {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        loop {
            if let Some(sample) = self.block.next() {
                return Some(sample);
            }
            let factor = if self.hurry.load(Ordering::Relaxed) {
                self.least.max(HURRY)
            } else {
                self.least
            };
            self.block = self.stretcher.next_block(factor)?.into_iter();
        }
    }
}

impl Source for Hurried {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        NonZero::<u16>::MIN
    }

    fn sample_rate(&self) -> SampleRate {
        RATE
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc, sync::mpsc::channel};

    use super::*;

    /// What the fake voice was made to do.
    type Did = Rc<RefCell<Vec<String>>>;

    struct Fake(Did);

    impl Output for Fake {
        fn start(&mut self, line: &str, lane: Lane, _time: Option<f64>) -> Result<(), String> {
            if line == "bad" {
                return Err("cannot say it".into());
            }
            let mark = if lane == Lane::Video { "video: " } else { "" };
            self.0.borrow_mut().push(format!("{mark}{line}"));
            Ok(())
        }
        fn on(&self, _lane: Lane) -> bool {
            false
        }
        fn hold(&mut self, _on: bool) {}
        fn hurry(&mut self, _on: bool) {}
        fn stop(&mut self, lane: Lane) {
            let stop = match lane {
                Lane::Game => "<stop>",
                Lane::Video => "<stop video>",
            };
            self.0.borrow_mut().push(stop.into());
        }
    }

    impl Voice for Fake {
        fn choose(&mut self, speech: &Speech) -> Result<(), String> {
            self.0.borrow_mut().push(format!("<{}>", speech.voice));
            Ok(())
        }

        fn video_volume(&mut self, volume: f32) {
            self.0.borrow_mut().push(format!("video volume {volume}"));
        }
    }

    fn say(line: &str) -> Order {
        Order::Say(line.into())
    }

    fn chosen(on: bool, voice: &str) -> Order {
        Order::Choose(Speech {
            on,
            voice: voice.into(),
            ..Speech::default()
        })
    }

    /// (what the voice did, errors told, the voices it was loaded as)
    fn run(orders: &[Order], loads: bool) -> (Vec<String>, Vec<String>, Vec<String>) {
        let (send, receive) = channel();
        for order in orders {
            send.send(order.clone()).unwrap();
        }
        drop(send);
        let did = Did::default();
        let told = RefCell::new(Vec::new());
        let mut loaded = Vec::new();
        speak(
            receive,
            |speech| {
                loaded.push(speech.voice.clone());
                if loads {
                    Ok(Fake(did.clone()))
                } else {
                    Err("no voice".into())
                }
            },
            Sound(Did::default()),
            |error| told.borrow_mut().push(error),
            |_| {},
        );
        let did = did.borrow().clone();
        (did, told.into_inner(), loaded)
    }

    #[test]
    fn the_chosen_voice_is_loaded_once_for_the_first_line() {
        let orders = [chosen(true, "vf_mai_anh"), say("một"), say("hai")];
        let (did, told, loaded) = run(&orders, true);
        assert_eq!(did, ["một", "hai"]);
        assert_eq!(loaded, ["vf_mai_anh"]);
        assert!(told.is_empty());
    }

    #[test]
    fn a_voice_is_made_at_its_own_speed() {
        let mut speech = Speech {
            voice: "vf_kim_thanh".into(),
            ..Speech::default()
        };
        assert_eq!(speed_of(&speech), 1.4);
        speech.speeds.insert("vf_kim_thanh".into(), 1.0);
        speech.speeds.insert("vm_adam".into(), 1.7);
        assert_eq!(speed_of(&speech), 1.0);
        speech.voice = "vf_mai_anh".into();
        assert_eq!(speed_of(&speech), 1.2);
    }

    #[test]
    fn the_fillers_are_not_read_unless_asked_for() {
        let line = "H\u{1eeb}m... \u{1eeb}m, \u{111}i th\u{f4}i.";
        let (did, _, _) = run(&[say(line), say("Hmm.")], true);
        assert_eq!(did, ["\u{111}i th\u{f4}i."]);
        let kept = Order::Choose(Speech {
            on: true,
            skip_fillers: false,
            ..Speech::default()
        });
        assert_eq!(run(&[kept, say("Hmm.")], true).0, ["Hmm."]);
    }

    #[test]
    fn without_a_line_nothing_is_loaded() {
        let (_, _, loaded) = run(&[chosen(true, "vm_adam"), Order::Silence], true);
        assert!(loaded.is_empty());
    }

    #[test]
    fn silence_stops_and_a_new_choice_reaches_the_voice() {
        let orders = [say("một"), Order::Silence, chosen(true, "vm_duc_tri")];
        assert_eq!(run(&orders, true).0, ["một", "<stop>", "<vm_duc_tri>"]);
    }

    #[test]
    fn a_video_is_read_whatever_the_games_switch_says_and_has_its_own_volume() {
        let orders = [
            Order::VideoVolume(0.5),
            chosen(false, "vm_adam"),
            Order::SayVideo("phim".into(), 5.0, 0.0),
            Order::Silence,
        ];
        let (did, _, _) = run(&orders, true);
        assert_eq!(did, ["video volume 0.5", "video: phim", "<stop>"]);
        let orders = [
            Order::SayVideo("phim".into(), 5.0, 0.0),
            Order::SilenceVideo,
        ];
        assert_eq!(run(&orders, true).0, ["video: phim", "<stop video>"]);
    }

    #[test]
    fn switching_off_stops() {
        let orders = [say("một"), chosen(false, "vm_adam")];
        assert!(run(&orders, true).0.contains(&"<stop>".to_string()));
    }

    #[test]
    fn a_voice_that_does_not_load_is_told_once_until_switched_on_again() {
        let orders = [say("một"), say("hai")];
        let (_, told, loaded) = run(&orders, false);
        assert_eq!((told.len(), loaded.len()), (1, 1));
        let orders = [
            say("một"),
            chosen(false, "vm_adam"),
            chosen(true, "vm_adam"),
            say("hai"),
        ];
        assert_eq!(run(&orders, false).2.len(), 2);
    }

    /// What was reported for the videos' pages.
    fn reported(orders: &[Order], loads: bool) -> Vec<Reading> {
        let (send, receive) = channel();
        for order in orders {
            send.send(order.clone()).unwrap();
        }
        drop(send);
        let reports = RefCell::new(Vec::new());
        speak(
            receive,
            |_| {
                if loads {
                    Ok(Fake(Did::default()))
                } else {
                    Err("no voice".into())
                }
            },
            Sound(Did::default()),
            |_| {},
            |report| reports.borrow_mut().push(report),
        );
        reports.into_inner()
    }

    #[test]
    fn the_pages_are_told_that_the_voice_does_not_load_and_that_it_is_tried_anew() {
        let line = Order::SayVideo("phim".into(), 5.0, 0.0);
        assert_eq!(
            reported(&[line.clone(), line.clone()], false),
            [Reading::Ready(false)]
        );
        let orders = [line, chosen(false, "vm_adam")];
        assert_eq!(
            reported(&orders, false),
            [Reading::Ready(false), Reading::Ready(true)]
        );
        assert!(reported(&[chosen(false, "vm_adam")], true).is_empty());
    }

    /// A voice whose lines last until stopped.
    #[derive(Default)]
    struct Lasting {
        game: bool,
        video: bool,
    }

    impl Output for Lasting {
        fn start(&mut self, _line: &str, lane: Lane, _time: Option<f64>) -> Result<(), String> {
            match lane {
                Lane::Game => self.game = true,
                Lane::Video => self.video = true,
            }
            Ok(())
        }
        fn on(&self, lane: Lane) -> bool {
            match lane {
                Lane::Game => self.game,
                Lane::Video => self.video,
            }
        }
        fn hold(&mut self, _on: bool) {}
        fn hurry(&mut self, _on: bool) {}
        fn stop(&mut self, lane: Lane) {
            match lane {
                Lane::Game => self.game = false,
                Lane::Video => self.video = false,
            }
        }
    }

    impl Voice for Lasting {
        fn choose(&mut self, _speech: &Speech) -> Result<(), String> {
            Ok(())
        }
        fn video_volume(&mut self, _volume: f32) {}
    }

    #[test]
    fn the_videos_sound_is_lowered_only_while_its_line_is_heard_and_if_chosen() {
        let reports = |duck: bool| {
            let (send, receive) = channel();
            let chosen = Speech {
                duck,
                duck_level: 0.4,
                ..Speech::default()
            };
            for order in [
                Order::Choose(chosen),
                Order::SayVideo("phim".into(), 5.0, 0.0),
                Order::HoldVideo(true),
                Order::HoldVideo(false),
                Order::SilenceVideo,
            ] {
                send.send(order).unwrap();
            }
            drop(send);
            let reports = RefCell::new(Vec::new());
            speak(
                receive,
                |_| Ok(Lasting::default()),
                Sound(Did::default()),
                |_| {},
                |report| reports.borrow_mut().push(report),
            );
            reports.into_inner()
        };
        let (low, as_was) = (Reading::Lower(Some(0.4)), Reading::Lower(None));
        assert_eq!(reports(true), [low, as_was, low, as_was]);
        assert!(reports(false).is_empty());
    }

    /// A video line that ends the moment its lowering has been told, with no order after it.
    struct Ending(Arc<AtomicBool>, bool);

    impl Output for Ending {
        fn start(&mut self, _line: &str, _lane: Lane, _time: Option<f64>) -> Result<(), String> {
            self.1 = true;
            Ok(())
        }
        fn on(&self, lane: Lane) -> bool {
            lane == Lane::Video && self.1 && !self.0.load(Ordering::Relaxed)
        }
        fn hold(&mut self, _on: bool) {}
        fn hurry(&mut self, _on: bool) {}
        fn stop(&mut self, _lane: Lane) {}
    }

    impl Voice for Ending {
        fn choose(&mut self, _speech: &Speech) -> Result<(), String> {
            Ok(())
        }
        fn video_volume(&mut self, _volume: f32) {}
    }

    #[test]
    fn the_videos_sound_is_raised_again_without_waiting_for_an_order() {
        let (send, receive) = channel();
        let (report, reports) = channel();
        let thread = std::thread::spawn(move || {
            let ended = Arc::new(AtomicBool::new(false));
            let over = ended.clone();
            speak(
                receive,
                move |_| Ok(Ending(over.clone(), false)),
                Sound(Did::default()),
                |_| {},
                move |told| {
                    ended.store(told != Reading::Lower(None), Ordering::Relaxed);
                    report.send(told).unwrap();
                },
            );
        });
        let chosen = Speech {
            duck: true,
            ..Speech::default()
        };
        send.send(Order::Choose(chosen)).unwrap();
        send.send(Order::SayVideo("phim".into(), 5.0, 0.0)).unwrap();
        let soon = Duration::from_secs(5);
        assert_eq!(reports.recv_timeout(soon), Ok(Reading::Lower(Some(0.3))));
        assert_eq!(reports.recv_timeout(soon), Ok(Reading::Lower(None)));
        drop(send);
        thread.join().unwrap();
    }

    #[test]
    fn a_line_that_fails_is_told_and_the_next_is_said() {
        let (did, told, _) = run(&[say("bad"), say("hai")], true);
        assert_eq!(did, ["hai"]);
        assert_eq!(told, ["cannot say it"]);
    }

    /// Both engines are in one process, as in the app.
    #[test]
    #[ignore = "plays sounds; needs the models and the voice"]
    fn the_voice_says_lines_hurried_stopped_and_again() {
        let files = crate::paths::files();
        crate::paths::prepare_engine(&files.libraries);
        let models = files.models(lumina_core::language::Language::Vietnamese);
        let _reader = lumina_core::ocr::reader::Reader::load(&models, 1).unwrap();
        let mut voice = Spoken::load(&files.voice(), &Speech::default()).unwrap();
        let mut queue = lumina_speech::queue::Queue::default();
        let pause = || std::thread::sleep(std::time::Duration::from_millis(20));
        queue.say(
            "Xin chào, tôi sẽ đọc phụ đề cho bạn, câu này khá là dài.",
            Lane::Game,
        );
        queue.step(&mut voice).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(1));
        queue.say("Còn đây là câu thứ hai.", Lane::Game);
        while queue.busy() || voice.on(Lane::Game) {
            queue.step(&mut voice).unwrap();
            pause();
        }
        queue.say("Câu này bị ngắt giữa chừng.", Lane::Game);
        queue.step(&mut voice).unwrap();
        pause();
        queue.clear(Lane::Game, &mut voice);
        queue.say("Và đọc lại được.", Lane::Game);
        while queue.busy() || voice.on(Lane::Game) {
            queue.step(&mut voice).unwrap();
            pause();
        }
    }

    /// Stands for the game's sound, and notes what it was told.
    struct Sound(Did);

    impl Lower for Sound {
        fn choose(&mut self, level: Option<f32>) {
            self.0.borrow_mut().push(format!("level {level:?}"));
        }
        fn game(&mut self, game: Option<Game>) {
            let program = game.map(|game| game.program);
            self.0.borrow_mut().push(format!("game {program:?}"));
        }
        fn tick(&mut self, speaking: bool) -> Result<(), String> {
            if speaking {
                self.0.borrow_mut().push("speaking".into());
            }
            Ok(())
        }
        fn release(&mut self) {
            self.0.borrow_mut().push("release".into());
        }
        fn busy(&self) -> bool {
            false
        }
    }

    #[test]
    fn the_games_sound_follows_the_choices_and_is_put_back_at_the_end() {
        let told = Did::default();
        let (send, orders) = channel();
        let chosen = |on, duck| {
            Order::Choose(Speech {
                on,
                duck,
                ..Speech::default()
            })
        };
        let game = Game {
            window: 1,
            program: "game.exe".into(),
        };
        for order in [
            chosen(true, true),
            chosen(false, true),
            chosen(true, false),
            Order::Game(Some(game)),
            Order::Silence,
            Order::Quit,
        ] {
            send.send(order).unwrap();
        }
        let load = |_: &Speech| Ok(Fake(Did::default()));
        speak(orders, load, Sound(told.clone()), |_| {}, |_| {});
        assert_eq!(
            *told.borrow(),
            [
                "level Some(0.3)",
                "level None",
                "level None",
                "game Some(\"game.exe\")",
                "release",
                "release",
            ]
        );
    }
}
