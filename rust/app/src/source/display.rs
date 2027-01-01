//! What is known of how the watched window is shown, which can only be seen while it is in
//! front.

#[derive(Default)]
pub struct Display {
    window: Option<isize>,
    full_screen: bool,
}

impl Display {
    /// Takes in a look at `window`; true if what is known of it changed.
    pub fn saw(&mut self, window: isize, full_screen: Option<bool>) -> bool {
        let other = self.window != Some(window);
        if other {
            *self = Self {
                window: Some(window),
                full_screen: false,
            };
        }
        let changed = full_screen.is_some_and(|seen| seen != self.full_screen);
        if let Some(seen) = full_screen {
            self.full_screen = seen;
        }
        other || changed
    }

    pub fn full_screen(&self, window: isize) -> bool {
        self.window == Some(window) && self.full_screen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_remembered_while_nothing_is_seen() {
        let mut display = Display::default();
        assert!(!display.full_screen(1));
        assert!(display.saw(1, Some(true)));
        assert!(!display.saw(1, None));
        assert!(!display.saw(1, Some(true)));
        assert!(display.full_screen(1));
        assert!(display.saw(1, Some(false)));
        assert!(!display.full_screen(1));
    }

    #[test]
    fn another_window_starts_from_nothing() {
        let mut display = Display::default();
        display.saw(1, Some(true));
        assert!(!display.full_screen(2));
        assert!(display.saw(2, None));
        assert!(!display.full_screen(1));
    }
}
