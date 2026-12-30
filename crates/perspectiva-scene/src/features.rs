//! What a draughtsman looks for in a mesh before drawing it: circles, slopes and flights of steps.
//! They are measured on the mesh; what does not fit within the tolerances is left out.

use crate::{Mesh, TopoEdge};
use perspectiva_geometry::{Point3, Vector3, triangle_normal};
use std::collections::HashMap;

/// A circle whose polygon was found in a mesh, or one drawn by hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub center: Point3,
    /// Unit vector square to its plane.
    pub normal: Vector3,
    pub radius: f64,
}

/// Steps of one flight: the lines of the first and of the last nosing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub first: [Point3; 2],
    pub last: [Point3; 2],
    pub steps: usize,
}

/// An inclined plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slope {
    /// Unit normal, upwards.
    pub normal: Vector3,
    /// Square metres.
    pub area: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Features {
    pub circles: Vec<Circle>,
    /// The largest first; one for each direction.
    pub slopes: Vec<Slope>,
    pub flights: Vec<Flight>,
}

/// Fewest sides of a polygon standing for a circle.
const FEWEST_SIDES: usize = 10;
/// Relative gap between the corners of such a polygon and its circle.
const ROUNDNESS: f64 = 5e-3;
const SMALLEST_RADIUS: f64 = 0.02;
/// Square metres under which a slope is a detail.
const SMALLEST_SLOPE: f64 = 0.3;
/// Most features of a kind kept for an object.
const MOST: usize = 200;

impl Features {
    pub fn of(mesh: &Mesh, edges: &[TopoEdge]) -> Self {
        let facets = facets(mesh);
        let mut circles: Vec<Circle> = Vec::new();
        for f in &facets {
            // A polygon of `FEWEST_SIDES` sides takes two triangles less.
            if f.triangles.len() + 2 < FEWEST_SIDES || circles.len() >= MOST {
                continue;
            }
            for c in f.loops(mesh).iter().filter_map(|l| circle(l, f.normal)) {
                let same = |d: &Circle| {
                    (d.center - c.center).length() < 1e-3
                        && (d.radius - c.radius).abs() < 1e-3
                        && d.normal.dot(c.normal).abs() > 0.9999
                };
                if !circles.iter().any(same) {
                    circles.push(c);
                }
            }
        }
        let mut slopes: Vec<Slope> = Vec::new();
        for f in &facets {
            let n = if f.normal.z < 0.0 { -f.normal } else { f.normal };
            // Within a degree of level or upright, it is drawn as such.
            if n.z < 0.0175 || n.truncate().length() < 0.0175 {
                continue;
            }
            match slopes.iter_mut().find(|s| s.normal.dot(n) > 1.0 - 1e-7) {
                Some(s) => s.area += f.area,
                None => slopes.push(Slope {
                    normal: n,
                    area: f.area,
                }),
            }
            if slopes.len() > MOST {
                // A curved body, not planes.
                slopes.clear();
                break;
            }
        }
        slopes.retain(|s| s.area >= SMALLEST_SLOPE);
        slopes.sort_by(|a, b| b.area.total_cmp(&a.area));
        Self {
            circles,
            slopes,
            flights: flights(edges),
        }
    }
}

/// Triangles of one plane that touch by their sides.
struct Facet {
    normal: Vector3,
    area: f64,
    triangles: Vec<[u32; 3]>,
}

fn facets(mesh: &Mesh) -> Vec<Facet> {
    let normals: Vec<Option<Vector3>> = mesh
        .triangles
        .iter()
        .map(|t| mesh.corners(*t).and_then(triangle_normal))
        .collect();
    let mut sides: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            sides.entry((t[k], t[(k + 1) % 3])).or_default().push(i);
        }
    }
    let mut taken = vec![false; mesh.triangles.len()];
    let mut out = Vec::new();
    for start in 0..mesh.triangles.len() {
        let Some(normal) = normals[start].filter(|_| !taken[start]) else {
            continue;
        };
        taken[start] = true;
        let mut facet = Facet {
            normal,
            area: 0.0,
            triangles: Vec::new(),
        };
        let mut todo = vec![start];
        while let Some(i) = todo.pop() {
            let t = mesh.triangles[i];
            facet.triangles.push(t);
            if let Some([a, b, c]) = mesh.corners(t) {
                facet.area += (b - a).cross(c - a).length() / 2.0;
            }
            for k in 0..3 {
                for &j in sides.get(&(t[(k + 1) % 3], t[k])).into_iter().flatten() {
                    // Compared with the first, so that a gentle curve does not pass for a plane.
                    if !taken[j] && normals[j].is_some_and(|n| n.dot(normal) > 1.0 - 1e-8) {
                        taken[j] = true;
                        todo.push(j);
                    }
                }
            }
        }
        out.push(facet);
    }
    out
}

