//! Checks against values worked out by hand and against the defining properties of a perspective.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_camera::{Camera, Lens, Placement, Side, ViewPreset, compose};
use perspectiva_geometry::{DVec4, Line2, Point2, Point3, UprightBox, Vector3};
use perspectiva_projection::*;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

const ROOM: UprightBox = UprightBox {
    origin: Point3::ZERO,
    yaw: 0.0,
    size: Vector3::new(5.0, 4.0, 2.5),
};

fn camera(eye: Point3, heading: f64, pitch: f64, focal: f64) -> Camera {
    let lens = Lens {
        focal,
        aspect: 1.5,
        shift: Point2::ZERO,
    };
    Camera {
        eye,
        heading,
        pitch,
        lens,
        near: 0.05,
    }
}

fn projector(c: &Camera) -> Projector {
    Projector::new(c).unwrap()
}

fn near(a: Point2, b: Point2, tolerance: f64) {
    assert!((a - b).length() < tolerance, "{a} is not {b}");
}

#[test]
fn hand_computed_frontal_projection() {
    // Eye at 1.60 m looking north, focal 40 mm: a point 4 m ahead is drawn at a hundredth.
    let p = projector(&camera(Point3::new(2.5, -1.0, 1.6), FRAC_PI_2, 0.0, 40.0));
    let at = |x, y, z| p.project(Point3::new(x, y, z)).unwrap();
    near(at(2.5, 3.0, 1.6), Point2::ZERO, 1e-12);
    near(at(0.5, 3.0, 0.0), Point2::new(-20.0, -16.0), 1e-12);
    near(at(4.5, 3.0, 2.6), Point2::new(20.0, 10.0), 1e-12);
    // Twice as far, half as large.
    near(at(4.5, 7.0, 2.6), Point2::new(10.0, 5.0), 1e-12);
}

#[test]
fn one_point_perspective() {
    let p = projector(&camera(Point3::new(1.2, -3.0, 1.6), FRAC_PI_2, 0.0, 40.0));
    assert_eq!(p.kind(&ROOM), PerspectiveKind::OnePoint);
    let [x, y, z] = ROOM.axes();
    // The only finite vanishing point is the principal point; widths and heights stay parallel.
    near(
        p.vanishing_point(y).unwrap().finite().unwrap(),
        Point2::ZERO,
        1e-12,
    );
    let VanishingPoint::Infinite(dx) = p.vanishing_point(x).unwrap() else {
        panic!("x must stay parallel")
    };
    let VanishingPoint::Infinite(dz) = p.vanishing_point(z).unwrap() else {
        panic!("z must stay parallel")
    };
    assert!(dx.y.abs() < 1e-12 && dz.x.abs() < 1e-12);
    // The back wall keeps its proportions.
    let a = p.project(ROOM.corner(2)).unwrap();
    let b = p.project(ROOM.corner(7)).unwrap();
    assert!(((b.x - a.x) / (b.y - a.y) - 5.0 / 2.5).abs() < 1e-12);
}

#[test]
fn two_point_perspective_at_45_degrees() {
    for focal in [20.0, 38.6, 85.0] {
        let p = projector(&camera(Point3::new(0.4, 0.3, 1.6), FRAC_PI_4, 0.0, focal));
        assert_eq!(p.kind(&ROOM), PerspectiveKind::TwoPoint);
        let [x, y, z] = ROOM.axes();
        // tan 45° = 1: each vanishing point is one focal length from the principal point.
        near(
            p.vanishing_point(x).unwrap().finite().unwrap(),
            Point2::new(focal, 0.0),
            1e-10,
        );
        near(
            p.vanishing_point(y).unwrap().finite().unwrap(),
            Point2::new(-focal, 0.0),
            1e-10,
        );
        assert!(matches!(p.vanishing_point(z), Some(VanishingPoint::Infinite(_))));
    }
}

