//! Rooms found in a building laid out by hand, turned and moved as any model may be.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_geometry::{Point3, Ray3, UprightBox, Vector3};
use perspectiva_scene::{Category, Object, Scene, Survey, shapes::block};

const YAW: f64 = 0.31;
const ORIGIN: Point3 = Point3::new(120.0, -40.0, 0.0);

fn place(x: f64, y: f64, z: f64) -> Point3 {
    let (s, c) = YAW.sin_cos();
    ORIGIN + Vector3::new(c * x - s * y, s * x + c * y, z)
}

/// Two storeys of 3 m. Below, a room of 5 × 4 m and one of 3 × 4 m beside it, 2.50 m high, with
/// walls of 20 cm and an opening of 1 × 2.10 m between them; above, one room under the open sky.
fn house() -> Scene {
    let mut objects = Vec::new();
    let mut add = |name: &str, category, from: [f64; 3], to: [f64; 3]| {
        let b = UprightBox {
            origin: place(from[0], from[1], from[2]),
            yaw: YAW,
            size: Vector3::from_array(to) - Vector3::from_array(from),
        };
        objects.push(Object::new(name, name, category, block(&b)));
    };
    use Category::{Floor, Furniture, Unclassified, Wall};
    add("ground", Floor, [-0.2, -0.2, -0.3], [8.4, 4.2, 0.0]);
    add("first", Floor, [-0.2, -0.2, 2.5], [8.4, 4.2, 3.0]);
    for (i, z) in [0.0, 3.0].into_iter().enumerate() {
        add(&format!("west{i}"), Wall, [-0.2, -0.2, z], [0.0, 4.2, z + 2.5]);
        add(&format!("east{i}"), Wall, [8.2, -0.2, z], [8.4, 4.2, z + 2.5]);
        add(&format!("south{i}"), Wall, [0.0, -0.2, z], [8.2, 0.0, z + 2.5]);
        add(&format!("north{i}"), Wall, [0.0, 4.0, z], [8.2, 4.2, z + 2.5]);
    }
    add("between a", Wall, [5.0, 0.0, 0.0], [5.2, 1.5, 2.5]);
    add("between b", Wall, [5.0, 2.5, 0.0], [5.2, 4.0, 2.5]);
    add("lintel", Wall, [5.0, 1.5, 2.1], [5.2, 2.5, 2.5]);
    add("cupboard", Furniture, [0.0, 0.0, 0.0], [0.6, 4.0, 2.4]);
    add("tree", Unclassified, [-9.0, 1.0, 0.0], [-8.5, 1.5, 6.0]);
    Scene {
        objects,
        ..Scene::empty(UprightBox {
            origin: Point3::ZERO,
            yaw: 0.0,
            size: Vector3::ONE,
        })
    }
}

fn near(a: Vector3, b: Vector3) {
    assert!((a - b).length() < 1e-9, "{a} is not {b}");
}

#[test]
fn the_axes_and_the_floors_are_found() {
    let s = Survey::of(&house().objects);
    assert!((s.yaw - YAW).abs() < 1e-9, "{}", s.yaw);
    assert_eq!(s.floors.len(), 2);
    assert!(s.floors[0].abs() < 1e-9 && (s.floors[1] - 3.0).abs() < 1e-9);
    assert_eq!(
        (s.floor_under(1.6), s.floor_under(2.9)),
        (s.floors[0], s.floors[1])
    );
}

#[test]
fn a_room_is_the_box_between_its_walls() {
    let scene = house();
    // Before the doorway too, where the rays at half height go on into the next room.
    for (x, y) in [(2.0, 1.0), (4.5, 2.0), (0.3, 3.9)] {
        let r = scene.room_around(place(x, y, 0.0), 0.0, YAW).unwrap();
        near(r.volume.origin, place(0.0, 0.0, 0.0));
        near(r.volume.size, Vector3::new(5.0, 4.0, 2.5));
        assert!(r.covered && r.flat);
        for w in r.walls {
            assert!((w - 0.2).abs() < 1e-9, "a wall of {w} m");
        }
    }
    let above = scene.room_around(place(2.0, 1.0, 0.0), 3.0, YAW).unwrap();
    near(above.volume.size.with_z(0.0), Vector3::new(8.2, 4.0, 0.0));
    assert!(!above.covered && (above.volume.floor_z() - 3.0).abs() < 1e-9);
    assert!(scene.room_around(place(-4.0, 1.0, 0.0), 0.0, YAW).is_none());
}

