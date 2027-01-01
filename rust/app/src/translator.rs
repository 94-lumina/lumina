//! The translation's thread: translates the lines it is handed, each after those before it in
//! the same area.

use std::{collections::BTreeMap, path::Path, sync::mpsc::Receiver};

use lumina_translate::{without_sounds, Translator};

/// Subtitles this far apart, in seconds, are not of one scene.
const PAUSE: f64 = 10.0;
/// The lines of a scene that are kept: the two the model is given and the newest.
const KEPT: usize = 3;
/// One thread, as the voice: a line takes tens of milliseconds.
const THREADS: usize = 1;

/// What the translation's thread is told.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// A subtitle to translate: when it is first shown, and again if its text is put right.
    Line {
        /// Of its entry.
        key: String,
        area: usize,
        /// Seconds since the app started when it was first read.
        position: f64,
        text: String,
        style: String,
        /// Left as they are.
        names: Vec<String>,
    },
    /// The lines so far are not what the next ones follow.
    Forget,
    /// A model that did not load is to be tried again.
    Retry,
}

pub trait Translate {
    fn translate(
        &mut self,
        text: &str,
        style: &str,
        previous: &[String],
        names: &[String],
    ) -> Result<String, String>;
}

impl Translate for Translator {
    fn translate(
        &mut self,
        text: &str,
        style: &str,
        previous: &[String],
        names: &[String],
    ) -> Result<String, String> {
        Translator::translate(self, text, style, previous, names)
            .map_err(|error| format!("Không dịch được một câu: {error}"))
    }
}

pub fn load(folder: &Path) -> Result<Translator, String> {
    Translator::load(folder, THREADS).map_err(|error| format!("Không dịch được: {error}"))
}

/// A line of the scene, as the model was given it.
struct Heard {
    key: String,
    position: f64,
    text: String,
}

