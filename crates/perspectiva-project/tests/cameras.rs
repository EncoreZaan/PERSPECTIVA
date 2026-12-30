//! Cameras of BIMCraft and SketchCraft as views, checked against the picture they give there.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_geometry::Point3;
use perspectiva_import::{Camera, Sight};
use perspectiva_project::*;
use perspectiva_projection::Projector;

const HOUSE: &[u8] = include_bytes!("../../../fixtures/bimcraft/maison.glb");

fn camera(id: &str, eye: [f64; 3], target: [f64; 3], sight: Sight) -> Camera {
    let program = match sight {
        Sight::Focal(_) => Program::Bimcraft,
        Sight::Upright(_) => Program::Sketchcraft,
    };
    Camera {
        program,
        id: id.into(),
        name: format!("Caméra {id}"),
        eye,
        target,
        sight,
    }
}

fn salon(id: &str) -> Camera {
    camera(id, [1.0, 1.0, 1.7], [5.0, 3.0, 1.2], Sight::Focal(28.0))
}

fn house(cameras: Vec<Camera>) -> Document {
    let maquette = Maquette::from_glb(HOUSE).unwrap();
    Document::from_reading(
        "Maison",
        Reading {
            maquette,
            cameras: Some((Program::Bimcraft, cameras)),
        },
    )
}

/// Where a pinhole at `c.eye` puts `p`: distances square to the sight over the distance along it,
/// worked out with cross products and nothing of what is tested.
fn pinhole(c: &Camera, p: Point3) -> (f64, f64) {
    let (eye, at) = (Point3::from_array(c.eye), Point3::from_array(c.target));
    let ahead = (at - eye).normalize();
    let right = ahead.cross(Point3::Z).normalize();
    let d = p - eye;
    (
        d.dot(right) / d.dot(ahead),
        d.dot(right.cross(ahead)) / d.dot(ahead),
    )
}

#[test]
fn a_view_shows_what_its_camera_shows() {
    let points = [[4.0, 3.0, 0.0], [6.0, 2.0, 2.5], [3.0, 5.0, 1.0], [7.5, 4.0, 0.3]].map(Point3::from_array);
    for c in [
        salon("a"),
        camera("b", [1.0, 1.0, 4.6], [5.0, 3.5, 4.6], Sight::Focal(50.0)),
        camera("c", [1.0, 1.0, 1.7], [5.0, 3.0, 1.2], Sight::Upright(40.0)),
    ] {
        let mut d = house(Vec::new());
        assert!(d.take_cameras(c.program, std::slice::from_ref(&c)).is_empty());
        assert_eq!(d.views.last().unwrap().name, c.name);
        assert_eq!(
            d.view,
            d.views.last().unwrap().id,
            "a camera just placed is drawn"
        );
        let p = Projector::new(&d.camera()).unwrap();
        // BIMCraft's lens is for a picture 36 mm wide; SketchCraft gives the angle in height.
        let focal = match c.sight {
            Sight::Focal(f) => f,
            Sight::Upright(a) => 36.0 / d.observer.aspect / 2.0 / (a / 2.0).to_radians().tan(),
        };
        for q in points {
            let (x, y) = pinhole(&c, q);
            let seen = p.project(q).unwrap();
            assert!(
                (seen.x - x * focal).abs() < 1e-9 && (seen.y - y * focal).abs() < 1e-9,
                "{c:?}"
            );
        }
        let o = d.observer;
        assert!((o.floor + o.eye_height - c.eye[2]).abs() < 1e-12, "{o:?}");
        assert!(d.maquette.as_ref().unwrap().survey().floors.contains(&o.floor));
        // And back, for the program the view is sent to.
        let back = o.camera_for(c.program, &c.name);
        for q in points {
            let ((x, y), (u, v)) = (pinhole(&c, q), pinhole(&back, q));
            assert!((x - u).abs() < 1e-9 && (y - v).abs() < 1e-9);
        }
        let (Sight::Focal(a) | Sight::Upright(a), Sight::Focal(b) | Sight::Upright(b)) =
            (c.sight, back.sight);
        assert!((a - b).abs() < 1e-9);
    }
}

#[test]
fn a_project_opens_on_its_first_camera() {
    let d = house(vec![
        salon("a"),
        camera("b", [2.0, 1.0, 1.6], [5.0, 3.0, 1.6], Sight::Focal(35.0)),
    ]);
    let names: Vec<_> = d.views.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["Caméra a", "Caméra b"]);
    assert_eq!(d.view, d.views[0].id);
    assert_eq!(d.observer, d.views[0].observer);
    d.check().unwrap();
    // Without one, it is framed on its main room as before.
    let plain = Document::from_maquette("Maison", Maquette::from_glb(HOUSE).unwrap());
    assert_eq!(house(Vec::new()), plain);
}

