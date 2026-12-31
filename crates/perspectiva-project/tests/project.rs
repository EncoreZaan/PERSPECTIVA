#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_construction::{Group, Layer, Level, Note, Palette, Retouch, RetouchKind, Touched};
use perspectiva_export::{Format, Sheet};
use perspectiva_geometry::Point2;
use perspectiva_import::{Camera, Sight};
use perspectiva_project::*;

macro_rules! fixtures {
    ($folder:literal) => {
        [
            (
                Template::Cube,
                include_str!(concat!("../../../fixtures/", $folder, "/cube.perspectiva.json")),
            ),
            (
                Template::SimpleRoom,
                include_str!(concat!(
                    "../../../fixtures/",
                    $folder,
                    "/simple-room.perspectiva.json"
                )),
            ),
            (
                Template::FurnishedRoom,
                include_str!(concat!(
                    "../../../fixtures/",
                    $folder,
                    "/furnished-room.perspectiva.json"
                )),
            ),
        ]
    };
}

/// A project as they were before the sketch of format 6.
fn bare(template: Template) -> Document {
    let mut d = Document::new(template);
    d.show_sketch(false);
    d
}

/// The files in `fixtures/format-2` were written by format 2. If this fails, the format changed:
/// raise `SCHEMA` and migrate instead of rewriting them.
#[test]
fn fixtures_of_format_2_still_open() {
    for (template, text) in fixtures!("format-2") {
        assert_eq!(Document::from_json(text).unwrap(), bare(template));
    }
}

