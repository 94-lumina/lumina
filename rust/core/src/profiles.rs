//! Named sets of scan areas, and which one each program uses.
//!
//! The file may have been written by the earlier Python app, so whatever it holds is kept.

use std::collections::BTreeMap;
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::{
    language::Language,
    names::Names,
    regions::{Region, MAX_AREAS},
    Error, Result,
};

pub const DEFAULT_NAME: &str = "Mặc định";

/// The speaking style of a translation until another is chosen.
pub const USUAL_STYLE: &str = "neutral";

/// The areas of a profile, None for one that is off; `WRITTEN` to `MAX_AREAS` of them.
pub type Areas = Vec<Option<Region>>;

/// A profile is written with at least two entries, as the files always were.
const WRITTEN: usize = 2;

/// One or two threads are offered; two, the usual, read sooner than one.
const MOST_THREADS: usize = 2;

/// Which side of the box the subtitle over the game keeps to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    Left,
    #[default]
    Centre,
    Right,
}

/// Whether subtitles are read aloud, by which voice and how.
#[derive(Clone, Debug, PartialEq)]
pub struct Speech {
    pub on: bool,
    pub voice: String,
    /// Of the voice itself, 0.5 to 2, for those voices it was chosen for.
    pub speeds: BTreeMap<String, f32>,
    /// 0 to 1.
    pub volume: f32,
    /// The sounds in `fillers` are not read.
    pub skip_fillers: bool,
    pub fillers: Vec<String>,
    /// The game's sound is lowered while a line is read.
    pub duck: bool,
    /// What is left of it then, of what it was.
    pub duck_level: f32,
}

/// Sounds of hesitation, English and Vietnamese: what means yes, asks or feels is not among them.
const FILLERS: [&str; 13] = [
    "hm",
    "mm",
    "um",
    "uh",
    "uhm",
    "er",
    "erm",
    "h\u{1eeb}m",
    "\u{1eeb}m",
    "\u{1edd}",
    "\u{1edd}m",
    "\u{1b0}m",
    "m\u{1eeb}m",
];

impl Default for Speech {
    fn default() -> Self {
        Self {
            on: false,
            voice: "vm_adam".into(),
            speeds: BTreeMap::new(),
            volume: 1.0,
            skip_fillers: true,
            fillers: FILLERS.map(String::from).to_vec(),
            duck: false,
            duck_level: 0.3,
        }
    }
}

/// What the subtitle over the game shows, and how it is aligned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overlay {
    pub text: bool,
    /// The Vietnamese of English subtitles, while they are translated.
    pub translated: bool,
    pub first_read: bool,
    pub settle: bool,
    pub matching: bool,
    pub align: Align,
}

impl Default for Overlay {
    fn default() -> Self {
        Self {
            text: true,
            translated: false,
            first_read: false,
            settle: false,
            matching: false,
            align: Align::Centre,
        }
    }
}

/// Where the subtitle over the game was dragged to, as shares of the game's window.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubtitlePlace {
    pub left: f64,
    pub right: f64,
    /// The edge that stays: the top if it grows downward, else the bottom.
    pub edge: f64,
    pub downward: bool,
}

/// How the alignments are written, in the order of `Align`.
const ALIGNS: [(Align, &str); 3] = [
    (Align::Left, "left"),
    (Align::Centre, "centre"),
    (Align::Right, "right"),
];

pub struct Profiles {
    path: PathBuf,
    default_region: Region,
    /// The file as read: "profiles", "videos" (the Python app's), "programs", "bubbles",
    /// "threads", "language", "translate", "overlay", "overlays", "speech", "styles", "names", "lowered",
    /// "check_updates", "beta_updates" and "window".
    file: Map<String, Value>,
    set_aside: Option<PathBuf>,
}

impl Profiles {
    /// A missing file is no profiles; a damaged one is renamed, see `set_aside`.
    pub fn open(default_region: Region, path: &Path) -> Result<Self> {
        let mut store = Self {
            path: path.to_path_buf(),
            default_region,
            file: Map::new(),
            set_aside: None,
        };
        match fs::read(path) {
            Ok(bytes) => match parse(&bytes) {
                Some(file) => store.file = file,
                None => {
                    let aside = with_suffix(path, ".damaged");
                    fs::rename(path, &aside).map_err(|error| file_error(path, error))?;
                    store.set_aside = Some(aside);
                }
            },
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(file_error(path, error)),
        }
        // Earlier versions translated as long as the translation was shown.
        if !store.file.contains_key("translate") && store.overlay().translated {
            store.file.insert("translate".into(), json!(true));
        }
        Ok(store)
    }

