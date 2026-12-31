use crate::sketch::Sketch;
use crate::{
    Cells, Dimension, Drawing, Layer, Lighting, Line, Mark, Named, Note, Place, Retouch, TEXT_HEIGHT,
};
use perspectiva_camera::{Camera, CameraError};
use perspectiva_geometry::{
    DVec2, LENGTH_TOLERANCE, Line2, Point2, Point3, QuickMap, QuickSet, Rect2, UprightBox, Vector3, both,
    gather,
};
use perspectiva_projection::{Projector, VanishingPoint};
use perspectiva_scene::{Circle, Object, Scene};
use perspectiva_visibility::{DrawnEdge, EdgeRole, Sight};
use std::collections::BTreeSet;

/// What is drawn beside the model itself.
#[derive(Clone, Copy, Debug, Default)]
pub struct ConstructionOptions<'a> {
    /// Spacing of the floor and wall grids, metres.
    pub grid: f64,
    /// Side of the squares, metres. Chosen when left out.
    pub side: Option<f64>,
    /// Puts a sketch of the plan beside the frame, with the names of these objects, the most telling
    /// first.
    pub sketch: Option<&'a [Named]>,
    /// Whether the plan laid above will be shown: the sketch then leaves it its place.
    pub plan: bool,
    /// Whether the sheet goes out to every point of the construction: the sketch is made larger.
    pub wide: bool,
    /// The light shadows are drawn for, if any.
    pub lighting: Option<Lighting>,
    /// What stops that light: the drawn scene itself when left out.
    pub casters: Option<&'a Scene>,
    /// Height of a level ground that takes shadows without being drawn.
    pub ground: Option<f64>,
    /// Circles drawn by hand on the model.
    pub circles: &'a [Circle],
    pub dimensions: &'a [Dimension],
    pub notes: &'a [Note],
    pub retouches: &'a [Retouch],
    /// The objects whose own construction is drawn, by rank: all of them when left out.
    pub only: Option<&'a BTreeSet<usize>>,
}

/// Widths of the picture within which the points of the horizon are drawn, when none of the volume's
/// stands farther.
pub(crate) const NEAR: f64 = 2.0;

/// More grid lines than this on a side are a mistake of scale, not a construction.
const MAX_GRID_LINES: usize = 200;

pub(crate) struct Builder<'a> {
    pub projector: &'a Projector,
    pub window: Rect2,
    pub lines: Vec<Line>,
    pub marks: Vec<Mark>,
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
    let mut b = Builder::new(projector);

    let sight = Sight::new(projector, scene);
    let edges = sight.edges(scene);
    b.contours(&edges);
    b.section(scene);
    b.vanishing_points(&vanishing, &axes);
    let span = b.span(&vanishing, &axes);
    b.horizon(span);
    for axis in 0..3 {
        for [p, q] in volume.edges_along(axis) {
            b.run_to_vanishing_point(Layer::VanishingLines, p, q);
        }
    }
    b.vertical_guides(volume);
    b.grids(volume, scene.interior, options.grid);
    b.diagonals(volume);
    let (picture_plane, corner) = b.ground_line(volume, scene.interior, span);
    let cells = Cells::of(volume.size, options.side);
    // None of these needs another: made at the same time, and put in the drawing in this order.
    let objects = || {
        Builder::apart(projector, |b| {
            b.objects(scene, &sight, &edges, corner, options.only)
        })
    };
    let around = || {
        Builder::apart(projector, |b| {
            b.axes(volume);
            b.principal_lines();
            b.face_diagonals(volume, scene.interior);
            if let Some(corner) = corner {
                b.height_scale(volume, corner, span);
                b.measuring(volume, corner);
            }
            b.station(volume);
            b.vision_cone();
            let plan = scene.plan(volume.floor_z());
            b.plan(scene, &plan, &edges, picture_plane);
            b.slopes(scene, &edges, &vanishing);
            b.squares(volume, scene.interior, cells, &vanishing);
            let sketch = options.sketch;
            // From outside, what the walls hide is not told.
            let seen = || edges.iter().filter(|e| e.visible).map(|e| e.object).collect();
            let seen: Option<BTreeSet<usize>> = (!scene.interior).then(seen);
            sketch.map(|named| Sketch::new(projector, scene, &plan, cells, named, seen.as_ref()))
        })
    };
    let circles = || Builder::apart(projector, |b| b.circles(scene, &sight, options.circles));
    let shadows = || {
        Builder::apart(projector, |b| {
            if let Some(lighting) = options.lighting {
                let casters = options.casters.unwrap_or(scene);
                b.shadows(scene, casters, options.ground, &sight, lighting, picture_plane);
            }
        })
    };
    let (((constructed, objects), (sketch, around)), (((), circles), (((), shadows), corners))) = both(
        || both(objects, around),
        || both(circles, || both(shadows, || corners(projector, scene, &edges))),
    );
    for part in [objects, around, circles, shadows] {
        b.add(part);
    }
    for (rank, d) in options.dimensions.iter().enumerate() {
        b.dimension(d, rank);
    }
    for (rank, n) in options.notes.iter().enumerate() {
        b.note(n, rank);
    }
    let sketch = sketch.map(|s| b.put_sketch(s, options.plan, options.wide));

    let mut drawing = Drawing {
        window,
        sketch,
        kind: projector.kind(volume),
        vanishing,
        lines: b.lines,
        marks: b.marks,
        freehand: Vec::new(),
        corners,
        picture_plane,
        scale: projector.focal() / picture_plane,
        true_corner: corner,
        constructed,
    };
    drawing.retouch(options.retouches);
    Ok(drawing)
}