/// Format 1 had one view and no way to open a room: its files keep drawing what they did.
#[test]
fn fixtures_of_format_1_still_open() {
    for (template, text) in fixtures!("format-1") {
        let (old, new) = (Document::from_json(text).unwrap(), Document::new(template));
        assert_eq!((old.schema, old.views.len(), &old.model), (SCHEMA, 1, &new.model));
        assert!(!old.observer.open_room && !old.observer.framed);
        assert_eq!(old.camera().eye, new.camera().eye);
        let (a, b) = (old.report().unwrap(), new.report().unwrap());
        assert_eq!(a.vanishing_points, b.vanishing_points);
        // The room is now opened by a plane instead of a clipped sight: the same cut.
        for l in [
            Layer::PrimaryContours,
            Layer::SecondaryContours,
            Layer::Section,
            Layer::VanishingLines,
        ] {
            assert_eq!(a.lines.get(&l), b.lines.get(&l), "{template:?} {l:?}");
        }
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
    d.keep_view();
    d.add_view(Some("Du dessus".into()));
    assert_eq!(Document::from_json(&d.to_json().unwrap()).unwrap(), d);
    assert_eq!(Document::from_bytes(&d.to_bytes().unwrap()).unwrap(), d);
}

#[test]
fn bad_files_are_refused() {
    let good = Document::new(Template::SimpleRoom).to_json().unwrap();
    assert!(matches!(Document::from_json("{}"), Err(ProjectError::Format(_))));
    let newer = good.replacen("\"schema\": 6", "\"schema\": 99", 1);
    assert!(matches!(
        Document::from_json(&newer),
        Err(ProjectError::Newer { found: 99, .. })
    ));
    let tall = good.replacen("\"eye_height\": 1.6", "\"eye_height\": 160.0", 1);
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
    let mut d = bare(Template::SimpleRoom);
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
                    // At standing height, looking down on a room is done from within.
                    let inside = view == View::ThreePoint && template != Template::Cube;
                    assert_eq!(known, ViewRequest { inside, ..asked });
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

#[test]
fn a_two_point_view_of_a_room_shows_all_of_it() {
    for wall in 0..4 {
        for eye_height in [1.6, 2.0, 6.0] {
            let mut d = Document::new(Template::FurnishedRoom);
            d.observer.eye_height = eye_height;
            d.compose(ViewRequest::new(View::TwoPoint, wall));
            let scene = d.scene();
            let projector = perspectiva_projection::Projector::new(&d.camera()).unwrap();
            let window = projector.window();
            for i in 0..8 {
                let p = projector.project(scene.volume.corner(i)).unwrap();
                assert!(
                    window.contains(p),
                    "wall {wall}, eye at {eye_height}, corner {i}: {p}"
                );
            }
            // The two walls between the eye and the room are cut away, the two others stay.
            let walls = |scene: &perspectiva_scene::Scene| {
                let faces =
                    |o: &perspectiva_scene::Object| o.id.starts_with("wall") && !o.mesh.triangles.is_empty();
                scene.objects.iter().filter(|o| faces(o)).count()
            };
            assert_eq!((walls(&d.world()), walls(&scene)), (4, 2));
            assert_eq!(d.report().unwrap().finite_vanishing_points, 2);
        }
    }
}

#[test]
fn a_framed_view_stays_framed_until_it_is_moved() {
    let mut s = Session::new(Document::new(Template::SimpleRoom));
    let edit = |s: &mut Session, f: fn(&mut Document)| {
        s.edit(|d| {
            f(d);
            Ok(())
        })
        .unwrap();
        s.document().observer
    };
    let two = edit(&mut s, |d| d.compose(ViewRequest::new(View::TwoPoint, 0)));
    let wide = edit(&mut s, |d| d.observer.field_of_view = 80.0);
    assert!(wide.framed && wide.x > two.x, "a wider lens comes closer");
    let turned = edit(&mut s, |d| d.orient(Orientation::Frontal));
    assert_eq!(s.document().report().unwrap().finite_vanishing_points, 1);
    assert!(turned.framed);
    // Placed by hand, the eye is left where it is, and turns there.
    let moved = edit(&mut s, |d| {
        d.place_camera(
            perspectiva_geometry::Point2::new(1.0, 1.0),
            perspectiva_geometry::Point2::new(3.0, 1.4),
            0.0,
        )
    });
    assert!(!moved.framed && !moved.open_room && moved.target == Some([3.0, 1.4]));
    let up = edit(&mut s, |d| d.observer.eye_height = 2.0);
    assert_eq!((up.x, up.y, up.framed), (1.0, 1.0, false));
    let diagonal = edit(&mut s, |d| d.orient(Orientation::Diagonal));
    assert_eq!((diagonal.x, diagonal.y, diagonal.heading), (1.0, 1.0, 45.0));
}

#[test]
fn views_are_kept_apart() {
    let mut s = Session::new(Document::new(Template::SimpleRoom));
    let first = s.document().view.clone();
    let before = s.document().observer;
    let second = s
        .edit(|d| {
            let id = d.add_view(Some("Vers la fenêtre".into()));
            d.compose(ViewRequest::new(View::TwoPoint, 0));
            Ok(id)
        })
        .unwrap();
    s.edit(|d| d.open_view(&first)).unwrap();
    assert_eq!(s.document().observer, before);
    s.edit(|d| d.open_view(&second)).unwrap();
    assert_eq!(s.document().report().unwrap().finite_vanishing_points, 2);
    s.edit(|d| d.remove_view(&second)).unwrap();
    assert_eq!((s.document().views.len(), s.document().observer), (1, before));
    assert!(s.edit(|d| d.remove_view(&first)).is_err());
    assert!(s.edit(|d| d.open_view("none")).is_err());
}

/// A room with one of each thing format 3 brought.
fn dressed() -> Document {
    let mut d = bare(Template::FurnishedRoom);
    d.light = Some(d.default_light());
    d.strength = 0.5;
    d.palette = Palette::Graphite;
    let mut style = d.styles.of(Layer::Horizon, d.palette);
    style.opacity = 0.25;
    d.styles.0.insert(Layer::Horizon, style);
    d.circles.push(PlacedCircle {
        view: String::new(),
        center: [2.0, 1.5, 0.0],
        normal: [0.0, 0.0, 1.0],
        radius: 0.6,
    });
    d.add_dimension([0.0, 4.0, 0.0], [5.0, 4.0, 0.0], None, None)
        .unwrap();
    d.notes.push(Note {
        view: d.view.clone(),
        at: [1.0, 2.0],
        text: "Séjour".into(),
        height: 4.0,
        leader: Some([3.0, 3.0]),
    });
    for kind in [
        RetouchKind::Stroke(Layer::Retouch.default_style(Palette::Colour)),
        RetouchKind::Eraser {
            radius: 1.0,
            construction_only: true,
        },
    ] {
        d.retouches.push(Retouch {
            view: d.view.clone(),
            points: vec![[-5.0, -3.0], [5.0, 3.0]],
            widths: Vec::new(),
            kind,
        });
    }
    d
}

/// Written by format 3: see `fixtures_of_format_2_still_open`.
#[test]
fn a_fixture_of_format_3_still_opens() {
    let text = include_str!("../../../fixtures/format-3/dressed-room.perspectiva.json");
    let d = Document::from_json(text).unwrap();
    assert_eq!(d, dressed());
}

/// Written by format 4: see `fixtures_of_format_2_still_open`.
#[test]
fn a_fixture_of_format_4_still_opens() {
    let mut d = dressed();
    let camera = |id: &str, x| Camera {
        program: Program::Bimcraft,
        id: id.into(),
        name: format!("Vue {id}"),
        eye: [x, 0.5, 1.6],
        target: [2.5, 4.0, 1.2],
        sight: Sight::Focal(35.0),
    };
    d.take_cameras(Program::Bimcraft, &[camera("a", 1.0), camera("b", 4.0)]);
    d.remove_view("view-3").unwrap();
    let text = include_str!("../../../fixtures/format-4/cameras.perspectiva.json");
    assert_eq!(Document::from_json(text).unwrap(), d);
}

/// Written by format 5: see `fixtures_of_format_2_still_open`.
#[test]
fn a_fixture_of_format_5_still_opens() {
    let mut d = dressed();
    d.cut_along(Point2::new(0.0, 1.0), Point2::new(5.0, 1.0)).unwrap();
    d.cut_at_height(2.25);
    d.construct_only(Some(["table".to_owned()].into()));
    let text = include_str!("../../../fixtures/format-5/cuts.perspectiva.json");
    assert_eq!(Document::from_json(text).unwrap(), d);
}

/// Written by format 6: see `fixtures_of_format_2_still_open`.
#[test]
fn a_fixture_of_format_6_still_opens() {
    let mut d = dressed();
    d.show_everything();
    d.side = Some(1.25);
    d.strength = 1.5;
    d.set_strength_of(Group::Drawing, 0.4);
    d.show_layer(Layer::SketchGuides, false);
    if let Some(to) = std::env::var_os("PERSPECTIVA_FIXTURE") {
        std::fs::write(to, d.to_json().unwrap() + "\n").unwrap();
    }
    let text = include_str!("../../../fixtures/format-6/everything.perspectiva.json");
    assert_eq!(Document::from_json(text).unwrap(), d);
    assert_eq!(d.to_json().unwrap(), text.trim_end());
}

#[test]
fn every_line_there_is_shows_at_once() {
    let mut d = Document::new(Template::FurnishedRoom);
    d.compose(ViewRequest::new(View::TwoPoint, 0));
    d.show_layer(Layer::Horizon, false);
    d.construct_only(Some(["table".to_owned()].into()));
    let before = (d.clone(), d.lines_shown());
    assert!(!d.shows_everything());
    d.show_everything();
    assert!(d.shows_everything() && Layer::ALL.into_iter().all(|l| d.shows(l)));
    // Each kind the view has is on the paper, whole: no line is cut by the edge of the sheet but the
    // two that go across it.
    let drawing = d.drawing().unwrap();
    let sheet = Sheet::lay_out(&drawing, &d.sheet_options(100.0)).unwrap();
    for l in Layer::ALL {
        let (made, laid) = (
            drawing.layer(l).count(),
            sheet.strokes.iter().filter(|s| s.layer == l),
        );
        assert!(laid.count() >= made || matches!(l, Layer::GroundLine), "{l:?}");
    }
    for l in [
        Layer::Squares,
        Layer::SquareDiagonals,
        Layer::Sketch,
        Layer::SketchGuides,
        Layer::PlanView,
        Layer::SightLines,
        Layer::Station,
        Layer::Measuring,
        Layer::ObjectVanishing,
        Layer::Hidden,
    ] {
        assert!(drawing.layer(l).count() > 0, "{l:?}");
    }
    d.show_lines(before.1);
    assert_eq!(d, before.0);
}

#[test]
fn opacities_go_by_line_by_group_and_all_together() {
    let mut d = Document::new(Template::FurnishedRoom);
    let own = |d: &Document, l: Layer| f64::from(d.style(l).opacity);
    let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} {b}");
    let [fine, bold, other] = [Layer::SquareDiagonals, Layer::PrimaryContours, Layer::Horizon];
    let first = [fine, bold, other].map(|l| own(&d, l));
    d.strength = 0.5;
    d.set_strength_of(Group::Shapes, 0.5);
    close(own(&d, fine), first[0] / 4.0);
    close(own(&d, other), first[2] / 2.0);
    close(own(&d, bold), first[1]);
    // The drawing itself fades to let its construction be read.
    d.set_strength_of(Group::Drawing, 0.2);
    close(own(&d, bold), first[1] * 0.2);
    // Twice as strong, and never more than opaque.
    d.strength = 2.0;
    d.set_strength_of(Group::Shapes, 1.0);
    assert!(!d.strengths.contains_key(&Group::Shapes));
    close(own(&d, fine), (first[0] * 2.0).min(1.0));
    close(own(&d, other), 1.0);
    d.check().unwrap();
    // What is exported is what is seen.
    let sheet = d.sheet_options(100.0);
    assert!(sheet.layers.iter().all(|(l, s)| *s == d.style(*l)));
    for wrong in [-0.1, 2.1, f32::NAN] {
        let mut bad = d.clone();
        bad.set_strength_of(Group::Plan, wrong);
        assert!(bad.check().is_err());
    }
}

#[test]
fn points_out_of_the_sheet_are_told_with_their_distance() {
    for (view, left, right) in [
        (View::OnePoint, "45G", "45D"),
        (View::TwoPoint, "PF1 = 45G", "PF2 = 45D"),
    ] {
        let mut d = Document::new(Template::FurnishedRoom);
        d.compose(ViewRequest::new(view, 0));
        let sheet = Sheet::lay_out(&d.drawing().unwrap(), &d.sheet_options(100.0)).unwrap();
        // One focal length from the principal point, in the picture and then on the paper.
        let camera = d.camera();
        let frame = sheet.frame;
        let scale = frame.size().x / camera.lens.picture_size().x;
        let principal = frame.center().x - camera.lens.shift.x * scale;
        let aside = camera.lens.focal * scale;
        for (name, away) in [
            (left, frame.min.x - (principal - aside)),
            (right, principal + aside - frame.max.x),
        ] {
            let at = |s: &str| sheet.texts.iter().find(|t| t.text == s).map(|t| t.at);
            assert!(away > 0.0 && at(name).is_some(), "{name}");
            assert!(at(&format!("à {away:.0} mm du cadre")).is_some(), "{name} {away}");
        }
        // With everything on the sheet there is nothing to tell.
        d.show_everything();
        let sheet = Sheet::lay_out(&d.drawing().unwrap(), &d.sheet_options(100.0)).unwrap();
        assert!(!sheet.texts.iter().any(|t| t.text.contains("du cadre")));
        assert!(
            ["45G", "45D"]
                .iter()
                .all(|n| sheet.texts.iter().any(|t| t.text == *n))
        );
    }
}

#[test]
fn with_the_sketch_the_construction_goes_across_the_sheet() {
    let mut d = Document::new(Template::FurnishedRoom);
    d.compose(ViewRequest::new(View::TwoPoint, 0));
    d.level = Level::Complete;
    assert!(d.sketch && d.shows(Layer::Sketch));
    let drawing = d.drawing().unwrap();
    let sheet = Sheet::lay_out(&drawing, &d.sheet_options(100.0)).unwrap();
    let paper = sheet.size;
    let ends = |l: Layer| {
        let own = sheet.strokes.iter().filter(move |s| s.layer == l);
        own.flat_map(|s| [s.a, s.b]).collect::<Vec<_>>()
    };
    let reach = |l: Layer| {
        let xs = ends(l).into_iter().map(|p| p.x);
        xs.fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], x| {
            [a.min(x), b.max(x)]
        })
    };
    // The horizon and the ground line from margin to margin, the vanishing lines out of the frame.
    for l in [Layer::Horizon, Layer::GroundLine] {
        let [a, b] = reach(l);
        assert!(
            (a - 10.0).abs() < 1e-6 && (b - paper.x + 10.0).abs() < 1e-6,
            "{l:?} {a} {b}"
        );
    }
    let [a, b] = reach(Layer::VanishingLines);
    assert!(a < sheet.frame.min.x - 5.0 && b > sheet.frame.max.x + 5.0);
    // The drawing stays in its frame, and the sketch over it.
    let frame = sheet.frame.grown(1e-6);
    assert!(ends(Layer::PrimaryContours).iter().all(|p| frame.contains(*p)));
    assert!(ends(Layer::Sketch).iter().all(|p| p.y > sheet.frame.max.y));
    for s in &sheet.strokes {
        for p in [s.a, s.b] {
            assert!(p.min_element() > 8.0 && (paper - p).min_element() > 8.0, "{s:?}");
        }
    }
    let texts: Vec<&str> = sheet.texts.iter().map(|t| t.text.as_str()).collect();
    for said in ["HSP : 250", "5 m", "4 m", "Canapé, H 80", "LH 160"] {
        assert!(texts.contains(&said), "{said} in {texts:?}");
    }
    // Every metre of the ground line has its number, but where the name of the line stands.
    let lt = sheet.texts.iter().find(|t| t.layer == Layer::GroundLine).unwrap();
    let metres = sheet.texts.iter().filter(|t| t.layer == Layer::HeightScale);
    let along: Vec<_> = metres.filter(|t| (t.at.y - lt.at.y).abs() < 2.0).collect();
    assert!(along.len() > 4, "{along:?}");
    assert!(along.iter().all(|t| t.at.x + 1.0 < lt.at.x), "{along:?} {lt:?}");
    // Taken away, the sheet is the framed one of before.
    d.show_sketch(false);
    let framed = Sheet::lay_out(&d.drawing().unwrap(), &d.sheet_options(100.0)).unwrap();
    assert!(framed.frame.size().x > sheet.frame.size().x);
    assert!(
        framed
            .strokes
            .iter()
            .all(|s| framed.frame.grown(1.3).contains(s.a))
    );
}

