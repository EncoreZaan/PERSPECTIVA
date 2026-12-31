//! The sketch students put in the corner of the sheet before anything else: a small plan cut in cells
//! with their diagonals, the observer on their sight line, what stands there with its height, and the
//! wall faced beside it with the heights. Both are drawn to scale from the model.

use crate::build::Builder;
use crate::squares::{Cells, across_cells, between, cuts};
use crate::station::arc;
use crate::{Layer, Line, Mark, Named, Place};
use perspectiva_geometry::{DVec2, Point2, Point3, QuickSet, Rect2, UprightBox};
use perspectiva_projection::Projector;
use perspectiva_scene::{Category, Object, Plan, Scene};
use std::collections::BTreeSet;
use std::f64::consts::PI;

// Lengths of the sketch, in 36ths of the width of the picture: millimetres on a usual one.
/// Height of its letters.
const LETTER: f64 = 0.42;
/// What a letter takes in width, on average, for its height: a little more than it does.
const ADVANCE: f64 = 0.78;
const WIDEST: f64 = 10.0;
const HIGHEST: f64 = 7.0;
/// Around the plan, for lines to run over its outline and the observer to stand out of it.
const AROUND: f64 = 1.3;
/// How far cells and diagonals run over the outline, as strokes of a hand do.
const OVER: f64 = 0.35;
const EYE: f64 = 0.24;
const MOST_NAMES: usize = 7;
const LONGEST_NAME: usize = 22;

/// Metres from a wall within which something is part of it.
const OF_WALL: f64 = 0.35;
/// The same behind the front of a building, whose eaves stand out from its walls.
const OF_FRONT: f64 = 1.5;

/// The sketch, its lower left corner at the origin.
pub(crate) struct Sketch {
    pub size: DVec2,
    pub lines: Vec<Line>,
    pub marks: Vec<Mark>,
}

/// `250`, as heights are written on a sketch.
fn centimetres(length: f64) -> String {
    format!("{:.0}", length * 100.0)
}

/// `6 m`, `4,25 m`.
fn short(length: f64) -> String {
    let text = format!("{length:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text} m").replace('.', ",")
}

fn width(text: &str) -> f64 {
    text.chars().count() as f64 * LETTER * ADVANCE
}

/// The model seen from above, turned by quarters for the sight to go up the sheet.
struct Above {
    centre: DVec2,
    right: DVec2,
    up: DVec2,
    /// Of the volume, along `right` and `up`, metres.
    size: DVec2,
    /// Whether the side of the volume along `right` goes the same way.
    onward: bool,
}

impl Above {
    fn new(volume: &UprightBox, projector: &Projector) -> Self {
        let sight = projector.basis().right.truncate().perp();
        let [x, y, _] = volume.axes().map(|a| a.truncate());
        let mut up = y;
        for way in [x, -y, -x] {
            if way.dot(sight) > up.dot(sight) + 1e-9 {
                up = way;
            }
        }
        let straight = up.dot(y).abs() > 0.5;
        let size = volume.size.truncate();
        Self {
            centre: volume.center().truncate(),
            right: -up.perp(),
            up,
            size: if straight { size } else { size.perp().abs() },
            onward: (x + y).dot(-up.perp()) > 0.0,
        }
    }

    /// From the middle of the volume, metres along `right` and `up`.
    fn way(&self, d: DVec2) -> DVec2 {
        DVec2::new(d.dot(self.right), d.dot(self.up))
    }

    fn at(&self, p: Point3) -> DVec2 {
        self.way(p.truncate() - self.centre)
    }
}

