//! Shades and shadows, drawn as hatching.
//!
//! The faces seen are ruled with lines that lie on them, so the hatching is in perspective too. On a
//! face turned away from the light the whole line is kept (shade); on a lit one, the parts a face
//! hides from the light (cast shadow), found as hidden lines are. The outline of a shadow is where
//! the light stopped by an edge ends: each edge between a lit face and an unlit one is carried onto
//! the faces behind it, and what other faces already keep in the dark is left out.

use crate::build::Builder;
use crate::{Layer, Line, Place};
use perspectiva_geometry::{LENGTH_TOLERANCE, Point3, UprightBox, Vector3, clip_linear, triangle_normal};
use perspectiva_projection::VanishingPoint;
use perspectiva_scene::{Scene, TopoEdge};
use perspectiva_visibility::{Light, Shadows, Sight, spread};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A light and how its shadows are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lighting {
    pub light: Light,
    /// Between two lines of hatching, picture millimetres on the picture plane.
    pub hatch: f64,
}

/// A face kept for its hatching, with those of the same plane.
struct Ruled {
    object: Option<usize>,
    /// Towards the eye.
    normal: Vector3,
    faces: Vec<[Point3; 3]>,
}

/// A lit face that may be seen, and its object.
type Receiver = (Option<usize>, [Point3; 3]);

/// More lines than this on a plane would be a grey, not hatching.
const MOST_LINES: f64 = 1500.0;