#[test]
fn a_view_is_cut_open_where_one_wants() {
    let mut d = Document::new(Template::FurnishedRoom);
    let nearest = |d: &Document| {
        let scene = d.scene();
        let seen = scene
            .visible()
            .flat_map(|(_, o)| o.mesh.positions.iter().map(|p| p.y));
        seen.fold(f64::INFINITY, f64::min)
    };
    // The eye is south of the room, looking north: the south goes.
    let whole = d.drawing().unwrap();
    d.cut_along(Point2::new(0.0, 1.5), Point2::new(5.0, 1.5)).unwrap();
    assert!((nearest(&d) - 1.5).abs() < 1e-9);
    assert_ne!(d.drawing().unwrap(), whole);
    // Drawn from the other end, the line keeps the same side.
    let kept = d.sections[0].kept;
    d.sections.clear();
    d.cut_along(Point2::new(5.0, 1.5), Point2::new(0.0, 1.5)).unwrap();
    assert_eq!(d.sections[0].kept, kept);
    d.sections[0].slide(0.5);
    assert!((nearest(&d) - 2.0).abs() < 1e-9);
    d.sections[0].turn();
    assert!(nearest(&d) < 0.01);

    d.sections.clear();
    d.cut_at_height(1.0);
    assert!(d.sections[0].is_level() && d.sections[0].kept[2] < 0.0);
    let top = d.scene().bounds().unwrap()[1].z;
    assert!((top - 1.0).abs() < 1e-9, "{top}");

    // A cut belongs to its view, is copied with it and goes with it.
    let first = d.view.clone();
    let copy = d.duplicate_view(None);
    assert_eq!(d.sections.len(), 2);
    d.remove_view(&copy).unwrap();
    assert_eq!((d.sections.len(), d.sections[0].view.clone()), (1, first));
    assert!(d.cut_along(Point2::ZERO, Point2::ZERO).is_err());
    d.sections[0].kept = [0.0; 3];
    assert!(d.check().is_err());
}

