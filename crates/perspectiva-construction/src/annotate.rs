//! What a person adds to a drawing: dimensions, texts, strokes and rubbings-out.

use crate::build::Builder;
use crate::station::metres;
use crate::{Drawing, Freehand, Layer, LineStyle, Mark, Place};
use perspectiva_geometry::{DVec2, Point2, Point3, Rect2, Vector3, clip_linear, trig};
use perspectiva_projection::Projector;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

/// A length measured in space and written on the drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Dimension {
    /// The view it is drawn in; empty for all.
    #[serde(default)]
    pub view: String,
    /// Ends of what is measured, metres in space.
    pub a: [f64; 3],
    pub b: [f64; 3],
    /// From what is measured to the line of the dimension, metres in space.
    pub offset: [f64; 3],
    /// Written instead of the length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// A text written on a view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Note {
    /// The view it is written on; empty for all.
    #[serde(default)]
    pub view: String,
    /// Where it starts: picture millimetres from the principal point, on a picture 36 mm wide; y up.
    pub at: [f64; 2],
    pub text: String,
    /// Height of its letters, millimetres on paper.
    pub height: f64,
    /// A point it is joined to by a line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leader: Option<[f64; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RetouchKind {
    Stroke(LineStyle),
    /// Rubs out what is within `radius` picture millimetres of the stroke.
    Eraser {
        radius: f64,
        /// Leaves the model, its shadows and what was written.
        #[serde(default)]
        construction_only: bool,
    },
}

/// A stroke made by hand on a view, in the order they were made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Retouch {
    #[serde(default)]
    pub view: String,
    /// Picture millimetres from the principal point; y up.
    pub points: Vec<[f64; 2]>,
    /// Width at each point, millimetres on paper, for a stroke made by a pen that tells how hard it
    /// presses. Empty: that of its style everywhere.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub widths: Vec<f32>,
    pub kind: RetouchKind,
}

/// How much wider a piece of a stroke may be than the one before without it being seen as a step.
const WIDENING: f64 = 1.08;

/// A stroke as lines of one width each. A line seen through, or dashed, keeps the width of its style:
/// its pieces would show where they meet.
pub fn by_width(points: &[Point2], widths: &[f32], style: LineStyle) -> Vec<(Vec<Point2>, LineStyle)> {
    let plain = style.opacity < 1.0 || style.dash.is_some() || widths.iter().any(|w| *w <= 0.0);
    if plain || widths.len() != points.len() || points.len() < 2 {
        return vec![(points.to_vec(), style)];
    }
    let mut out: Vec<(Vec<Point2>, LineStyle)> = Vec::new();
    let step = WIDENING.ln();
    let mut last = None;
    for (p, w) in points.windows(2).zip(widths.windows(2)) {
        let [a, b] = [w[0], w[1]].map(|w| f64::from(w).ln() / step);
        let pieces = (b - a).abs().ceil().max(1.0);
        for i in 0..pieces as usize {
            let at = |i: usize| p[0].lerp(p[1], i as f64 / pieces);
            let rank = (a + (b - a) * (i as f64 + 0.5) / pieces).round();
            match out.last_mut().filter(|_| last == Some(rank)) {
                Some((points, _)) => points.push(at(i + 1)),
                None => {
                    let width = WIDENING.powf(rank) as f32;
                    out.push((vec![at(i), at(i + 1)], LineStyle { width, ..style }));
                }
            }
            last = Some(rank);
        }
    }
    out
}