impl Builder<'_> {
    pub fn shadows(
        &mut self,
        scene: &Scene,
        casters: &Scene,
        ground: Option<f64>,
        sight: &Sight,
        lighting: Lighting,
        distance: f64,
    ) {
        let Lighting { light, hatch } = lighting;
        let stops: Vec<[Point3; 3]> = casters
            .visible()
            .flat_map(|(_, o)| o.opaque.as_ref().unwrap_or(&o.mesh).faces())
            .collect();
        let shadows = Shadows::new(light, &stops);
        let mut ruled = self.ruled(scene, sight);
        ruled.extend(ground.and_then(|z| self.ground(casters, light, z)));
        let spacing = hatch * distance / self.projector.focal();
        let hatching = spread(&ruled, |r| {
            self.apart(|b| b.hatch(r, &scene.volume, &shadows, sight, [spacing, distance]))
        });
        self.lines.extend(hatching.into_iter().flatten());
        self.outlines(casters, &ruled, &shadows, sight);
        self.light_points(light, &scene.volume);
    }

    /// The lines a part of the work draws, to be added in order once all parts are done.
    fn apart(&self, work: impl FnOnce(&mut Self)) -> Vec<Line> {
        let mut b = Self {
            projector: self.projector,
            window: self.window,
            lines: Vec::new(),
            marks: Vec::new(),
        };
        work(&mut b);
        b.lines
    }

    /// The faces that may be seen, gathered by plane.
    fn ruled(&self, scene: &Scene, sight: &Sight) -> Vec<Ruled> {
        let eye = self.projector.eye();
        let mut out: Vec<Ruled> = Vec::new();
        let mut places: HashMap<_, usize> = HashMap::new();
        for (object, o) in scene.visible().filter(|(_, o)| sight.frame.may_show(o)) {
            // The back of a closed body is never seen.
            let closed = o.edges.iter().all(|e| e.normals[1].is_some());
            let middle = (o.bounds[0] + o.bounds[1]) / 2.0;
            let faces: Vec<_> = o.mesh.faces().collect();
            let kept = spread(&faces, |t| {
                let n = triangle_normal(*t)?;
                let front = n.dot(eye - t[0]);
                if closed && front <= 0.0 || sight.occluders.covers(t) {
                    return None;
                }
                Some((*t, if front < 0.0 { -n } else { n }))
            });
            for (t, normal) in kept.into_iter().flatten() {
                let key = (
                    object,
                    (normal * 1e4).round().as_i64vec3(),
                    (normal.dot(t[0] - middle) * 1e3).round() as i64,
                );
                let at = *places.entry(key).or_insert_with(|| {
                    out.push(Ruled {
                        object: Some(object),
                        normal,
                        faces: Vec::new(),
                    });
                    out.len() - 1
                });
                if let Some(r) = out.get_mut(at) {
                    r.faces.push(t);
                }
            }
        }
        out
    }

    /// The part of a level ground the shadows of the model can reach.
    fn ground(&self, casters: &Scene, light: Light, z: f64) -> Option<Ruled> {
        /// How far shadows are followed, over the size of what casts them.
        const FAR: f64 = 12.0;
        if self.projector.eye().z <= z {
            return None;
        }
        let bounds = casters.visible().map(|(_, o)| o.bounds);
        let [lo, hi] = bounds.reduce(|[a, b], [c, d]| [a.min(c), b.max(d)])?;
        let (mut from, mut to) = (lo.truncate(), hi.truncate());
        let reach = (hi - lo).length() * FAR;
        for i in 0..4 {
            let pick = |bit: usize, a: f64, b: f64| if i >> bit & 1 == 1 { a } else { b };
            let p = Point3::new(pick(0, lo.x, hi.x), pick(1, lo.y, hi.y), hi.z);
            let way = -light.toward(p);
            let fall = if way.z < 0.0 {
                (p.z - z) / -way.z
            } else {
                f64::INFINITY
            };
            let run = way.truncate() * fall;
            let run = if run.is_finite() {
                run.clamp_length_max(reach)
            } else {
                way.truncate().normalize_or_zero() * reach
            };
            (from, to) = (from.min(p.truncate() + run), to.max(p.truncate() + run));
        }
        // The ends of the farthest shadows must fall inside, not along its sides.
        let more = (to - from) * 0.01;
        (from, to) = (from - more, to + more);
        let corner = |x: f64, y: f64| Point3::new(x, y, z);
        let [a, b, c, d] = [
            corner(from.x, from.y),
            corner(to.x, from.y),
            corner(to.x, to.y),
            corner(from.x, to.y),
        ];
        Some(Ruled {
            object: None,
            normal: Vector3::Z,
            faces: vec![[a, b, c], [a, c, d]],
        })
    }

    fn hatch(
        &mut self,
        r: &Ruled,
        volume: &UprightBox,
        shadows: &Shadows,
        sight: &Sight,
        [spacing, distance]: [f64; 2],
    ) {
        let Some(origin) = r.faces.first().map(|f| f[0]) else {
            return;
        };
        let lit = r.normal.dot(shadows.light().toward(origin)) > 1e-9;
        // At 45° between the level lines of the plane and its steepest ones.
        let level = match Vector3::Z.cross(r.normal).try_normalize() {
            Some(u) if r.normal.z.abs() < 1.0 - 1e-6 => u,
            _ => volume.axes()[0],
        };
        let along = (level + r.normal.cross(level)).normalize();
        let across = r.normal.cross(along);
        // Planes much farther than the picture plane are ruled wider, by steps of two.
        let depth = r.faces.iter().flatten().map(|p| self.projector.depth(*p));
        let nearest = depth.fold(f64::INFINITY, f64::min).max(self.projector.near());
        let steps = (nearest / distance).log2().round().clamp(-3.0, 6.0);
        let spacing = spacing * steps.exp2() * if lit { 1.0 } else { 1.5 };

        let (mut lowest, mut highest) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in r.faces.iter().flatten() {
            let c = across.dot(*p);
            (lowest, highest) = (lowest.min(c), highest.max(c));
        }
        let spacing = spacing.max((highest - lowest) / MOST_LINES);
        // Counted from the origin of space: planes that continue each other share their lines.
        let mut lines: BTreeMap<i64, Vec<[f64; 2]>> = BTreeMap::new();
        for f in &r.faces {
            let c = f.map(|p| across.dot(p));
            let t = f.map(|p| along.dot(p));
            let (low, high) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
            for k in (low / spacing).ceil() as i64..=(high / spacing).floor() as i64 {
                let at = k as f64 * spacing;
                let mut ends = [f64::INFINITY, f64::NEG_INFINITY];
                for i in 0..3 {
                    let j = (i + 1) % 3;
                    if (c[i] >= at) != (c[j] >= at) {
                        let v = t[i] + (t[j] - t[i]) * (at - c[i]) / (c[j] - c[i]);
                        ends = [ends[0].min(v), ends[1].max(v)];
                    }
                }
                if ends[1] - ends[0] > 1e-6 {
                    lines.entry(k).or_default().push(ends);
                }
            }
        }
        // A hair in front of the plane, which must not hide its own hatching.
        let height = r.normal.dot(origin) + 2.0 * LENGTH_TOLERANCE;
        for (k, mut parts) in lines {
            parts.sort_by(|a, b| a[0].total_cmp(&b[0]));
            let mut joined: Vec<[f64; 2]> = Vec::new();
            for p in parts {
                match joined.last_mut() {
                    Some(last) if p[0] <= last[1] + 1e-5 => last[1] = last[1].max(p[1]),
                    _ => joined.push(p),
                }
            }
            let point = |t: f64| r.normal * height + across * (k as f64 * spacing) + along * t;
            for [t0, t1] in joined {
                self.rule(r.object, point(t0), point(t1), lit, shadows, sight);
            }
        }
    }

    /// A line of hatching: whole on an unlit face, in its shadows on a lit one.
    fn rule(
        &mut self,
        object: Option<usize>,
        a: Point3,
        b: Point3,
        lit: bool,
        shadows: &Shadows,
        sight: &Sight,
    ) {
        // Most of what is in the picture is seen: the frame first, then the light, then the eye.
        let Some([t0, t1]) = sight.frame.keep(a, b) else {
            return;
        };
        let (a, b) = (a.lerp(b, t0), a.lerp(b, t1));
        if !lit {
            for [p, q] in sight.seen(a, b) {
                self.segment(Layer::Shade, p, q, object);
            }
            return;
        }
        for s in shadows.split(a, b).into_iter().filter(|s| !s.visible) {
            let [p, q] = s.range.map(|t| a.lerp(b, t));
            for [p, q] in sight.seen(p, q) {
                self.segment(Layer::CastShadow, p, q, object);
            }
        }
    }

    fn outlines(&mut self, casters: &Scene, ruled: &[Ruled], shadows: &Shadows, sight: &Sight) {
        let light = shadows.light();
        let receivers: Vec<Receiver> = ruled
            .iter()
            .flat_map(|r| r.faces.iter().map(move |f| (r, f)))
            .filter(|(r, f)| r.normal.dot(light.toward(f[0])) > 1e-9 && !shadows.covers(*f))
            .map(|(r, f)| (r.object, *f))
            .collect();
        let faces: Vec<[Point3; 3]> = receivers.iter().map(|r| r.1).collect();
        let behind = Shadows::receivers(light, &faces);
        let mut edges = Vec::new();
        for (_, o) in casters.visible() {
            match &o.opaque {
                Some(m) => edges.extend(m.edges()),
                None => edges.extend(o.edges.iter().copied()),
            }
        }
        edges.retain(|e| {
            let facing = |n: Vector3| n.dot(light.toward(e.a)) > 0.0;
            match e.normals {
                [Some(m), Some(n)] => e.irregular || facing(m) != facing(n),
                _ => true,
            }
        });
        let outlines = spread(&edges, |e| {
            self.apart(|b| {
                if !shadows.covers(&[e.a, e.b]) {
                    b.outline(e, &receivers, &behind, shadows, sight);
                }
            })
        });
        self.lines.extend(outlines.into_iter().flatten());

        let mut known = HashSet::new();
        let points: Vec<Point3> = edges
            .iter()
            .filter(|e| e.is_crease())
            .flat_map(|e| [e.a, e.b])
            .filter(|p| known.insert((*p * 1e3).round().as_i64vec3()))
            .collect();
        let rays = spread(&points, |p| {
            self.apart(|b| b.ray(*p, &receivers, &behind, shadows, sight))
        });
        self.lines.extend(rays.into_iter().flatten());
    }

    /// What an edge between light and shadow draws on the faces behind it.
    fn outline(
        &mut self,
        e: &TopoEdge,
        receivers: &[Receiver],
        behind: &Shadows,
        shadows: &Shadows,
        sight: &Sight,
    ) {
        let mut around = Vec::new();
        behind.facing(e.a, e.b, |i| around.push(i));
        around.sort_unstable();
        around.dedup();
        for (object, face) in around.iter().filter_map(|i| receivers.get(*i)) {
            let Some([p, q]) = shadows.light().border(e.a, e.b, *face) else {
                continue;
            };
            let Some([t0, t1]) = sight.frame.keep(p, q) else {
                continue;
            };
            let (p, q) = (p.lerp(q, t0), p.lerp(q, t1));
            for s in shadows.split_borders(p, q).into_iter().filter(|s| s.visible) {
                let [p, q] = s.range.map(|t| p.lerp(q, t));
                for [p, q] in sight.seen(p, q) {
                    self.segment(Layer::ShadowOutlines, p, q, *object);
                }
            }
        }
    }

    /// The ray from a point seen to the shadow it gives, when that is seen too, and the line on the
    /// ground from the foot of the point to it.
    fn ray(&mut self, p: Point3, receivers: &[Receiver], behind: &Shadows, shadows: &Shadows, sight: &Sight) {
        let Some(image) = self.projector.project(p) else {
            return;
        };
        if !self.window.contains(image) || sight.occluders.hides(p) || shadows.hides(p) {
            return;
        }
        let way = -shadows.light().toward(p).normalize();
        let mut nearest: Option<(f64, bool)> = None;
        behind.facing(p, p, |i| {
            let Some((_, face)) = receivers.get(i) else { return };
            let Some(n) = triangle_normal(*face) else { return };
            let slope = n.dot(way);
            if slope.abs() < 1e-9 {
                return;
            }
            let t = n.dot(face[0] - p) / slope;
            let q = p + way * t;
            let inside = (0..3).all(|k| (face[(k + 1) % 3] - face[k]).cross(q - face[k]).dot(n) >= -1e-9);
            if t > 1e-3 && inside && nearest.is_none_or(|(d, _)| t < d) {
                nearest = Some((t, n.z.abs() > 1.0 - 1e-6));
            }
        });
        let Some((t, flat)) = nearest else { return };
        let q = p + way * t;
        if sight.occluders.hides(q) {
            return;
        }
        self.segment(Layer::LightRays, p, q, None);
        if flat {
            self.segment(Layer::LightRays, p.with_z(q.z), q, None);
        }
    }

    /// Where the rays run to: the sun's vanishing point S and, on the horizon, that of its direction
    /// on the ground; for a lamp, its image and its foot.
    fn light_points(&mut self, light: Light, volume: &UprightBox) {
        let ends = match light {
            Light::Sun(d) => {
                [d, d.with_z(0.0)].map(|d| self.projector.vanishing_point(d).and_then(VanishingPoint::finite))
            }
            Light::Lamp(at) => {
                let foot = at.with_z(volume.floor_z());
                let seen = clip_linear(
                    [0.0, 1.0],
                    self.projector.depth(at) - self.projector.near(),
                    self.projector.depth(foot) - self.projector.near(),
                );
                if seen.is_none() {
                    return;
                }
                [at, foot].map(|p| self.projector.project(p))
            }
        };
        for (p, name) in ends.into_iter().zip(["S", "S'"]) {
            if let Some(p) = p {
                self.mark(Layer::LightRays, p, name, Place::Above);
            }
        }
        if let [Some(a), Some(b)] = ends {
            self.line(Layer::LightRays, [a, b], None);
        }
    }
}
