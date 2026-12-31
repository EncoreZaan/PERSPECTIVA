//! How the observer, the picture and the model stand in space, drawn flat: from above and from the
//! side. The perspective is read off these two: a sight line crosses the picture where its image is.

use crate::{Drawing, Layer, Line, Mark, Place, TEXT_HEIGHT, metres};
use perspectiva_camera::{Camera, CameraError};
use perspectiva_geometry::{Point2, Point3, Rect2, UprightBox, Vector3};
use perspectiva_projection::{Projector, VanishingPoint};
use perspectiva_scene::Scene;

/// Picture millimetres for a metre: 1/50. The sheet may scale it.
const SCALE: f64 = 20.0;
/// Around what is shown, metres.
const AROUND: f64 = 0.6;
/// Vanishing points farther from its middle than this many widths of the picture are left out of the
/// plan, for the model to stay large; the lines to them still show the way.
const FAR: f64 = 0.8;

/// The usual size of these pictures on paper, millimetres, to keep names apart.
const PICTURE: Point2 = Point2::new(200.0, 140.0);
/// Half lines a name may go down to be alone.
const MOST_MOVES: usize = 24;

/// Something to place: its rank in the scene and its name.
pub type Named = (usize, String);

struct Flat<'a> {
    drawing: &'a Drawing,
    lines: Vec<Line>,
    marks: Vec<Mark>,
}

impl Flat<'_> {
    fn line(&mut self, layer: Layer, a: Point2, b: Point2, object: Option<usize>) {
        if a.distance(b) > 1e-9 {
            let [a, b] = [a, b].map(|p| p * SCALE);
            self.lines.push(Line { layer, a, b, object });
        }
    }

    fn ring(&mut self, layer: Layer, corners: [Point2; 4], object: Option<usize>) {
        for i in 0..4 {
            self.line(layer, corners[i], corners[(i + 1) % 4], object);
        }
    }

    fn mark(&mut self, layer: Layer, at: Point2, label: &str, place: Place) {
        self.marks.push(Mark {
            layer,
            at: at * SCALE,
            label: label.into(),
            place,
            // Names stand close together.
            height: if layer == Layer::Notes { 2.2 } else { TEXT_HEIGHT },
            object: None,
        });
    }

    /// A small cross stroke where a sight line meets the picture.
    fn tick(&mut self, at: Point2, across: Point2) {
        let half = across * 0.06;
        self.line(Layer::GroundLine, at - half, at + half, None);
    }

    /// Moves names down until none lies on another, as they fall on a picture of usual size. Where too
    /// many stand together, the last are left out: the stages name each object anyway.
    fn spread_names(&mut self, shown: Rect2) {
        let fitted = shown.size() * SCALE / PICTURE;
        let paper = fitted.x.max(fitted.y);
        let mut placed: Vec<Rect2> = Vec::new();
        self.marks.retain_mut(|m| {
            if m.layer != Layer::Notes {
                return true;
            }
            let height = m.height * paper;
            let size = Point2::new(m.label.chars().count() as f64 * height * 0.7, height * 1.3);
            for _ in 0..MOST_MOVES {
                let on = |r: &Rect2| {
                    let gap = (r.min - m.at).abs();
                    let reach = if r.min.x > m.at.x { size.x } else { r.size().x };
                    gap.x < reach && gap.y < size.y
                };
                if !placed.iter().any(on) {
                    placed.push(Rect2 {
                        min: m.at,
                        max: m.at + size,
                    });
                    return true;
                }
                m.at.y -= size.y * 0.5;
            }
            false
        });
    }

    fn finish(mut self, shown: Rect2) -> Drawing {
        self.spread_names(shown);
        let window = Rect2 {
            min: shown.min * SCALE,
            max: shown.max * SCALE,
        };
        self.lines.retain_mut(|l| {
            let kept = window.clip_segment([l.a, l.b]);
            if let Some([a, b]) = kept {
                (l.a, l.b) = (a, b);
            }
            kept.is_some()
        });
        Drawing {
            window,
            sketch: None,
            kind: self.drawing.kind,
            vanishing: [VanishingPoint::Infinite(Point2::Y); 3],
            lines: self.lines,
            marks: self.marks,
            freehand: Vec::new(),
            corners: Vec::new(),
            picture_plane: self.drawing.picture_plane,
            scale: SCALE,
            true_corner: None,
            constructed: Vec::new(),
        }
    }
}

