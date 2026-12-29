#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_construction::{Layer, Level};
use perspectiva_export::Format;
use perspectiva_project::*;

const FIXTURES: [(Template, &str); 3] = [
    (
        Template::Cube,
        include_str!("../../../fixtures/cube.perspectiva.json"),
    ),
    (
        Template::SimpleRoom,
        include_str!("../../../fixtures/simple-room.perspectiva.json"),
    ),
    (
        Template::FurnishedRoom,
        include_str!("../../../fixtures/furnished-room.perspectiva.json"),
    ),
];

/// The files in `fixtures/` were written by format 1. If this fails, the format changed: raise
/// `SCHEMA` and migrate instead of rewriting them.
#[test]
fn fixtures_of_format_1_still_open() {
    for (template, text) in FIXTURES {
        assert_eq!(Document::from_json(text).unwrap(), Document::new(template));
    }
}

#[test]
fn documents_survive_a_round_trip() {
    let mut d = Document::new(Template::FurnishedRoom);
    d.compose(ViewRequest {
        view: View::ThreePoint,
        wall: 2,
        angle: 33.3,
        inside: false,
    });
    d.hidden.insert("sofa".into());
    d.layers.insert(Layer::WallGrid, true);
    assert_eq!(Document::from_json(&d.to_json().unwrap()).unwrap(), d);
}

#[test]
fn bad_files_are_refused() {
    let good = Document::new(Template::SimpleRoom).to_json().unwrap();
    assert!(matches!(Document::from_json("{}"), Err(ProjectError::Format(_))));
    let newer = good.replacen("\"schema\": 1", "\"schema\": 99", 1);
    assert!(matches!(
        Document::from_json(&newer),
        Err(ProjectError::Newer { found: 99, .. })
    ));
    let tall = good.replacen("\"eye_height\": 1.6", "\"eye_height\": 16.0", 1);
    assert!(matches!(
        Document::from_json(&tall),
        Err(ProjectError::Invalid(_))
    ));
}

#[test]
fn views_have_the_vanishing_points_they_promise() {
    for template in Template::ALL {
        for wall in 0..4 {
            for (view, count) in [(View::OnePoint, 1), (View::TwoPoint, 2), (View::ThreePoint, 3)] {
                let mut d = Document::new(template);
                d.compose(ViewRequest::new(view, wall));
                d.check().unwrap();
                let r = d.report().unwrap();
                assert_eq!(r.finite_vanishing_points, count, "{template:?} {view:?} {wall}");
                assert!(r.lines[&Layer::PrimaryContours] > 0);
                assert!((d.observer.eye_height - 1.6).abs() < 1e-12);
            }
        }
    }
}

#[test]
fn every_format_exports_every_level() {
    let mut d = Document::new(Template::FurnishedRoom);
    for level in [Level::Simplified, Level::Intermediate, Level::Complete] {
        d.level = level;
        for f in Format::ALL {
            assert!(d.export(f, 72.0).unwrap().len() > 500);
        }
    }
}

#[test]
fn hiding_furniture_uncovers_what_is_behind() {
    let mut d = Document::new(Template::FurnishedRoom);
    let hidden = |d: &Document| {
        d.report()
            .unwrap()
            .lines
            .get(&Layer::Hidden)
            .copied()
            .unwrap_or(0)
    };
    let before = hidden(&d);
    d.hidden
        .extend(["sofa", "table", "shelf", "lamp"].map(String::from));
    assert!(hidden(&d) < before);
}

#[test]
fn a_refused_edit_changes_nothing() {
    let mut s = Session::new(Document::new(Template::FurnishedRoom));
    let before = s.document().clone();
    let r = s.edit(|d| {
        d.name = "x".into();
        d.model.size[0] = -1.0;
        Ok(())
    });
    assert!(r.is_err());
    assert_eq!((s.document(), s.revision(), s.can_undo()), (&before, 0, false));
}

#[test]
fn undo_and_redo_with_gestures() {
    let mut s = Session::new(Document::new(Template::Cube));
    for (i, height) in [1.5, 1.4, 1.3].into_iter().enumerate() {
        let mut d = s.document().clone();
        d.observer.eye_height = height;
        s.replace(d, Some(7)).unwrap();
        assert_eq!(s.revision(), i as u64 + 1);
    }
    s.edit(|d| {
        d.grid = 0.1;
        Ok(())
    })
    .unwrap();
    assert!(s.undo() && s.document().observer.eye_height == 1.3);
    // The three moves of the gesture are undone together.
    assert!(s.undo() && s.document().observer.eye_height == 1.6);
    assert!(!s.undo());
    assert!(s.redo() && s.redo() && !s.redo());
    assert_eq!(s.document().grid, 0.1);
}

