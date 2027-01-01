//! The voice's thread: reads the lines it is handed, as the choices say.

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

use lumina_core::profiles::Speech;
use lumina_duck::{Ducker, Game, Notes, WindowsMixer};
use lumina_speech::{
    queue::{Output, Queue},
    stretch::Stretcher,
    usual_speed, without_fillers, Tts, SAMPLE_RATE, VOICES,
};
use rodio::{ChannelCount, DeviceSinkBuilder, MixerDeviceSink, Player, SampleRate, Source};

/// How often it is looked whether a line has ended, while another waits.
const WATCH: Duration = Duration::from_millis(20);

/// How much faster a line is heard while another waits.
const HURRY: f64 = 1.4;

const RATE: SampleRate = match NonZero::new(SAMPLE_RATE) {
    Some(rate) => rate,
    None => panic!("a sample rate of zero"),
};

/// What the voice's thread is told.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// A newly shown subtitle.
    Say(String),
    Choose(Speech),
    /// Stop, and forget what waits.
    Silence,
    /// The window now read, whose sound may be lowered.
    Game(Option<Game>),
    /// The program is ending.
    Quit,
}

/// A voice and where it is heard.
pub trait Voice: Output {
    fn choose(&mut self, speech: &Speech) -> Result<(), String>;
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
) {
    let mut queue = Queue::default();
    let mut speech = Speech::default();
    let mut voice: Option<V> = None;
    // Not tried again, and not told again, until switched off and on.
    let mut failed = false;
    loop {
        let speaking = queue.busy() || voice.as_ref().is_some_and(Output::playing);
        let order = if speaking || game.busy() {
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
            Some(Order::Say(line)) => {
                if voice.is_none() && !failed {
                    match load(&speech) {
                        Ok(loaded) => voice = Some(loaded),
                        Err(error) => {
                            failed = true;
                            tell(error);
                        }
                    }
                }
                if voice.is_some() {
                    if speech.skip_fillers {
                        queue.say(&without_fillers(&line, &speech.fillers));
                    } else {
                        queue.say(&line);
                    }
                }
            }
            Some(Order::Choose(chosen)) => {
                speech = chosen;
                game.choose((speech.on && speech.duck).then_some(speech.duck_level));
                if !speech.on {
                    failed = false;
                }
                if let Some(voice) = &mut voice {
                    if !speech.on {
                        queue.clear(voice);
                    }
                    if let Err(error) = voice.choose(&speech) {
                        tell(error);
                    }
                }
            }
            Some(Order::Silence) => {
                if let Some(voice) = &mut voice {
                    queue.clear(voice);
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
        let speaking = queue.busy() || voice.as_ref().is_some_and(Output::playing);
        if let Err(error) = game.tick(speaking) {
            tell(error);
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
    player: Player,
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
        Ok(Self {
            tts,
            voice: voice.into(),
            speed: speed_of(speech),
            hurry: Arc::default(),
            player,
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
}

impl Output for Spoken {
    fn start(&mut self, line: &str) -> Result<(), String> {
        let samples = self
            .tts
            .synthesize(line, self.speed)
            .map_err(|error| format!("Không đọc được một câu: {error}"))?;
        if !samples.is_empty() {
            self.player.append(Hurried {
                stretcher: Stretcher::new(samples),
                hurry: self.hurry.clone(),
                block: Vec::new().into_iter(),
            });
        }
        Ok(())
    }

    fn playing(&self) -> bool {
        !self.player.empty()
    }

    fn hurry(&mut self, on: bool) {
        self.hurry.store(on, Ordering::Relaxed);
    }

    fn stop(&mut self) {
        self.player.stop();
    }
}

/// A line's sound, made faster block by block while that is asked for.
struct Hurried {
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
                HURRY
            } else {
                1.0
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
        fn start(&mut self, line: &str) -> Result<(), String> {
            if line == "bad" {
                return Err("cannot say it".into());
            }
            self.0.borrow_mut().push(line.to_string());
            Ok(())
        }
        fn playing(&self) -> bool {
            false
        }
        fn hurry(&mut self, _on: bool) {}
        fn stop(&mut self) {
            self.0.borrow_mut().push("<stop>".into());
        }
    }

    impl Voice for Fake {
        fn choose(&mut self, speech: &Speech) -> Result<(), String> {
            self.0.borrow_mut().push(format!("<{}>", speech.voice));
            Ok(())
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
        queue.say("Xin chào, tôi sẽ đọc phụ đề cho bạn, câu này khá là dài.");
        queue.step(&mut voice).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(1));
        queue.say("Còn đây là câu thứ hai.");
        while queue.busy() || voice.playing() {
            queue.step(&mut voice).unwrap();
            pause();
        }
        queue.say("Câu này bị ngắt giữa chừng.");
        queue.step(&mut voice).unwrap();
        pause();
        queue.clear(&mut voice);
        queue.say("Và đọc lại được.");
        while queue.busy() || voice.playing() {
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
        speak(orders, load, Sound(told.clone()), |_| {});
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