impl Sketch {
    /// `seen` leaves out the objects that are not in it.
    pub fn new(
        projector: &Projector,
        scene: &Scene,
        plan: &Plan,
        cells: Cells,
        named: &[Named],
        seen: Option<&BTreeSet<usize>>,
    ) -> Self {
        let told = |rank: &usize| seen.is_none_or(|s| s.contains(rank));
        let named = named.iter().filter(|n| told(&n.0));
        let mut s = Self {
            size: DVec2::ZERO,
            lines: Vec::new(),
            marks: Vec::new(),
        };
        let volume = &scene.volume;
        let above = Above::new(volume, projector);
        let k = (DVec2::new(WIDEST, HIGHEST) / above.size).min_element();
        let sides = [above.size.x, above.size.y].map(short);

        // Under the plan: a line of text, then room for the observer.
        let foot = 2.0 * LETTER + AROUND;
        let left = (width(&sides[1]) + OVER + 0.5).max(AROUND);
        let min = Point2::new(left, foot);
        let outline = Rect2 {
            min,
            max: min + above.size * k,
        };
        let at = |p: Point3| outline.center() + above.at(p) * k;

        // Straight ways through the model run a little out of the volume: thresholds, thick walls.
        let shown = outline.grown((OF_WALL * k).min(AROUND * 0.7));
        for [a, b] in plan.cut.iter().chain(&plan.below) {
            if let Some([a, b]) = shown.clip_segment([at(*a), at(*b)]) {
                s.line(Layer::Sketch, a, b);
            }
        }
        s.ring(&outline);
        s.cells(volume.size.truncate(), cells.side, |c| {
            at(volume.point(c.extend(0.0)))
        });

        // Written over the outline, clear of the sight line.
        let y = outline.max.y + 0.5;
        let crossed = s.observer(projector, &above, &outline, k, y + LETTER / 2.0);
        let end = outline.min.x + width(&sides[0]) + 0.4;
        let x = match crossed {
            Some(x) if (outline.min.x - 0.6..=end).contains(&x) => x + 0.6,
            _ => outline.min.x,
        };
        s.write(Point2::new(x, y), &sides[0]);
        let middle = outline.center().y - LETTER / 2.0;
        s.write(
            Point2::new(outline.min.x - OVER - 0.3 - width(&sides[1]), middle),
            &sides[1],
        );
        let head = if scene.interior { "HSP" } else { "H" };
        let head = format!("{head} : {}", centimetres(volume.size.z));
        s.write(Point2::new(0.0, 0.3), &head);

        let top = outline.max.y + AROUND;
        let names = s.names(scene, named, &outline, &at, top);
        s.heights(
            projector,
            scene,
            &above,
            cells,
            (Point2::new(names + 0.5, foot), k),
            told,
        );
        s.size.y = s.size.y.max(top);

        s.grow(projector.window().size().x / 36.0);
        s
    }

    fn grow(&mut self, by: f64) {
        for l in &mut self.lines {
            (l.a, l.b) = (l.a * by, l.b * by);
        }
        for m in &mut self.marks {
            (m.at, m.height) = (m.at * by, m.height * by);
        }
        self.size *= by;
    }

    fn line(&mut self, layer: Layer, a: Point2, b: Point2) {
        if a.distance(b) > 1e-6 {
            self.lines.push(Line {
                layer,
                a,
                b,
                object: None,
            });
        }
    }

    fn ring(&mut self, r: &Rect2) {
        let corners = [r.min, r.min.with_x(r.max.x), r.max, r.max.with_x(r.min.x)];
        for i in 0..4 {
            self.line(Layer::Sketch, corners[i], corners[(i + 1) % 4]);
        }
    }

    fn write(&mut self, at: Point2, text: &str) {
        self.size.x = self.size.x.max(at.x + width(text));
        self.marks.push(Mark {
            layer: Layer::Sketch,
            at,
            label: text.into(),
            place: Place::Free,
            height: LETTER,
            object: None,
        });
    }

    /// The squares of a face and their diagonals, drawn a little over its outline. `at` places a point
    /// of the face.
    fn cells(&mut self, face: DVec2, side: f64, at: impl Fn(DVec2) -> Point2) {
        let diagonals = across_cells(face, side).into_iter().flatten();
        for s in between(face, side).into_iter().chain(diagonals) {
            let [a, b] = s.map(&at);
            let over = (b - a).normalize_or_zero() * OVER;
            self.line(Layer::SketchGuides, a - over, b + over);
        }
    }

    /// A circle for the eye and an arrow for the sight. Too far to be in the sketch, the eye is brought
    /// along its sight to the edge, and its distance is written. Gives where the arrow crosses `level`.
    fn observer(
        &mut self,
        projector: &Projector,
        above: &Above,
        outline: &Rect2,
        k: f64,
        level: f64,
    ) -> Option<f64> {
        let eye = outline.center() + above.at(projector.eye()) * k;
        let sight = above.way(projector.basis().forward.truncate()).try_normalize();
        let edge = outline.grown(AROUND - EYE - 0.1);
        let (at, label) = if edge.contains(eye) {
            (eye, "O".to_owned())
        } else {
            let far = eye + sight? * (eye.distance(outline.center()) + outline.size().length());
            let [met, _] = outline.clip_segment([eye, far])?;
            let [at, _] = edge.clip_segment([eye, far])?;
            (
                at,
                format!("O à {}", short((eye.distance(met) / k * 10.0).round() / 10.0)),
            )
        };
        for w in arc(at, at + Point2::X * EYE, 2.0 * PI).windows(2) {
            self.line(Layer::Sketch, w[0], w[1]);
        }
        self.write(at + Point2::new(EYE + 0.2, -LETTER), &label);
        let sight = sight?;
        let far = at + sight * (outline.size().length() + 2.0 * AROUND);
        let [_, tip] = outline.grown(AROUND * 0.75).clip_segment([at, far])?;
        if tip.distance(at) < 2.0 * EYE {
            return None;
        }
        self.line(Layer::Sketch, at + sight * EYE, tip);
        for turn in [2.7, -2.7] {
            self.line(
                Layer::Sketch,
                tip,
                tip + DVec2::from_angle(turn).rotate(sight) * 0.5,
            );
        }
        (tip.y > level - LETTER).then_some(at.x + sight.x * (level - at.y) / sight.y)
    }

