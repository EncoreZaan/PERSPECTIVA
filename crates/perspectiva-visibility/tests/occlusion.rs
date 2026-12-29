#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_camera::{Camera, Lens};
use perspectiva_geometry::{Point2, Point3, UprightBox, Vector3};
use perspectiva_projection::Projector;
use perspectiva_scene::{Category, Mesh, Object, Scene, shapes::*};
use perspectiva_visibility::{Occluders, Span, drawn_edges};

fn looking_at(eye: Point3, target: Point3) -> Projector {
    let lens = Lens {
        focal: 30.0,
        aspect: 1.4,
        shift: Point2::ZERO,
    };
    let mut c = Camera {
        eye,
        heading: 0.0,
        pitch: 0.0,
        lens,
        near: 0.05,
    };
    c.look_at(target);
    Projector::new(&c).unwrap()
}

fn cube(origin: Point3, size: f64) -> UprightBox {
    UprightBox {
        origin,
        yaw: 0.0,
        size: Vector3::splat(size),
    }
}

fn scene(meshes: Vec<Mesh>) -> Scene {
    let object = |(i, mesh)| Object {
        id: format!("{i}"),
        name: String::new(),
        category: Category::Furniture,
        visible: true,
        mesh,
    };
    let objects = meshes.into_iter().enumerate().map(object).collect();
    Scene {
        objects,
        volume: cube(Point3::ZERO, 1.0),
        interior: false,
    }
}

fn length(s: &Scene, p: &Projector, object: usize, visible: bool) -> f64 {
    let edges = drawn_edges(p, s);
    edges
        .iter()
        .filter(|e| e.object == object && e.visible == visible)
        .map(|e| (e.b - e.a).length())
        .sum()
}

#[test]
fn a_cube_hides_the_three_edges_of_its_far_corner() {
    let s = scene(vec![block(&cube(Point3::ZERO, 1.0))]);
    // Also exactly on the diagonal, where far edges run right behind near ones.
    for eye in [
        Point3::new(4.0, 3.0, 2.5),
        Point3::new(-3.0, 5.0, 1.7),
        Point3::splat(3.0),
        Point3::new(4.0, 4.0, 1.6),
    ] {
        let p = looking_at(eye, Point3::splat(0.5));
        assert!(
            (length(&s, &p, 0, true) - 9.0).abs() < 1e-3,
            "from {eye}: {}",
            length(&s, &p, 0, true)
        );
        assert!((length(&s, &p, 0, false) - 3.0).abs() < 1e-3);
    }
}

#[test]
fn a_screen_hides_exactly_its_shadow() {
    // A screen 1 m wide halfway to a wall hides 2 m of it.
    let p = looking_at(Point3::ZERO, Point3::X);
    let mut screen = Mesh::default();
    let at = |y, z| Point3::new(2.0, y, z);
    screen.add_quad([at(-0.5, -1.0), at(0.5, -1.0), at(0.5, 1.0), at(-0.5, 1.0)]);
    let o = Occluders::new(&p, screen.faces());
    let spans = o.split(Point3::new(4.0, -4.0, 0.0), Point3::new(4.0, 4.0, 0.0));
    let expected = [
        ([0.0, 0.375], true),
        ([0.375, 0.625], false),
        ([0.625, 1.0], true),
    ];
    assert_eq!(spans.len(), 3);
    for (s, (r, visible)) in spans.iter().zip(expected) {
        assert_eq!(s.visible, visible);
        assert!(
            (s.range[0] - r[0]).abs() < 1e-6 && (s.range[1] - r[1]).abs() < 1e-6,
            "{s:?}"
        );
    }
    // In front of the screen, everything shows.
    let front = o.split(Point3::new(1.0, -4.0, 0.0), Point3::new(1.0, 4.0, 0.0));
    assert_eq!(
        front,
        [Span {
            range: [0.0, 1.0],
            visible: true
        }]
    );
}