    /// Where a damaged file went, to be told to the user.
    pub fn set_aside(&self) -> Option<&Path> {
        self.set_aside.as_deref()
    }

    pub fn names(&self) -> Vec<&str> {
        let saved = self
            .section("profiles")
            .into_iter()
            .flatten()
            .map(|(name, _)| name.as_str());
        std::iter::once(DEFAULT_NAME).chain(saved).collect()
    }

    /// The areas of a profile; those of the default one if there is none of that name.
    pub fn areas(&self, name: &str) -> Areas {
        self.section("profiles")
            .and_then(|profiles| profiles.get(name))
            .and_then(areas_of)
            .unwrap_or_else(|| vec![Some(self.default_region), None])
    }

    pub fn save(&mut self, name: &str, mut areas: Areas) -> Result<()> {
        if name.trim().is_empty() || name == DEFAULT_NAME {
            return Err(Error::ProfileName);
        }
        if areas.len() > MAX_AREAS {
            return Err(Error::TooManyAreas);
        }
        trim(&mut areas);
        self.section_mut("profiles")
            .insert(name.to_string(), json!(areas));
        self.write()
    }

    pub fn delete(&mut self, name: &str) -> Result<()> {
        if self.section_mut("profiles").shift_remove(name).is_none() {
            return Ok(());
        }
        self.section_mut("styles").shift_remove(name);
        self.section_mut("names").shift_remove(name);
        for users in ["videos", "programs"] {
            self.section_mut(users)
                .retain(|_, used| used.as_str() != Some(name));
        }
        self.write()
    }

    /// How the translation of a profile's game speaks, by the name the model knows.
    pub fn style(&self, name: &str) -> &str {
        let kept = self.section("styles").and_then(|styles| styles.get(name));
        kept.and_then(Value::as_str).unwrap_or(USUAL_STYLE)
    }

    pub fn set_style(&mut self, name: &str, style: &str) -> Result<()> {
        self.section_mut("styles")
            .insert(name.to_string(), Value::from(style));
        self.write()
    }

    /// The names of a profile's game. A new profile has none.
    pub fn names_of(&self, name: &str) -> Names {
        let usual = Names::default();
        let kept = self.section("names").and_then(|names| names.get(name));
        let list = |key: &str| {
            let written = kept.and_then(|kept| kept.get(key));
            written.map_or_else(Vec::new, strings)
        };
        Names {
            keep: kept
                .and_then(|kept| kept.get("keep"))
                .and_then(Value::as_bool)
                .unwrap_or(usual.keep),
            known: list("known"),
            blocked: list("blocked"),
        }
    }

    pub fn set_names(&mut self, name: &str, names: &Names) -> Result<()> {
        let kept = json!({
            "keep": names.keep,
            "known": names.known,
            "blocked": names.blocked,
        });
        self.section_mut("names").insert(name.to_string(), kept);
        self.write()
    }

    /// What a game's sound is to be put back to, noted while it is lowered.
    pub fn lowered(&self) -> Option<Value> {
        self.file.get("lowered").cloned()
    }

    pub fn set_lowered(&mut self, noted: Option<Value>) -> Result<()> {
        match noted {
            Some(noted) => self.file.insert("lowered".into(), noted),
            None => self.file.shift_remove("lowered"),
        };
        self.write()
    }

    /// The profile last chosen for a program, by its file name.
    pub fn for_program(&self, program: &str) -> &str {
        let remembered = self
            .section("programs")
            .and_then(|programs| programs.get(&program.to_lowercase()))
            .and_then(Value::as_str);
        match (remembered, self.section("profiles")) {
            (Some(name), Some(profiles)) if profiles.contains_key(name) => name,
            _ => DEFAULT_NAME,
        }
    }

    pub fn remember(&mut self, program: &str, name: &str) -> Result<()> {
        let key = program.to_lowercase();
        let saved = self
            .section("profiles")
            .is_some_and(|profiles| profiles.contains_key(name));
        let programs = self.section_mut("programs");
        if saved {
            programs.insert(key, Value::from(name));
        } else {
            programs.shift_remove(&key);
        }
        self.write()
    }