/// Cut through, a wall shows where it was cut and nothing of its inside.
#[test]
fn one_does_not_look_into_a_wall_cut_open() {
    let mut d = Document::new(Template::Cube);
    let block = |id: &str, position: [f64; 3], size: [f64; 3]| Item {
        id: id.into(),
        name: id.into(),
        shape: Shape::Block,
        position,
        size,
        rotation: 0.0,
    };
    // A wall running north, and a pipe in it; the volume is out of the way.
    d.model.size = [0.2, 0.2, 0.2];
    d.model.items = vec![
        block("wall", [1.0, 2.0, 0.0], [0.6, 4.0, 2.5]),
        block("pipe", [1.0, 3.0, 1.0], [0.2, 0.2, 0.2]),
    ];
    d.observer = Observer {
        x: 1.0,
        y: -4.0,
        target: Some([1.0, 3.0]),
        ..Document::new(Template::SimpleRoom).observer
    };
    d.cut_along(Point2::new(-3.0, 1.0), Point2::new(3.0, 1.0))
        .unwrap();
    let scene = d.scene();
    let rank = |id: &str| scene.objects.iter().position(|o| o.id == id).unwrap();
    let lines = |d: &Document, id: &str| {
        let i = Some(rank(id));
        d.drawing()
            .unwrap()
            .lines
            .iter()
            .filter(|l| {
                l.object == i
                    && (l.layer == Layer::PrimaryContours
                        || l.layer == Layer::SecondaryContours
                        || l.layer == Layer::Section)
            })
            .count()
    };
    assert_eq!(lines(&d, "pipe"), 0);
    assert!(lines(&d, "wall") >= 4);
    // Cut through the pipe too, one sees it.
    d.sections[0].slide(2.0);
    assert!(lines(&d, "pipe") >= 4);
}

