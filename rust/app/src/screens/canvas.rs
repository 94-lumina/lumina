//! The window's picture with the areas on it; dragging draws one.

use iced::{
    mouse,
    widget::{
        canvas::{self, Canvas, Event, Frame, Geometry},
        container, image, stack, text,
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
        return container(text("Chưa có ảnh chụp cửa sổ.").color(style::MUTED))
            .center_x(Fill)
            .padding(40)
            .style(style::frame)
            .into();
    };
    // The picture sets the size: as wide as there is room, in its own shape.
    let drawn = Canvas::new(Boxes { areas, chosen })
        .width(Fill)
        .height(Fill);
    container(stack![image(picture.handle.clone()).width(Fill), drawn])
        .id(PICTURE)
        .into()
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

/// The border of `area` as filled bars. A stroked path reaches past the bounds the
/// renderer repaints by, which leaves ghosts of old borders on screen.
fn bars(area: Rectangle, dashed: bool) -> Vec<Rectangle> {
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
    let mut bars = Vec::new();
    for (start, length, level) in sides {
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
    }
    bars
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
            for bar in bars(Rectangle::new(at, size), dashed) {
                frame.fill_rectangle(bar.position(), bar.size(), style::area(index));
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
