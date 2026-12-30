//! What a sheet holds, as the other programs want it: lines each with a pen, and texts.

use perspectiva_construction::{Color, Layer, LineStyle};
use perspectiva_export::Sheet;
use perspectiva_geometry::Point2;
use std::collections::{BTreeMap, BTreeSet};

/// How a kind of line is drawn on white paper.
#[derive(Clone, Debug, PartialEq)]
pub struct Pen {
    /// Shown to people in the lists of styles.
    pub name: String,
    pub color: Color,
    /// Millimetres.
    pub width: f64,
    pub dash: Option<[f64; 2]>,
}

impl Pen {
    fn of(name: String, style: &LineStyle) -> Self {
        Self {
            name,
            color: on_white(style.color, style.opacity),
            width: f64::from(style.width),
            dash: style.dash.map(|d| d.map(f64::from)),
        }
    }

    pub fn hex(&self) -> String {
        hex(self.color)
    }
}

pub fn hex([r, g, b]: Color) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// These programs have no transparency for lines: a light line takes the colour it has on white.
fn on_white(color: Color, opacity: f32) -> Color {
    let o = opacity.clamp(0.0, 1.0);
    color.map(|v| (255.0 - (255.0 - f32::from(v)) * o).round() as u8)
}

/// Lines drawn with one pen.
pub struct Strokes {
    pub pen: Pen,
    pub lines: Vec<Vec<Point2>>,
}

/// Everything on the sheet, from the bottom up: the picture's frame first.
pub fn strokes(sheet: &Sheet) -> Vec<Strokes> {
    let f = &sheet.frame;
    let corners = [f.min, f.min.with_x(f.max.x), f.max, f.max.with_x(f.min.x), f.min];
    let mut all = vec![Strokes {
        pen: Pen {
            name: FRAME.into(),
            color: [120; 3],
            width: 0.18,
            dash: None,
        },
        lines: vec![corners.to_vec()],
    }];
    for (layer, style) in &sheet.layers {
        let lines = sheet.paths(*layer);
        if !lines.is_empty() {
            let pen = Pen::of(style_name(*layer), style);
            all.push(Strokes { pen, lines });
        }
    }
    for (line, style) in &sheet.freehand {
        let pen = Pen::of(String::new(), style);
        let same = |s: &&mut Strokes| {
            s.pen
                == Pen {
                    name: s.pen.name.clone(),
                    ..pen.clone()
                }
                && s.pen.name.starts_with(HAND)
        };
        match all.iter_mut().find(same) {
            Some(s) => s.lines.push(line.clone()),
            None => {
                let n = all.iter().filter(|s| s.pen.name.starts_with(HAND)).count() + 1;
                all.push(Strokes {
                    pen: Pen {
                        name: format!("{HAND} {n}"),
                        ..pen
                    },
                    lines: vec![line.clone()],
                });
            }
        }
    }
    for s in &mut all {
        s.lines = joined(std::mem::take(&mut s.lines));
    }
    all
}

