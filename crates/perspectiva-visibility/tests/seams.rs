#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_camera::{Camera, Lens};
use perspectiva_geometry::{Point2, Point3, UprightBox, Vector3, clip_linear};
use perspectiva_projection::Projector;
use perspectiva_scene::{Category, Mesh, Object, Scene, shapes::*};
use perspectiva_visibility::{drawn_edges, seams};

fn upright(origin: Point3, size: Vector3, yaw: f64) -> UprightBox {
    UprightBox { origin, yaw, size }
}

fn object(category: Category, mesh: Mesh) -> Object {
    Object::new("", "", category, mesh)
}

fn between(a: Mesh, b: Mesh) -> Vec<Vec<Point3>> {
    let all = [object(Category::Floor, a), object(Category::Column, b)];
    let found = seams(all.iter().enumerate());
    assert!(
        found.iter().all(|(owner, _)| *owner == 0),
        "both are of the building"
    );
    found.into_iter().map(|f| f.1).collect()
}

fn length(runs: &[Vec<Point3>]) -> f64 {
    runs.iter()
        .flat_map(|r| r.windows(2))
        .map(|w| w[0].distance(w[1]))
        .sum()
}

fn slab() -> UprightBox {
    upright(Point3::new(-5.0, -5.0, -0.2), Vector3::new(10.0, 10.0, 0.2), 0.0)
}

#[test]
fn a_post_sunk_in_a_floor_is_ringed_once() {
    let post = |z: f64| {
        block(&upright(
            Point3::new(1.0, 1.0, z),
            Vector3::new(0.4, 0.3, 3.0),
            0.3,
        ))
    };
    let ring = between(block(&slab()), post(-0.1));
    assert_eq!(ring.len(), 1);
    // Four sides, whatever triangles the faces were cut in, and back to where it began.
    assert_eq!(ring[0].len(), 5, "{ring:?}");
    assert!(ring[0][0].distance(ring[0][4]) < 1e-9);
    assert!((length(&ring) - 1.4).abs() < 1e-6);
    assert!(ring[0].iter().all(|p| p.z.abs() < 1e-9));
    // Through and through, it has one above and one below.
    let two = between(block(&slab()), post(-1.0));
    assert!((length(&two) - 2.8).abs() < 1e-6);
}

#[test]
fn objects_that_touch_have_no_line_of_their_own() {
    let standing = |z: f64| block(&upright(Point3::new(0.0, 0.0, z), Vector3::splat(1.0), 0.0));
    // On the floor, and as files in single precision would put it: a hair in it, or over it.
    for z in [0.0, 3e-5, -3e-5] {
        assert!(between(block(&slab()), standing(z)).is_empty(), "{z}");
    }
    // Hung under it, side by side, and corner to corner.
    assert!(between(block(&slab()), standing(-1.2)).is_empty());
    for at in [
        Vector3::X,
        Vector3::new(1.0, 1.0, 0.0),
        Vector3::splat(1.0),
        Vector3::ZERO,
    ] {
        let next = block(&upright(at, Vector3::splat(1.0), 0.0));
        assert!(between(standing(0.0), next).is_empty(), "{at}");
    }
    // A pipe along the floor, which one of its sides touches.
    let pipe = Mesh {
        positions: cylinder(Point3::ZERO, 0.2, 2.0, 24)
            .positions
            .iter()
            .map(|p| Point3::new(p.z, p.x, p.y + 0.2))
            .collect(),
        ..cylinder(Point3::ZERO, 0.2, 2.0, 24)
    };
    assert!(between(block(&slab()), pipe).is_empty());
}

