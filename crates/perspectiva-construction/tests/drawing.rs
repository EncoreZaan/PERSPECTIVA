#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_camera::*;
use perspectiva_construction::*;
use perspectiva_geometry::{Line2, Point2, Point3, UprightBox, Vector3};
use perspectiva_projection::{PerspectiveKind, Projector, VanishingPoint};
use perspectiva_scene::{Category, Object, Scene, shapes};
use std::f64::consts::FRAC_PI_4;

const VOLUME: UprightBox = UprightBox {
    origin: Point3::ZERO,
    yaw: 0.0,
    size: Vector3::new(5.0, 4.0, 2.5),
};

fn room() -> Scene {
    let object = |id: &str, category, mesh| Object::new(id, id, category, mesh);
    let mut objects = vec![
        object("floor", Category::Floor, shapes::floor(&VOLUME)),
        object("ceiling", Category::Ceiling, shapes::ceiling(&VOLUME)),
    ];
    for k in 0..4 {
        let mesh = shapes::wall(&shapes::WallFrame::new(&VOLUME, k), &[]);
        objects.push(object(&format!("wall{k}"), Category::Wall, mesh));
    }
    let table = shapes::standing(Point3::new(2.6, 2.2, 0.0), Vector3::new(1.4, 0.8, 0.75), 0.0);
    objects.push(object("table", Category::Furniture, shapes::block(&table)));
    Scene {
        objects,
        interior: true,
        ..Scene::empty(VOLUME)
    }
}

fn camera(preset: ViewPreset) -> Camera {
    compose(
        &VOLUME,
        Side::Interior,
        preset,
        1.6,
        Lens::with_field_of_view(50.0, 1.414),
    )
}

fn presets() -> [ViewPreset; 4] {
    [
        ViewPreset::Frontal {
            quarter: 1,
            placement: Placement::Cutaway,
        },
        ViewPreset::Frontal {
            quarter: 1,
            placement: Placement::Inside,
        },
        ViewPreset::Oblique {
            quarter: 0,
            angle: FRAC_PI_4,
        },
        ViewPreset::Inclined {
            quarter: 0,
            angle: FRAC_PI_4,
        },
    ]
}

fn draw(scene: &Scene, camera: &Camera) -> Drawing {
    let options = ConstructionOptions {
        grid: 0.5,
        ..Default::default()
    };
    build(scene, camera, options).unwrap()
}

#[test]
fn every_vanishing_line_holds_a_vanishing_point() {
    for preset in presets() {
        let d = draw(&room(), &camera(preset));
        let points: Vec<Point2> = d.vanishing.iter().filter_map(|v| v.finite()).collect();
        let lines: Vec<&Line> = d.layer(Layer::VanishingLines).collect();
        // Looking down, the points are all out of the picture and some lines never cross it.
        let least = if matches!(preset, ViewPreset::Inclined { .. }) {
            2
        } else {
            4
        };
        assert!(lines.len() >= least, "{preset:?}: {}", lines.len());
        for l in lines {
            let line = Line2::through(l.a, l.b).unwrap();
            let gap = points
                .iter()
                .map(|p| line.distance(*p))
                .fold(f64::INFINITY, f64::min);
            assert!(gap < 1e-6, "{preset:?}: {gap}");
            assert!(
                points.iter().any(|p| (l.b - *p).length() < 1e-9),
                "it must reach the point"
            );
            assert!(
                d.window.clip_segment([l.a, l.b]).is_some(),
                "it must cross the picture"
            );
        }
    }
}

#[test]
fn horizon_holds_pf1_and_pf2_and_the_eye_height() {
    for preset in presets() {
        let c = camera(preset);
        let d = draw(&room(), &c);
        let h = d.layer(Layer::Horizon).next().unwrap();
        let line = Line2::through(h.a, h.b).unwrap();
        for label in ["PF1", "PF2"] {
            if let Some(m) = d.mark(label) {
                assert!(line.distance(m.at) < 1e-9);
            }
        }
        // A point far away at eye height is on the horizon too.
        let far = c.eye + Vector3::new(c.heading.cos(), c.heading.sin(), 0.0) * 50.0;
        assert!(line.distance(Projector::new(&c).unwrap().project(far).unwrap()) < 1e-9);
    }
}

#[test]
fn marks_match_the_kind_of_perspective() {
    let expected = [
        (PerspectiveKind::OnePoint, vec!["PF1", "45G", "45D"]),
        (PerspectiveKind::OnePoint, vec!["PF1", "45G", "45D"]),
        (PerspectiveKind::TwoPoint, vec!["PF1", "PF2", "45G", "45D", "PF"]),
        (
            PerspectiveKind::ThreePoint,
            vec!["PF1", "PF2", "PF3", "45G", "45D", "PF"],
        ),
    ];
    for (preset, (kind, labels)) in presets().into_iter().zip(expected) {
        let d = draw(&room(), &camera(preset));
        assert_eq!(d.kind, kind);
        let shown: Vec<_> = d
            .marks
            .iter()
            .filter(|m| m.layer == Layer::VanishingPoints)
            .map(|m| m.label.as_str())
            .collect();
        assert_eq!(shown, labels);
    }
}