/// The same ink in as few lines as it takes: those that meet at an end are drawn in one go, and one
/// drawn twice is drawn once. These programs count lines, not their points.
fn joined(lines: Vec<Vec<Point2>>) -> Vec<Vec<Point2>> {
    // To a hundred thousandth of a millimetre: ends calculated twice are the same.
    let place = |p: &Point2| (*p * 1e5).round().as_i64vec2().to_array();
    let mut known = BTreeSet::new();
    let mut lines: Vec<Vec<Point2>> = lines
        .into_iter()
        .filter(|l| {
            let mut way: Vec<_> = l.iter().map(place).collect();
            if way.first() > way.last() {
                way.reverse();
            }
            way.len() > 1 && known.insert(way)
        })
        .collect();
    let ends = |l: &[Point2]| [l.first(), l.last()].map(|p| p.map(place).unwrap_or_default());
    let mut around: BTreeMap<[i64; 2], Vec<usize>> = BTreeMap::new();
    for (i, l) in lines.iter().enumerate() {
        for e in ends(l) {
            around.entry(e).or_default().push(i);
        }
    }
    let mut out = Vec::new();
    // Where an odd number meet, a line begins or stops whatever is done; the others go through.
    let count = |l: &[Point2]| ends(l).map(|e| around.get(&e).map_or(0, |a| a.len() % 2));
    let odd: Vec<[usize; 2]> = lines.iter().map(|l| count(l)).collect();
    for pass in [true, false] {
        for i in 0..lines.len() {
            if pass && odd.get(i) == Some(&[0, 0]) {
                continue;
            }
            let Some(mut line) = lines.get_mut(i).map(std::mem::take).filter(|l| !l.is_empty()) else {
                continue;
            };
            if pass && odd.get(i).is_some_and(|o| o[0] == 0) {
                line.reverse();
            }
            loop {
                let end = line.last().map(place).unwrap_or_default();
                let free = |j: &&usize| lines.get(**j).is_some_and(|l| !l.is_empty());
                let next = around.get(&end).and_then(|all| all.iter().find(free)).copied();
                let Some(mut more) = next.and_then(|j| lines.get_mut(j)).map(std::mem::take) else {
                    break;
                };
                if ends(&more)[0] != end {
                    more.reverse();
                }
                line.extend(more.into_iter().skip(1));
            }
            out.push(line);
        }
    }
    out
}

/// Name of the style of the picture's frame: a drawing is found again by it.
pub const FRAME: &str = "PERSPECTIVA Cadre";
const HAND: &str = "PERSPECTIVA Crayon";

fn style_name(layer: Layer) -> String {
    format!("PERSPECTIVA {}", layer.name())
}

/// The colour a text has on white paper.
pub fn text_color(sheet: &Sheet, layer: Layer) -> Color {
    let style = sheet.layers.iter().find(|(l, _)| *l == layer);
    style.map_or([0; 3], |(_, s)| on_white(s.color, s.opacity))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Every step between two points, whichever way it is drawn.
    fn steps(lines: &[Vec<Point2>]) -> Vec<[[i64; 2]; 2]> {
        let at = |p: Point2| (p * 1e5).round().as_i64vec2().to_array();
        let one = |w: &[Point2]| {
            let (a, b) = (at(w[0]), at(w[1]));
            if a < b { [a, b] } else { [b, a] }
        };
        let mut all: Vec<_> = lines.iter().flat_map(|l| l.windows(2).map(one)).collect();
        all.sort_unstable();
        all
    }

    #[test]
    fn lines_that_meet_are_drawn_in_one_go() {
        let p = |x: f64, y: f64| Point2::new(x, y);
        // The edges of a cube as it is drawn: twelve lines, eight corners where three meet.
        let far = p(0.4, 0.3);
        let square = [p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)];
        let mut cube = Vec::new();
        for i in 0..4 {
            let j = (i + 1) % 4;
            cube.push(vec![square[i], square[j]]);
            cube.push(vec![square[j] + far, square[i] + far]);
            cube.push(vec![square[i], square[i] + far]);
        }
        let once = steps(&cube);
        // Drawn again, one the other way round.
        cube.push(vec![square[0], square[1]]);
        cube.push(vec![square[1], square[0]]);
        let lines = joined(cube);
        assert_eq!(steps(&lines), once, "the same ink, each line once");
        // No fewer are possible: each of the eight corners ends one.
        assert_eq!(lines.len(), 4);
        // One that goes round is one, and lines apart stay apart.
        let round = [[0, 1], [1, 2], [2, 3], [3, 0]].map(|[a, b]| vec![square[a], square[b]]);
        let mut all = round.to_vec();
        all.push(vec![p(5.0, 5.0), p(6.0, 5.0)]);
        assert_eq!(joined(all).iter().map(Vec::len).collect::<Vec<_>>(), [2, 5]);
    }
}