#[test]
fn looking_at_a_point_centres_it() {
    let mut d = Document::new(Template::FurnishedRoom);
    d.observer.shift_y = 0.0;
    d.look_at([4.0, 3.0, 0.5]);
    let p = perspectiva_projection::Projector::new(&d.camera()).unwrap();
    let image = p
        .project(perspectiva_geometry::Point3::new(4.0, 3.0, 0.5))
        .unwrap();
    assert!(image.length() < 1e-9);
}

#[test]
fn overlapping_openings_and_ids_are_refused() {
    let mut d = Document::new(Template::FurnishedRoom);
    let copy = d.model.openings[0].clone();
    d.model.openings.push(copy);
    assert!(d.check().is_err());
    let mut d = Document::new(Template::FurnishedRoom);
    d.model.items[1].id = "sofa".into();
    assert!(d.check().is_err());
}

#[test]
fn the_guide_gives_the_measurements_of_the_drawing() {
    let mut d = Document::new(Template::SimpleRoom);
    let titles = |d: &Document| {
        d.steps()
            .unwrap()
            .into_iter()
            .map(|s| s.title)
            .collect::<Vec<_>>()
    };
    assert!(titles(&d).iter().any(|t| t == "Profondeurs"));
    // At 45° the uprights and points are given too, and the eye height is stated.
    d.compose(ViewRequest::new(View::TwoPoint, 0));
    let steps = d.steps().unwrap();
    let text = |title: &str| {
        steps
            .iter()
            .find(|s| s.title.starts_with(title))
            .unwrap()
            .text
            .clone()
    };
    assert!(text("Points de fuite").contains("PF1") && text("Points de fuite").contains("PF2"));
    assert!(text("Ligne d'horizon").contains("1.60 m"));
    let r = d.report().unwrap();
    // A4 landscape less its margins leaves 277 × 190 mm; the picture's height is what limits it.
    let scale = 190.0 / (36.0 / 1.414) * r.scale_mm_per_metre;
    assert!(
        text("Verticales").contains(&format!("{:.1} mm pour 2.50 m", 2.5 * scale)),
        "{}",
        text("Verticales")
    );
}

#[test]
fn picking_finds_the_object_in_front() {
    use perspectiva_geometry::{Point3, Ray3, Vector3};
    let scene = Document::new(Template::FurnishedRoom).scene();
    let pick = |origin, direction| scene.pick(&Ray3 { origin, direction }).map(|o| o.id.as_str());
    let eye = Point3::new(1.7, 0.5, 0.41);
    assert_eq!(pick(eye, Vector3::Y), Some("table"));
    assert_eq!(pick(eye.with_z(0.6), Vector3::Y), Some("sofa"));
    assert_eq!(pick(eye.with_z(1.6), Vector3::Y), Some("wall-1"));
    // From above, through the back of the ceiling.
    assert_eq!(pick(Point3::new(1.0, 1.0, 9.0), -Vector3::Z), Some("floor"));
    assert_eq!(pick(eye.with_z(9.0), Vector3::Y), None);
}

#[test]
fn the_view_asked_for_is_read_back_from_the_observer() {
    for template in Template::ALL {
        for view in [View::OnePoint, View::TwoPoint, View::ThreePoint] {
            for wall in 0..4 {
                for angle in [30.0, 45.0, 71.3] {
                    let asked = ViewRequest {
                        view,
                        wall,
                        angle,
                        inside: false,
                    };
                    let mut d = Document::new(template);
                    d.compose(asked);
                    let known = d.view_request(asked);
                    assert_eq!(known, asked);
                    let blank = ViewRequest {
                        view: View::OnePoint,
                        wall: 0,
                        angle,
                        inside: false,
                    };
                    let read = d.view_request(blank);
                    assert_eq!((read.view, read.wall), (view, wall));
                    assert!((read.angle - angle).abs() < 1e-6);
                }
            }
        }
    }
    let mut d = Document::new(Template::SimpleRoom);
    d.compose(ViewRequest {
        inside: true,
        ..ViewRequest::new(View::OnePoint, 2)
    });
    assert!(d.view_request(ViewRequest::new(View::OnePoint, 0)).inside);
}