#[test]
fn what_is_added_belongs_to_its_view_and_can_be_taken_away() {
    let mut d = dressed();
    let drawing = d.drawing().unwrap();
    assert_eq!(drawing.freehand.len(), 1);
    // Each thing touched is found again in the project.
    for (layer, which) in [
        (Layer::Circles, Annotation::Circle(0)),
        (Layer::Dimensions, Annotation::Dimension(0)),
        (Layer::Notes, Annotation::Note(0)),
    ] {
        let l = drawing.layer(layer).next().unwrap();
        let touched = drawing.touched(l.a.lerp(l.b, 0.5), 0.05, |x| x == layer).unwrap();
        assert_eq!(d.annotation(touched), Some(which));
    }
    let first = d.view.clone();
    let copy = d.duplicate_view(None);
    assert_eq!((d.dimensions.len(), d.notes.len(), d.retouches.len()), (2, 2, 4));
    assert_eq!(d.circles.len(), 1, "a circle is on the model, for every view");
    let last = Touched {
        layer: Layer::Notes,
        object: Some(0),
    };
    assert_eq!(d.annotation(last), Some(Annotation::Note(1)), "that of the copy");
    assert!(d.remove_annotation(Annotation::Note(1)) && !d.remove_annotation(Annotation::Note(1)));
    d.remove_view(&copy).unwrap();
    assert_eq!(
        (d.view.clone(), d.dimensions.len(), d.retouches.len()),
        (first, 1, 2)
    );
    assert_eq!(d.clear_annotations(), 5);
    let plain = d.drawing().unwrap();
    assert!(plain.freehand.is_empty() && plain.layer(Layer::Dimensions).next().is_none());
}

#[test]
fn only_what_changes_the_lines_asks_for_a_new_drawing() {
    let d = dressed();
    let changed = |f: &dyn Fn(&mut Document)| {
        let mut e = d.clone();
        f(&mut e);
        assert_ne!(e, d);
        let same = e.plain_drawing_of(e.world()).unwrap() == d.plain_drawing_of(d.world()).unwrap();
        assert_eq!(e.draws_like(&d), same);
        same
    };
    assert!(changed(&|d| d.show_layer(Layer::Horizon, false)));
    assert!(changed(&|d| d.strength = 0.1));
    assert!(changed(&|d| d.palette = Palette::Colour));
    assert!(changed(&|d| d.retouches.clear()));
    assert!(changed(&|d| d.name = "Autre".into()));
    assert!(!changed(&|d| d.light = None));
    assert!(!changed(&|d| d.grid = 0.25));
    assert!(!changed(&|d| d.side = Some(0.8)));
    assert!(!changed(&|d| d.show_sketch(!d.sketch)));
    assert!(changed(&|d| d.set_strength_of(Group::Plan, 0.5)));
    assert!(!changed(&|d| d.circles.clear()));
    assert!(!changed(&|d| d.observer.eye_height = 1.2));
    assert!(!changed(&|d| {
        let first = d.world().objects[0].id.clone();
        d.hidden.insert(first);
    }));
}