    /// The language of the subtitles to read.
    pub fn language(&self) -> Language {
        let code = self.file.get("language").and_then(Value::as_str);
        code.and_then(Language::from_code).unwrap_or_default()
    }

    pub fn set_language(&mut self, language: Language) -> Result<()> {
        self.file.insert("language".into(), json!(language.code()));
        self.write()
    }

    /// Whether English subtitles are translated.
    pub fn translate(&self) -> bool {
        let kept = self.file.get("translate").and_then(Value::as_bool);
        kept.unwrap_or(false)
    }

    pub fn set_translate(&mut self, translate: bool) -> Result<()> {
        self.file.insert("translate".into(), json!(translate));
        self.write()
    }

    /// How many threads each model reads with.
    pub fn threads(&self) -> usize {
        match self.file.get("threads").and_then(Value::as_u64) {
            Some(1) => 1,
            _ => MOST_THREADS,
        }
    }

    pub fn set_threads(&mut self, threads: usize) -> Result<()> {
        let threads = threads.clamp(1, MOST_THREADS);
        self.file.insert("threads".into(), json!(threads));
        self.write()
    }

    /// Whether a newer version of the app is looked for at a start.
    pub fn check_updates(&self) -> bool {
        let kept = self.file.get("check_updates").and_then(Value::as_bool);
        kept.unwrap_or(true)
    }

    /// Whether pre-releases are taken as updates too, to try a release before it is everyone's.
    pub fn beta_updates(&self) -> bool {
        let kept = self.file.get("beta_updates").and_then(Value::as_bool);
        kept.unwrap_or(false)
    }

    pub fn set_beta_updates(&mut self, beta: bool) -> Result<()> {
        self.file.insert("beta_updates".into(), json!(beta));
        self.write()
    }

    pub fn set_check_updates(&mut self, check: bool) -> Result<()> {
        self.file.insert("check_updates".into(), json!(check));
        self.write()
    }