    /// The names in a column on the right, each joined to its object. Gives where the column ends.
    fn names<'a>(
        &mut self,
        scene: &Scene,
        named: impl Iterator<Item = &'a Named>,
        outline: &Rect2,
        at: &impl Fn(Point3) -> Point2,
        top: f64,
    ) -> f64 {
        const PITCH: f64 = LETTER * 1.9;
        let start = outline.max.x + AROUND;
        let bottom = outline.min.y - AROUND + LETTER;
        let room = ((top - bottom) / PITCH).floor() as usize;
        let floor = scene.volume.floor_z();
        let mut known = QuickSet::default();
        let mut all: Vec<(Point2, String)> = Vec::new();
        for (rank, name) in named {
            if all.len() >= MOST_NAMES.min(room) {
                break;
            }
            // What the view cuts away is still in the list, with nothing left of it.
            let there = |o: &&Object| o.visible && !o.mesh.triangles.is_empty();
            let Some(o) = scene.objects.get(*rank).filter(there) else {
                continue;
            };
            let b = o.enclosing(scene.volume.yaw);
            let ends = [b.corner(0), b.corner(3)].map(at);
            let middle = (ends[0] + ends[1]) / 2.0;
            if !outline.grown(0.2).contains(middle) {
                continue;
            }
            let (low, high) = (b.origin.z - floor, b.origin.z + b.size.z - floor);
            let height = if low > 0.05 {
                format!("H {} à {}", centimetres(low), centimetres(high))
            } else {
                format!("H {}", centimetres(high))
            };
            let mut name: String = name.chars().take(LONGEST_NAME).collect();
            name = format!("{}, {height}", name.trim());
            // The same chair six times is told once.
            if known.insert(name.clone()) {
                all.push((middle.with_x(ends[0].x.max(ends[1].x)), name));
            }
        }
        all.sort_by(|a, b| b.0.y.total_cmp(&a.0.y));
        let middle = (outline.center().y - LETTER / 2.0)
            .min(top - LETTER - PITCH * all.len().saturating_sub(1) as f64 / 2.0);
        let mut end = start;
        for (i, (from, name)) in all.iter().enumerate() {
            let y = middle + PITCH * ((all.len() - 1) as f64 / 2.0 - i as f64);
            self.line(Layer::Sketch, *from, Point2::new(start - 0.15, y + LETTER * 0.45));
            self.write(Point2::new(start, y), name);
            end = f64::max(end, start + width(name));
        }
        end
    }

    /// The wall faced, seen straight: its cells and diagonals, what is in it, the height of the eye.
    fn heights(
        &mut self,
        projector: &Projector,
        scene: &Scene,
        above: &Above,
        cells: Cells,
        (from, k): (Point2, f64),
        told: impl Fn(&usize) -> bool,
    ) {
        let volume = &scene.volume;
        let (height, floor) = (volume.size.z, volume.floor_z());
        let k = k.min(HIGHEST / height);
        let eye = projector.eye().z - floor;
        let sight = format!("LH {}", centimetres(eye));
        let seen = (0.0..=height * 1.1).contains(&eye);
        let min = from + Point2::X * if seen { width(&sight) + OVER + 0.3 } else { OVER };
        let outline = Rect2 {
            min,
            max: min + DVec2::new(above.size.x, height) * k,
        };
        // The far wall of a room, the front of a building: what lies between so much before it and so
        // much behind.
        let (wall, before, behind) = if scene.interior {
            (above.size.y / 2.0, OF_WALL, OF_WALL)
        } else {
            (above.size.y / -2.0, OF_WALL, OF_FRONT)
        };
        let on = |y: f64| (-before..=behind).contains(&(y - wall));
        let mut known = QuickSet::default();
        for (rank, o) in scene.visible() {
            // Of the building, what is on this wall; of the rest, only what is flat against it: part of
            // a deep object would show it cut. A roof is seen whole over its front.
            let b = o.enclosing(volume.yaw);
            let ys = [b.corner(0), b.corner(3)].map(|p| above.at(p).y);
            let roof = !scene.interior && o.category == Category::Roof;
            let there = on(ys[0]) && on(ys[1]) || o.category.is_structure();
            if !there || !told(&rank) {
                continue;
            }
            for e in o.edges.iter().filter(|e| e.is_crease()) {
                let ends = [e.a, e.b].map(|p| (above.at(p), p.z - floor));
                if !roof && !ends.iter().all(|(p, _)| on(p.y)) {
                    continue;
                }
                let flat = |(p, z): (DVec2, f64)| min + DVec2::new(p.x + above.size.x / 2.0, z) * k;
                let Some([a, b]) = outline.clip_segment(ends.map(flat)) else {
                    continue;
                };
                // Its front and its back edge are one on the wall.
                let mut place = [a, b].map(|p| (p * 1e3).round().as_i64vec2());
                place.sort_by_key(|p| (p.x, p.y));
                if known.insert(place) {
                    self.line(Layer::Sketch, a, b);
                }
            }
        }
        self.ring(&outline);
        // Counted from the first corner of the volume, as on the plan.
        let wide = above.size.x;
        self.cells(DVec2::new(wide, height), cells.side, |c| {
            let x = if above.onward { c.x } else { wide - c.x };
            min + DVec2::new(x, c.y) * k
        });

        let right = outline.max.x + OVER + 0.25;
        let clear = 1.4 * LETTER / k;
        let mut below = -clear;
        for z in cuts(height, cells.side) {
            // The floor and the ceiling are always written, what is between them where it can be read.
            let ends = z == 0.0 || z == height;
            if !ends && (z - below < clear || height - z < clear) {
                continue;
            }
            below = z;
            let y = outline.min.y + z * k - LETTER / 2.0;
            self.write(Point2::new(right, y), &centimetres(z));
        }
        if seen {
            let y = outline.min.y + eye * k;
            let start = Point2::new(outline.min.x - OVER - 0.1, y);
            self.line(Layer::Sketch, start, Point2::new(outline.max.x + OVER, y));
            self.write(
                Point2::new(start.x - 0.2 - width(&sight), y - LETTER / 2.0),
                &sight,
            );
        }
        self.size.y = self.size.y.max(outline.max.y + 0.6);
    }
}

