//! Which profile and areas are in use, as the user and the watched program set them.

use std::path::Path;

use lumina_core::language::Language;
use lumina_core::names::Names;
use lumina_core::{
    profiles::{Areas, Overlay, Profiles, Speech, SubtitlePlace, DEFAULT_NAME},
    regions::{Region, MAX_AREAS},
    Error,
};

/// The area of the default profile.
const DEFAULT_REGION: Region = [0.10, 0.855, 0.80, 0.075];

/// Errors are texts for the user.
pub type Result<T> = std::result::Result<T, String>;

pub struct Session {
    store: Profiles,
    profile: String,
    areas: Areas,
    /// The file name of the watched window's program, if Windows told it.
    program: Option<String>,
    /// The bubble's place over a program without a name, for this run only.
    unnamed_bubble: Option<[f64; 2]>,
    unnamed_overlay: Option<SubtitlePlace>,
}

fn said(error: Error) -> String {
    match error {
        Error::ProfileName => "Hãy đặt một tên khác tên mặc định và không để trống.".into(),
        Error::TooManyAreas => format!("Nhiều nhất {MAX_AREAS} vùng."),
        other => other.to_string(),
    }
}

impl Session {
    pub fn open(path: &Path) -> Result<Self> {
        let store = Profiles::open(DEFAULT_REGION, path).map_err(said)?;
        let areas = store.areas(DEFAULT_NAME);
        Ok(Self {
            store,
            profile: DEFAULT_NAME.into(),
            areas,
            program: None,
            unnamed_bubble: None,
            unnamed_overlay: None,
        })
    }

    /// Where a damaged profiles file went.
    pub fn set_aside(&self) -> Option<&Path> {
        self.store.set_aside()
    }

    pub fn profile(&self) -> &str {
        &self.profile
    }

    pub fn names(&self) -> Vec<String> {
        self.store.names().into_iter().map(String::from).collect()
    }

    pub fn areas(&self) -> &Areas {
        &self.areas
    }

    pub fn overlay(&self) -> Overlay {
        self.store.overlay()
    }

    pub fn set_overlay(&mut self, overlay: Overlay) -> Result<()> {
        self.store.set_overlay(overlay).map_err(said)
    }

    pub fn window_place(&self) -> Option<[i32; 4]> {
        self.store.window_place()
    }

    pub fn set_window_place(&mut self, place: [i32; 4]) -> Result<()> {
        self.store.set_window_place(place).map_err(said)
    }

    pub fn translate(&self) -> bool {
        self.store.translate()
    }

    pub fn set_translate(&mut self, translate: bool) -> Result<()> {
        self.store.set_translate(translate).map_err(said)
    }

    /// How the translation speaks with this profile.
    pub fn style(&self) -> String {
        let kept = self.store.style(&self.profile);
        let known = lumina_translate::STYLES.contains(&kept);
        let style = if known {
            kept
        } else {
            lumina_translate::STYLES[0]
        };
        style.to_string()
    }

    pub fn set_style(&mut self, style: &str) -> Result<()> {
        self.store.set_style(&self.profile, style).map_err(said)
    }

    /// The names of this profile's game.
    pub fn names_kept(&self) -> Names {
        self.store.names_of(&self.profile)
    }

    pub fn set_names_kept(&mut self, names: &Names) -> Result<()> {
        self.store.set_names(&self.profile, names).map_err(said)
    }

    pub fn lowered(&self) -> Option<lumina_duck::Value> {
        self.store.lowered()
    }

    pub fn set_lowered(&mut self, noted: Option<lumina_duck::Value>) -> Result<()> {
        self.store.set_lowered(noted).map_err(said)
    }

    pub fn speech(&self) -> Speech {
        self.store.speech()
    }

    pub fn set_speech(&mut self, speech: &Speech) -> Result<()> {
        self.store.set_speech(speech).map_err(said)
    }

    /// Where the subtitle was dragged to over the watched program's window.
    pub fn video_volume(&self) -> f32 {
        self.store.video_volume()
    }

    pub fn set_video_volume(&mut self, volume: f32) -> Result<()> {
        self.store.set_video_volume(volume).map_err(said)
    }

    pub fn overlay_place(&self) -> Option<SubtitlePlace> {
        match &self.program {
            Some(program) => self.store.overlay_place(program),
            None => self.unnamed_overlay,
        }
    }

