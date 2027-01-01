//! Where the bubble and the popup go, and when the bubble shows. Screen pixels.

/// The bubble's side at 100% scaling.
pub const SIDE: i32 = 40;
/// A button held and moved no farther than this is a click.
pub const DRAG: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// The bubble's place: its share of the free space in the window, across and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub across: f64,
    pub down: f64,
}

impl Default for Place {
    /// The right edge, a quarter down.
    fn default() -> Self {
        Self {
            across: 1.0,
            down: 0.25,
        }
    }
}

/// Whose window has the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The program being read.
    Game,
    /// This app.
    App,
    Other,
}

/// The bubble's side on a window of `dpi` dots per inch.
pub fn side(dpi: u32) -> i32 {
    SIDE * dpi.max(96) as i32 / 96
}

/// The top left corner of a bubble of `side` in the window `frame`.
pub fn corner(frame: Rect, side: i32, place: Place) -> (i32, i32) {
    let along = |from: i32, to: i32, share: f64| {
        from + (share * f64::from((to - from - side).max(0))).round() as i32
    };
    (
        along(frame.left, frame.right, place.across),
        along(frame.top, frame.bottom, place.down),
    )
}

/// The place of a bubble of `side` dragged to the corner `at`.
pub fn place(frame: Rect, side: i32, at: (i32, i32)) -> Place {
    let share = |at: i32, from: i32, to: i32| {
        (f64::from(at - from) / f64::from((to - from - side).max(1))).clamp(0.0, 1.0)
    };
    Place {
        across: share(at.0, frame.left, frame.right),
        down: share(at.1, frame.top, frame.bottom),
    }
}

/// The side of the button that puts the subtitle back.
pub fn reset_side(dpi: u32) -> i32 {
    side(dpi) * 3 / 4
}

/// The subtitle is seen over the game in front; over this app only while it may be dragged,
/// which is while the popup is open: else the app in front is its main window.
pub fn subtitle_shown(focus: Owner, minimised: bool, exclusive: bool, popup: bool) -> bool {
    let wanted = focus == Owner::Game || popup && focus == Owner::App;
    wanted && !minimised && !exclusive
}

/// True if the pointer has moved far enough from where the button went down.
pub fn is_drag(from: (i32, i32), to: (i32, i32)) -> bool {
    (to.0 - from.0).abs() > DRAG || (to.1 - from.1).abs() > DRAG
}

/// The bubble shows over the game, and stays while this app has the focus. Never over a full
/// screen game, which a click on it would minimise.
pub fn shown(focus: Owner, minimised: bool, exclusive: bool) -> bool {
    !minimised && !exclusive && focus != Owner::Other
}

/// The corner of a popup of `size` beside `bubble`, on the screen area `screen`: left of the
/// bubble, or right of it where there is no room.
pub fn popup_corner(screen: Rect, bubble: Rect, size: (i32, i32)) -> (i32, i32) {
    let (width, height) = size;
    let gap = (bubble.right - bubble.left) / 4;
    let mut left = bubble.left - gap - width;
    if left < screen.left {
        left = bubble.right + gap;
    }
    // `max` before `min`: a popup larger than the screen starts at its top left corner.
    let left = left.min(screen.right - width).max(screen.left);
    let top = bubble.top.min(screen.bottom - height).max(screen.top);
    (left, top)
}

