//! The engine keeps memory for every size of picture it has searched and gives none of it
//! back, so the models are loaded anew when the sizes read have changed.

use super::{
    reader::{Line, TextReader},
    Quad,
};
use crate::{image::Bgr, language::Language, Result};

/// A reader that is dropped and loaded anew once it has seen more sizes than are in use.
pub struct Renewing<R, F> {
    reader: Option<R>,
    load: F,
    /// The sizes of picture the reader has been given.
    sizes: Vec<(usize, usize)>,
    /// How many sizes can be in use at once: one for each area.
    kept: usize,
    outdated: Box<dyn FnMut() -> bool>,
    /// Of the reader loaded last.
    language: Language,
}

impl<R: TextReader, F: FnMut() -> Result<R>> Renewing<R, F> {
    /// `reader` is one that `load` made.
    pub fn new(reader: R, kept: usize, load: F) -> Self {
        Self {
            language: reader.language(),
            reader: Some(reader),
            load,
            sizes: Vec::new(),
            kept,
            outdated: Box::new(|| false),
        }
    }
}

impl<R, F> Renewing<R, F> {
    /// Also loads anew at the next read once `outdated` says so.
    pub fn when(mut self, outdated: impl FnMut() -> bool + 'static) -> Self {
        self.outdated = Box::new(outdated);
        self
    }
}

impl<R: TextReader, F: FnMut() -> Result<R>> TextReader for Renewing<R, F> {
    fn read(&mut self, image: &Bgr, keep: Option<&dyn Fn(&Quad) -> bool>) -> Result<Vec<Line>> {
        let size = (image.width, image.height);
        let full = !self.sizes.contains(&size) && self.sizes.len() >= self.kept;
        if (self.outdated)() || full {
            // Before the new one is loaded, so that memory never holds two.
            self.reader = None;
            self.sizes.clear();
        }
        if !self.sizes.contains(&size) {
            self.sizes.push(size);
        }
        let reader = match &mut self.reader {
            Some(reader) => reader,
            empty => empty.insert((self.load)()?),
        };
        self.language = reader.language();
        reader.read(image, keep)
    }

    fn language(&self) -> Language {
        self.language
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Notes when it is loaded, asked and dropped.
    struct Noted<'a>(usize, &'a RefCell<Vec<String>>);

    impl TextReader for Noted<'_> {
        fn read(&mut self, image: &Bgr, _: Option<&dyn Fn(&Quad) -> bool>) -> Result<Vec<Line>> {
            let said = format!("read {} by {}", image.width, self.0);
            self.1.borrow_mut().push(said);
            Ok(Vec::new())
        }
    }

    impl Drop for Noted<'_> {
        fn drop(&mut self) {
            self.1.borrow_mut().push(format!("drop {}", self.0));
        }
    }

    /// What happens when pictures of these widths are read, with room for `kept` sizes.
    fn history(kept: usize, widths: &[usize]) -> Vec<String> {
        let said = RefCell::new(Vec::new());
        let mut made = 0;
        let mut reader = Renewing::new(Noted(0, &said), kept, || {
            made += 1;
            said.borrow_mut().push(format!("load {made}"));
            Ok(Noted(made, &said))
        });
        for &width in widths {
            reader.read(&Bgr::filled(width, 40, 0), None).unwrap();
        }
        let seen = said.borrow().clone();
        seen
    }

    #[test]
    fn the_sizes_in_use_are_read_by_one_reader() {
        assert_eq!(
            history(2, &[100, 200, 100, 200]),
            [
                "read 100 by 0",
                "read 200 by 0",
                "read 100 by 0",
                "read 200 by 0"
            ]
        );
    }

    /// The old one goes first, so that memory never holds two.
    #[test]
    fn a_size_beyond_them_drops_the_reader_and_loads_another() {
        assert_eq!(
            history(2, &[100, 200, 300, 100, 300]),
            [
                "read 100 by 0",
                "read 200 by 0",
                "drop 0",
                "load 1",
                "read 300 by 1",
                "read 100 by 1",
                "read 300 by 1",
            ]
        );
    }

    #[test]
    fn a_reader_said_to_be_outdated_is_loaded_anew_at_the_next_read() {
        let said = RefCell::new(Vec::new());
        let outdated = std::rc::Rc::new(std::cell::Cell::new(false));
        let asked = outdated.clone();
        let mut reader = Renewing::new(Noted(0, &said), 2, || Ok(Noted(1, &said)))
            .when(move || asked.replace(false));
        let picture = Bgr::filled(100, 40, 0);
        reader.read(&picture, None).unwrap();
        outdated.set(true);
        reader.read(&picture, None).unwrap();
        reader.read(&picture, None).unwrap();
        assert_eq!(
            *said.borrow(),
            ["read 100 by 0", "drop 0", "read 100 by 1", "read 100 by 1"]
        );
    }

    #[test]
    fn a_load_that_failed_is_tried_at_the_next_read() {
        let said = RefCell::new(Vec::new());
        let mut tries = 0;
        let mut reader = Renewing::new(Noted(0, &said), 1, || {
            tries += 1;
            if tries == 1 {
                Err(crate::Error::Engine("no".into()))
            } else {
                Ok(Noted(tries, &said))
            }
        });
        let picture = |width| Bgr::filled(width, 40, 0);
        reader.read(&picture(100), None).unwrap();
        assert!(reader.read(&picture(200), None).is_err());
        reader.read(&picture(200), None).unwrap();
        assert_eq!(*said.borrow(), ["read 100 by 0", "drop 0", "read 200 by 2"]);
    }
}