    pub fn speech(&self) -> Speech {
        let usual = Speech::default();
        let kept = self.section("speech");
        let value = |key: &str| kept.and_then(|kept| kept.get(key));
        let number = |key: &str, usual: f32, least: f32, most: f32| {
            let written = value(key).and_then(Value::as_f64);
            written.map_or(usual, |number| (number as f32).clamp(least, most))
        };
        Speech {
            on: value("on").and_then(Value::as_bool).unwrap_or(usual.on),
            voice: value("voice")
                .and_then(Value::as_str)
                .map_or(usual.voice, str::to_string),
            speeds: value("speeds")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(voice, speed)| {
                    let speed = speed.as_f64()? as f32;
                    Some((voice.clone(), speed.clamp(0.5, 2.0)))
                })
                .collect(),
            volume: number("volume", usual.volume, 0.0, 1.0),
            skip_fillers: value("skip_fillers")
                .and_then(Value::as_bool)
                .unwrap_or(usual.skip_fillers),
            fillers: value("fillers").map_or(usual.fillers, strings),
            duck: value("duck").and_then(Value::as_bool).unwrap_or(usual.duck),
            duck_level: number("duck_level", usual.duck_level, 0.1, 0.8),
        }
    }

    pub fn set_speech(&mut self, speech: &Speech) -> Result<()> {
        let kept = json!({
            "on": speech.on,
            "voice": speech.voice,
            "speeds": speech.speeds,
            "volume": speech.volume,
            "skip_fillers": speech.skip_fillers,
            "fillers": speech.fillers,
            "duck": speech.duck,
            "duck_level": speech.duck_level,
        });
        self.file.insert("speech".into(), kept);
        self.write()
    }

    /// Of the voice that reads a video, 0 to 1; apart from the game voice's.
    pub fn video_volume(&self) -> f32 {
        let written = self.file.get("video_volume").and_then(Value::as_f64);
        written.map_or(1.0, |volume| (volume as f32).clamp(0.0, 1.0))
    }

    pub fn set_video_volume(&mut self, volume: f32) -> Result<()> {
        self.file.insert("video_volume".into(), json!(volume));
        self.write()
    }

    pub fn overlay(&self) -> Overlay {
        let usual = Overlay::default();
        let kept = self.section("overlay");
        let ticked = |key: &str, usual: bool| {
            kept.and_then(|kept| kept.get(key))
                .and_then(Value::as_bool)
                .unwrap_or(usual)
        };
        let written = kept
            .and_then(|kept| kept.get("align"))
            .and_then(Value::as_str);
        let align = ALIGNS.iter().find(|(_, name)| Some(*name) == written);
        Overlay {
            text: ticked("text", usual.text),
            translated: ticked("translated", usual.translated),
            first_read: ticked("first_read", usual.first_read),
            settle: ticked("settle", usual.settle),
            matching: ticked("matching", usual.matching),
            align: align.map_or(usual.align, |(align, _)| *align),
        }
    }

    pub fn set_overlay(&mut self, overlay: Overlay) -> Result<()> {
        let align = ALIGNS.iter().find(|(align, _)| *align == overlay.align);
        let kept = json!({
            "text": overlay.text,
            "translated": overlay.translated,
            "first_read": overlay.first_read,
            "settle": overlay.settle,
            "matching": overlay.matching,
            "align": align.map(|(_, name)| name),
        });
        self.file.insert("overlay".into(), kept);
        self.write()
    }

    /// Where the subtitle was dragged to over a program's window.
    pub fn overlay_place(&self, program: &str) -> Option<SubtitlePlace> {
        let saved = self.section("overlays")?.get(&program.to_lowercase())?;
        let mut place = SubtitlePlace::deserialize(saved).ok()?;
        for share in [&mut place.left, &mut place.right, &mut place.edge] {
            *share = share.clamp(0.0, 1.0);
        }
        (place.left < place.right).then_some(place)
    }

    /// None: it lies where it does by itself.
    pub fn set_overlay_place(&mut self, program: &str, place: Option<SubtitlePlace>) -> Result<()> {
        let kept = self.section_mut("overlays");
        match place {
            Some(place) => kept.insert(program.to_lowercase(), json!(place)),
            None => kept.remove(&program.to_lowercase()),
        };
        self.write()
    }

    /// Where the bubble lies over a program's window: shares across and down.
    pub fn bubble_place(&self, program: &str) -> Option<[f64; 2]> {
        shares(self.section("bubbles")?.get(&program.to_lowercase())?)
    }

    pub fn set_bubble_place(&mut self, program: &str, place: [f64; 2]) -> Result<()> {
        self.section_mut("bubbles")
            .insert(program.to_lowercase(), json!(place));
        self.write()
    }

    /// The main window's left, top, width and height, as Windows gave them.
    pub fn window_place(&self) -> Option<[i32; 4]> {
        let written = self.file.get("window")?.as_array()?;
        let number = |value: &Value| value.as_i64().and_then(|it| i32::try_from(it).ok());
        let [left, top, width, height] = written.as_slice() else {
            return None;
        };
        let place = [number(left)?, number(top)?, number(width)?, number(height)?];
        (place[2] > 0 && place[3] > 0).then_some(place)
    }

    pub fn set_window_place(&mut self, place: [i32; 4]) -> Result<()> {
        self.file.insert("window".into(), json!(place));
        self.write()
    }

    fn section(&self, key: &str) -> Option<&Map<String, Value>> {
        self.file.get(key).and_then(Value::as_object)
    }

    fn section_mut(&mut self, key: &str) -> &mut Map<String, Value> {
        let value = self.file.entry(key).or_insert_with(|| json!({}));
        if !value.is_object() {
            *value = json!({});
        }
        match value {
            Value::Object(map) => map,
            _ => unreachable!("made an object above"),
        }
    }

    fn write(&mut self) -> Result<()> {
        // The Python app wants both of these to be there.
        self.section_mut("profiles");
        self.section_mut("videos");
        let failed = |error| file_error(&self.path, error);
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder).map_err(failed)?;
        }
        let partial = with_suffix(&self.path, ".partial");
        let text = format!("{:#}", Value::Object(self.file.clone()));
        let mut file = fs::File::create(&partial).map_err(failed)?;
        file.write_all(text.as_bytes()).map_err(failed)?;
        // A power cut must not lose the profiles.
        file.sync_all().map_err(failed)?;
        drop(file);
        fs::rename(&partial, &self.path).map_err(failed)
    }
}

fn shares(saved: &Value) -> Option<[f64; 2]> {
    let place: [f64; 2] = serde_json::from_value(saved.clone()).ok()?;
    Some(place.map(|share| share.clamp(0.0, 1.0)))
}