/// Takes requests until the senders are gone, and answers every line: (its key, the text that
/// was asked, the translation, or None if there is none). The model is loaded for the first
/// line, so that it costs nothing to someone who does not translate.
pub fn work<T: Translate>(
    requests: Receiver<Request>,
    mut load: impl FnMut() -> Result<T, String>,
    answer: impl Fn(String, String, Option<String>),
    tell: impl Fn(String),
) {
    let mut translator: Option<T> = None;
    // Not tried again, and not told again, until translating is started anew.
    let mut failed = false;
    let mut scenes: BTreeMap<usize, Vec<Heard>> = BTreeMap::new();
    for request in requests {
        let (key, area, position, text, style, names) = match request {
            Request::Line {
                key,
                area,
                position,
                text,
                style,
                names,
            } => (key, area, position, text, style, names),
            Request::Forget => {
                scenes.clear();
                failed = false;
                continue;
            }
            Request::Retry => {
                failed = false;
                continue;
            }
        };
        let said = without_sounds(&text);
        if said.is_empty() {
            answer(key, text, Some(String::new()));
            continue;
        }
        let scene = scenes.entry(area).or_default();
        if let Some(at) = scene.iter().position(|heard| heard.key == key) {
            scene.truncate(at);
        } else if scene
            .last()
            // Backwards too: a video can be wound back.
            .is_some_and(|last| (position - last.position).abs() > PAUSE)
        {
            scene.clear();
        }
        let previous: Vec<String> = scene[scene.len().saturating_sub(KEPT - 1)..]
            .iter()
            .map(|heard| heard.text.clone())
            .collect();
        scene.push(Heard {
            key: key.clone(),
            position,
            text: said.clone(),
        });
        scene.drain(..scene.len().saturating_sub(KEPT));
        if translator.is_none() && !failed {
            match load() {
                Ok(loaded) => translator = Some(loaded),
                Err(error) => {
                    failed = true;
                    tell(error);
                }
            }
        }
        let translation = translator.as_mut().and_then(|translator| {
            translator
                .translate(&said, &style, &previous, &names)
                .map_err(&tell)
                .ok()
        });
        answer(key, text, translation);
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, sync::mpsc::channel};

    use super::*;

    /// Says what it was given: "text|style|lines before".
    struct Echo;

    impl Translate for Echo {
        fn translate(
            &mut self,
            text: &str,
            style: &str,
            previous: &[String],
            names: &[String],
        ) -> Result<String, String> {
            if text == "named" {
                return Ok(names.join("+"));
            }
            if text == "bad" {
                return Err("cannot translate it".into());
            }
            Ok(format!("{text}|{style}|{}", previous.join("+")))
        }
    }

    fn line(area: usize, position: f64, text: &str) -> Request {
        Request::Line {
            key: format!("{area}:{position}"),
            area,
            position,
            text: text.into(),
            style: "casual".into(),
            names: vec!["Mirel".into()],
        }
    }

    /// (the translations answered, errors told, times loaded)
    fn run(requests: &[Request], loads: bool) -> (Vec<Option<String>>, Vec<String>, usize) {
        let (send, receive) = channel();
        for request in requests {
            send.send(request.clone()).unwrap();
        }
        drop(send);
        let answers = RefCell::new(Vec::new());
        let told = RefCell::new(Vec::new());
        let mut loaded = 0;
        work(
            receive,
            || {
                loaded += 1;
                if loads {
                    Ok(Echo)
                } else {
                    Err("no model".into())
                }
            },
            |_, _, translation| answers.borrow_mut().push(translation),
            |error| told.borrow_mut().push(error),
        );
        (answers.into_inner(), told.into_inner(), loaded)
    }

    fn said(requests: &[Request]) -> Vec<String> {
        run(requests, true).0.into_iter().flatten().collect()
    }

    #[test]
    fn a_line_is_given_the_two_before_it_in_its_own_area() {
        let requests = [
            line(0, 1.0, "One."),
            line(1, 2.0, "Other."),
            line(0, 3.0, "Two."),
            line(0, 5.0, "Three."),
            line(0, 7.0, "Four."),
        ];
        assert_eq!(said(&requests)[4], "Four.|casual|Two.+Three.");
        assert_eq!(said(&requests)[1], "Other.|casual|");
    }

    #[test]
    fn a_long_pause_ends_the_scene() {
        let requests = [line(0, 1.0, "One."), line(0, 11.5, "Two.")];
        assert_eq!(said(&requests)[1], "Two.|casual|");
        let requests = [line(0, 1.0, "One."), line(0, 10.5, "Two.")];
        assert_eq!(said(&requests)[1], "Two.|casual|One.");
    }

    #[test]
    fn a_line_read_again_takes_its_own_place() {
        let requests = [
            line(0, 1.0, "One."),
            line(0, 3.0, "Tw0."),
            line(0, 3.0, "Two."),
            line(0, 5.0, "Three."),
        ];
        let said = said(&requests);
        assert_eq!(said[2], "Two.|casual|One.");
        assert_eq!(said[3], "Three.|casual|One.+Two.");
    }

    #[test]
    fn sounds_are_not_translated_and_are_not_part_of_the_scene() {
        let requests = [
            line(0, 1.0, "(Coughs) Hi."),
            line(0, 2.0, "[Door slams]"),
            line(0, 3.0, "Bye."),
        ];
        assert_eq!(said(&requests), ["Hi.|casual|", "", "Bye.|casual|Hi."]);
    }

    #[test]
    fn forgetting_ends_the_scene() {
        let requests = [line(0, 1.0, "One."), Request::Forget, line(0, 2.0, "Two.")];
        assert_eq!(said(&requests)[1], "Two.|casual|");
    }

    #[test]
    fn a_line_that_fails_is_answered_without_a_translation_and_the_next_goes_on() {
        let (answers, told, _) = run(&[line(0, 1.0, "bad"), line(0, 2.0, "Hi.")], true);
        assert_eq!(answers, [None, Some("Hi.|casual|bad".into())]);
        assert_eq!(told, ["cannot translate it"]);
    }

    #[test]
    fn a_model_that_did_not_load_is_tried_again_when_asked_and_the_scene_stays() {
        let (send, receive) = channel();
        for request in [
            line(0, 1.0, "a"),
            line(0, 2.0, "b"),
            Request::Retry,
            line(0, 3.0, "c"),
        ] {
            send.send(request).unwrap();
        }
        drop(send);
        let answers = RefCell::new(Vec::new());
        let mut loads = 0;
        work(
            receive,
            || {
                loads += 1;
                if loads > 1 {
                    Ok(Echo)
                } else {
                    Err("no model".into())
                }
            },
            |_, _, translation| answers.borrow_mut().push(translation),
            |_| {},
        );
        assert_eq!(
            answers.into_inner(),
            [None, None, Some("c|casual|a+b".into())]
        );
    }

    #[test]
    fn lines_from_later_in_a_video_are_not_what_an_earlier_one_follows() {
        let requests = [line(0, 40.0, "Late."), line(0, 5.0, "Early.")];
        assert_eq!(said(&requests)[1], "Early.|casual|");
    }

    #[test]
    fn a_model_that_does_not_load_is_told_once_and_every_line_is_still_answered() {
        let (answers, told, loaded) = run(&[line(0, 1.0, "a"), line(0, 2.0, "b")], false);
        assert_eq!(answers, [None, None]);
        assert_eq!((told.len(), loaded), (1, 1));
    }

    /// The three engines are in one process, as in the app.
    #[test]
    #[ignore = "needs the models, the voice and the translation model"]
    fn reading_translating_and_the_voice_work_together() {
        let files = crate::paths::files();
        crate::paths::prepare_engine(&files.libraries);
        let models = files.models(lumina_core::language::Language::English);
        let _reader = lumina_core::ocr::reader::Reader::load(&models, 1).unwrap();
        let mut voice = lumina_speech::Tts::load(&files.voice(), "vm_adam").unwrap();
        let mut translator = load(&files.translation()).unwrap();
        let line = Translate::translate(&mut translator, "Where is the key?", "casual", &[], &[]);
        let line = line.unwrap();
        assert_ne!(line, "Where is the key?");
        assert!(!voice.synthesize(&line, 1.2).unwrap().is_empty());
    }

    #[test]
    fn the_names_of_the_line_go_to_the_model() {
        assert_eq!(said(&[line(0, 1.0, "named")]), ["Mirel"]);
    }

    #[test]
    fn without_a_line_nothing_is_loaded() {
        assert_eq!(run(&[Request::Forget], true).2, 0);
    }
}