#[test]
fn furniture_hides_the_wall_behind_it_but_not_its_own_contact_lines() {
    let room = UprightBox {
        origin: Point3::ZERO,
        yaw: 0.0,
        size: Vector3::new(5.0, 4.0, 2.5),
    };
    let sofa = standing(Point3::new(2.5, 3.5, 0.0), Vector3::new(2.0, 1.0, 0.8), 0.0);
    let p = looking_at(Point3::new(2.5, 0.3, 1.6), Point3::new(2.5, 4.0, 1.6));
    let floor_line = [room.corner(2), room.corner(3)];
    let s = scene(vec![
        floor(&room),
        wall(&WallFrame::new(&room, 1), &[]),
        block(&sofa),
    ]);
    let o = Occluders::of_scene(&p, &s);
    let hidden: f64 = o
        .split(floor_line[0], floor_line[1])
        .iter()
        .filter(|s| !s.visible)
        .map(|s| s.range[1] - s.range[0])
        .sum();
    // Hidden by the sofa's front, 2 m wide at 2.7 m, projected on the wall at 3.7 m.
    assert!((hidden * 5.0 - 2.0 * 3.7 / 2.7).abs() < 1e-3, "{}", hidden * 5.0);
    // The front lower edge of the sofa lies on the floor and shows whole.
    let front = o.split(sofa.corner(0), sofa.corner(1));
    assert!(front.iter().all(|s| s.visible));
}

#[test]
fn what_the_cutting_plane_removes_hides_nothing() {
    let lens = Lens {
        focal: 30.0,
        aspect: 1.4,
        shift: Point2::ZERO,
    };
    let mut c = Camera {
        eye: Point3::ZERO,
        heading: 0.0,
        pitch: 0.0,
        lens,
        near: 0.05,
    };
    let block = block(&standing(
        Point3::new(1.5, 0.0, -1.0),
        Vector3::new(1.0, 2.0, 2.0),
        0.0,
    ));
    let line = [Point3::new(4.0, -0.5, 0.0), Point3::new(4.0, 0.5, 0.0)];
    let shows = |c: &Camera| {
        let o = Occluders::new(&Projector::new(c).unwrap(), block.faces());
        o.split(line[0], line[1]).iter().all(|s| s.visible)
    };
    assert!(!shows(&c));
    c.near = 2.5;
    assert!(shows(&c));
}

/// Independent check: Möller–Trumbore rays from the eye, against the analytic intervals.
#[test]
fn agrees_with_ray_casting() {
    fn hit(eye: Point3, to: Point3, [a, b, c]: [Point3; 3]) -> bool {
        let d = to - eye;
        let (e1, e2) = (b - a, c - a);
        let h = d.cross(e2);
        let det = e1.dot(h);
        if det.abs() < 1e-12 {
            return false;
        }
        let s = eye - a;
        let u = s.dot(h) / det;
        let q = s.cross(e1);
        let v = d.dot(q) / det;
        let t = e2.dot(q) / det;
        u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 1e-6 && t < 1.0 - 1e-4
    }
    // A small deterministic generator: the test must not change from run to run.
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut random = |lo: f64, hi: f64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        lo + (hi - lo) * (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut meshes = Vec::new();
    for _ in 0..14 {
        let centre = Point3::new(random(-2.0, 2.0), random(-2.0, 2.0), random(0.0, 1.0));
        let size = Vector3::new(random(0.2, 1.2), random(0.2, 1.2), random(0.2, 1.5));
        meshes.push(block(&standing(centre, size, random(0.0, 3.0))));
    }
    meshes.push(cylinder(Point3::new(0.3, 0.1, 0.0), 0.4, 1.8, 24));
    let s = scene(meshes);
    let (mut checked, mut wrong) = (0, 0);
    for eye in [
        Point3::new(6.0, 1.0, 1.6),
        Point3::new(-4.0, -5.0, 1.6),
        Point3::new(0.5, 6.0, 3.0),
    ] {
        let p = looking_at(eye, Point3::new(0.0, 0.0, 0.7));
        for e in drawn_edges(&p, &s) {
            for k in 1..8 {
                let q = e.a.lerp(e.b, f64::from(k) / 8.0);
                let hidden = s
                    .objects
                    .iter()
                    .flat_map(|o| o.mesh.faces())
                    .any(|t| hit(eye, q, t));
                checked += 1;
                wrong += i32::from(hidden == e.visible);
            }
        }
    }
    assert!(checked > 5000, "{checked}");
    // Samples grazing an outline may fall either side of the two methods' tolerances.
    assert!(wrong * 1000 < checked, "{wrong} of {checked} samples disagree");
}