#[test]
fn strength_and_levels_are_those_shown_and_exported() {
    let mut d = dressed();
    d.level = Level::Complete;
    d.show_plan(true);
    d.show_sketch(true);
    assert!(Layer::ALL.into_iter().all(|l| d.shows(l)), "every line there is");
    let full = d.styles.of(Layer::Slopes, d.palette).opacity;
    assert!((d.style(Layer::Slopes).opacity - full * 0.5).abs() < 1e-6);
    assert_eq!(
        d.style(Layer::PrimaryContours).opacity,
        1.0,
        "the drawing keeps its own"
    );
    d.show_only(Layer::Station);
    let construction: Vec<Layer> = Layer::ALL
        .into_iter()
        .filter(|l| l.group().is_construction() && d.shows(*l))
        .collect();
    assert_eq!(construction, [Layer::Station]);
    assert!(d.shows(Layer::PrimaryContours));
    assert!(!d.sheet_options(100.0).layers.contains_key(&Layer::Horizon));
}

#[test]
fn all_views_go_in_one_file() {
    let mut d = Document::new(Template::SimpleRoom);
    for v in [View::TwoPoint, View::ThreePoint] {
        d.add_view(Some(format!("Vue {v:?} / bis")));
        d.compose(ViewRequest::new(v, 0));
    }
    d.keep_view();
    let (pdf, extension) = d.export_views(Format::Pdf, 100.0).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!((extension, text.matches("/Type /Page\n").count()), ("pdf", 3));
    assert!(text.contains("/Count 3"));
    let (zip, extension) = d.export_views(Format::Svg, 100.0).unwrap();
    assert_eq!(extension, "zip");
    // Names are kept in the archive as they are; one drawing is that of the view alone.
    let names = String::from_utf8_lossy(&zip);
    assert!(
        names.contains("01 Vue 1.svg") && names.contains("02 Vue TwoPoint - bis.svg"),
        "no path in names"
    );
}

#[test]
fn a_model_in_the_wrong_unit_is_put_right_and_stays_so() {
    let glb = include_bytes!("../../../fixtures/bimcraft/maison.glb");
    let mut d = Document::from_maquette("Maison", Maquette::from_glb(glb).unwrap());
    let size = |d: &Document| {
        let [low, high] = d.world().bounds().unwrap();
        high - low
    };
    let before = size(&d);
    d.add_dimension([0.0; 3], [1.0, 0.0, 0.0], None, None).unwrap();
    let turned = Adjustment {
        scale: 0.5,
        quarters: 1,
    };
    d.adjust_maquette(turned).unwrap();
    let after = size(&d);
    // Lying on its back: what was deep is high.
    assert!((after.z - before.y * 0.5).abs() < 1e-9 && (after.y - before.z * 0.5).abs() < 1e-9);
    assert!(d.dimensions.is_empty());
    let back = Document::from_bytes(&d.to_bytes().unwrap()).unwrap();
    assert_eq!((back.adjustment, size(&back)), (turned, after));
    assert!(
        d.adjust_maquette(Adjustment {
            scale: 0.0,
            quarters: 0
        })
        .is_err()
    );
    d.adjust_maquette(Adjustment::default()).unwrap();
    assert_eq!(size(&d), before);
}

/// The sun at 45° due east enters by the only window, whose glass stops nothing: what is at a height
/// `z` in the wall x = 5 lights the floor at x = 5 - z.
#[test]
fn the_sun_enters_by_the_windows_alone() {
    let mut d = Document::new(Template::SimpleRoom);
    d.light = Some(LightSetup {
        source: LightSource::Sun {
            azimuth: 0.0,
            elevation: 45.0,
        },
        hatch: 0.1,
        open: false,
    });
    let near = |d: &Document, x: f64, y: f64| {
        let projector = perspectiva_projection::Projector::new(&d.camera()).unwrap();
        let at = projector
            .project(perspectiva_geometry::Point3::new(x, y, 0.0))
            .unwrap();
        d.drawing()
            .unwrap()
            .layer(Layer::CastShadow)
            .map(|l| {
                let along = l.b - l.a;
                let t = ((at - l.a).dot(along) / along.length_squared()).clamp(0.0, 1.0);
                (l.a + along * t - at).length()
            })
            .fold(f64::INFINITY, f64::min)
    };
    // The window is between 2.05 and 3.45 m along the wall, and 0.90 and 2.15 m high; a post stands in
    // its middle, 2.75 m along.
    // Hatching is 0.1 mm apart: in the dark, a line is always within half of that.
    let (dark, lit) = (|r: f64| r < 0.051, |r: f64| r > 0.1);
    assert!(lit(near(&d, 3.5, 2.4)), "in the sun");
    assert!(dark(near(&d, 3.5, 1.7)), "beside the window");
    assert!(dark(near(&d, 3.5, 2.75)), "behind its post");
    assert!(dark(near(&d, 1.0, 2.4)), "too far for the sun");
    d.hidden.insert("window-0".into());
    assert!(lit(near(&d, 3.5, 2.75)), "no post any more");
}

/// The wall of the window is made of several faces, which divide its top edge: the ceiling still has
/// four corners and no more.
#[test]
fn corners_are_those_of_the_room() {
    let d = Document::new(Template::SimpleRoom).drawing().unwrap();
    let mut top: Vec<[i32; 2]> = d
        .corners
        .iter()
        .filter(|(_, p)| (p.z - 2.5).abs() < 1e-6)
        .map(|(_, p)| [p.x, p.y].map(|v| (v * 1000.0).round() as i32))
        .collect();
    top.sort_unstable();
    top.dedup();
    assert_eq!(top, [[0, 0], [0, 4000], [5000, 0], [5000, 4000]]);
}