#[test]
fn rooms_are_listed_largest_first() {
    let rooms = house().rooms(0.0, YAW);
    let sizes: Vec<[f64; 2]> = rooms
        .iter()
        .map(|(_, r)| [r.volume.size.x, r.volume.size.y].map(|v| (v * 1e6).round() / 1e6))
        .collect();
    assert_eq!(sizes, [[5.0, 4.0], [3.0, 4.0]]);
    // A crossing of corridors is not as open as a room: all of these are seen whole.
    assert!(rooms.iter().all(|(_, r)| r.open == 1.0));
    assert!(house().rooms(3.0, YAW).is_empty(), "a terrace is no room");
}

#[test]
fn a_slope_gives_its_highest_point() {
    let mut scene = house();
    // A roof rising eastwards over the first storey, 5.6 m high at one end and 7.24 m at the other.
    let mut roof = block(&UprightBox {
        origin: place(-0.2, -0.2, 5.5),
        yaw: YAW,
        size: Vector3::new(8.6, 4.4, 0.2),
    });
    for p in &mut roof.positions {
        let along = (*p - place(0.0, 0.0, 0.0)).dot(place(1.0, 0.0, 0.0) - place(0.0, 0.0, 0.0));
        p.z += 0.2 * along;
    }
    scene
        .objects
        .push(Object::new("roof", "roof", Category::Roof, roof));
    let r = scene.room_around(place(2.0, 1.0, 0.0), 3.0, YAW).unwrap();
    assert!(r.covered && !r.flat);
    // The highest of the rays is at 9/10 of the room.
    let expected = 2.5 + 0.2 * 0.9 * 8.2;
    assert!(
        (r.volume.size.z - expected).abs() < 1e-9,
        "{} for {expected}",
        r.volume.size.z
    );
}

#[test]
fn a_room_opens_towards_the_eye_only() {
    let scene = house();
    let r = scene.room_around(place(2.0, 1.0, 0.0), 0.0, YAW).unwrap();
    assert!(r.opened_to(place(2.0, 1.0, 1.6)).is_empty());
    let eye = place(-6.0, -5.0, 1.6);
    let open = scene.cut(&r.opened_to(eye));
    let kept = |name: &str| {
        let o = open.objects.iter().find(|o| o.id == name).unwrap();
        !o.mesh.triangles.is_empty()
    };
    for gone in ["west0", "south0", "first", "west1", "tree", "east0"] {
        // The slab over the ceiling only keeps its lower face.
        assert!(gone == "first" || !kept(gone), "{gone} is still there");
    }
    for there in ["north0", "between a", "ground", "first"] {
        assert!(kept(there), "{there} is gone");
    }
    // The far corner is now in sight, and was not.
    let far = place(4.9, 3.9, 1.0);
    let ray = Ray3 {
        origin: eye,
        direction: (far - eye).normalize(),
    };
    assert_eq!(scene.pick(&ray).unwrap().id, "west0");
    assert_ne!(open.pick(&ray).unwrap().id, "west0");
}

#[test]
fn one_does_not_stand_in_a_cupboard() {
    let scene = house();
    let p = scene.clear_place(place(0.3, 0.3, 1.6), place(2.5, 2.0, 1.6));
    let along = (p - ORIGIN).dot(place(1.0, 0.0, 0.0) - ORIGIN);
    assert!(along > 0.6, "still in it at {along} m from the wall");
    let free = place(1.5, 1.0, 1.6);
    assert_eq!(scene.clear_place(free, place(2.5, 2.0, 1.6)), free);
}