/// The corner of a popup of `size` at the top middle of the window `frame`, on the screen
/// area `screen`: out of the way of a subtitle while the areas are drawn.
pub fn top_corner(screen: Rect, frame: Rect, size: (i32, i32)) -> (i32, i32) {
    let (width, height) = size;
    let middle = frame.left + (frame.right - frame.left - width) / 2;
    (
        middle.min(screen.right - width).max(screen.left),
        frame.top.min(screen.bottom - height).max(screen.top),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Rect = Rect {
        left: 100,
        top: 50,
        right: 900,
        bottom: 650,
    };

    #[test]
    fn the_bubble_grows_with_the_scaling() {
        assert_eq!([side(96), side(144), side(192), side(0)], [40, 60, 80, 40]);
    }

    #[test]
    fn a_place_stays_inside_the_window_at_every_size_and_comes_back() {
        assert_eq!(corner(FRAME, 40, Place::default()), (860, 190));
        for frame in [
            FRAME,
            Rect {
                left: -1920,
                top: 0,
                right: -600,
                bottom: 300,
            },
        ] {
            for (across, down) in [(0.0, 0.0), (1.0, 1.0), (0.3, 0.7)] {
                let (x, y) = corner(frame, 60, Place { across, down });
                assert!(x >= frame.left && x + 60 <= frame.right, "{x}");
                assert!(y >= frame.top && y + 60 <= frame.bottom, "{y}");
                let back = place(frame, 60, (x, y));
                assert!((back.across - across).abs() < 0.01 && (back.down - down).abs() < 0.01);
            }
        }
    }

    #[test]
    fn dragged_past_an_edge_it_stays_on_that_edge() {
        let out = place(FRAME, 40, (5000, -5000));
        assert_eq!(
            out,
            Place {
                across: 1.0,
                down: 0.0
            }
        );
        // A window smaller than the bubble.
        let tiny = Rect {
            left: 0,
            top: 0,
            right: 20,
            bottom: 20,
        };
        let out = place(tiny, 40, (0, 0));
        assert_eq!(corner(tiny, 40, out), (0, 0));
    }

    #[test]
    fn a_short_movement_is_a_click() {
        assert!(!is_drag((10, 10), (14, 6)));
        assert!(is_drag((10, 10), (15, 10)) && is_drag((10, 10), (10, 5)));
    }

    #[test]
    fn it_shows_over_the_game_and_this_app_only() {
        assert!(shown(Owner::Game, false, false) && shown(Owner::App, false, false));
        assert!(!shown(Owner::Other, false, false));
        assert!(!shown(Owner::Game, true, false) && !shown(Owner::App, true, false));
    }

    /// A click on it would minimise the game.
    #[test]
    fn it_does_not_show_over_a_full_screen_game() {
        assert!(!shown(Owner::Game, false, true));
    }

    #[test]
    fn the_subtitle_is_over_the_game_and_over_this_app_only_with_the_popup() {
        assert!(subtitle_shown(Owner::Game, false, false, false));
        assert!(subtitle_shown(Owner::App, false, false, true));
        // Over the main window it would only hide what is under it.
        assert!(!subtitle_shown(Owner::App, false, false, false));
        assert!(!subtitle_shown(Owner::Other, false, false, true));
        assert!(!subtitle_shown(Owner::Game, true, false, true));
        assert!(!subtitle_shown(Owner::Game, false, true, true));
    }

    #[test]
    fn a_popup_is_beside_the_bubble_and_on_the_screen() {
        let screen = Rect {
            left: 0,
            top: 0,
            right: 1000,
            bottom: 700,
        };
        let bubble = |left, top| Rect {
            left,
            top,
            right: left + 40,
            bottom: top + 40,
        };
        // Left of the bubble, level with it.
        assert_eq!(
            popup_corner(screen, bubble(900, 100), (400, 500)),
            (490, 100)
        );
        // No room on the left: on the right.
        assert_eq!(popup_corner(screen, bubble(20, 100), (400, 500)), (70, 100));
        // Low down: moved up to fit.
        assert_eq!(
            popup_corner(screen, bubble(900, 650), (400, 500)),
            (490, 200)
        );
        // Higher than the screen: from its top.
        assert_eq!(popup_corner(screen, bubble(900, 100), (400, 900)), (490, 0));
    }

    #[test]
    fn the_small_popup_goes_to_the_top_middle_of_the_window_and_stays_on_screen() {
        let screen = Rect {
            left: 0,
            top: 0,
            right: 1000,
            bottom: 700,
        };
        assert_eq!(top_corner(screen, FRAME, (400, 300)), (300, 50));
        // A window half off the screen.
        let off = Rect {
            left: 800,
            top: -40,
            right: 1600,
            bottom: 500,
        };
        assert_eq!(top_corner(screen, off, (400, 300)), (600, 0));
    }
}