#[test]
fn boards_tell_how_each_view_is_made() {
    let mut d = Document::new(Template::FurnishedRoom);
    let making = d.making(d.world()).unwrap();
    assert_eq!(making.stages.list.len(), making.steps.len());
    // Every piece of furniture has its own stages, under its own name, with its own lengths.
    for id in ["sofa", "bookcase"] {
        let Some(rank) = making.scene.objects.iter().position(|o| o.id == id) else {
            continue;
        };
        let own = making.stages.list.iter().zip(&making.steps);
        let own: Vec<&Step> = own
            .filter(|(s, _)| s.object == Some(rank))
            .map(|(_, t)| t)
            .collect();
        assert_eq!(own.len(), 3, "{id}");
        let name = object_name(&making.scene.objects[rank]);
        assert!(
            own.iter()
                .all(|t| t.title.starts_with(&name) && !t.text.is_empty())
        );
    }
    let furniture = making.scene.objects.iter().enumerate();
    let furniture = furniture.filter(|(_, o)| o.category == perspectiva_scene::Category::Furniture);
    for (i, o) in furniture {
        let told = making.stages.list.iter().filter(|s| s.object == Some(i)).count();
        assert!(told > 0, "{}", o.name);
    }

    // The whole on a sheet, then the plan, the side view and the stages four by four.
    let pages = |pdf: &[u8]| String::from_utf8_lossy(pdf).matches("/Type /Page\n").count();
    let count = 1 + (2 + making.steps.len()).div_ceil(4);
    assert_eq!(pages(&d.export_boards(false).unwrap()), count);
    let (png, all) = d.board_picture(count - 1, 40.0).unwrap();
    assert!(png.starts_with(b"\x89PNG") && all == count);
    assert!(d.board_picture(count, 40.0).is_err());

    // Every view has its own boards, and telling them changes nothing.
    d.add_view(None);
    d.compose(ViewRequest::new(View::ThreePoint, 0));
    let before = d.clone();
    let own = d.making(d.world()).unwrap().steps;
    assert!(own.iter().any(|s| s.text.contains("PF3")));
    let second = 1 + (2 + own.len()).div_ceil(4);
    assert_eq!(pages(&d.export_boards(true).unwrap()), count + second);
    assert_eq!(d, before);
}

#[test]
fn numbered_objects_are_named_after_what_they_are() {
    let mut o = Document::new(Template::FurnishedRoom).world().objects.remove(0);
    o.category = perspectiva_scene::Category::Door;
    for (name, said) in [
        ("100015", "Porte 100015"),
        ("door 100015", "Porte 100015"),
        ("Porte d'entrée", "Porte d'entrée"),
        ("Chaise 2", "Chaise 2"),
    ] {
        o.name = name.into();
        assert_eq!(object_name(&o), said);
    }
}

#[test]
fn the_plan_is_laid_over_the_drawing_when_asked_for() {
    let mut d = bare(Template::FurnishedRoom);
    d.compose(ViewRequest::new(View::TwoPoint, 0));
    let of_plan = [Layer::PlanView, Layer::SightLines];
    d.level = Level::Complete;
    assert!(of_plan.iter().all(|l| !d.shows(*l)), "no level lays it");
    let drawing = d.drawing().unwrap();
    let page = |d: &Document| Sheet::lay_out(&drawing, &d.sheet_options(100.0)).unwrap();
    let bare = page(&d);
    d.show_plan(true);
    assert!(of_plan.iter().all(|l| d.shows(*l)));
    let with = page(&d);
    // The plan is whole on the paper, over the frame, and everything else stays in the frame.
    let count = |s: &Sheet, l: Layer| s.strokes.iter().filter(|t| t.layer == l).count();
    assert_eq!(count(&bare, Layer::PlanView), 0);
    assert!(count(&with, Layer::PlanView) >= drawing.layer(Layer::PlanView).count());
    assert!(with.frame.size().y < bare.frame.size().y);
    let frame = with.frame.grown(1e-6);
    for s in &with.strokes {
        if s.layer == Layer::PlanView && s.a.x != s.b.x {
            assert!(s.a.y > frame.max.y || s.a.y < with.size.y);
        }
        // Crosses that mark points are as wide as they are.
        let inside = frame.grown(1.3);
        assert!(
            of_plan.contains(&s.layer) || inside.contains(s.a) && inside.contains(s.b),
            "{s:?}"
        );
    }
    // Looking down, the horizon is over the frame: it is where the rays turn, and is drawn.
    let mut down = d.clone();
    down.compose(ViewRequest::new(View::ThreePoint, 1));
    let drawing = down.drawing().unwrap();
    let seen = |d: &Document| {
        let s = Sheet::lay_out(&drawing, &d.sheet_options(100.0)).unwrap();
        s.strokes.iter().any(|t| t.layer == Layer::Horizon) && s.texts.iter().any(|t| t.text == "LH")
    };
    assert!(seen(&down));
    down.show_plan(false);
    assert!(!seen(&down));

    // Kept with the project, for all its views; one of its layers can be hidden alone.
    d.keep_view();
    let read = Document::from_json(&d.to_json().unwrap()).unwrap();
    assert!(read.plan && read == d);
    d.show_layer(Layer::SightLines, false);
    assert!(d.shows(Layer::PlanView) && !d.shows(Layer::SightLines) && d.plan);
    d.show_layer(Layer::PlanView, false);
    assert!(!d.plan && d.layers.is_empty());
    d.show_layer(Layer::PlanView, true);
    assert!(d.plan && d.shows(Layer::PlanView) && !d.shows(Layer::SightLines));

    // Before, it was a layer like others.
    let mut old: serde_json::Value = serde_json::from_str(&d.to_json().unwrap()).unwrap();
    old["schema"] = 4.into();
    old.as_object_mut().unwrap().remove("plan");
    old["layers"] = serde_json::json!({ "plan_view": true });
    let d = Document::from_json(&old.to_string()).unwrap();
    assert!(d.shows(Layer::PlanView) && !d.shows(Layer::SightLines));
}