#[test]
fn a_plan_shows_what_it_cuts() {
    let plan = house().plan(0.0);
    let length = |lines: &[[Point3; 2]]| -> f64 { lines.iter().map(|[a, b]| (*b - *a).length()).sum() };
    // Outlines at 1.20 m: outer walls 2 × (4.4 + 0.2) and 2 × (8.2 + 0.2) each twice; the two walls
    // between, the cupboard and the tree. The lintel is over the cut.
    let walls = 4.0 * (4.4 + 0.2) + 4.0 * (8.2 + 0.2) + 4.0 * (1.5 + 0.2);
    let others = 2.0 * (0.6 + 4.0) + 2.0 * (0.5 + 0.5);
    assert!(
        (length(&plan.cut) - walls - others).abs() < 1e-6,
        "{}",
        length(&plan.cut)
    );
    assert!(length(&plan.below) > 0.0);
}

fn part(name: &str, category: Category, from: [f64; 3], to: [f64; 3]) -> Object {
    let b = UprightBox {
        origin: place(from[0], from[1], from[2]),
        yaw: YAW,
        size: Vector3::from_array(to) - Vector3::from_array(from),
    };
    Object::new(name, name, category, block(&b))
}

#[test]
fn before_a_wide_window_the_room_still_ends_at_the_wall() {
    use Category::{Wall, Window};
    let mut scene = house();
    scene.objects.retain(|o| o.id != "south0");
    scene.objects.extend([
        part("left", Wall, [0.0, -0.2, 0.0], [1.0, 0.0, 2.5]),
        part("right", Wall, [4.0, -0.2, 0.0], [8.2, 0.0, 2.5]),
        part("sill", Wall, [1.0, -0.2, 0.0], [4.0, 0.0, 0.9]),
        part("over", Wall, [1.0, -0.2, 2.4], [4.0, 0.0, 2.5]),
        part("glass", Window, [1.0, -0.12, 0.9], [4.0, -0.08, 2.4]),
    ]);
    // Six rays out of nine meet the glass.
    let r = scene.room_around(place(2.5, 2.0, 0.0), 0.0, YAW).unwrap();
    near(r.volume.origin, place(0.0, 0.0, 0.0));
    near(r.volume.size, Vector3::new(5.0, 4.0, 2.5));
}

#[test]
fn a_room_belongs_to_the_storey_its_floor_is_on() {
    let mut scene = house();
    scene.objects.retain(|o| o.id != "ground");
    scene.objects.push(part(
        "ground",
        Category::Floor,
        [5.0, -0.2, -0.3],
        [8.4, 4.2, 0.0],
    ));
    // No floor drawn under the larger room: it stays a room, but the last one.
    let sizes = |s: &Scene, floor: f64| -> Vec<f64> {
        s.rooms(floor, YAW).iter().map(|r| r.1.volume.size.x).collect()
    };
    let found = sizes(&scene, 0.0);
    assert!(
        (found[0] - 3.0).abs() < 1e-9 && (found[1] - 5.0).abs() < 1e-9,
        "{found:?}"
    );
    // Its floor is a storey lower: it is a room of that storey, as high as it really is.
    scene.objects.extend([
        part("pit", Category::Floor, [-0.2, -0.2, -3.2], [5.2, 4.2, -3.0]),
        part("west-", Category::Wall, [-0.2, -0.2, -3.0], [0.0, 4.2, 0.0]),
        part("east-", Category::Wall, [5.0, -0.2, -3.0], [5.2, 4.2, 0.0]),
        part("south-", Category::Wall, [0.0, -0.2, -3.0], [5.0, 0.0, 0.0]),
        part("north-", Category::Wall, [0.0, 4.0, -3.0], [5.0, 4.2, 0.0]),
    ]);
    assert_eq!(sizes(&scene, 0.0).len(), 1);
    let r = scene.room_around(place(2.0, 1.0, 0.0), 0.0, YAW).unwrap();
    near(r.volume.origin, place(0.0, 0.0, -3.0));
    near(r.volume.size, Vector3::new(5.0, 4.0, 5.5));
}
