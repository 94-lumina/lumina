//! Arranging the detector's boxes into lines.

use super::Quad;

/// Word boxes on one row closer than this, in line heights, are one line.
const WORD_GAP: f32 = 1.0;

/// (left, top, right, bottom) around the corners of a box.
pub fn extent(quad: &Quad) -> [f32; 4] {
    let mut found = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for &[x, y] in quad {
        found = [
            found[0].min(x),
            found[1].min(y),
            found[2].max(x),
            found[3].max(y),
        ];
    }
    found
}

/// Top line first, and left to right within a line.
pub fn reading_order(mut boxes: Vec<Quad>) -> Vec<Quad> {
    let middle = |quad: &Quad| quad.iter().map(|p| p[1]).sum::<f32>() / 4.0;
    boxes.sort_by(|a, b| middle(a).total_cmp(&middle(b)));
    let mut lines: Vec<Vec<Quad>> = Vec::new();
    for quad in boxes {
        let [_, top, _, bottom] = extent(&quad);
        match lines.last_mut() {
            Some(line)
                if line
                    .last()
                    .is_some_and(|last| middle(&quad) - middle(last) < (bottom - top) * 0.6) =>
            {
                line.push(quad);
            }
            _ => lines.push(vec![quad]),
        }
    }
    for line in &mut lines {
        line.sort_by(|a, b| extent(a)[0].total_cmp(&extent(b)[0]));
    }
    lines.concat()
}

/// Boxes with the words of one line joined: large text is often boxed word by word.
pub fn join_words(mut boxes: Vec<Quad>) -> Vec<Quad> {
    boxes.sort_by(|a, b| extent(a)[0].total_cmp(&extent(b)[0]));
    // The extent of each row and, while it has a single box, that box.
    let mut rows: Vec<([f32; 4], Option<Quad>)> = Vec::new();
    for quad in boxes {
        let [left, top, right, bottom] = extent(&quad);
        let row = rows.iter_mut().find(|(row, _)| {
            let height = (bottom - top).min(row[3] - row[1]);
            let shared = bottom.min(row[3]) - top.max(row[1]);
            shared > 0.5 * height && left - row[2] < WORD_GAP * height
        });
        match row {
            Some((row, single)) => {
                *row = [
                    row[0],
                    top.min(row[1]),
                    right.max(row[2]),
                    bottom.max(row[3]),
                ];
                *single = None;
            }
            None => rows.push(([left, top, right, bottom], Some(quad))),
        }
    }
    rows.into_iter()
        .map(|([left, top, right, bottom], single)| {
            single.unwrap_or([[left, top], [right, top], [right, bottom], [left, bottom]])
        })
        .collect()
}

/// The box longer by `margin` line heights at both ends, within a picture of `width`.
pub fn widen(quad: &Quad, margin: f32, width: usize) -> Quad {
    let mut out = *quad;
    let along = [quad[1][0] - quad[0][0], quad[1][1] - quad[0][1]];
    let height = (quad[3][0] - quad[0][0]).hypot(quad[3][1] - quad[0][1]);
    let factor = margin * height / along[0].hypot(along[1]).max(1e-6);
    let step = [along[0] * factor, along[1] * factor];
    for (index, sign) in [(0, -1.0), (3, -1.0), (1, 1.0), (2, 1.0)] {
        out[index][0] += sign * step[0];
        out[index][1] += sign * step[1];
    }
    for point in &mut out {
        point[0] = point[0].clamp(0.0, width as f32 - 1.0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(left: f32, top: f32, right: f32, bottom: f32) -> Quad {
        [[left, top], [right, top], [right, bottom], [left, bottom]]
    }

    #[test]
    fn boxes_are_read_line_by_line_then_left_to_right() {
        let at = |x: f32, y: f32| quad(x, y, x + 80.0, y + 30.0);
        // The right half of the first line sits a little higher than the left half.
        let ordered = reading_order(vec![at(200.0, 10.0), at(20.0, 16.0), at(100.0, 60.0)]);
        let corners: Vec<[f32; 2]> = ordered.iter().map(|b| b[0]).collect();
        assert_eq!(corners, [[20.0, 16.0], [200.0, 10.0], [100.0, 60.0]]);
    }

    #[test]
    fn words_boxed_one_by_one_are_one_line() {
        let words = [
            quad(10.0, 100.0, 80.0, 140.0),
            quad(95.0, 102.0, 230.0, 141.0),
            quad(250.0, 99.0, 300.0, 139.0),
        ];
        let other_row = quad(10.0, 160.0, 120.0, 200.0);
        let far_away = quad(500.0, 100.0, 600.0, 140.0);
        let joined = join_words(vec![words[1], far_away, words[2], other_row, words[0]]);
        let mut extents: Vec<[f32; 4]> = joined.iter().map(extent).collect();
        extents.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(
            extents,
            [
                [10.0, 99.0, 300.0, 141.0],
                [10.0, 160.0, 120.0, 200.0],
                [500.0, 100.0, 600.0, 140.0]
            ]
        );
    }

    #[test]
    fn a_box_is_widened_along_the_line_and_stays_in_the_picture() {
        let tight = quad(10.0, 20.0, 210.0, 60.0);
        assert_eq!(widen(&tight, 0.25, 215), quad(0.0, 20.0, 214.0, 60.0));
        assert_eq!(widen(&tight, 0.25, 1000), quad(0.0, 20.0, 220.0, 60.0));
    }
}
