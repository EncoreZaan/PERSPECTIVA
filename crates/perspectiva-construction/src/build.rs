use crate::{Drawing, Layer, Line, Mark};
use perspectiva_camera::{Camera, CameraError};
use perspectiva_geometry::{DVec2, Line2, Point2, Point3, Rect2, UprightBox, Vector3};
use perspectiva_projection::{Projector, VanishingPoint};
use perspectiva_scene::Scene;
use perspectiva_visibility::{EdgeRole, drawn_edges};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConstructionOptions {
    /// Spacing of the floor and wall grids, metres.
    pub grid: f64,
}

/// More grid lines than this on a side are a mistake of scale, not a construction.
const MAX_GRID_LINES: usize = 200;

struct Builder<'a> {
    projector: &'a Projector,
    window: Rect2,
    lines: Vec<Line>,
    marks: Vec<Mark>,
}

/// Draws `scene` as `camera` sees it, on all layers. Styles and layer choices come later.
pub fn build(scene: &Scene, camera: &Camera, options: ConstructionOptions) -> Result<Drawing, CameraError> {
    let projector = &Projector::new(camera)?;
    let volume = &scene.volume;
    let axes = volume.axes();
    let window = projector.window();
    let vanishing = axes.map(|d| {
        projector
            .vanishing_point(d)
            .unwrap_or(VanishingPoint::Infinite(DVec2::Y))
    });
    let mut b = Builder {
        projector,
        window,
        lines: Vec::new(),
        marks: Vec::new(),
    };

    b.contours(scene);
    b.section(scene);
    b.vanishing_points(&vanishing);
    b.horizon(&vanishing);
    for axis in 0..3 {
        for [p, q] in volume.edges_along(axis) {
            b.run_to_vanishing_point(Layer::VanishingLines, p, q);
        }
    }
    b.vertical_guides(volume);
    b.grids(volume, scene.interior, options.grid);
    b.diagonals(volume);
    let picture_plane = b.ground_line(volume, scene.interior);
    b.axes(volume);

    Ok(Drawing {
        window,
        kind: projector.kind(volume),
        vanishing,
        lines: b.lines,
        marks: b.marks,
        picture_plane,
        scale: projector.focal() / picture_plane,
    })
}

