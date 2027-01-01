//! Which of the main window, the bubble and the popup are up. No window is touched here:
//! each input answers with what to do, in order.

use lumina_overlay::geometry::Owner;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// The user asked to be in the game; `watching` if a game window is being read.
    Enter { watching: bool },
    /// The bubble was clicked.
    Clicked,
    /// The focus moved.
    Focus(Owner),
    /// The popup was closed by itself: Esc, or Windows asking it to close.
    Dismiss,
    /// The main window was asked for: tray, popup, a second start.
    Open,
    /// The watched window is gone.
    Gone,
    /// Another window was chosen to be read.
    Watching,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Over the watched window, replacing one there is.
    ShowBubble,
    DropBubble,
    CloseMain,
    /// Make the main window, or bring up the one there is.
    OpenMain,
    OpenPopup,
    ClosePopup,
    FocusGame,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Popup {
    #[default]
    Closed,
    /// Open, but it has not had the focus yet: the game still has it.
    Opening,
    Focused,
}

#[derive(Default)]
pub struct Mode {
    bubble: bool,
    popup: Popup,
}

impl Mode {
    pub fn step(&mut self, input: Input) -> Vec<Action> {
        use Action::*;
        if !self.bubble {
            return match input {
                Input::Enter { watching: true } => {
                    self.bubble = true;
                    // The focus before the window goes: it can only be handed on while we have it.
                    vec![ShowBubble, FocusGame, CloseMain]
                }
                Input::Open => vec![OpenMain],
                _ => Vec::new(),
            };
        }
        match (input, self.popup) {
            (Input::Clicked, Popup::Closed) => {
                self.popup = Popup::Opening;
                vec![OpenPopup]
            }
            (Input::Clicked | Input::Dismiss, Popup::Opening | Popup::Focused) => {
                self.popup = Popup::Closed;
                // The focus first: it can only be handed on while we have it.
                vec![FocusGame, ClosePopup]
            }
            (Input::Focus(Owner::App), Popup::Opening) => {
                self.popup = Popup::Focused;
                Vec::new()
            }
            (Input::Focus(Owner::Game | Owner::Other), Popup::Focused) => {
                self.popup = Popup::Closed;
                vec![ClosePopup]
            }
            (Input::Open | Input::Gone, popup) => {
                *self = Self::default();
                let mut actions = vec![DropBubble, OpenMain];
                if popup != Popup::Closed {
                    actions.insert(0, ClosePopup);
                }
                actions
            }
            (Input::Watching, _) => vec![ShowBubble],
            _ => Vec::new(),
        }
    }

    /// The bubble stands for the app.
    pub fn in_game(&self) -> bool {
        self.bubble
    }

    /// The bubble could not be made: the main window is all there is.
    pub fn without_bubble(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::{Action::*, Input::*, *};

    fn after(inputs: &[Input]) -> Mode {
        let mut mode = Mode::default();
        for &input in inputs {
            mode.step(input);
        }
        mode
    }

    const BUBBLE: Input = Enter { watching: true };
    const OPEN_POPUP: [Input; 3] = [BUBBLE, Clicked, Focus(Owner::App)];

    #[test]
    fn going_into_the_game_leaves_only_the_bubble() {
        let mut mode = Mode::default();
        assert_eq!(mode.step(Enter { watching: false }), []);
        assert!(!mode.in_game());
        // The game gets the focus while this app still has it to give.
        assert_eq!(mode.step(BUBBLE), [ShowBubble, FocusGame, CloseMain]);
        assert!(mode.in_game());
        assert_eq!(mode.step(BUBBLE), []);
    }

    #[test]
    fn with_the_main_window_up_there_is_no_popup() {
        let mut mode = Mode::default();
        for input in [Clicked, Focus(Owner::Game), Dismiss, Gone, Watching] {
            assert_eq!(mode.step(input), [], "{input:?}");
        }
        assert_eq!(mode.step(Open), [OpenMain]);
    }

    #[test]
    fn a_click_opens_the_popup_and_another_gives_the_game_the_focus_back() {
        let mut mode = after(&[BUBBLE]);
        assert_eq!(mode.step(Clicked), [OpenPopup]);
        assert_eq!(mode.step(Clicked), [FocusGame, ClosePopup]);
        assert_eq!(mode.step(Clicked), [OpenPopup]);
    }

    #[test]
    fn the_game_keeping_the_focus_does_not_close_an_opening_popup() {
        let mut mode = after(&[BUBBLE, Clicked]);
        assert_eq!(mode.step(Focus(Owner::Game)), []);
        assert_eq!(mode.step(Focus(Owner::App)), []);
        assert_eq!(mode.step(Focus(Owner::Game)), [ClosePopup]);
    }

    #[test]
    fn a_click_elsewhere_closes_the_popup_and_leaves_the_focus_there() {
        let mut mode = after(&OPEN_POPUP);
        assert_eq!(mode.step(Focus(Owner::Other)), [ClosePopup]);
        assert_eq!(mode.step(Focus(Owner::Game)), []);
    }

    #[test]
    fn dismissing_the_popup_returns_to_the_game() {
        let mut mode = after(&OPEN_POPUP);
        assert_eq!(mode.step(Dismiss), [FocusGame, ClosePopup]);
        assert_eq!(mode.step(Dismiss), []);
    }

    #[test]
    fn the_main_window_comes_back_when_asked_or_when_the_game_is_gone() {
        for input in [Open, Gone] {
            assert_eq!(after(&[BUBBLE]).step(input), [DropBubble, OpenMain]);
            let mut mode = after(&OPEN_POPUP);
            assert_eq!(mode.step(input), [ClosePopup, DropBubble, OpenMain]);
            assert_eq!(mode.step(Clicked), []);
        }
    }

    #[test]
    fn another_window_gets_the_bubble_and_the_popup_stays() {
        let mut mode = after(&OPEN_POPUP);
        assert_eq!(mode.step(Watching), [ShowBubble]);
        assert_eq!(mode.step(Dismiss), [FocusGame, ClosePopup]);
    }

    #[test]
    fn a_bubble_that_cannot_be_made_leaves_the_main_window_in_charge() {
        let mut mode = after(&[BUBBLE]);
        mode.without_bubble();
        assert_eq!(mode.step(Clicked), []);
        assert_eq!(mode.step(BUBBLE), [ShowBubble, FocusGame, CloseMain]);
    }
}