#[test]
fn an_exercise_gives_what_is_needed_and_answers_at_the_same_scale() {
    let mut d = Document::new(Template::FurnishedRoom);
    let measuring = d.exercise(ExerciseKind::Measuring, None);
    assert!(
        matches!(measuring, Err(ProjectError::NoExercise)),
        "one point alone"
    );
    d.compose(ViewRequest::new(View::TwoPoint, 1));
    let has = |s: &Sheet, l: Layer| s.strokes.iter().any(|t| t.layer == l);
    for (kind, asked, told) in [
        (
            ExerciseKind::VanishingPoints,
            Layer::Horizon,
            ["PF1, PF2", "1,60 m"],
        ),
        (ExerciseKind::Measuring, Layer::Station, ["5,00 m", "4,00 m"]),
        (
            ExerciseKind::Placing,
            Layer::ObjectBoxes,
            ["2,00 m × 0,90 m", "0,80 m"],
        ),
    ] {
        let before = d.clone();
        let object = (kind == ExerciseKind::Placing).then_some("sofa");
        let e = d.exercise(kind, object).unwrap();
        let [question, answer] = &e.sheets[..] else {
            panic!("two sheets")
        };
        assert_eq!((question.frame, question.scale), (answer.frame, answer.scale));
        assert!(!has(question, asked) && has(answer, asked), "{kind:?}");
        assert!(has(question, Layer::PrimaryContours));
        assert!(told.iter().all(|t| e.answer.contains(t)), "{}", e.answer);
        assert_eq!(d, before);
        let pdf = d.export_exercise(kind, object).unwrap();
        assert_eq!(String::from_utf8_lossy(&pdf).matches("/Type /Page\n").count(), 2);
    }
    // The object is not in the question: it has the lines of the room without it.
    let e = d.exercise(ExerciseKind::Placing, Some("sofa")).unwrap();
    let mut without = d.clone();
    without.hidden.insert("sofa".into());
    let count = without.drawing().unwrap().layer(Layer::PrimaryContours).count();
    let given = e.sheets[0].strokes.iter();
    assert_eq!(given.filter(|s| s.layer == Layer::PrimaryContours).count(), count);
    assert!(matches!(
        d.exercise(ExerciseKind::Placing, Some("piano")),
        Err(ProjectError::UnknownObject(_))
    ));
    let names = d.placeable(&d.scene_of(d.world()), &d.drawing().unwrap());
    assert!(names.iter().any(|n| n.0 == "sofa" && n.1 == "Canapé"));
}

#[test]
fn views_proposed_are_those_that_show_the_most() {
    let d = Document::new(Template::FurnishedRoom);
    let before = d.clone();
    let all = d.suggest_views().unwrap();
    assert!(all.len() == 3 && d == before);
    // Counted again from the drawing of every view: objects with lines that nothing hides.
    let shown = |r: ViewRequest| {
        let mut d = d.clone();
        d.compose(r);
        let scene = d.scene_of(d.world());
        let drawing = d.drawing().unwrap();
        let length = |i: usize, hidden: bool| -> f64 {
            let own = drawing
                .lines
                .iter()
                .filter(|l| l.object == Some(i) && !l.layer.group().is_construction());
            let own = own.filter(|l| (l.layer == Layer::Hidden) == hidden);
            own.map(|l| l.a.distance(l.b)).sum()
        };
        let objects = scene.objects.iter().enumerate();
        let things = objects.filter(|(_, o)| !["Sol", "Plafond"].contains(&&*o.name));
        let things = things.filter(|(_, o)| !o.name.starts_with("Mur"));
        things
            .filter(|(i, _)| length(*i, false) > 0.25 * (length(*i, false) + length(*i, true)))
            .count()
    };
    let mut every: Vec<usize> = (0..4)
        .flat_map(|w| {
            [
                ViewRequest::new(View::OnePoint, w),
                ViewRequest::new(View::TwoPoint, w),
            ]
        })
        .map(shown)
        .collect();
    every.sort_by(|a, b| b.cmp(a));
    assert_eq!(all.iter().map(|s| s.shown).collect::<Vec<_>>(), every[..3]);
    assert!(
        all.iter()
            .all(|s| shown(s.request) == s.shown && s.of >= s.shown && s.clear <= 1.0)
    );
}