impl Builder<'_> {
    fn line(&mut self, layer: Layer, [a, b]: [Point2; 2], object: Option<usize>) {
        if (b - a).length() > 1e-6 {
            self.lines.push(Line { layer, a, b, object });
        }
    }

    /// Projects a segment and keeps what is in the frame.
    fn segment(&mut self, layer: Layer, a: Point3, b: Point3, object: Option<usize>) {
        if let Some(s) = self
            .projector
            .project_segment(a, b)
            .and_then(|s| self.window.clip_segment(s))
        {
            self.line(layer, s, object);
        }
    }

    fn contours(&mut self, scene: &Scene) {
        for e in drawn_edges(self.projector, scene) {
            let layer = match (e.visible, e.role) {
                (false, _) => Layer::Hidden,
                (true, EdgeRole::Primary) => Layer::PrimaryContours,
                (true, EdgeRole::Secondary) => Layer::SecondaryContours,
            };
            self.segment(layer, e.a, e.b, Some(e.object));
        }
    }

    /// The cutting plane through every face it meets.
    fn section(&mut self, scene: &Scene) {
        for (object, [a, b]) in &scene.section {
            self.segment(Layer::Section, *a, *b, Some(*object));
        }
        let near = self.projector.near();
        for (object, o) in scene.visible() {
            for t in o.mesh.faces() {
                let d = t.map(|p| self.projector.depth(p) - near);
                let mut cut = Vec::with_capacity(2);
                for i in 0..3 {
                    let j = (i + 1) % 3;
                    if (d[i] >= 0.0) != (d[j] >= 0.0) {
                        cut.push(t[i].lerp(t[j], d[i] / (d[i] - d[j])));
                    }
                }
                if let [a, b] = cut[..] {
                    self.segment(Layer::Section, a, b, Some(object));
                }
            }
        }
    }

    fn mark(&mut self, layer: Layer, at: Point2, label: &'static str, cross: bool) {
        self.marks.push(Mark {
            layer,
            at,
            label,
            cross,
        });
    }

    fn vanishing_points(&mut self, vanishing: &[VanishingPoint; 3]) {
        let mut horizontal: Vec<Point2> = vanishing[..2].iter().filter_map(|v| v.finite()).collect();
        horizontal.sort_by(|a, b| a.x.total_cmp(&b.x));
        for (p, label) in horizontal.into_iter().zip(["PF1", "PF2"]) {
            self.mark(Layer::VanishingPoints, p, label, true);
        }
        if let Some(p) = vanishing[2].finite() {
            self.mark(Layer::VanishingPoints, p, "PF3", true);
        }
    }

    fn horizon(&mut self, vanishing: &[VanishingPoint; 3]) {
        let Some(h) = self.projector.horizon() else { return };
        let area = vanishing[..2]
            .iter()
            .filter_map(|v| v.finite())
            .fold(self.window, |r, p| r.including(p));
        // The horizon can be out of the frame; its line is drawn all the same.
        let area = area.including(h.point).grown(self.window.size().x * 0.04);
        if let Some(s) = h.clip(&area) {
            self.line(Layer::Horizon, s, None);
            let left = if s[0].x <= s[1].x { s[0] } else { s[1] };
            self.mark(Layer::Horizon, left, "LH", false);
        }
    }

    /// Draws the segment `p`–`q` carried on to its vanishing point, or only itself when it has none.
    fn run_to_vanishing_point(&mut self, layer: Layer, p: Point3, q: Point3) {
        let Some(VanishingPoint::Finite(v)) = self.projector.vanishing_point(q - p) else {
            return;
        };
        // Going away from the eye leads to the vanishing point.
        let (from, to) = if self.projector.depth(p) <= self.projector.depth(q) {
            (p, q)
        } else {
            (q, p)
        };
        let Some([start, _]) = self.projector.project_segment(from, to) else {
            return;
        };
        // A line that misses the frame helps draw nothing in it.
        if self.window.clip_segment([start, v]).is_none() {
            return;
        }
        if let Some(s) = self.window.including(v).clip_segment([start, v]) {
            self.line(layer, s, None);
        }
    }

    /// The uprights of the volume across the whole picture. In a three-point view the vanishing
    /// lines already do this.
    fn vertical_guides(&mut self, volume: &UprightBox) {
        if matches!(
            self.projector.vanishing_point(Vector3::Z),
            Some(VanishingPoint::Finite(_))
        ) {
            return;
        }
        for [p, q] in volume.edges_along(2) {
            let line = self
                .projector
                .project_segment(p, q)
                .and_then(|[a, b]| Line2::through(a, b));
            if let Some(s) = line.and_then(|l| l.clip(&self.window)) {
                self.line(Layer::VerticalGuides, s, None);
            }
        }
    }

    fn grids(&mut self, volume: &UprightBox, interior: bool, spacing: f64) {
        let steps = |length: f64| -> Vec<f64> {
            let count = (length / spacing + 1e-9).floor();
            if !(spacing > 0.0 && count <= MAX_GRID_LINES as f64) {
                return Vec::new();
            }
            let mut s: Vec<f64> = (0..=count as usize).map(|i| i as f64 * spacing).collect();
            if s.last().is_some_and(|l| length - l > 1e-6) {
                s.push(length);
            }
            s
        };
        let size = volume.size;
        let eye = self.projector.eye();
        let mut face = |layer, origin: Vector3, u: Vector3, v: Vector3| {
            // `u` and `v` are the sides of the face in local coordinates.
            let (lu, lv) = (u.length(), v.length());
            for s in steps(lu) {
                let foot = origin + u * (s / lu);
                self.segment(layer, volume.point(foot), volume.point(foot + v), None);
            }
            for s in steps(lv) {
                let foot = origin + v * (s / lv);
                self.segment(layer, volume.point(foot), volume.point(foot + u), None);
            }
        };
        let (x, y, z) = (Vector3::X * size.x, Vector3::Y * size.y, Vector3::Z * size.z);
        face(Layer::FloorGrid, Vector3::ZERO, x, y);
        let [ax, ay, _] = volume.axes();
        let walls = [
            (Vector3::ZERO, y, -ax),
            (x, y, ax),
            (Vector3::ZERO, x, -ay),
            (y, x, ay),
        ];
        for (origin, along, outward) in walls {
            let outside = outward.dot(eye - volume.point(origin)) > 0.0;
            if outside != interior {
                face(Layer::WallGrid, origin, along, z);
            }
        }
    }

    /// The diagonals at 45° from the floor's corners, and the distance points they run to: the
    /// classic way of carrying a measurement from the picture into depth.
    fn diagonals(&mut self, volume: &UprightBox) {
        let side = volume.size.x.min(volume.size.y);
        let (sx, sy) = (volume.size.x, volume.size.y);
        for (corner, dx, dy) in [
            ([0., 0.], 1., 1.),
            ([sx, 0.], -1., 1.),
            ([sx, sy], -1., -1.),
            ([0., sy], 1., -1.),
        ] {
            let p = volume.point(Vector3::new(corner[0], corner[1], 0.0));
            let q = volume.point(Vector3::new(corner[0] + dx * side, corner[1] + dy * side, 0.0));
            self.segment(Layer::ProjectionGuides, p, q, None);
            self.run_to_vanishing_point(Layer::ProjectionGuides, p, q);
        }
        let [x, y, _] = volume.axes();
        let mut points: Vec<Point2> = [x + y, x - y]
            .into_iter()
            .filter_map(|d| self.projector.vanishing_point(d)?.finite())
            .collect();
        points.sort_by(|a, b| a.x.total_cmp(&b.x));
        for (p, label) in points.into_iter().zip(["D1", "D2"]) {
            self.mark(Layer::ProjectionGuides, p, label, true);
        }
    }

    /// The picture plane is set through the upright of the volume farthest from the eye in a room,
    /// nearest to it outside: heights and widths read true there. Returns its distance.
    fn ground_line(&mut self, volume: &UprightBox, interior: bool) -> f64 {
        let depth = |p: &Point3| self.projector.depth(*p);
        let corners: Vec<Point3> = volume.edges_along(2).iter().map(|e| e[0]).collect();
        let by_depth = |a: &&Point3, b: &&Point3| depth(a).total_cmp(&depth(b));
        let corner = if interior {
            corners.iter().max_by(by_depth)
        } else {
            corners.iter().min_by(by_depth)
        };
        let Some(&corner) = corner else { return 1.0 };
        let distance = depth(&corner);
        if distance <= self.projector.near() {
            return 1.0;
        }
        // The line goes through the corner along the camera's right, which is always level.
        let right = self.projector.basis().right;
        let Some(at) = self.projector.project(corner) else {
            return distance;
        };
        let line = Line2 {
            point: at,
            direction: DVec2::X,
        };
        let Some(s) = line.clip(&self.window) else {
            return distance;
        };
        self.line(Layer::GroundLine, s, None);
        self.mark(Layer::GroundLine, s[1], "LT", false);
        let metre = self.projector.focal() / distance;
        let reach = ((self.window.size().x / metre).ceil() + 1.0).min(MAX_GRID_LINES as f64) as i32;
        for k in -reach..=reach {
            let Some(p) = self.projector.project(corner + right * f64::from(k)) else {
                continue;
            };
            let tick = Point2::Y * 0.4;
            if self.window.contains(p) {
                self.line(Layer::GroundLine, [p - tick, p + tick], None);
            }
        }
        distance
    }

    fn axes(&mut self, volume: &UprightBox) {
        // From the floor corner farthest from the eye, where they are least likely to be cut off.
        let depth = |p: &Point3| self.projector.depth(*p);
        let corners = [0, 1, 2, 3].map(|i| volume.corner(i));
        let Some(&corner) = corners.iter().max_by(|a, b| depth(a).total_cmp(&depth(b))) else {
            return;
        };
        let centre = volume.center();
        for (d, label) in volume.axes().into_iter().zip(["X", "Y", "Z"]) {
            let inward = if d.dot(centre - corner) < 0.0 { -d } else { d };
            let end = corner + inward * 0.5;
            self.segment(Layer::Axes, corner, end, None);
            if let Some(p) = self.projector.project(end).filter(|p| self.window.contains(*p)) {
                self.mark(Layer::Axes, p, label, false);
            }
        }
    }
}
