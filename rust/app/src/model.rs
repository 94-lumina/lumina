//! What the interface is told.

use crate::source::Source;
use iced::widget::image::Handle;
use lumina_core::language::Language;
use lumina_core::names::Names;
use lumina_core::{
    image::Bgr,
    profiles::{Areas, Overlay, Speech},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub id: isize,
    pub title: String,
    pub program: String,
}

impl std::fmt::Display for Listed {
    /// How a window is named in the list to choose from.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.title)
    }
}

/// Where the app is with a newer version of itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Update {
    /// Nothing to say.
    #[default]
    Idle,
    Checking,
    /// Asked for, and there is none.
    Latest,
    Available(String),
    /// So many percent fetched.
    Installing(u64),
    /// The newer version could not be taken.
    Failed(String),
    /// It could not be asked about.
    CheckFailed(String),
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// The models are loaded.
    pub ready: bool,
    pub source: Option<Source>,
    /// No bubble over such a game.
    pub full_screen: bool,
    pub paused: bool,
    /// The language of the subtitles to read.
    pub language: Language,
    /// Each model reads with this many.
    pub threads: usize,
    /// English subtitles are to be translated.
    pub translate: bool,
    /// What the subtitle over the game shows.
    pub overlay: Overlay,
    pub speech: Speech,
    /// How the translation speaks, for this profile.
    pub style: String,
    /// The names this profile's translation keeps.
    pub names: Names,
    pub profile: String,
    pub profiles: Vec<String>,
    pub areas: Areas,
    pub update: Update,
    /// This start is the first of a newer version.
    pub updated: bool,
    pub check_on_start: bool,
    /// Pre-releases are offered as updates too.
    pub beta_updates: bool,
    /// Only a package can be brought up to date.
    pub can_update: bool,
    /// The last thing that went wrong, for the user.
    pub error: Option<String>,
}

impl Snapshot {
    /// The window read, if the source is on the screen.
    pub fn window(&self) -> Option<&Listed> {
        self.source.as_ref().and_then(Source::window)
    }

    pub fn out_of_reach(&self) -> bool {
        self.source.as_ref().is_some_and(Source::out_of_reach)
    }

    /// English subtitles are translated.
    pub fn translating(&self) -> bool {
        self.language == Language::English && self.translate
    }

    /// There are Vietnamese lines, which the voice can read.
    pub fn reads_aloud(&self) -> bool {
        self.language == Language::Vietnamese || self.translating()
    }
}

/// The watched window's picture, for drawing areas on.
#[derive(Clone)]
pub struct Picture {
    /// Made once: the pixels are not copied again for each frame.
    pub handle: Handle,
    /// Of the picture, for its shape.
    pub width: u32,
    pub height: u32,
}

impl Picture {
    pub fn of(image: &Bgr) -> Self {
        let rgba: Vec<u8> = image
            .data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[b, g, r]| [r, g, b, 255])
            .collect();
        Self {
            handle: Handle::from_rgba(image.width as u32, image.height as u32, rgba),
            width: image.width as u32,
            height: image.height as u32,
        }
    }

    /// A black picture of that size.
    #[cfg(test)]
    pub fn sized(width: usize, height: usize) -> Self {
        Self::of(&Bgr {
            width,
            height,
            data: vec![0; width * height * 3],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_turns_blue_green_red_into_red_green_blue() {
        let image = Bgr {
            width: 2,
            height: 1,
            data: vec![10, 20, 30, 40, 50, 60],
        };
        let Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } = Picture::of(&image).handle
        else {
            panic!("not pixels");
        };
        assert_eq!((width, height), (2, 1));
        assert_eq!(pixels.as_ref(), [30, 20, 10, 255, 60, 50, 40, 255]);
    }
}