    /// None: it lies where it does by itself.
    pub fn set_overlay_place(&mut self, place: Option<SubtitlePlace>) -> Result<()> {
        match &self.program {
            Some(program) => self.store.set_overlay_place(program, place).map_err(said),
            None => {
                self.unnamed_overlay = place;
                Ok(())
            }
        }
    }

    pub fn language(&self) -> Language {
        self.store.language()
    }

    pub fn set_language(&mut self, language: Language) -> Result<()> {
        self.store.set_language(language).map_err(said)
    }

    pub fn check_updates(&self) -> bool {
        self.store.check_updates()
    }

    pub fn beta_updates(&self) -> bool {
        self.store.beta_updates()
    }

    pub fn set_beta_updates(&mut self, beta: bool) -> Result<()> {
        self.store.set_beta_updates(beta).map_err(said)
    }

    pub fn set_check_updates(&mut self, check: bool) -> Result<()> {
        self.store.set_check_updates(check).map_err(said)
    }

    pub fn threads(&self) -> usize {
        self.store.threads()
    }

    pub fn set_threads(&mut self, threads: usize) -> Result<()> {
        self.store.set_threads(threads).map_err(said)
    }

    /// A window is watched: its program's profile, or else what is in use stays.
    pub fn watch(&mut self, program: &str) {
        self.program = (!program.is_empty()).then(|| program.to_string());
        let remembered = self.store.for_program(program).to_string();
        if remembered != DEFAULT_NAME {
            self.areas = self.store.areas(&remembered);
            self.profile = remembered;
        }
    }

    /// Where the bubble was left over the watched program's window.
    pub fn bubble_place(&self) -> Option<[f64; 2]> {
        match &self.program {
            Some(program) => self.store.bubble_place(program),
            None => self.unnamed_bubble,
        }
    }

    pub fn set_bubble_place(&mut self, place: [f64; 2]) -> Result<()> {
        match &self.program {
            Some(program) => self.store.set_bubble_place(program, place).map_err(said),
            None => {
                self.unnamed_bubble = Some(place);
                Ok(())
            }
        }
    }

    /// Areas drawn by the user; a named profile follows them.
    pub fn set_areas(&mut self, areas: Areas) -> Result<()> {
        if areas.len() > MAX_AREAS {
            return Err(said(Error::TooManyAreas));
        }
        let fraction = |value: f64| (0.0..=1.0).contains(&value);
        let sound = areas.iter().flatten().all(|&[x, y, width, height]| {
            [x, y, width, height].into_iter().all(fraction) && width > 0.0 && height > 0.0
        });
        if !sound {
            return Err("Vùng quét không hợp lệ.".into());
        }
        self.areas = areas;
        if self.profile != DEFAULT_NAME {
            self.store
                .save(&self.profile, self.areas.clone())
                .map_err(said)?;
        }
        Ok(())
    }

    pub fn choose(&mut self, name: &str) -> Result<()> {
        if !self.store.names().contains(&name) {
            return Err(format!("Không có profile tên \"{name}\"."));
        }
        self.areas = self.store.areas(name);
        self.profile = name.to_string();
        self.remember()
    }

    /// A new profile holding the areas in use.
    pub fn create(&mut self, name: &str) -> Result<()> {
        let name = name.trim();
        if self.store.names().contains(&name) {
            return Err(format!("Đã có profile tên \"{name}\"."));
        }
        let style = self.style();
        self.store.save(name, self.areas.clone()).map_err(said)?;
        self.profile = name.to_string();
        self.set_style(&style)?;
        self.remember()
    }

    /// Deletes the profile in use; the default one cannot be.
    pub fn delete(&mut self) -> Result<()> {
        if self.profile == DEFAULT_NAME {
            return Ok(());
        }
        self.store.delete(&self.profile).map_err(said)?;
        self.choose(DEFAULT_NAME)
    }
}