#[test]
fn horizontal_vanishing_points_see_each_other_at_a_right_angle() {
    // Classic construction: seen from the eye, PF1 and PF2 are 90° apart, so PF1·PF2 = -f².
    for degrees in [10.0, 30.0, 60.0, 80.0] {
        let p = projector(&camera(Point3::Z, f64::to_radians(degrees), 0.0, 35.0));
        let [x, y, _] = ROOM.axes();
        let a = p.vanishing_point(x).unwrap().finite().unwrap();
        let b = p.vanishing_point(y).unwrap().finite().unwrap();
        assert!((a.dot(b) + 35.0 * 35.0).abs() < 1e-8);
    }
}

#[test]
fn three_point_perspective_has_the_principal_point_as_orthocentre() {
    let pitch = f64::to_radians(-20.0);
    let p = projector(&camera(Point3::new(0.0, 0.0, 1.6), 0.6, pitch, 40.0));
    assert_eq!(p.kind(&ROOM), PerspectiveKind::ThreePoint);
    let v = ROOM
        .axes()
        .map(|d| p.vanishing_point(d).unwrap().finite().unwrap());
    // Vertical vanishing point: f / tan(pitch) below the centre when looking down.
    near(v[2], Point2::new(0.0, 40.0 / pitch.tan()), 1e-9);
    // Altitudes of the triangle of vanishing points cross at the principal point (0, 0).
    for i in 0..3 {
        let (a, b, c) = (v[i], v[(i + 1) % 3], v[(i + 2) % 3]);
        assert!(a.dot(b - c).abs() < 1e-7);
    }
}

#[test]
fn horizon_is_level_at_eye_height() {
    let eye = Point3::new(0.0, 0.0, 1.6);
    let p = projector(&camera(eye, 0.3, 0.0, 40.0));
    let h = p.horizon().unwrap();
    assert!(h.distance(Point2::ZERO) < 1e-12 && h.direction.y.abs() < 1e-12);
    // Whatever stands as high as the eye is drawn on it.
    let q = p.project(Point3::new(7.0, 1.0, 1.6)).unwrap();
    assert!(h.distance(q) < 1e-12);
    // Inclined by a, it moves by f·tan a the other way, and still holds PF1 and PF2.
    let p = projector(&camera(eye, 0.3, -0.35, 40.0));
    let h = p.horizon().unwrap();
    assert!((h.point.y - 40.0 * 0.35_f64.tan()).abs() < 1e-10);
    for d in &ROOM.axes()[..2] {
        assert!(h.distance(p.vanishing_point(*d).unwrap().finite().unwrap()) < 1e-9);
    }
}

#[test]
fn parallel_lines_run_to_their_vanishing_point() {
    for (heading, pitch) in [(FRAC_PI_4, 0.0), (0.3, -0.3), (1.1, 0.25), (FRAC_PI_2, 0.0)] {
        let p = projector(&camera(Point3::new(1.0, 1.0, 1.6), heading, pitch, 38.0));
        for (axis, d) in ROOM.axes().into_iter().enumerate() {
            for [a, b] in ROOM.edges_along(axis) {
                let Some([ia, ib]) = p.project_segment(a, b) else {
                    continue;
                };
                let line = Line2::through(ia, ib);
                match p.vanishing_point(d).unwrap() {
                    VanishingPoint::Finite(v) => {
                        // Lines through the eye project to a point; others must hold v.
                        let Some(line) = line else { continue };
                        let scale = (v - ia).length().max((ia - ib).length()).max(1.0);
                        assert!(
                            line.distance(v) < 1e-7 * scale * scale,
                            "axis {axis}: {}",
                            line.distance(v)
                        );
                    }
                    VanishingPoint::Infinite(dir) => {
                        assert!(line.unwrap().direction.perp_dot(dir).abs() < 1e-9);
                    }
                }
            }
        }
    }
}

