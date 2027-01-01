//! The window's picture with the areas on it; dragging draws one.

use iced::{
    mouse,
    widget::{
        canvas::{self, Canvas, Event, Frame, Geometry},
        container, image, responsive, stack, text,
    },
    Element, Fill, Point, Rectangle, Renderer, Size, Theme,
};
use lumina_core::profiles::Areas;

use crate::{
    model::Picture,
    style,
    view::{format::dragged, Message},
};

pub(super) const PICTURE: &str = "picture";

pub fn view<'a>(
    picture: Option<&'a Picture>,
    areas: &'a Areas,
    chosen: usize,
) -> Element<'a, Message> {
    let Some(picture) = picture else {
        let note = container(text("Chưa có ảnh chụp cửa sổ.").color(style::MUTED))
            .center_x(Fill)
            .padding(40)
            .style(style::frame);
        return container(note).height(Fill).into();
    };
    // As large as the room left allows, in its own shape: nothing is pushed off the screen.
    responsive(move |room| {
        let size = fitted(room, picture);
        let shown = image(picture.handle.clone()).width(Fill).height(Fill);
        let drawn = Canvas::new(Boxes { areas, chosen })
            .width(Fill)
            .height(Fill);
        let boxed = container(stack![shown, drawn])
            .id(PICTURE)
            .width(size.width)
            .height(size.height);
        container(boxed).center(Fill).into()
    })
    .into()
}

/// The largest size of the picture's shape within `room`.
fn fitted(room: Size, picture: &Picture) -> Size {
    let (width, height) = (picture.width.max(1) as f32, picture.height.max(1) as f32);
    let scale = (room.width / width).min(room.height / height).max(0.0);
    Size::new(width * scale, height * scale)
}

struct Boxes<'a> {
    areas: &'a Areas,
    /// Which area a drag draws; the line being dragged has its colour.
    chosen: usize,
}

/// Where the held button went down.
#[derive(Default)]
struct Drag(Option<Point>);

/// The pointer within the picture's corner and size.
fn within(cursor: mouse::Cursor, bounds: Rectangle) -> Option<Point> {
    cursor
        .position()
        .map(|at| Point::new(at.x - bounds.x, at.y - bounds.y))
}

const LINE: f32 = 2.0;
const DASH: f32 = 6.0;
const GAP: f32 = 4.0;

/// The border of `area` as filled bars, side by side. A stroked path reaches past the bounds the
/// renderer repaints by, which leaves ghosts of old borders on screen.
fn bars(area: Rectangle, dashed: bool) -> [Vec<Rectangle>; 4] {
    let half = LINE / 2.0;
    let (left, top) = (area.x - half, area.y - half);
    let (width, height) = (area.width + LINE, (area.height - LINE).max(0.0));
    let across = |y| (Point::new(left, y), width, true);
    let down = |x| (Point::new(x, area.y + half), height, false);
    let sides = [
        across(top),
        across(top + area.height),
        down(left),
        down(left + area.width),
    ];
    sides.map(|(start, length, level)| {
        let mut bars = Vec::new();
        let (piece, step) = if dashed {
            (DASH, DASH + GAP)
        } else {
            (length, length.max(1.0))
        };
        let mut at = 0.0;
        while at < length {
            let long = piece.min(length - at);
            bars.push(if level {
                Rectangle::new(Point::new(start.x + at, start.y), Size::new(long, LINE))
            } else {
                Rectangle::new(Point::new(start.x, start.y + at), Size::new(LINE, long))
            });
            at += step;
        }
        bars
    })
}