/// A place for the line of a dimension that keeps it clear of what it measures: under or over a level
/// line, beside an upright.
pub fn natural_offset(a: Point3, b: Point3, projector: &Projector) -> Vector3 {
    let middle = (a + b) / 2.0;
    let reach = 1.3 * projector.depth(middle).max(projector.near()) / projector.focal();
    let d = b - a;
    if d.truncate().length() < 0.2 * d.length() {
        let right = projector.basis().right;
        let window = projector.window();
        let outside = |v: Vector3| projector.project(middle + v).is_none_or(|p| !window.contains(p));
        let away = match projector.project(middle) {
            Some(p) if p.x < window.center().x => -right,
            _ => right,
        };
        return if outside(away * 2.0 * reach) {
            -away * reach
        } else {
            away * reach
        };
    }
    if middle.z < projector.eye().z {
        -Vector3::Z * reach
    } else {
        Vector3::Z * reach
    }
}

impl Builder<'_> {
    pub fn dimension(&mut self, d: &Dimension, rank: usize) {
        let own = Some(rank);
        let [a, b, offset] = [d.a, d.b, d.offset].map(Vector3::from_array);
        let (from, to) = (a + offset, b + offset);
        self.segment(Layer::Dimensions, from, to, own);
        for p in [a, b] {
            self.segment(Layer::Dimensions, p + offset * 0.15, p + offset * 1.2, own);
        }
        let Some([p, q]) = self.projector.project_segment(from, to) else {
            return;
        };
        let Some(way) = (q - p).try_normalize() else {
            return;
        };
        let (s, c) = trig::sin_cos(FRAC_PI_4);
        let tick = DVec2::new(c, s).rotate(way) * 0.35;
        for end in [from, to] {
            if let Some(e) = self.projector.project(end).filter(|e| self.window.contains(*e)) {
                self.line(Layer::Dimensions, [e - tick, e + tick], own);
            }
        }
        // The middle in space, which is not that of the image.
        let middle = self.projector.project((from + to) / 2.0);
        if let Some(m) = middle.filter(|m| self.window.contains(*m)) {
            // Never upside down.
            let mut angle = trig::atan2(way.y, way.x);
            if angle > FRAC_PI_2 + 1e-9 {
                angle -= PI;
            } else if angle <= -FRAC_PI_2 + 1e-9 {
                angle += PI;
            }
            let text = d.text.clone().unwrap_or_else(|| metres((b - a).length()));
            self.mark(Layer::Dimensions, m, text, Place::Along(angle));
            if let Some(m) = self.marks.last_mut() {
                m.object = own;
            }
        }
    }

    pub fn note(&mut self, n: &Note, rank: usize) {
        let at = Point2::from_array(n.at);
        if let Some(p) = n.leader {
            self.line(Layer::Notes, [at, Point2::from_array(p)], Some(rank));
        }
        self.marks.push(Mark {
            layer: Layer::Notes,
            at,
            label: n.text.clone(),
            place: Place::Free,
            height: n.height,
            object: Some(rank),
        });
    }
}

/// The part of a segment within `radius` of another: what a round rubber covers is convex, so it is
/// one interval, that of its two ends and of its middle taken together.
fn covered([a, b]: [Point2; 2], [p, q]: [Point2; 2], radius: f64) -> Option<[f64; 2]> {
    let (low, high) = (p.min(q) - radius, p.max(q) + radius);
    if a.max(b).cmplt(low).any() || a.min(b).cmpgt(high).any() {
        return None;
    }
    let d = b - a;
    let disc = |c: Point2| {
        let m = a - c;
        let (k, half, rest) = (d.length_squared(), m.dot(d), m.length_squared() - radius * radius);
        if k < 1e-18 {
            return (rest <= 0.0).then_some([0.0, 1.0]);
        }
        let root = half * half - k * rest;
        if root < 0.0 {
            return None;
        }
        let ends = [(-half - root.sqrt()) / k, (-half + root.sqrt()) / k];
        (ends[1] >= 0.0 && ends[0] <= 1.0).then_some([ends[0].max(0.0), ends[1].min(1.0)])
    };
    let band = || {
        let length = (q - p).length();
        let way = (q - p).try_normalize()?;
        let (u, v) = ((a - p).dot(way), (b - p).dot(way));
        let (x, y) = (way.perp_dot(a - p), way.perp_dot(b - p));
        [
            (u, v),
            (length - u, length - v),
            (radius - x, radius - y),
            (radius + x, radius + y),
        ]
        .iter()
        .try_fold([0.0, 1.0], |r, (f, g)| clip_linear(r, *f, *g))
    };
    [disc(p), disc(q), band()]
        .into_iter()
        .flatten()
        .reduce(|r, s| [r[0].min(s[0]), r[1].max(s[1])])
}