#[test]
fn vanishing_point_is_the_limit_of_projections() {
    let p = projector(&camera(Point3::new(1.0, 1.0, 1.6), 0.5, -0.2, 38.0));
    let d = Vector3::new(0.8, 0.5, 0.1);
    let v = p.vanishing_point(d).unwrap().finite().unwrap();
    let mut last = f64::INFINITY;
    for s in [1e1, 1e3, 1e5, 1e7] {
        let gap = (p.project(Point3::new(2.0, 3.0, 0.0) + d * s).unwrap() - v).length();
        assert!(gap < last);
        last = gap;
    }
    assert!(last < 1e-4);
    assert_eq!(p.vanishing_point(-d), p.vanishing_point(d));
    assert_eq!(p.vanishing_point(Vector3::ZERO), None);
}

#[test]
fn points_behind_the_eye_are_never_drawn() {
    let p = projector(&camera(Point3::ZERO, 0.0, 0.0, 40.0));
    assert_eq!(p.project(Point3::new(-1.0, 0.2, 0.0)), None);
    assert_eq!(p.project(Point3::ZERO), None);
    assert_eq!(
        p.project_segment(Point3::new(-2.0, 1.0, 0.0), Point3::new(-1.0, 1.0, 0.0)),
        None
    );
    // A segment through the cutting plane is cut on it.
    let [a, b] = p
        .project_segment(Point3::new(-1.0, 1.0, 0.0), Point3::new(1.0, 1.0, 0.0))
        .unwrap();
    assert!((a.x + 40.0 / 0.05).abs() < 1e-6 && (b.x + 40.0).abs() < 1e-12);
}

#[test]
fn sights_go_back_through_what_they_show() {
    let p = projector(&camera(Point3::new(1.0, 1.0, 1.6), 0.8, -0.3, 30.0));
    let q = Point3::new(4.0, 3.5, 0.7);
    let ray = p.sight(p.project(q).unwrap());
    assert!((ray.at((q - p.eye()).length()) - q).length() < 1e-12);
}

#[test]
fn graphics_matrix_gives_the_same_picture() {
    let mut c = camera(Point3::new(1.0, -2.0, 1.6), 1.2, -0.15, 42.0);
    c.lens.shift = Point2::new(1.5, -3.0);
    let p = projector(&c);
    let m = p.clip_matrix(100.0);
    for i in 0..8 {
        let q = ROOM.corner(i);
        let h = m * DVec4::new(q.x, q.y, q.z, 1.0);
        let image = p.window().center() + Point2::new(h.x, h.y) / h.w * p.window().size() / 2.0;
        near(image, p.project(q).unwrap(), 1e-10);
        assert!((0.0..=1.0).contains(&(h.z / h.w)));
    }
}

#[test]
fn presets_give_the_perspective_they_name() {
    for yaw in [0.0, 0.4, 2.0] {
        let room = UprightBox { yaw, ..ROOM };
        for side in [Side::Interior, Side::Exterior] {
            for quarter in 0..4 {
                let kind = |preset| {
                    let c = compose(&room, side, preset, 1.6, Lens::with_field_of_view(50.0, 1.4));
                    projector(&c).kind(&room)
                };
                let angle = FRAC_PI_4;
                let placement = Placement::Cutaway;
                assert_eq!(
                    kind(ViewPreset::Frontal { quarter, placement }),
                    PerspectiveKind::OnePoint
                );
                assert_eq!(
                    kind(ViewPreset::Oblique { quarter, angle }),
                    PerspectiveKind::TwoPoint
                );
                assert_eq!(
                    kind(ViewPreset::Inclined { quarter, angle }),
                    PerspectiveKind::ThreePoint
                );
            }
        }
    }
}

#[test]
fn cutaway_frontal_view_shows_the_whole_room() {
    let preset = ViewPreset::Frontal {
        quarter: 1,
        placement: Placement::Cutaway,
    };
    let c = compose(
        &ROOM,
        Side::Interior,
        preset,
        1.6,
        Lens::with_field_of_view(50.0, 1.4),
    );
    let p = projector(&c);
    let shown = (0..8)
        .filter_map(|i| p.project(ROOM.corner(i)))
        .inspect(|q| assert!(p.window().contains(*q)));
    // The four far corners; the near ones are just in front of the cutting plane.
    assert_eq!(shown.count(), 4);
}