/// What is left of a segment when `hole` is cut out of it.
fn around(hole: &Rect2, l: Line) -> impl Iterator<Item = Line> {
    let ends = match hole.clip_segment([l.a, l.b]) {
        Some([a, b]) => [[l.a, a], [b, l.b]],
        None => [[l.a, l.b], [l.b, l.b]],
    };
    ends.into_iter()
        .filter(|[a, b]| a.distance(*b) > 1e-6)
        .map(move |[a, b]| Line { a, b, ..l })
}

impl Builder<'_> {
    /// Puts the sketch over the frame, on the left as on a sheet, or beside the plan when that is there.
    /// It goes up over the points already named, and other lines stop at its edge. On a sheet that goes
    /// out to every point it is larger, to be read with them. Gives its place.
    pub fn put_sketch(&mut self, mut sketch: Sketch, plan: bool, wide: bool) -> Rect2 {
        if wide {
            let ends = self.lines.iter().filter(|l| plan || !l.layer.is_of_plan());
            let all = ends
                .flat_map(|l| [l.a, l.b])
                .fold(self.window, |r, p| r.including(p));
            sketch.grow((all.size().y / self.window.size().y / 2.0).clamp(1.0, 4.0));
        }
        let window = self.window;
        let gap = window.size().x / 60.0;
        let counts = |l: Layer| plan || !l.is_of_plan();
        let left = if plan {
            let ends = self.lines.iter().filter(|l| l.layer == Layer::PlanView);
            let least = ends.flat_map(|l| [l.a.x, l.b.x]).fold(window.min.x, f64::min);
            least - sketch.size.x - 2.0 * gap
        } else {
            window.min.x
        };
        let within = |x: f64| (left - gap..=left + sketch.size.x + gap).contains(&x);
        let horizon = self
            .lines
            .iter()
            .filter(|l| l.layer == Layer::Horizon)
            .map(|l| l.a.y);
        let named = self
            .marks
            .iter()
            .filter(|m| m.cross() && counts(m.layer) && within(m.at.x));
        let mut busy: Vec<f64> = named.map(|m| m.at.y).chain(horizon).collect();
        busy.sort_by(f64::total_cmp);
        let mut bottom = window.max.y + gap;
        for y in busy {
            // Farther than that, it would no longer be on the same sheet.
            let up = y + 2.0 * gap;
            if y > bottom - 2.0 * gap
                && y < bottom + sketch.size.y + gap
                && up < window.max.y + window.size().y
            {
                bottom = up;
            }
        }
        let min = Point2::new(left, bottom);
        let place = Rect2 {
            min,
            max: min + sketch.size,
        };
        self.lines = std::mem::take(&mut self.lines)
            .into_iter()
            .flat_map(|l| around(&place, l))
            .collect();
        self.lines.extend(sketch.lines.into_iter().map(|l| Line {
            a: l.a + min,
            b: l.b + min,
            ..l
        }));
        self.marks
            .extend(sketch.marks.into_iter().map(|m| Mark { at: m.at + min, ..m }));
        place
    }
}