fn boxes<'a>(scene: &'a Scene, named: &'a [Named]) -> impl Iterator<Item = (usize, &'a str, UprightBox)> {
    named.iter().filter_map(|(i, name)| {
        let o = scene.objects.get(*i)?;
        Some((*i, name.as_str(), o.enclosing(scene.volume.yaw)))
    })
}

/// The plan: the model, the eye, the picture seen from above and the sight lines to each object.
/// `drawing` is the perspective it explains, `scene` and `camera` what it was built from.
pub fn setup_plan(
    drawing: &Drawing,
    scene: &Scene,
    camera: &Camera,
    named: &[Named],
) -> Result<Drawing, CameraError> {
    let p = Projector::new(camera)?;
    let volume = &scene.volume;
    let mut f = Flat {
        drawing,
        lines: Vec::new(),
        marks: Vec::new(),
    };
    let eye = p.eye().truncate();
    let right = p.basis().right.truncate();
    let forward = -right.perp();
    let forward = if forward.dot(p.basis().forward.truncate()) < 0.0 {
        -forward
    } else {
        forward
    };

    let plan = scene.plan(volume.floor_z());
    for (layer, lines) in [
        (Layer::PrimaryContours, &plan.cut),
        (Layer::SecondaryContours, &plan.below),
    ] {
        for [a, b] in lines {
            f.line(layer, a.truncate(), b.truncate(), None);
        }
    }
    let ground = [0, 1, 3, 2].map(|i| volume.corner(i).truncate());
    f.ring(Layer::PlanView, ground, None);

    // The picture is upright over this line when the sight is level. Tilted, this is where it cuts
    // the height of the eye.
    let tilt = p.basis().forward.truncate().length().max(1e-6);
    let distance = drawing.picture_plane / tilt;
    let middle = eye + forward * distance;
    let k = drawing.picture_plane / p.focal();
    let window = p.window();
    let ends = [window.min.x, window.max.x].map(|x| middle + right * (x * k));
    f.line(Layer::GroundLine, ends[0], ends[1], None);
    f.mark(Layer::GroundLine, ends[1], "Tableau", Place::Line);
    f.line(Layer::PrincipalLines, eye, middle, None);
    let reach = ground
        .iter()
        .map(|c| (*c - eye).dot(forward))
        .fold(distance, f64::max)
        / distance;
    for e in ends {
        f.line(Layer::VisionCone, eye, eye + (e - eye) * reach, None);
    }
    f.mark(Layer::PlanView, eye, "Observateur (O)", Place::Below);

    let crossing = |q: Point2| {
        let along = (q - eye).dot(forward);
        (along > 1e-6).then(|| eye + (q - eye) * (distance / along))
    };
    for (rank, name, b) in boxes(scene, named) {
        let corners = [0, 1, 3, 2].map(|i| b.corner(i).truncate());
        f.ring(Layer::ObjectBoxes, corners, Some(rank));
        for c in corners {
            let Some(at) = crossing(c) else { continue };
            // To the farther of the two: the line goes through the picture either way.
            let far = if (c - eye).dot(forward) > distance { c } else { at };
            f.line(Layer::SightLines, eye, far, Some(rank));
            f.tick(at, forward);
        }
        let centre = corners.iter().sum::<Point2>() / 4.0;
        f.mark(Layer::Notes, centre, name, Place::Free);
    }
    // Parallels to the walls from the eye meet the picture under the vanishing points.
    let mut shown = ground
        .into_iter()
        .chain(ends)
        .fold(Rect2::centered(eye, Point2::ZERO), |r, c| r.including(c));
    let [x, y, _] = volume.axes();
    let mut points: Vec<(f64, Point2)> = [x, y]
        .into_iter()
        .filter_map(|d| {
            let d = d.truncate();
            let d = if d.dot(forward) < 0.0 { -d } else { d };
            let at = crossing(eye + d).filter(|_| d.dot(forward) > 1e-6)?;
            Some(((at - middle).dot(right), at))
        })
        .collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    for ((aside, at), name) in points.into_iter().zip(["PF1", "PF2"]) {
        f.line(Layer::VanishingLines, eye, at, None);
        f.line(Layer::GroundLine, middle, at, None);
        f.mark(Layer::VanishingPoints, at, name, Place::Above);
        if aside.abs() < FAR * window.size().x * k {
            shown = shown.including(at);
        }
    }
    Ok(f.finish(shown.grown(AROUND)))
}