impl canvas::Program<Message> for Boxes<'_> {
    type State = Drag;

    fn update(
        &self,
        drag: &mut Drag,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let Event::Mouse(event) = event else {
            return None;
        };
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                drag.0 = cursor.position_in(bounds);
                drag.0.map(|_| canvas::Action::capture())
            }
            mouse::Event::CursorMoved { .. } => drag.0.map(|_| canvas::Action::request_redraw()),
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                let from = drag.0.take()?;
                let to = within(cursor, bounds)?;
                let size = (bounds.width, bounds.height);
                Some(match dragged((from.x, from.y), (to.x, to.y), size) {
                    Some(region) => canvas::Action::publish(Message::Drawn(region)),
                    None => canvas::Action::request_redraw(),
                })
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        drag: &Drag,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let mut outline = |at: Point, size: Size, index: usize, dashed: bool| {
            // One piece a side: the renderer repaints each changed piece on its own.
            for side in bars(Rectangle::new(at, size), dashed) {
                if side.is_empty() {
                    continue;
                }
                let path = canvas::Path::new(|path| {
                    for bar in &side {
                        path.rectangle(bar.position(), bar.size());
                    }
                });
                frame.fill(&path, style::area(index));
            }
        };
        for (index, region) in self.areas.iter().enumerate() {
            let Some([left, top, width, height]) = region.map(|region| region.map(|v| v as f32))
            else {
                continue;
            };
            outline(
                Point::new(left * bounds.width, top * bounds.height),
                Size::new(width * bounds.width, height * bounds.height),
                index,
                false,
            );
        }
        if let (Some(from), Some(to)) = (drag.0, within(cursor, bounds)) {
            let to = Point::new(
                to.x.clamp(0.0, bounds.width),
                to.y.clamp(0.0, bounds.height),
            );
            outline(
                Point::new(from.x.min(to.x), from.y.min(to.y)),
                Size::new((from.x - to.x).abs(), (from.y - to.y).abs()),
                self.chosen,
                true,
            );
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _: &Drag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use iced::{widget::canvas::Program, Font, Pixels};
    use iced_tiny_skia::geometry::Geometry as Drawn;

    use super::*;

    /// Bars drawn as one piece must stay as sharp as drawn one by one: a smoothed edge reaches
    /// past the bounds the renderer repaints by.
    #[test]
    fn a_side_in_one_piece_paints_what_its_bars_paint_alone() {
        let renderer = Renderer::new(Font::DEFAULT, Pixels(16.0));
        let size = Size::new(400.0, 300.0);
        let area = Rectangle::new(Point::new(20.4, 30.7), Size::new(301.3, 150.6));
        let painted = |one_piece: bool| {
            let mut frame = Frame::new(&renderer, size);
            for side in bars(area, true) {
                if one_piece {
                    let path = canvas::Path::new(|path| {
                        for bar in &side {
                            path.rectangle(bar.position(), bar.size());
                        }
                    });
                    frame.fill(&path, style::area(0));
                } else {
                    for bar in &side {
                        frame.fill_rectangle(bar.position(), bar.size(), style::area(0));
                    }
                }
            }
            let Drawn::Live { primitives, .. } = frame.into_geometry() else {
                panic!("not drawn now");
            };
            let mut pixels = tiny_skia::Pixmap::new(400, 300).unwrap();
            let still = tiny_skia::Transform::identity();
            for primitive in primitives {
                let iced_tiny_skia::Primitive::Fill { path, paint, rule } = primitive else {
                    panic!("not filled");
                };
                pixels.fill_path(&path, &paint, rule, still, None);
            }
            pixels.take()
        };
        assert!(painted(true) == painted(false));
    }

    /// The renderer repaints each piece that changed on its own, at a cost for each: a dashed
    /// border of hundreds of pieces crossing another made a drag crawl.
    #[test]
    fn a_border_is_drawn_as_one_piece_a_side_however_long() {
        let areas = vec![Some([0.05, 0.05, 0.60, 0.60]), None];
        let boxes = Boxes {
            areas: &areas,
            chosen: 0,
        };
        let renderer = Renderer::new(Font::DEFAULT, Pixels(16.0));
        let bounds = Rectangle::with_size(Size::new(1600.0, 900.0));
        let drawn = boxes.draw(
            &Drag(Some(Point::new(1200.0, 700.0))),
            &renderer,
            &style::theme(),
            bounds,
            mouse::Cursor::Available(Point::new(400.0, 200.0)),
        );
        let [Drawn::Live { primitives, .. }] = drawn.as_slice() else {
            panic!("{drawn:?}");
        };
        // Four sides of the area and four of the dashed border being dragged.
        assert_eq!(primitives.len(), 8);
    }

    /// The renderer repaints what moved by the bounds it is told: paint outside them
    /// stays on screen as a ghost of the old border.
    #[test]
    fn borders_are_painted_within_the_bounds_the_renderer_repaints() {
        let areas = vec![Some([0.10, 0.50, 0.50, 0.25]), None];
        let boxes = Boxes {
            areas: &areas,
            chosen: 1,
        };
        let renderer = Renderer::new(Font::DEFAULT, Pixels(16.0));
        let bounds = Rectangle::with_size(Size::new(400.0, 300.0));
        // A second border is being dragged.
        let drawn = boxes.draw(
            &Drag(Some(Point::new(20.0, 20.0))),
            &renderer,
            &style::theme(),
            bounds,
            mouse::Cursor::Available(Point::new(300.0, 120.0)),
        );
        let [Drawn::Live { primitives, .. }] = drawn.as_slice() else {
            panic!("{drawn:?}");
        };
        let mut painted = 0;
        for primitive in primitives {
            let mut pixels = tiny_skia::Pixmap::new(400, 300).unwrap();
            let still = tiny_skia::Transform::identity();
            match primitive {
                iced_tiny_skia::Primitive::Fill { path, paint, rule } => {
                    pixels.fill_path(path, paint, *rule, still, None);
                }
                iced_tiny_skia::Primitive::Stroke {
                    path,
                    paint,
                    stroke,
                } => pixels.stroke_path(path, paint, stroke, still, None),
            }
            let told = primitive.visible_bounds();
            for (i, pixel) in pixels.pixels().iter().enumerate() {
                if pixel.alpha() > 0 {
                    let at = Point::new((i % 400) as f32 + 0.5, (i / 400) as f32 + 0.5);
                    assert!(told.contains(at), "{at:?} is painted outside {told:?}");
                    painted += 1;
                }
            }
        }
        assert!(painted > 500, "{painted}");
    }
}