impl Facet {
    /// Its outline and those of its holes. One that crosses itself is left out.
    fn loops(&self, mesh: &Mesh) -> Vec<Vec<Point3>> {
        let mut next: HashMap<u32, u32> = HashMap::new();
        let mut order = Vec::new();
        let inner: std::collections::HashSet<(u32, u32)> = self
            .triangles
            .iter()
            .flat_map(|t| (0..3).map(|k| (t[k], t[(k + 1) % 3])))
            .collect();
        for t in &self.triangles {
            for k in 0..3 {
                let (i, j) = (t[k], t[(k + 1) % 3]);
                if !inner.contains(&(j, i)) {
                    order.push(i);
                    if next.insert(i, j).is_some() {
                        return Vec::new();
                    }
                }
            }
        }
        let mut out = Vec::new();
        for start in order {
            let mut points = Vec::new();
            let mut at = start;
            while let Some(to) = next.remove(&at) {
                points.extend(mesh.positions.get(at as usize));
                at = to;
            }
            if at == start && points.len() >= FEWEST_SIDES {
                out.push(points);
            }
        }
        out
    }
}

/// The circle a closed polygon stands for.
fn circle(points: &[Point3], normal: Vector3) -> Option<Circle> {
    let n = points.len();
    // Corners on a straight side say nothing of the shape.
    let corners: Vec<Point3> = (0..n)
        .filter(|i| {
            let (a, b, c) = (points[(i + n - 1) % n], points[*i], points[(i + 1) % n]);
            triangle_normal([a, b, c]).is_some() && (b - a).normalize().dot((c - b).normalize()) < 1.0 - 1e-6
        })
        .map(|i| points[i])
        .collect();
    let n = corners.len();
    if n < FEWEST_SIDES {
        return None;
    }
    let (a, b, c) = (corners[0], corners[n / 3], corners[2 * n / 3]);
    let (u, v) = (b - a, c - a);
    let w = u.cross(v);
    let square = w.length_squared();
    if square <= 0.0 {
        return None;
    }
    let center = a + (v.length_squared() * w.cross(u) + u.length_squared() * v.cross(w)) / (2.0 * square);
    let radius = (a - center).length();
    let round = corners
        .iter()
        .all(|p| ((*p - center).length() - radius).abs() < ROUNDNESS * radius);
    // No side longer than that of an octagon: a flat is not part of a circle.
    let even = (0..n).all(|i| (corners[(i + 1) % n] - corners[i]).length() < 0.77 * radius);
    (round && even && radius >= SMALLEST_RADIUS && radius.is_finite()).then_some(Circle {
        center,
        normal,
        radius,
    })
}

/// Flights are level edges that climb by equal steps.
fn flights(edges: &[TopoEdge]) -> Vec<Flight> {
    const RISE: std::ops::Range<f64> = 0.10..0.25;
    const RUN: std::ops::Range<f64> = 0.15..0.50;
    const GAP: f64 = 0.004;
    let level: Vec<[Point3; 2]> = edges
        .iter()
        .filter(|e| e.is_crease() && (e.b.z - e.a.z).abs() < GAP && (e.b - e.a).length() > 0.4)
        .map(|e| {
            // Both ends in the same order on every step.
            let d = e.b - e.a;
            if d.x > 1e-6 || (d.x.abs() <= 1e-6 && d.y > 0.0) {
                [e.a, e.b]
            } else {
                [e.b, e.a]
            }
        })
        .take(2000)
        .collect();
    let next = |e: &[Point3; 2], step: Vector3| {
        level
            .iter()
            .find(|f| (f[0] - e[0] - step).length() < GAP && (f[1] - e[1] - step).length() < GAP)
    };
    let mut out: Vec<Flight> = Vec::new();
    for first in &level {
        for second in &level {
            let step = second[0] - first[0];
            let along = (first[1] - first[0]).normalize();
            let run = (step - along * step.dot(along)).truncate().length();
            if !RISE.contains(&step.z)
                || !RUN.contains(&run)
                || (second[1] - first[1] - step).length() > GAP
                || next(first, -step).is_some()
            {
                continue;
            }
            let (mut last, mut steps) = (second, 2);
            while let Some(e) = next(last, step) {
                (last, steps) = (e, steps + 1);
            }
            if steps < 4 {
                continue;
            }
            // The front and the back of the steps climb alike: one of them is enough.
            let way = (last[0] - first[0]).normalize();
            let known = out
                .iter()
                .any(|f| (f.last[0] - f.first[0]).normalize().dot(way) > 1.0 - 1e-6);
            if !known && out.len() < MOST {
                out.push(Flight {
                    first: *first,
                    last: *last,
                    steps,
                });
            }
        }
    }
    out
}