/// The side view along the sight: the height of the eye, the picture on its edge, and the sight lines
/// to the top and the foot of each object.
pub fn setup_profile(
    drawing: &Drawing,
    scene: &Scene,
    camera: &Camera,
    named: &[Named],
) -> Result<Drawing, CameraError> {
    let p = Projector::new(camera)?;
    let volume = &scene.volume;
    let mut f = Flat {
        drawing,
        lines: Vec::new(),
        marks: Vec::new(),
    };
    let eye = p.eye();
    let forward = p.basis().forward;
    let level = forward.with_z(0.0).normalize_or(Vector3::X);
    let flat = |q: Point3| Point2::new((q - eye).dot(level), q.z);
    let from = flat(eye);
    let floor = volume.floor_z();

    let span = |b: &UprightBox| {
        let all: Vec<Point2> = (0..8).map(|i| flat(b.corner(i))).collect();
        let first = Rect2::centered(all.first().copied().unwrap_or_default(), Point2::ZERO);
        all.into_iter().fold(first, |r, c| r.including(c))
    };
    let ring = |r: &Rect2| [r.min, r.min.with_x(r.max.x), r.max, r.max.with_x(r.min.x)];
    let whole = span(volume);
    f.ring(Layer::PrimaryContours, ring(&whole), None);

    // The picture on its edge, square to the sight.
    let sight = Point2::new(forward.dot(level), forward.z);
    let middle = from + sight * drawing.picture_plane;
    let k = drawing.picture_plane / p.focal();
    let up = sight.perp();
    let window = p.window();
    let ends = [window.min.y, window.max.y].map(|y| middle + up * (y * k));
    f.line(Layer::GroundLine, ends[0], ends[1], None);
    f.mark(Layer::GroundLine, ends[1], "Tableau", Place::Line);
    f.line(Layer::PrincipalLines, from, middle, None);
    let foot = from.with_y(floor);
    f.line(
        Layer::PlanView,
        foot,
        whole.min.with_x(whole.min.x.max(foot.x)),
        None,
    );
    f.line(Layer::HeightScale, foot, from, None);
    f.mark(
        Layer::HeightScale,
        foot.lerp(from, 0.5),
        &metres(eye.z - floor),
        Place::Line,
    );
    f.mark(Layer::PlanView, from, "Œil (O)", Place::Above);
    let far = whole.max.x.max(middle.x);
    f.line(Layer::Horizon, from, from.with_x(far), None);
    f.mark(Layer::Horizon, from.with_x(far), "LH", Place::Line);

    for (rank, name, b) in boxes(scene, named) {
        let r = span(&b);
        f.ring(Layer::ObjectBoxes, ring(&r), Some(rank));
        for c in [r.min, r.min.with_y(r.max.y)] {
            let along = (c - from).dot(sight);
            if along <= 1e-6 {
                continue;
            }
            let at = from + (c - from) * (drawing.picture_plane / along);
            f.line(
                Layer::SightLines,
                from,
                if along > drawing.picture_plane { c } else { at },
                Some(rank),
            );
            f.tick(at, sight);
        }
        f.mark(Layer::Notes, r.min.with_y(r.max.y), name, Place::Free);
    }
    let shown = ends
        .into_iter()
        .chain([foot, from, whole.min])
        .fold(whole, |r, c| r.including(c));
    Ok(f.finish(shown.grown(AROUND)))
}