/// What is left of a segment once rubbed out along a stroke.
fn rubbed(s: [Point2; 2], stroke: &[[Point2; 2]], radius: f64) -> Vec<[Point2; 2]> {
    let mut gone: Vec<[f64; 2]> = stroke.iter().filter_map(|t| covered(s, *t, radius)).collect();
    if gone.is_empty() {
        return vec![s];
    }
    gone.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out = Vec::new();
    let mut at = 0.0;
    let mut keep = |from: f64, to: f64| {
        if to - from > 1e-9 {
            out.push([s[0].lerp(s[1], from), s[0].lerp(s[1], to)]);
        }
    };
    for [t0, t1] in gone {
        keep(at, t0);
        at = f64::max(at, t1);
    }
    keep(at, 1.0);
    out
}

impl Drawing {
    /// Adds and rubs out by hand, in order.
    pub fn retouch(&mut self, retouches: &[Retouch]) {
        for (rank, r) in retouches.iter().enumerate() {
            let points: Vec<Point2> = r.points.iter().map(|p| Point2::from_array(*p)).collect();
            let (radius, construction_only) = match r.kind {
                RetouchKind::Stroke(style) => {
                    let pieces = by_width(&points, &r.widths, style).into_iter();
                    let pieces = pieces.map(|(points, style)| Freehand { points, style, rank });
                    self.freehand.extend(pieces);
                    continue;
                }
                RetouchKind::Eraser {
                    radius,
                    construction_only,
                } => (radius, construction_only),
            };
            let stroke: Vec<[Point2; 2]> = match points[..] {
                [p] => vec![[p, p]],
                _ => points.windows(2).map(|w| [w[0], w[1]]).collect(),
            };
            let touched = |l: Layer| !construction_only || l.group().is_construction();
            // Most lines are nowhere near the stroke.
            let Some(first) = points.first() else { continue };
            let area = Rect2 {
                min: *first,
                max: *first,
            };
            let area = points.iter().fold(area, |r, p| r.including(*p)).grown(radius);
            let away =
                |l: &crate::Line| l.a.max(l.b).cmplt(area.min).any() || l.a.min(l.b).cmpgt(area.max).any();
            let lines = std::mem::take(&mut self.lines);
            for l in lines {
                if !touched(l.layer) || away(&l) {
                    self.lines.push(l);
                    continue;
                }
                let left = rubbed([l.a, l.b], &stroke, radius).into_iter();
                self.lines.extend(left.map(|[a, b]| crate::Line { a, b, ..l }));
            }
            let covers = |p: Point2| stroke.iter().any(|t| covered([p, p], *t, radius).is_some());
            self.marks.retain(|m| !touched(m.layer) || !covers(m.at));
            if construction_only {
                continue;
            }
            for f in std::mem::take(&mut self.freehand) {
                let mut piece: Vec<Point2> = Vec::new();
                for w in f.points.windows(2) {
                    for [a, b] in rubbed([w[0], w[1]], &stroke, radius) {
                        if piece.last() != Some(&a) {
                            if piece.len() > 1 {
                                let points = std::mem::take(&mut piece);
                                self.freehand.push(Freehand { points, ..f });
                            }
                            piece = vec![a];
                        }
                        piece.push(b);
                    }
                }
                if piece.len() > 1 {
                    self.freehand.push(Freehand { points: piece, ..f });
                }
            }
        }
    }
}
