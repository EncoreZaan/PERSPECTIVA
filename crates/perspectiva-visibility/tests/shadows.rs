#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Shadows against rays thrown one by one at the triangles.
use perspectiva_geometry::{Point3, UprightBox, Vector3};
use perspectiva_scene::shapes::block;
use perspectiva_visibility::{Light, Shadows};

type Face = [Point3; 3];

fn blocks() -> Vec<Face> {
    let block = |x, y, z, sx, sy, sz, yaw| {
        block(&UprightBox {
            origin: Point3::new(x, y, z),
            yaw,
            size: Vector3::new(sx, sy, sz),
        })
    };
    [
        block(0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0),
        block(2.0, 0.5, 0.0, 0.4, 2.0, 1.7, 0.4),
        block(-1.5, 1.2, 0.3, 0.8, 0.3, 0.2, 1.1),
        // Wholly in the shadow of the first for many lights.
        block(0.4, 0.4, 0.1, 0.2, 0.2, 0.2, 0.0),
    ]
    .iter()
    .flat_map(|m| m.faces().collect::<Vec<_>>())
    .collect()
}

/// Möller and Trumbore: how far along `way` a ray meets a triangle.
fn meets(from: Point3, way: Vector3, [a, b, c]: Face) -> Option<f64> {
    let (u, v) = (b - a, c - a);
    let h = way.cross(v);
    let det = u.dot(h);
    if det.abs() < 1e-12 {
        return None;
    }
    let s = from - a;
    let x = s.dot(h) / det;
    let q = s.cross(u);
    let y = way.dot(q) / det;
    let t = v.dot(q) / det;
    (x >= 0.0 && y >= 0.0 && x + y <= 1.0).then_some(t)
}

fn dark(p: Point3, light: Light, faces: &[Face]) -> bool {
    let way = light.toward(p);
    let end = if matches!(light, Light::Sun(_)) {
        f64::INFINITY
    } else {
        1.0
    };
    faces
        .iter()
        .any(|f| meets(p, way, *f).is_some_and(|t| t > 1e-9 && t < end))
}

fn lights() -> Vec<Light> {
    vec![
        Light::Sun(Vector3::new(0.3, -0.8, 0.9).normalize()),
        Light::Sun(Vector3::new(-1.0, 0.2, 0.35).normalize()),
        Light::Sun(Vector3::Z),
        Light::Lamp(Point3::new(0.6, -1.3, 2.2)),
        Light::Lamp(Point3::new(1.5, 0.9, 1.1)),
        Light::Lamp(Point3::new(-0.7, 2.6, 0.4)),
    ]
}

#[test]
fn the_dark_parts_of_a_line_are_those_no_ray_reaches() {
    let faces = blocks();
    let mut compared = 0;
    for light in lights() {
        let shadows = Shadows::new(light, &faces);
        for k in 0..60 {
            // Lines on the ground and over it, none along a side of a block.
            let y = -3.0 + 0.1031 * f64::from(k);
            let (a, b) = (
                Point3::new(-4.0, y, 0.001 + 0.013 * f64::from(k)),
                Point3::new(4.5, y + 0.37, 0.002),
            );
            let spans = shadows.split(a, b);
            for s in spans {
                // Away from the ends of a span, where rounding decides.
                for i in 1..8 {
                    let t = s.range[0] + (s.range[1] - s.range[0]) * f64::from(i) / 8.0;
                    let p = a.lerp(b, t);
                    assert_eq!(!s.visible, dark(p, light, &faces), "{light:?} {p}");
                    assert_eq!(shadows.hides(p), dark(p, light, &faces), "{light:?} {p}");
                    compared += 1;
                }
            }
        }
    }
    assert!(compared > 3000, "{compared}");
}

#[test]
fn a_border_is_on_the_face_and_on_the_rays_of_its_edge() {
    let ground = [
        Point3::new(-30.0, -30.0, 0.0),
        Point3::new(30.0, -30.0, 0.0),
        Point3::new(0.0, 45.0, 0.0),
    ];
    let (a, b) = (Point3::new(0.0, 0.0, 1.0), Point3::new(1.0, 0.4, 1.3));
    for light in [
        Light::Sun(Vector3::new(0.3, -0.8, 0.9).normalize()),
        Light::Lamp(Point3::new(0.6, -1.3, 2.2)),
    ] {
        let border = light.border(a, b, ground).unwrap();
        // Each end is where the ray by an end of the edge meets the ground.
        for (p, q) in [a, b].into_iter().zip(border) {
            let way = -light.toward(p);
            let hit = p + way * meets(p, way, ground).unwrap();
            assert!((hit - border[0]).length().min((hit - border[1]).length()) < 1e-9);
            assert!(q.z.abs() < 1e-12);
        }
    }
    // Behind the edge, towards the light, there is none.
    let above = ground.map(|p| p.with_z(8.0));
    assert!(Light::Sun(Vector3::Z).border(a, b, above).is_none());
}

#[test]
fn what_one_face_covers_is_all_in_the_dark() {
    let faces = blocks();
    let mut covered = 0;
    for light in lights() {
        let shadows = Shadows::new(light, &faces);
        for i in 0..2000 {
            let r = |k: u32| f64::from((i * 7919 + k * 104_729) % 1000) / 1000.0;
            let p = Point3::new(r(1) * 5.0 - 2.0, r(2) * 5.0 - 2.0, r(3) * 0.2);
            let q = p + Vector3::new(r(4) - 0.5, r(5) - 0.5, 0.0) * 0.3;
            if shadows.covers(&[p, q]) {
                covered += 1;
                for t in [0.0, 0.3, 0.5, 0.9, 1.0] {
                    assert!(dark(p.lerp(q, t), light, &faces));
                }
            }
        }
    }
    assert!(covered > 300, "{covered}");
}