/// The construction of one object by itself, with the lines it shares with others.
pub(crate) fn alone(
    scene: &Scene,
    camera: &Camera,
    rank: usize,
    corner: Option<Point3>,
) -> Result<(Vec<Line>, Vec<Mark>), CameraError> {
    let projector = &Projector::new(camera)?;
    let mut b = Builder::new(projector);
    b.object_alone(scene, rank, corner);
    Ok((b.lines, b.marks))
}

/// The ends of the edges seen, once each. Where a straight edge is only cut in two by the way its faces
/// were divided, there is no corner. Nor is there where a wall was cut away, but for those of the room:
/// the cut is a hair inside it, and lengths are measured from the wall itself.
fn corners(projector: &Projector, scene: &Scene, edges: &[DrawnEdge]) -> Vec<(Point2, Point3)> {
    /// Farther than the cut is from the wall.
    const HAIR: f64 = 0.02;
    let place = |p: Point3| (p * 1e3).round().as_i64vec3();
    // An edge cut short ends where the lines of the cut across its two faces meet. Looked for on both
    // sides, for rounding not to matter.
    let ends: QuickSet<_> = scene.section.iter().flat_map(|(_, s)| *s).map(place).collect();
    let cut = |p: Point3| {
        let around = |i: i32| {
            let side = |bit: i32| {
                if i >> bit & 1 == 0 {
                    -LENGTH_TOLERANCE
                } else {
                    LENGTH_TOLERANCE
                }
            };
            Vector3::new(side(0), side(1), side(2))
        };
        !ends.is_empty() && (0..8).any(|i| ends.contains(&place(p + around(i))))
    };
    let own = |p: Point3| {
        if !cut(p) {
            return Some(p);
        }
        let mut of_room = (0..8).map(|i| scene.volume.corner(i));
        of_room.find(|c| scene.interior && c.distance(p) < HAIR)
    };
    // In the order of the edges, for the list to be the same each time.
    let mut places: QuickMap<_, usize> = QuickMap::default();
    let mut found: Vec<(Point3, bool, Ways)> = Vec::new();
    for e in edges {
        for (p, other, whole) in [(e.a, e.b, e.whole[0]), (e.b, e.a, e.whole[1])] {
            let Some(p) = own(p).filter(|_| whole) else {
                continue;
            };
            let at = *places.entry(place(p)).or_insert(found.len());
            if at == found.len() {
                found.push((p, false, Ways::default()));
            }
            if let Some((_, seen, ways)) = found.get_mut(at) {
                *seen |= e.visible;
                if let Some(way) = (other - p).try_normalize() {
                    ways.add(way);
                }
            }
        }
    }
    found
        .into_iter()
        .filter(|(_, seen, ways)| *seen && !ways.straight())
        .filter_map(|(p, _, _)| Some((projector.project(p)?, p)))
        .collect()
}

