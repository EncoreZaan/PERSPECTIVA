//! The faces a cut gives to solids, against rays shot through space: a point of the plane is in a
//! solid when a ray from it leaves it an odd number of times. Neither knows of the other.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_geometry::{Plane3, Point3, UprightBox, Vector3};
use perspectiva_scene::{Category, Mesh, Object, Scene, shapes::*};

struct Dice(u64);

impl Dice {
    /// From 0 to 1.
    fn roll(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as f64 / (1u64 << 31) as f64
    }

    fn within(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.roll()
    }
}

fn upright(origin: Point3, size: Vector3, yaw: f64) -> UprightBox {
    UprightBox { origin, yaw, size }
}

fn scene(meshes: Vec<Mesh>) -> Scene {
    let mut s = Scene::empty(upright(Point3::ZERO, Vector3::ONE, 0.0));
    let all = meshes.into_iter().enumerate();
    s.objects = all
        .map(|(i, m)| Object::new(i.to_string(), "", Category::Wall, m))
        .collect();
    s
}

/// A tube standing up: a solid with a hole through it, all of one piece.
fn tube(base: Point3, [inner, outer, height]: [f64; 3], sides: u32) -> Mesh {
    let ring = |r: f64, z: f64| {
        (0..sides).map(move |i| {
            let (s, c) = (std::f64::consts::TAU * f64::from(i) / f64::from(sides)).sin_cos();
            base + Point3::new(r * c, r * s, z)
        })
    };
    let positions = ring(outer, 0.0)
        .chain(ring(outer, height))
        .chain(ring(inner, height))
        .chain(ring(inner, 0.0))
        .collect();
    let mut triangles = Vec::new();
    for i in 0..sides {
        let j = (i + 1) % sides;
        for k in 0..4 {
            let (a, b) = (k * sides, ((k + 1) % 4) * sides);
            triangles.extend([[a + i, a + j, b + j], [a + i, b + j, b + i]]);
        }
    }
    Mesh { positions, triangles }
}

fn crossings(faces: impl Iterator<Item = [Point3; 3]>, from: Point3, way: Vector3) -> usize {
    faces
        .filter(|[a, b, c]| {
            let (u, v) = (*b - *a, *c - *a);
            let h = way.cross(v);
            let det = u.dot(h);
            let s = (from - *a) / det;
            let (x, q) = (s.dot(h), s.cross(u));
            let y = way.dot(q);
            x >= 0.0 && y >= 0.0 && x + y <= 1.0 && v.dot(q) > 0.0
        })
        .count()
}

fn covered(caps: &[(usize, [Point3; 3])], p: Point3, n: Vector3) -> bool {
    caps.iter().any(|(_, [a, b, c])| {
        let sides = [(a, b), (b, c), (c, a)].map(|(u, v)| (*v - *u).cross(p - *u).dot(n));
        sides.iter().all(|s| *s >= 0.0) || sides.iter().all(|s| *s <= 0.0)
    })
}

#[test]
fn what_is_filled_is_what_is_solid() {
    let mut dice = Dice(7);
    let (mut inside, mut asked) = (0, 0);
    for round in 0..60 {
        let at = |dice: &mut Dice| {
            Point3::new(
                dice.within(-2.0, 2.0),
                dice.within(-2.0, 2.0),
                dice.within(-1.0, 1.0),
            )
        };
        let size = Vector3::new(
            dice.within(0.5, 3.0),
            dice.within(0.2, 3.0),
            dice.within(0.5, 3.0),
        );
        let all = vec![
            block(&upright(at(&mut dice), size, dice.within(0.0, 3.0))),
            tube(at(&mut dice), [0.4, 0.7, 2.0], 9),
            cylinder(at(&mut dice), 0.8, 1.5, 24),
        ];
        let s = scene(all);
        // Standing, level and leaning cuts, two at a time.
        let normal = match round % 3 {
            0 => Vector3::new(dice.within(-1.0, 1.0), dice.within(-1.0, 1.0), 0.0),
            1 => Vector3::Z,
            _ => Vector3::new(
                dice.within(-1.0, 1.0),
                dice.within(-1.0, 1.0),
                dice.within(-1.0, 1.0),
            ),
        };
        let plane = Plane3::through(at(&mut dice), normal).unwrap();
        let other = Plane3::through(at(&mut dice), Vector3::new(dice.within(-1.0, 1.0), 1.0, 0.0)).unwrap();
        let caps = s.caps(&[plane, other]);
        for (i, o) in s.objects.iter().enumerate() {
            let own: Vec<_> = caps
                .iter()
                .filter(|(j, t)| *j == i && t.iter().all(|p| plane.signed_distance(*p).abs() < 1e-9))
                .copied()
                .collect();
            let [lo, hi] = o.bounds;
            for _ in 0..60 {
                let p = lo + (hi - lo) * Point3::new(dice.roll(), dice.roll(), dice.roll());
                let p = p - plane.normal * plane.signed_distance(p);
                if other.signed_distance(p) < 1e-6 {
                    continue;
                }
                let way = Vector3::new(0.31, 0.52, 0.79).normalize();
                let solid = crossings(o.mesh.faces(), p, way) % 2 == 1;
                assert_eq!(
                    covered(&own, p, plane.normal),
                    solid,
                    "round {round}, object {i}, {p}"
                );
                (inside, asked) = (inside + usize::from(solid), asked + 1);
            }
        }
    }
    assert!(inside > 500 && asked - inside > 500, "{inside} of {asked}");
}

#[test]
fn a_sheet_is_not_a_solid_and_solids_touching_are_whole() {
    let mut sheet = Mesh::default();
    sheet.add_quad([
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(2.0, 0.0, 0.0),
        Point3::new(2.0, 0.0, 2.0),
        Point3::new(0.0, 0.0, 2.0),
    ]);
    let plane = Plane3::through(Point3::new(1.0, 0.0, 0.0), Vector3::X).unwrap();
    assert!(scene(vec![sheet]).caps(&[plane]).is_empty());

    // Two layers of a wall, in one object, sharing a face; and a core put inside another solid.
    let mut layers = block(&upright(Point3::ZERO, Vector3::new(2.0, 0.1, 1.0), 0.0));
    layers.append(&block(&upright(
        Point3::new(0.0, 0.1, 0.0),
        Vector3::new(2.0, 0.2, 1.0),
        0.0,
    )));
    let mut core = block(&upright(Point3::ZERO, Vector3::new(2.0, 0.3, 1.0), 0.0));
    core.append(&block(&upright(
        Point3::new(0.0, 0.1, 0.1),
        Vector3::new(2.0, 0.1, 0.5),
        0.0,
    )));
    for m in [layers, core] {
        let caps = scene(vec![m]).caps(&[plane]);
        for (y, z) in [(0.05, 0.5), (0.15, 0.3), (0.25, 0.9)] {
            assert!(covered(&caps, Point3::new(1.0, y, z), Vector3::X), "{y} {z}");
        }
    }
}