#[test]
fn a_mesh_divided_at_the_very_level_is_crossed_all_the_same() {
    // A post in two halves of one mesh, whose joint is flat and at floor level.
    let mut post = block(&upright(
        Point3::new(0.0, 0.0, -0.1),
        Vector3::new(1.0, 1.0, 0.1),
        0.0,
    ));
    let upper = block(&upright(Point3::ZERO, Vector3::splat(1.0), 0.0));
    let level = |m: &Mesh, z: f64| -> Vec<[u32; 3]> {
        let flat = |t: &[u32; 3]| m.corners(*t).unwrap().iter().all(|p| p.z == z);
        m.triangles.iter().copied().filter(|t| !flat(t)).collect()
    };
    post.triangles = level(&post, 0.0);
    let upper = Mesh {
        triangles: level(&upper, 0.0),
        ..upper
    };
    post.append(&upper);
    let post = post.welded(1e-6);
    let ring = between(block(&slab()), post);
    assert!((length(&ring) - 4.0).abs() < 1e-6, "{ring:?}");
    // A step in the post at that level is an edge of its own: it is not drawn twice.
    let mut stepped = block(&upright(
        Point3::new(0.0, 0.0, -0.1),
        Vector3::new(1.0, 1.0, 0.1),
        0.0,
    ));
    stepped.append(&block(&upright(
        Point3::new(0.25, 0.25, 0.0),
        Vector3::splat(0.5),
        0.0,
    )));
    assert!(between(block(&slab()), stepped.welded(1e-6)).is_empty());
}

/// Independent check: two boxes are two sets of half-spaces, so the line where two of their planes meet,
/// clipped to all the others, is what they have in common there.
#[test]
fn agrees_with_half_spaces() {
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = |lo: f64, hi: f64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        lo + (hi - lo) * (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    // Outward normals, and heights of the planes.
    let planes = |b: &UprightBox| -> Vec<(Vector3, f64)> {
        let middle = (0..8).map(|i| b.corner(i)).sum::<Point3>() / 8.0;
        let one = |(axis, half): (Vector3, f64)| [axis, -axis].map(|n| (n, n.dot(middle) + half));
        b.axes()
            .into_iter()
            .zip(b.size.to_array().map(|s| s / 2.0))
            .flat_map(one)
            .collect()
    };
    let mut crossed = 0;
    for _ in 0..200 {
        let mut any = || {
            let at = Point3::new(random(-1.0, 1.0), random(-1.0, 1.0), random(-1.0, 0.5));
            let size = Vector3::new(random(0.3, 2.0), random(0.3, 2.0), random(0.3, 2.0));
            upright(at, size, random(0.0, 3.0))
        };
        let (a, b) = (any(), any());
        let (pa, pb) = (planes(&a), planes(&b));
        let mut expected = 0.0;
        for (n, h) in &pa {
            for (m, k) in &pb {
                let way = n.cross(*m);
                if way.length() < 1e-9 {
                    continue;
                }
                // The point of the line nearest the origin, then both ways along it.
                let p = (m.cross(way) * *h + way.cross(*n) * *k) / way.length_squared();
                let u = way.normalize() * 10.0;
                let (from, to) = (p - u, p + u);
                let inside = pa
                    .iter()
                    .chain(&pb)
                    .filter(|q| *q != &(*n, *h) && *q != &(*m, *k));
                let kept = inside.into_iter().try_fold([0.0, 1.0], |r, (q, l)| {
                    clip_linear(r, l - q.dot(from), l - q.dot(to))
                });
                expected += kept.map_or(0.0, |[s, t]| (t - s) * 20.0);
            }
        }
        let found = length(&between(block(&a), block(&b)));
        assert!(
            (found - expected).abs() < 5e-3,
            "{found} and {expected}: {a:?} {b:?}"
        );
        crossed += i32::from(expected > 0.0);
    }
    assert!(crossed > 80, "{crossed}");
}

#[test]
fn the_line_is_seen_from_above_and_hidden_from_below() {
    let post = block(&upright(
        Point3::new(-0.2, -0.2, -0.1),
        Vector3::new(0.4, 0.4, 0.5),
        0.0,
    ));
    let scene = Scene {
        objects: vec![
            object(Category::Furniture, post),
            object(Category::Floor, block(&slab())),
        ],
        ..Scene::empty(slab())
    };
    let seen = |eye: Point3| -> f64 {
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
        c.look_at(Point3::ZERO);
        let edges = drawn_edges(&Projector::new(&c).unwrap(), &scene);
        let level = edges
            .iter()
            .filter(|e| e.object == 0 && e.visible && e.a.z.abs() + e.b.z.abs() < 1e-9);
        level.map(|e| e.a.distance(e.b)).sum()
    };
    // The two sides turned to the eye.
    assert!((seen(Point3::new(3.0, 2.0, 1.6)) - 0.8).abs() < 1e-3);
    assert_eq!(seen(Point3::new(3.0, 2.0, -3.0)), 0.0);
}