/// None if this is not a profiles file.
fn parse(bytes: &[u8]) -> Option<Map<String, Value>> {
    let Value::Object(file) = serde_json::from_slice(bytes).ok()? else {
        return None;
    };
    let profiles = file.get("profiles")?.as_object()?;
    file.get("videos")?.as_object()?;
    profiles
        .values()
        .all(|areas| areas_of(areas).is_some())
        .then_some(file)
}

/// Areas, each [x, y, width, height] or null.
fn areas_of(value: &Value) -> Option<Areas> {
    let mut areas: Areas = serde_json::from_value(value.clone()).ok()?;
    areas.truncate(MAX_AREAS);
    trim(&mut areas);
    Some(areas)
}

/// Areas off at the end are left out, down to the two that are always there.
fn trim(areas: &mut Areas) {
    while areas.len() > WRITTEN && areas.last() == Some(&None) {
        areas.pop();
    }
    if areas.len() < WRITTEN {
        areas.resize(WRITTEN, None);
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn file_error(path: &Path, error: std::io::Error) -> Error {
    Error::Profiles(path.display().to_string(), error.to_string())
}

/// The texts of a written list; what is not one is passed over.
fn strings(written: &Value) -> Vec<String> {
    let list = written.as_array().into_iter().flatten();
    list.filter_map(Value::as_str).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT: Region = [0.0, 0.78, 1.0, 0.16];
    const TOP: Region = [0.0, 0.0, 0.5, 0.2];

    /// A path in a fresh folder of its own.
    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("lumina-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder.join("profiles.json")
    }

    fn open(path: &Path) -> Profiles {
        Profiles::open(DEFAULT, path).unwrap()
    }

    #[test]
    fn reading_aloud_is_off_until_chosen_and_kept() {
        let path = scratch("speech");
        let mut store = open(&path);
        assert_eq!(store.speech(), Speech::default());
        assert!(!store.speech().on);
        let chosen = Speech {
            on: true,
            voice: "vf_mai_anh".into(),
            speeds: [("vf_mai_anh".to_string(), 1.25)].into(),
            volume: 0.5,
            ..Speech::default()
        };
        store.set_speech(&chosen).unwrap();
        assert_eq!(open(&path).speech(), chosen);
    }

    #[test]
    fn nonsense_about_reading_aloud_is_put_right() {
        let path = scratch("speech-bad");
        std::fs::write(
            &path,
            r#"{"profiles": {}, "videos": {}, "speech": {"on": "yes", "voice": 3, "speeds": {"vm_adam": 9, "vf_mai_anh": "fast"}, "volume": -1}}"#,
        )
        .unwrap();
        let read = open(&path).speech();
        assert_eq!(
            read,
            Speech {
                speeds: [("vm_adam".to_string(), 2.0)].into(),
                volume: 0.0,
                ..Speech::default()
            }
        );
    }

    #[test]
    fn only_the_default_profile_exists_at_first() {
        let store = open(&scratch("first"));
        assert_eq!(store.names(), [DEFAULT_NAME]);
        assert_eq!(store.areas(DEFAULT_NAME), [Some(DEFAULT), None]);
    }

    #[test]
    fn a_saved_profile_is_there_after_a_restart() {
        let path = scratch("saved");
        open(&path)
            .save("Crown", vec![Some(TOP), Some(DEFAULT)])
            .unwrap();
        open(&path).save("Áo", vec![None, Some(TOP)]).unwrap();
        let store = open(&path);
        assert_eq!(store.names(), [DEFAULT_NAME, "Crown", "Áo"]);
        assert_eq!(store.areas("Crown"), [Some(TOP), Some(DEFAULT)]);
        assert_eq!(store.areas("Áo"), [None, Some(TOP)]);
    }

    #[test]
    fn the_default_profile_and_empty_names_cannot_be_written() {
        let mut store = open(&scratch("names"));
        for name in ["", "   ", DEFAULT_NAME] {
            assert!(matches!(
                store.save(name, vec![Some(TOP), None]),
                Err(Error::ProfileName)
            ));
        }
        assert_eq!(store.areas(DEFAULT_NAME), [Some(DEFAULT), None]);
    }

    #[test]
    fn each_program_remembers_its_profile_until_that_is_deleted() {
        let path = scratch("programs");
        let mut store = open(&path);
        store.save("Crown", vec![Some(TOP), None]).unwrap();
        store.remember("ironcrown.exe", "Crown").unwrap();
        assert_eq!(open(&path).for_program("IRONCROWN.EXE"), "Crown");
        assert_eq!(store.for_program("other.exe"), DEFAULT_NAME);
        store.delete("Crown").unwrap();
        assert_eq!(store.for_program("ironcrown.exe"), DEFAULT_NAME);
        assert_eq!(open(&path).names(), [DEFAULT_NAME]);
    }

    #[test]
    fn what_the_python_app_wrote_is_kept() {
        let path = scratch("python");
        let written =
            r#"{"profiles": {"Old": [[0, 0, 0.5, 0.2], null]}, "videos": {"a.mp4": "Old"}}"#;
        fs::write(&path, written).unwrap();
        let mut store = open(&path);
        assert_eq!(store.areas("Old"), [Some(TOP), None]);
        store.save("New", vec![Some(TOP), None]).unwrap();
        let file: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(file["videos"]["a.mp4"], "Old");
        store.delete("Old").unwrap();
        let file: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(file["videos"], serde_json::json!({}));
    }

    #[test]
    fn a_damaged_file_is_set_aside_not_overwritten() {
        for damaged in [
            "{ half",
            r#"{"profiles": {"a": [[1, 2]]}, "videos": {}}"#,
            "[]",
        ] {
            let path = scratch("damaged");
            fs::write(&path, damaged).unwrap();
            let store = open(&path);
            assert_eq!(store.names(), [DEFAULT_NAME]);
            let aside = store.set_aside().unwrap();
            assert!(aside.ends_with("profiles.json.damaged"));
            assert_eq!(fs::read_to_string(aside).unwrap(), damaged);
        }
    }

    #[test]
    fn five_areas_are_kept_and_up_to_two_are_written_as_before() {
        let path = scratch("five");
        let mut store = open(&path);
        let five = vec![Some(TOP), None, Some(DEFAULT), None, Some(TOP)];
        store.save("Five", five.clone()).unwrap();
        store.save("One", vec![Some(TOP)]).unwrap();
        store
            .save("Trailing", vec![Some(TOP), None, None, None])
            .unwrap();
        let store = open(&path);
        assert_eq!(store.areas("Five"), five);
        assert_eq!(store.areas("One"), [Some(TOP), None]);
        let file: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(file["profiles"]["Trailing"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_sixth_area_is_not_saved() {
        let mut store = open(&scratch("sixth"));
        let six = vec![Some(TOP); MAX_AREAS + 1];
        assert!(matches!(store.save("Six", six), Err(Error::TooManyAreas)));
    }

    #[test]
    fn two_threads_read_until_one_is_chosen_and_that_is_kept() {
        let path = scratch("threads");
        let mut store = open(&path);
        assert_eq!(store.threads(), 2);
        store.set_threads(1).unwrap();
        assert_eq!(open(&path).threads(), 1);
        // No other number is offered.
        store.set_threads(7).unwrap();
        assert_eq!(open(&path).threads(), 2);
        fs::write(
            &path,
            r#"{"profiles": {}, "videos": {}, "threads": "many"}"#,
        )
        .unwrap();
        assert_eq!(open(&path).threads(), 2);
    }

    #[test]
    fn english_is_read_until_vietnamese_is_chosen_and_that_is_kept() {
        let path = scratch("language");
        let mut store = open(&path);
        assert_eq!(store.language(), Language::English);
        store.set_language(Language::Vietnamese).unwrap();
        assert_eq!(open(&path).language(), Language::Vietnamese);
        store.set_language(Language::English).unwrap();
        assert_eq!(open(&path).language(), Language::English);
    }

    #[test]
    fn only_the_text_is_ticked_at_first_and_the_ticks_are_kept() {
        let path = scratch("overlay");
        let mut store = open(&path);
        let first = store.overlay();
        assert!(first.text && !first.first_read && !first.settle && !first.matching);
        assert!(!first.translated, "translating is asked for");
        assert_eq!(first.align, Align::Centre);
        for align in [Align::Left, Align::Right, Align::Centre] {
            let chosen = Overlay {
                text: false,
                translated: true,
                first_read: true,
                settle: false,
                matching: true,
                align,
            };
            store.set_overlay(chosen).unwrap();
            assert_eq!(open(&path).overlay(), chosen);
        }
    }

    #[test]
    fn translating_is_asked_for_apart_from_showing_the_translation() {
        let path = scratch("translate");
        let mut store = open(&path);
        assert!(!store.translate());
        store.set_translate(true).unwrap();
        assert!(open(&path).translate());
        store.set_translate(false).unwrap();
        assert!(!open(&path).translate());
    }

    #[test]
    fn a_translation_ticked_by_an_earlier_version_is_still_translated() {
        let path = scratch("translate-earlier");
        fs::write(
            &path,
            r#"{"profiles": {}, "videos": {}, "overlay": {"translated": true}}"#,
        )
        .unwrap();
        let mut store = open(&path);
        assert!(store.translate());
        // No longer shown, it is still translated.
        let mut overlay = store.overlay();
        overlay.translated = false;
        store.set_overlay(overlay).unwrap();
        assert!(open(&path).translate());
    }

    #[test]
    fn the_main_windows_place_and_size_are_kept() {
        let path = scratch("window");
        let mut store = open(&path);
        assert_eq!(store.window_place(), None);
        store.set_window_place([-1200, 40, 440, 680]).unwrap();
        assert_eq!(open(&path).window_place(), Some([-1200, 40, 440, 680]));
        // Nonsense is as if there were none.
        for written in ["[1, 2, 0, 5]", "[1, 2, 3]", "7", "[1, 2, 3, 99999999999]"] {
            let file = format!(r#"{{"profiles": {{}}, "videos": {{}}, "window": {written}}}"#);
            fs::write(&path, file).unwrap();
            assert_eq!(open(&path).window_place(), None, "{written}");
        }
    }

    #[test]
    fn each_profile_keeps_its_own_speaking_style() {
        let path = scratch("style");
        let mut store = open(&path);
        assert_eq!(store.style(DEFAULT_NAME), "neutral");
        store.save("game", vec![Some(DEFAULT)]).unwrap();
        store.set_style(DEFAULT_NAME, "formal").unwrap();
        store.set_style("game", "epic").unwrap();
        assert_eq!(open(&path).style(DEFAULT_NAME), "formal");
        assert_eq!(open(&path).style("game"), "epic");
        // A profile made again under the same name starts as the usual one.
        store.delete("game").unwrap();
        store.save("game", vec![Some(DEFAULT)]).unwrap();
        assert_eq!(open(&path).style("game"), "neutral");
    }

    #[test]
    fn each_profile_keeps_its_own_names_and_a_new_one_has_none() {
        let path = scratch("names");
        let mut store = open(&path);
        assert_eq!(store.names_of(DEFAULT_NAME), Names::default());
        let mut names = Names::default();
        names.add("Aldren");
        names.block("Dusk");
        names.keep = false;
        store.save("game", vec![Some(DEFAULT)]).unwrap();
        store.set_names("game", &names).unwrap();
        assert_eq!(open(&path).names_of("game"), names);
        assert_eq!(open(&path).names_of(DEFAULT_NAME), Names::default());
        store.delete("game").unwrap();
        store.save("game", vec![Some(DEFAULT)]).unwrap();
        assert_eq!(open(&path).names_of("game"), Names::default());
    }

    #[test]
    fn the_fillers_left_out_are_kept_and_there_are_some_at_first() {
        let path = scratch("fillers");
        let mut store = open(&path);
        let mut speech = store.speech();
        assert!(speech.skip_fillers);
        assert!(speech.fillers.iter().any(|filler| filler == "hm"));
        assert!(speech.fillers.iter().any(|filler| filler == "\u{1eeb}m"));
        speech.skip_fillers = false;
        speech.fillers = vec!["uh".into()];
        store.set_speech(&speech).unwrap();
        assert_eq!(open(&path).speech(), speech);
    }

    #[test]
    fn lowering_the_game_is_off_at_first_and_kept_within_its_range() {
        let path = scratch("duck");
        let mut store = open(&path);
        let mut speech = store.speech();
        assert!(!speech.duck);
        assert_eq!(speech.duck_level, 0.3);
        speech.duck = true;
        speech.duck_level = 0.5;
        store.set_speech(&speech).unwrap();
        assert_eq!(open(&path).speech(), speech);
        speech.duck_level = 0.0;
        store.set_speech(&speech).unwrap();
        assert_eq!(open(&path).speech().duck_level, 0.1);
    }

    #[test]
    fn what_is_to_be_put_back_is_kept_with_the_rest_until_cleared() {
        let path = scratch("lowered");
        let mut store = open(&path);
        assert_eq!(store.lowered(), None);
        let noted = json!({ "program": "game.exe" });
        store.set_threads(1).unwrap();
        store.set_lowered(Some(noted.clone())).unwrap();
        assert_eq!(open(&path).lowered(), Some(noted));
        assert_eq!(open(&path).threads(), 1);
        store.set_lowered(None).unwrap();
        assert_eq!(open(&path).lowered(), None);
    }

    #[test]
    fn nonsense_in_the_ticks_falls_back_to_how_it_is_at_first() {
        let path = scratch("overlay-bad");
        fs::write(
            &path,
            r#"{"profiles": {}, "videos": {}, "overlay": {"text": "yes", "settle": true, "align": 3}}"#,
        )
        .unwrap();
        let read = open(&path).overlay();
        assert!(read.text && read.settle);
        assert_eq!(read.align, Align::Centre);
        fs::write(
            &path,
            r#"{"profiles": {}, "videos": {}, "overlay": 7, "overlays": {"game.exe": [1, 2]}}"#,
        )
        .unwrap();
        assert_eq!(open(&path).overlay(), Overlay::default());
        assert_eq!(open(&path).overlay_place("game.exe"), None);
    }

    #[test]
    fn a_dragged_subtitle_is_kept_for_its_program_until_put_back() {
        let path = scratch("overlay-place");
        let mut store = open(&path);
        let place = SubtitlePlace {
            left: 0.25,
            right: 0.75,
            edge: 0.5,
            downward: true,
        };
        store.set_overlay_place("Game.exe", Some(place)).unwrap();
        assert_eq!(open(&path).overlay_place("GAME.EXE"), Some(place));
        assert_eq!(open(&path).overlay_place("other.exe"), None);
        let outside = SubtitlePlace {
            left: -1.0,
            right: 2.0,
            edge: 7.0,
            downward: false,
        };
        store.set_overlay_place("game.exe", Some(outside)).unwrap();
        let read = open(&path).overlay_place("game.exe").unwrap();
        assert_eq!((read.left, read.right, read.edge), (0.0, 1.0, 1.0));
        let backwards = SubtitlePlace {
            left: 0.8,
            right: 0.2,
            ..place
        };
        store
            .set_overlay_place("game.exe", Some(backwards))
            .unwrap();
        assert_eq!(open(&path).overlay_place("game.exe"), None);
        store.set_overlay_place("game.exe", None).unwrap();
        assert_eq!(open(&path).overlay_place("game.exe"), None);
    }

    #[test]
    fn the_bubble_of_each_program_is_where_it_was_left() {
        let path = scratch("bubble");
        let mut store = open(&path);
        assert_eq!(store.bubble_place("ironcrown.exe"), None);
        store
            .set_bubble_place("IronCrown.exe", [0.5, 0.25])
            .unwrap();
        store.set_bubble_place("other.exe", [2.0, -1.0]).unwrap();
        let again = open(&path);
        assert_eq!(again.bubble_place("IRONCROWN.EXE"), Some([0.5, 0.25]));
        // A share outside the window is brought back into it.
        assert_eq!(again.bubble_place("other.exe"), Some([1.0, 0.0]));
        assert_eq!(again.set_aside(), None);
    }

    #[test]
    fn a_newer_version_is_looked_for_until_told_not_to() {
        let path = scratch("updates");
        let mut store = open(&path);
        assert!(store.check_updates());
        store.set_check_updates(false).unwrap();
        assert!(!open(&path).check_updates());
    }

    #[test]
    fn pre_releases_are_taken_only_by_one_who_asked_for_them() {
        let path = scratch("beta");
        assert!(!open(&path).beta_updates());
        // The two sections a file must have not to be taken for a damaged one.
        let written = r#"{"profiles": {}, "videos": {}, "beta_updates": true}"#;
        fs::write(&path, written).unwrap();
        let mut store = open(&path);
        assert!(store.beta_updates());
        // The app's own writing keeps the line.
        store.set_check_updates(false).unwrap();
        assert!(open(&path).beta_updates());
        store.set_beta_updates(false).unwrap();
        assert!(!open(&path).beta_updates());
    }
}
