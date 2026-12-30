//! A house made in BIMCraft, from its file to the drawing. What is expected of it was read in
//! BIMCraft, which knows the rooms by itself: the GLB says nothing about them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_construction::Layer;
use perspectiva_geometry::Point2;
use perspectiva_project::*;

const HOUSE: &[u8] = include_bytes!("../../../fixtures/bimcraft/maison.glb");
const PROJECT: &[u8] = include_bytes!("../../../fixtures/bimcraft/maison.bimc");

/// Areas between the axes of the walls, m², and a point in the room, both as BIMCraft gives them.
const ROOMS: [(&str, f64, [f64; 2]); 4] = [
    ("Living", 24.0, [3.0, 2.0]),
    ("Kitchen", 18.0, [1.5, 5.0]),
    ("Bedroom", 14.0, [8.4, 4.2]),
    ("Study", 14.0, [7.6, 2.6]),
];
/// Outer walls are 30 cm thick and inner ones 10 cm: each room has two of both around it, so one
/// half of each is taken from its two dimensions.
const HALF_WALLS: f64 = 0.15 + 0.05;

fn house() -> Document {
    Document::from_maquette("Maison", Maquette::from_glb(HOUSE).unwrap())
}

fn about(a: f64, b: f64) -> bool {
    // The file is in f32.
    (a - b).abs() < 1e-5
}

#[test]
fn the_rooms_are_those_bimcraft_knows() {
    let d = house();
    assert!(d.yaw().abs() < 1e-9);
    assert_eq!(d.maquette.as_ref().unwrap().survey().floors, [0.0]);
    let rooms = d.world().rooms(0.0, d.yaw());
    assert_eq!(rooms.len(), ROOMS.len());
    for (name, area, [x, y]) in ROOMS {
        let inside = |r: &&(perspectiva_geometry::Point3, perspectiva_scene::Room)| {
            let v = &r.1.volume;
            (v.origin.x..v.origin.x + v.size.x).contains(&x)
                && (v.origin.y..v.origin.y + v.size.y).contains(&y)
        };
        let (_, room) = rooms.iter().find(inside).expect(name);
        let s = room.volume.size;
        assert!(
            about((s.x + HALF_WALLS) * (s.y + HALF_WALLS), area),
            "{name}: {s}"
        );
        assert!(about(s.z, 2.6) && room.flat, "{name}: {s}");
    }
    // The living room is the largest: it is what the project opens on.
    let (_, seen) = d.subject(&d.world());
    assert!(about(seen.unwrap().volume.size.x, 5.8));
}

#[test]
fn it_opens_drawn_with_nothing_to_set() {
    let d = house();
    let r = d.report().unwrap();
    assert_eq!(r.finite_vanishing_points, 1);
    assert!(r.lines[&Layer::PrimaryContours] > 10 && r.lines[&Layer::VanishingLines] > 3);
    assert_eq!(d.observer.eye_height, 1.6);
}

#[test]
fn a_camera_placed_on_the_plan_turns_from_frontal_to_diagonal_where_it_stands() {
    let mut s = Session::new(house());
    s.edit(|d| {
        d.add_view(Some("Chambre".into()));
        d.place_camera(Point2::new(9.4, 3.8), Point2::new(8.0, 6.0), 0.0);
        Ok(())
    })
    .unwrap();
    for (to, points) in [(Orientation::Frontal, 1), (Orientation::Diagonal, 2)] {
        for height in [1.6, 2.0] {
            s.edit(|d| {
                d.orient(to);
                d.observer.eye_height = height;
                Ok(())
            })
            .unwrap();
            let d = s.document();
            assert_eq!([d.observer.x, d.observer.y], [9.4, 3.8]);
            assert_eq!(d.camera().eye.z, height);
            assert_eq!(d.report().unwrap().finite_vanishing_points, points);
        }
    }
    // The first view kept its own camera.
    s.edit(|d| d.open_view("view-1")).unwrap();
    assert_eq!(s.document().observer, house().observer);
}

#[test]
fn the_model_travels_in_the_project_file() {
    let mut d = house();
    d.add_view(Some("Cuisine".into()));
    assert!(d.frame_room(Point2::new(1.5, 5.0), 0.0));
    d.orient(Orientation::Diagonal);
    d.keep_view();
    let back = Document::from_bytes(&d.to_bytes().unwrap()).unwrap();
    assert_eq!(back, d);
    assert_eq!(back.world(), d.world());
    assert_eq!(back.drawing().unwrap(), d.drawing().unwrap());
    // The text alone says that a model is missing instead of drawing without it.
    assert!(Document::from_json(&d.to_json().unwrap()).is_err());
}

#[test]
fn a_newer_state_of_the_model_keeps_the_views() {
    let mut d = house();
    d.add_view(Some("Cuisine".into()));
    d.frame_room(Point2::new(1.5, 5.0), 0.0);
    d.keep_view();
    let views = d.views.clone();
    let wall = d.world().objects[0].id.clone();
    d.hidden = [wall.clone(), "gone".into()].into();
    d.update_maquette(Maquette::from_glb(HOUSE).unwrap());
    assert_eq!((d.views, d.hidden), (views, [wall].into()));
}

/// Runs where BIMCraft is installed; elsewhere, checks that its absence is said.
#[test]
fn a_bimcraft_project_gives_the_same_house() {
    match convert(PROJECT, "bimc") {
        Ok(read) => {
            let d = Document::from_maquette("Maison", Maquette::from_glb(&read.glb).unwrap());
            assert_eq!(d.world().rooms(0.0, d.yaw()).len(), ROOMS.len());
            assert_eq!(d.observer, house().observer);
        }
        Err(e) => assert!(e.to_string().contains("BIMCraft"), "{e}"),
    }
}