#[test]
fn a_camera_moved_there_moves_its_view_and_nothing_else_does() {
    let mut d = house(vec![salon("a")]);
    let id = d.view.clone();
    // Changed here: kept while the camera stays.
    d.observer.heading += 10.0;
    d.observer.aspect = 1.0;
    d.keep_view();
    let mine = d.observer;
    let mut again = salon("a");
    again.eye[0] += 1e-9;
    d.take_cameras(Program::Bimcraft, &[again]);
    assert_eq!(d.observer, mine);

    let mut moved = salon("a");
    (moved.eye[0], moved.name) = (2.0, "Salon".into());
    d.take_cameras(Program::Bimcraft, &[moved.clone()]);
    assert_eq!(
        (d.views.len(), &d.view, d.views[0].name.as_str()),
        (1, &id, "Salon")
    );
    assert_eq!((d.observer.x, d.observer.aspect), (2.0, 1.0));
    assert!((d.observer.heading - 2f64.atan2(3.0).to_degrees()).abs() < 1e-9);

    // A name given here is kept; a camera made anew under its name keeps its view.
    d.views[0].name = "Mon salon".into();
    moved.id = "new".into();
    d.take_cameras(Program::Bimcraft, &[moved]);
    assert_eq!((d.views.len(), d.views[0].name.as_str()), (1, "Mon salon"));
    assert_eq!(d.views[0].camera.as_ref().unwrap().id, "new");

    // Taken away there, the view stays by itself.
    d.take_cameras(Program::Bimcraft, &[]);
    assert_eq!((d.views.len(), &d.views[0].camera), (1, &None));
}

#[test]
fn a_view_taken_away_does_not_come_back() {
    let all = [salon("a"), salon("b")];
    let mut d = house(all.to_vec());
    let second = d.views[1].id.clone();
    d.remove_view(&second).unwrap();
    d.take_cameras(Program::Bimcraft, &all);
    assert_eq!(d.views.len(), 1);
    // Once the camera itself is gone, one of the same name is another.
    d.take_cameras(Program::Bimcraft, &all[..1]);
    d.take_cameras(Program::Bimcraft, &all);
    assert_eq!(d.views.len(), 2);
}

#[test]
fn cameras_that_cannot_be_drawn_are_told() {
    let down = camera("down", [1.0, 1.0, 5.0], [1.0, 1.0, 0.0], Sight::Focal(35.0));
    let wide = camera("wide", [1.0, 1.0, 1.6], [5.0, 1.0, 1.6], Sight::Focal(10.0));
    let high = camera("high", [1.0, 1.0, 400.0], [90.0, 80.0, 0.0], Sight::Focal(35.0));
    let still = camera("still", [1.0, 1.0, 1.6], [1.0, 1.0, 1.6], Sight::Focal(35.0));
    let mut d = house(Vec::new());
    let before = d.clone();
    let apart = d.take_cameras(Program::Bimcraft, &[down, wide, high, still]);
    assert_eq!(
        apart,
        ["Caméra down", "Caméra wide", "Caméra high", "Caméra still"]
    );
    assert_eq!(d, before);
}

#[test]
fn a_view_sent_there_is_one_with_its_camera() {
    let mut d = house(Vec::new());
    let mine = d.view.clone();
    let mut there = d.observer.camera_for(Program::Bimcraft, "Vue 1");
    there.id = "sent".into();
    // Seen there before this is said.
    d.take_cameras(Program::Bimcraft, std::slice::from_ref(&there));
    assert_eq!(d.views.len(), 2);
    d.link_camera(&mine, there.clone());
    assert_eq!((d.views.len(), &d.view), (1, &mine));
    d.take_cameras(Program::Bimcraft, &[there]);
    assert_eq!(d.views.len(), 1);
    d.check().unwrap();
}

#[test]
fn an_eye_is_measured_from_what_is_under_it() {
    // Beside the house, and over its roof: from the ground around it.
    for eye in [[-6.0, -5.0, 1.6], [4.0, 3.0, 20.0]] {
        let d = house(vec![camera("a", eye, [30.0, 20.0, eye[2]], Sight::Focal(35.0))]);
        assert_eq!((d.observer.floor, d.observer.eye_height), (0.0, eye[2]));
    }
}