impl Session {
    /// The watched program gets this profile next time.
    fn remember(&mut self) -> Result<()> {
        match &self.program {
            Some(program) => self.store.remember(program, &self.profile).map_err(said),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::*;

    const TOP: Region = [0.0, 0.0, 0.5, 0.2];

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("lumina-app-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder.join("profiles.json")
    }

    #[test]
    fn the_subtitle_stays_where_it_was_dragged_over_each_program() {
        let path = scratch("overlay");
        let place = SubtitlePlace {
            left: 0.1,
            right: 0.6,
            edge: 0.5,
            downward: true,
        };
        let mut session = Session::open(&path).unwrap();
        session.watch("ironcrown.exe");
        assert_eq!(session.overlay_place(), None);
        session.set_overlay_place(Some(place)).unwrap();
        let mut session = Session::open(&path).unwrap();
        session.watch("ironcrown.exe");
        assert_eq!(session.overlay_place(), Some(place));
        session.set_overlay_place(None).unwrap();
        assert_eq!(session.overlay_place(), None);
        // A program without a name: for this run only.
        session.watch("");
        session.set_overlay_place(Some(place)).unwrap();
        assert_eq!(session.overlay_place(), Some(place));
    }

    #[test]
    fn it_starts_with_the_default_profile_and_area() {
        let session = Session::open(&scratch("start")).unwrap();
        assert_eq!(session.profile(), DEFAULT_NAME);
        assert_eq!(*session.areas(), [Some(DEFAULT_REGION), None]);
    }

    #[test]
    fn a_new_profile_holds_the_areas_and_follows_later_drawing() {
        let path = scratch("follow");
        let mut session = Session::open(&path).unwrap();
        session.set_areas(vec![Some(TOP), None]).unwrap();
        session.create("  Crown ").unwrap();
        assert_eq!(session.profile(), "Crown");
        session
            .set_areas(vec![Some(TOP), Some(DEFAULT_REGION)])
            .unwrap();
        session.choose(DEFAULT_NAME).unwrap();
        assert_eq!(*session.areas(), [Some(DEFAULT_REGION), None]);
        session.choose("Crown").unwrap();
        assert_eq!(*session.areas(), [Some(TOP), Some(DEFAULT_REGION)]);
    }

    #[test]
    fn a_program_gets_its_profile_and_an_unknown_one_keeps_what_is_in_use() {
        let path = scratch("program");
        let mut session = Session::open(&path).unwrap();
        session.watch("ironcrown.exe");
        session.set_areas(vec![Some(TOP), None]).unwrap();
        session.create("Crown").unwrap();
        let mut session = Session::open(&path).unwrap();
        session.watch("IronCrown.exe");
        assert_eq!(session.profile(), "Crown");
        session.watch("other.exe");
        assert_eq!(session.profile(), "Crown");
        assert_eq!(*session.areas(), [Some(TOP), None]);
    }

    #[test]
    fn the_bubble_stays_where_it_was_left_for_each_program() {
        let path = scratch("bubble");
        let mut session = Session::open(&path).unwrap();
        // A program Windows does not name: nothing to remember it by.
        session.watch("");
        session.set_bubble_place([0.5, 0.5]).unwrap();
        assert_eq!(session.bubble_place(), Some([0.5, 0.5]));
        session.watch("ironcrown.exe");
        assert_eq!(session.bubble_place(), None);
        session.set_bubble_place([0.1, 0.9]).unwrap();
        let mut session = Session::open(&path).unwrap();
        session.watch("IronCrown.exe");
        assert_eq!(session.bubble_place(), Some([0.1, 0.9]));
    }

    #[test]
    fn names_are_checked_and_the_default_stays() {
        let mut session = Session::open(&scratch("names")).unwrap();
        session.create("A").unwrap();
        assert!(session.create("A").unwrap_err().contains("Đã có profile"));
        assert!(session.create("  ").is_err());
        assert!(session.create(DEFAULT_NAME).is_err());
        session.delete().unwrap();
        assert_eq!(session.names(), [DEFAULT_NAME]);
        session.delete().unwrap();
        assert_eq!(session.profile(), DEFAULT_NAME);
        assert!(session.choose("gone").is_err());
    }

    #[test]
    fn areas_that_make_no_sense_are_refused() {
        let mut session = Session::open(&scratch("areas")).unwrap();
        for bad in [
            vec![Some([0.0, 0.0, f64::NAN, 0.5])],
            vec![Some([0.0, 0.0, 0.0, 0.5])],
            vec![Some([-0.1, 0.0, 0.5, 0.5])],
            vec![Some(TOP); MAX_AREAS + 1],
        ] {
            assert!(session.set_areas(bad.clone()).is_err(), "{bad:?}");
        }
        assert_eq!(*session.areas(), [Some(DEFAULT_REGION), None]);
    }
}