/// The ways edges leave a point.
#[derive(Default)]
struct Ways {
    first: Option<Vector3>,
    /// Whether one leaves along another line than the first, and one the other way along it.
    aside: bool,
    back: bool,
}

impl Ways {
    fn add(&mut self, way: Vector3) {
        let along = way.dot(*self.first.get_or_insert(way));
        self.aside |= along.abs() <= 1.0 - 1e-9;
        self.back |= along < 0.0;
    }

    /// Whether they make one line that goes through the point.
    fn straight(&self) -> bool {
        self.back && !self.aside
    }
}

impl<'a> Builder<'a> {
    fn new(projector: &'a Projector) -> Self {
        Self {
            projector,
            window: projector.window(),
            lines: Vec::new(),
            marks: Vec::new(),
        }
    }

    /// What a part of the work draws by itself, to be added in order once all parts are done.
    pub fn apart<R>(projector: &'a Projector, work: impl FnOnce(&mut Self) -> R) -> (R, Self) {
        let mut b = Self::new(projector);
        (work(&mut b), b)
    }

    fn add(&mut self, part: Self) {
        self.lines.extend(part.lines);
        self.marks.extend(part.marks);
    }
}

impl Builder<'_> {
    /// Draws the lines of every item, in the order of the items.
    pub fn each<T: Sync>(&mut self, items: &[T], draw: impl Fn(&mut Self, &T) + Sync) {
        let (projector, window) = (self.projector, self.window);
        let lines = gather(items, |item, lines| {
            // The list goes in and out of a builder: one is not made for each item.
            let mut b = Self {
                projector,
                window,
                lines: std::mem::take(lines),
                marks: Vec::new(),
            };
            draw(&mut b, item);
            *lines = b.lines;
        });
        self.lines.extend(lines);
    }

    pub fn line(&mut self, layer: Layer, [a, b]: [Point2; 2], object: Option<usize>) {
        if (b - a).length() > 1e-6 {
            self.lines.push(Line { layer, a, b, object });
        }
    }

    /// Projects a segment and keeps what is in the frame.
    pub fn segment(&mut self, layer: Layer, a: Point3, b: Point3, object: Option<usize>) {
        if let Some(s) = self
            .projector
            .project_segment(a, b)
            .and_then(|s| self.window.clip_segment(s))
        {
            self.line(layer, s, object);
        }
    }

    fn contours(&mut self, edges: &[DrawnEdge]) {
        self.each(edges, |b, e| {
            let layer = match (e.visible, e.role) {
                (false, _) => Layer::Hidden,
                (true, EdgeRole::Primary) => Layer::PrimaryContours,
                (true, EdgeRole::Secondary) => Layer::SecondaryContours,
            };
            b.segment(layer, e.a, e.b, Some(e.object));
        });
    }

    /// The cutting plane through every face it meets.
    fn section(&mut self, scene: &Scene) {
        for (object, [a, b]) in &scene.section {
            self.segment(Layer::Section, *a, *b, Some(*object));
        }
        let near = self.projector.near();
        let cut = |b: &mut Self, (object, o): &(usize, &Object)| {
            for t in o.mesh.faces() {
                let d = t.map(|p| b.projector.depth(p) - near);
                let mut cut = Vec::with_capacity(2);
                for i in 0..3 {
                    let j = (i + 1) % 3;
                    if (d[i] >= 0.0) != (d[j] >= 0.0) {
                        cut.push(t[i].lerp(t[j], d[i] / (d[i] - d[j])));
                    }
                }
                if let [p, q] = cut[..] {
                    b.segment(Layer::Section, p, q, Some(*object));
                }
            }
        };
        self.each(&scene.visible().collect::<Vec<_>>(), cut);
    }

    pub fn mark(&mut self, layer: Layer, at: Point2, label: impl Into<String>, place: Place) {
        self.marks.push(Mark {
            layer,
            at,
            label: label.into(),
            place,
            height: TEXT_HEIGHT,
            object: None,
        });
    }

    fn vanishing_points(&mut self, vanishing: &[VanishingPoint; 3], axes: &[Vector3; 3]) {
        let mut horizontal: Vec<Point2> = vanishing[..2].iter().filter_map(|v| v.finite()).collect();
        horizontal.sort_by(|a, b| a.x.total_cmp(&b.x));
        for (p, label) in horizontal.into_iter().zip(["PF1", "PF2"]) {
            self.mark(Layer::VanishingPoints, p, label, Place::Above);
        }
        if let Some(p) = vanishing[2].finite() {
            self.mark(Layer::VanishingPoints, p, "PF3", Place::Above);
        }
        self.points_at_45(axes);
    }

    /// The points of the lines at 45° from the sight, left and right: those of the diagonals of the
    /// squares when a wall is faced, those of the walls when the room is seen by its corner. There the
    /// diagonals run to the middle one. At other angles nothing runs to them.
    fn points_at_45(&mut self, [x, y, _]: &[Vector3; 3]) {
        let basis = self.projector.basis();
        let (right, forward) = (basis.right, basis.forward.with_z(0.0).normalize_or_zero());
        let along = |d: Vector3, ways: [Vector3; 2]| ways.iter().any(|w| w.cross(d).length() < 1e-6);
        let (walls, diagonals) = ([*x, *y], [*x + *y, *x - *y]);
        for (d, label) in [
            (forward - right, "45G"),
            (forward + right, "45D"),
            (forward, "PF"),
        ] {
            let place = if along(d, diagonals) {
                Place::Above
            } else if d != forward && along(d, walls) {
                // PF1 and PF2 are the same points, named above.
                Place::Below
            } else {
                continue;
            };
            if let Some(p) = self.projector.vanishing_point(d).and_then(|v| v.finite()) {
                self.mark(Layer::VanishingPoints, p, label, place);
            }
        }
    }

    /// How far left and right the horizon and the ground line go: past every point that lies on the
    /// horizon and is within reach, as on a sheet they are drawn across before anything else.
    fn span(&self, vanishing: &[VanishingPoint; 3], axes: &[Vector3; 3]) -> [f64; 2] {
        let window = self.window;
        let [x, y, _] = *axes;
        let distance = [x + y, x - y].into_iter();
        let distance = distance.filter_map(|d| self.projector.vanishing_point(d)?.finite());
        let near = NEAR * window.size().x;
        let distance = distance.filter(|p| p.distance(window.center()) <= near);
        let ends = vanishing[..2].iter().filter_map(|v| v.finite()).chain(distance);
        let [least, most] = ends.fold([window.min.x, window.max.x], |[a, b], p| [a.min(p.x), b.max(p.x)]);
        let over = window.size().x * 0.3;
        [least - over, most + over]
    }

    fn horizon(&mut self, span: [f64; 2]) {
        let Some(h) = self.projector.horizon() else { return };
        // The horizon can be out of the frame; its line is drawn all the same.
        let area = self.window.including(h.point).grown(1.0);
        if let Some(s) = h.clip(&across(area, span)) {
            self.line(Layer::Horizon, s, None);
            let left = if s[0].x <= s[1].x { s[0] } else { s[1] };
            self.mark(Layer::Horizon, left, "LH", Place::Line);
        }
    }

    /// Draws the segment `p`–`q` carried on to its vanishing point, or only itself when it has none.
    pub fn run_to_vanishing_point(&mut self, layer: Layer, p: Point3, q: Point3) {
        self.run_on(layer, p, q, None);
    }

    pub fn run_on(&mut self, layer: Layer, p: Point3, q: Point3, object: Option<usize>) {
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
            self.line(layer, s, object);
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
        if (eye.z > volume.origin.z + size.z) != interior {
            face(Layer::CeilingGrid, z, x, y);
        }
        for (origin, along) in walls_faced(volume, interior, eye) {
            face(Layer::WallGrid, origin, along, z);
        }
    }

    /// The diagonals of the faces turned to the observer, which cross at their middles, and the
    /// lines that halve them.
    fn face_diagonals(&mut self, volume: &UprightBox, interior: bool) {
        let eye = self.projector.eye();
        let size = volume.size;
        let (x, y, z) = (Vector3::X * size.x, Vector3::Y * size.y, Vector3::Z * size.z);
        let mut faces = vec![(Vector3::ZERO, x, y)];
        if (eye.z > volume.origin.z + size.z) != interior {
            faces.push((z, x, y));
        }
        faces.extend(
            walls_faced(volume, interior, eye)
                .into_iter()
                .map(|(o, along)| (o, along, z)),
        );
        for (o, u, v) in faces {
            for (a, b) in [
                (o, o + u + v),
                (o + u, o + v),
                (o + u / 2.0, o + u / 2.0 + v),
                (o + v / 2.0, o + v / 2.0 + u),
            ] {
                self.segment(Layer::FaceDiagonals, volume.point(a), volume.point(b), None);
            }
        }
    }

    /// The principal point, where the sight meets the picture, and the vertical through it.
    fn principal_lines(&mut self) {
        let area = self.window.including(Point2::ZERO);
        let line = Line2 {
            point: Point2::ZERO,
            direction: DVec2::Y,
        };
        if let Some(s) = line.clip(&area) {
            self.line(Layer::PrincipalLines, s, None);
        }
        self.mark(Layer::PrincipalLines, Point2::ZERO, "P", Place::Below);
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
        let named: Vec<Point2> = self.marks.iter().map(|m| m.at).collect();
        for (p, label) in points.into_iter().zip(["D1", "D2"]) {
            // Facing a wall they are 45G and 45D, facing a corner PF.
            if named.iter().any(|n| n.distance(p) < 1e-6) {
                continue;
            }
            self.mark(Layer::ProjectionGuides, p, label, Place::Above);
        }
    }

    /// The picture plane is set through the upright of the volume farthest from the eye in a room,
    /// nearest to it outside: heights and widths read true there. Returns its distance, and the foot
    /// of that upright when it is in front of the observer.
    fn ground_line(&mut self, volume: &UprightBox, interior: bool, span: [f64; 2]) -> (f64, Option<Point3>) {
        let depth = |p: &Point3| self.projector.depth(*p);
        let corners: Vec<Point3> = volume.edges_along(2).iter().map(|e| e[0]).collect();
        let by_depth = |a: &&Point3, b: &&Point3| depth(a).total_cmp(&depth(b));
        let corner = if interior {
            corners.iter().max_by(by_depth)
        } else {
            corners.iter().min_by(by_depth)
        };
        let Some(&corner) = corner else {
            return (1.0, None);
        };
        let distance = depth(&corner);
        if distance <= self.projector.near() {
            return (1.0, None);
        }
        // The line goes through the corner along the camera's right, which is always level.
        let right = self.projector.basis().right;
        let Some(at) = self.projector.project(corner) else {
            return (distance, Some(corner));
        };
        let line = Line2 {
            point: at,
            direction: DVec2::X,
        };
        if line.clip(&self.window).is_none() {
            return (distance, Some(corner));
        }
        let span = across(self.window, span);
        let Some(s) = line.clip(&span) else {
            return (distance, Some(corner));
        };
        self.line(Layer::GroundLine, s, None);
        self.mark(Layer::GroundLine, s[1], "LT", Place::Line);
        let metre = self.projector.focal() / distance;
        let reach = ((span.size().x / metre).ceil() + 1.0).min(MAX_GRID_LINES as f64) as i32;
        for k in -reach..=reach {
            let Some(p) = self.projector.project(corner + right * f64::from(k)) else {
                continue;
            };
            let tick = Point2::Y * 0.4;
            if span.contains(p) {
                self.line(Layer::GroundLine, [p - tick, p + tick], None);
            }
        }
        (distance, Some(corner))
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
                self.mark(Layer::Axes, p, label, Place::Line);
            }
        }
    }
}

/// `r` from the first to the second of `ends`, left to right.
fn across(r: Rect2, [left, right]: [f64; 2]) -> Rect2 {
    Rect2 {
        min: r.min.with_x(left),
        max: r.max.with_x(right),
    }
}

/// The walls of the volume whose inside (for a room) or outside is turned to the eye: a corner and
/// the side along the floor, in local coordinates.
pub(crate) fn walls_faced(volume: &UprightBox, interior: bool, eye: Point3) -> Vec<(Vector3, Vector3)> {
    let (x, y) = (Vector3::X * volume.size.x, Vector3::Y * volume.size.y);
    let [ax, ay, _] = volume.axes();
    [
        (Vector3::ZERO, y, -ax),
        (x, y, ax),
        (Vector3::ZERO, x, -ay),
        (y, x, ay),
    ]
    .into_iter()
    .filter(|(origin, _, outward)| (outward.dot(eye - volume.point(*origin)) > 0.0) != interior)
    .map(|(origin, along, _)| (origin, along))
    .collect()
}