#[test]
fn the_points_at_45_are_one_focal_length_left_and_right() {
    let at = |d: &Drawing, name: &str| d.mark(name).unwrap().at;
    // Facing a wall, on both sides of PF1.
    let c = camera(presets()[0]);
    let d = draw(&room(), &c);
    let pf = at(&d, "PF1");
    let aside = Point2::X * c.lens.focal;
    assert!(at(&d, "45G").distance(pf - aside) < 1e-9 && at(&d, "45D").distance(pf + aside) < 1e-9);
    // By a corner they are PF1 and PF2, and the diagonals run to the middle.
    for preset in &presets()[2..] {
        let d = draw(&room(), &camera(*preset));
        assert!(at(&d, "45G").distance(at(&d, "PF1")) < 1e-9);
        assert!(at(&d, "45D").distance(at(&d, "PF2")) < 1e-9);
        let middle = (at(&d, "PF1") + at(&d, "PF2")) / 2.0;
        assert!(at(&d, "PF").distance(middle) < 1e-9 && middle.x.abs() < 1e-9);
    }
    // At another angle nothing runs to them: the diagonals of the room have points of their own.
    let d = draw(
        &room(),
        &camera(ViewPreset::Oblique {
            quarter: 0,
            angle: 0.5,
        }),
    );
    assert!(["45G", "45D", "PF"].iter().all(|n| d.mark(n).is_none()));
    assert!(["D1", "D2"].iter().all(|n| d.mark(n).is_some()));
}

#[test]
fn contours_stay_in_the_frame() {
    for preset in presets() {
        let d = draw(&room(), &camera(preset));
        let frame = d.window.grown(1e-9);
        for layer in [
            Layer::PrimaryContours,
            Layer::SecondaryContours,
            Layer::Hidden,
            Layer::Section,
        ] {
            assert!(d.layer(layer).all(|l| frame.contains(l.a) && frame.contains(l.b)));
        }
        // With their back to the wall, 1.5 m from the table, the observer sees over it: at 50° only
        // the top of the far wall is in the frame.
        let close = matches!(
            preset,
            ViewPreset::Frontal {
                placement: Placement::Inside,
                ..
            }
        );
        let least = if close { 1 } else { 6 };
        assert!(d.layer(Layer::PrimaryContours).count() >= least, "{preset:?}");
        assert!(
            close || d.layer(Layer::Hidden).count() > 0,
            "the table hides part of the room"
        );
    }
}

#[test]
fn cutaway_section_is_the_outline_of_the_cut_wall() {
    let c = camera(presets()[0]);
    let d = draw(&room(), &c);
    let length: f64 = d.layer(Layer::Section).map(|l| (l.b - l.a).length()).sum();
    let perimeter = 2.0 * (5.0 + 2.5) * c.lens.focal / c.near;
    assert!((length - perimeter).abs() < 1e-6, "{length} {perimeter}");
}

#[test]
fn heights_are_true_on_the_picture_plane() {
    let c = camera(presets()[2]);
    let d = draw(&room(), &c);
    // The far corner of the room is on the picture plane: its 2.5 m measure 2.5 times the scale.
    let p = Projector::new(&c).unwrap();
    let height = (p.project(VOLUME.corner(7)).unwrap() - p.project(VOLUME.corner(3)).unwrap()).length();
    assert!((height - 2.5 * d.scale).abs() < 1e-9);
    // One metre between ticks.
    let mut ticks: Vec<f64> = d
        .layer(Layer::GroundLine)
        .filter(|l| (l.a.x - l.b.x).abs() < 1e-9)
        .map(|l| l.a.x)
        .collect();
    ticks.sort_by(f64::total_cmp);
    assert!(ticks.windows(2).all(|w| (w[1] - w[0] - d.scale).abs() < 1e-9) && ticks.len() > 3);
}

#[test]
fn a_moved_and_turned_scene_gives_the_same_drawing() {
    let c = camera(presets()[2]);
    let (yaw, by) = (0.83, Point3::new(120.0, -45.0, 6.2));
    let reference = draw(&room(), &c);
    let moved = room().moved(yaw, by);
    let (s, k) = f64::sin_cos(yaw);
    let eye = Point3::new(k * c.eye.x - s * c.eye.y, s * c.eye.x + k * c.eye.y, c.eye.z) + by;
    let d = draw(
        &moved,
        &Camera {
            eye,
            heading: c.heading + yaw,
            ..c
        },
    );
    for l in Layer::ALL {
        assert_eq!(d.layer(l).count(), reference.layer(l).count(), "{l:?}");
    }
    for (l, r) in d.lines.iter().zip(&reference.lines) {
        assert_eq!(l.layer, r.layer);
        assert!((l.a - r.a).length() < 1e-6 && (l.b - r.b).length() < 1e-6);
    }
}

#[test]
fn drawings_are_deterministic_and_levels_nest() {
    let c = camera(presets()[3]);
    assert_eq!(draw(&room(), &c), draw(&room(), &c));
    for l in Layer::ALL {
        assert!(!l.is_in(Level::Simplified) || l.is_in(Level::Intermediate));
        assert!(!l.is_in(Level::Intermediate) || l.is_in(Level::Complete));
        assert!(l.is_in(Level::Complete));
    }
}

#[test]
fn grid_nodes_are_where_the_floor_is_divided() {
    let c = camera(presets()[0]);
    let d = draw(&room(), &c);
    let node = Projector::new(&c)
        .unwrap()
        .project(Point3::new(1.5, 2.0, 0.0))
        .unwrap();
    let through = d
        .layer(Layer::FloorGrid)
        .filter(|l| Line2::through(l.a, l.b).unwrap().distance(node) < 1e-9);
    assert_eq!(through.count(), 2);
    assert!(matches!(d.vanishing[0], VanishingPoint::Infinite(_)));
}
