#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! A drawing taken stage by stage, and the two views that tell where its observer stands.
use perspectiva_camera::*;
use perspectiva_construction::*;
use perspectiva_geometry::{Line2, Point2, Point3, UprightBox, Vector3};
use perspectiva_projection::Projector;
use perspectiva_scene::{Category, Mesh, Object, Scene, shapes};

const VOLUME: UprightBox = UprightBox {
    origin: Point3::ZERO,
    yaw: 0.0,
    size: Vector3::new(5.0, 4.0, 2.5),
};
const TABLE: usize = 6;
const SHELF: usize = 7;

fn object(id: &str, category: Category, mesh: Mesh) -> Object {
    Object::new(id, id, category, mesh)
}

fn room() -> Scene {
    let mut objects = vec![
        object("floor", Category::Floor, shapes::floor(&VOLUME)),
        object("ceiling", Category::Ceiling, shapes::ceiling(&VOLUME)),
    ];
    for k in 0..4 {
        let mesh = shapes::wall(&shapes::WallFrame::new(&VOLUME, k), &[]);
        objects.push(object(&format!("wall{k}"), Category::Wall, mesh));
    }
    let table = shapes::standing(Point3::new(3.3, 2.7, 0.0), Vector3::new(1.4, 0.8, 0.75), 0.5);
    let shelf = shapes::standing(Point3::new(4.8, 1.5, 0.0), Vector3::new(0.4, 1.2, 1.9), 0.0);
    objects.push(object("table", Category::Furniture, shapes::block(&table)));
    objects.push(object("shelf", Category::Furniture, shapes::block(&shelf)));
    Scene {
        objects,
        interior: true,
        ..Scene::empty(VOLUME)
    }
}

/// One, two and three vanishing points.
fn cameras() -> [Camera; 3] {
    let lens = Lens::with_field_of_view(60.0, 1.414);
    let oblique = ViewPreset::Oblique {
        quarter: 0,
        angle: 0.6,
    };
    let frontal = ViewPreset::Frontal {
        quarter: 1,
        placement: Placement::Cutaway,
    };
    let level = compose(&VOLUME, Side::Interior, oblique, 1.6, lens);
    let mut tilted = level;
    tilted.pitch = -0.25;
    [
        compose(&VOLUME, Side::Interior, frontal, 1.6, lens),
        level,
        tilted,
    ]
}

fn draw(scene: &Scene, camera: &Camera) -> Drawing {
    let options = ConstructionOptions {
        grid: 0.5,
        lighting: Some(Lighting {
            light: Light::Sun(Vector3::new(-1.0, -0.5, 1.2).normalize()),
            hatch: 0.6,
        }),
        ..Default::default()
    };
    build(scene, camera, options).unwrap()
}

fn stages(scene: &Scene, camera: &Camera) -> Stages {
    Stages::new(draw(scene, camera), scene, camera).unwrap()
}

/// Whether `l` runs along `other`, inside it.
fn lies_on(l: &Line, other: &Line) -> bool {
    let along = Line2::through(other.a, other.b).unwrap();
    let (span, start) = (other.b - other.a, other.a);
    [l.a, l.b].iter().all(|p| {
        let t = (*p - start).dot(span) / span.length_squared();
        along.distance(*p) < 1e-6 && (-1e-6..=1.0 + 1e-6).contains(&t)
    })
}

#[test]
fn stages_hold_every_line_of_the_drawing_and_no_other() {
    let s = room();
    for c in cameras() {
        let told = stages(&s, &c);
        let d = told.drawing();
        let all: Vec<&Line> = told.list.iter().flat_map(|s| &s.lines).collect();
        for l in &d.lines {
            let times = all.iter().filter(|t| **t == l).count();
            if l.layer.group() == Group::Objects {
                assert!(times >= 1, "{l:?}");
            } else {
                let twice = d.lines.iter().filter(|t| *t == l).count();
                assert_eq!(times, twice, "{l:?}");
            }
        }
        // A line two objects share is drawn once in the whole, and told for each of them.
        for l in all.iter().filter(|l| !d.lines.contains(l)) {
            assert_eq!(l.layer.group(), Group::Objects);
            let shared = |o: &&Line| o.layer.group() == Group::Objects && lies_on(l, o);
            assert!(d.lines.iter().any(|o| shared(&o)), "{l:?}");
        }
        for m in &d.marks {
            assert!(told.list.iter().any(|s| s.marks.contains(m)), "{m:?}");
        }
    }
}

#[test]
fn objects_come_one_after_the_other_and_whole() {
    let s = room();
    for c in cameras() {
        let told = stages(&s, &c);
        let parts = |o| -> Vec<Part> {
            let own = told.list.iter().filter(|s| s.object == Some(o));
            own.map(|s| s.part).collect()
        };
        for o in [TABLE, SHELF] {
            assert_eq!(parts(o), [Part::Placing, Part::Raising, Part::Edges]);
        }
        for stage in told.list.iter().filter(|s| s.object.is_some()) {
            assert!(stage.lines.iter().all(|l| l.object == stage.object));
        }
        // Measured from the corner on the picture: the shelf by hand, 1.9 m high, 0.4 by 1.2.
        let shelf = told.list.iter().find(|s| s.object == Some(SHELF)).unwrap();
        let setting = shelf.setting.as_ref().unwrap();
        assert!((Vector3::from_array(setting.size) - Vector3::new(0.4, 1.2, 1.9)).length() < 1e-9);
        assert!(!setting.turned);
        let corner = told.drawing().true_corner.unwrap();
        for (axis, (centre, half)) in [(4.8, 0.2), (1.5, 0.6)].into_iter().enumerate() {
            for at in [centre - half, centre + half] {
                let length: f64 = (at - corner[axis]).abs();
                let told = setting.lengths[axis].iter().any(|l| (l - length).abs() < 1e-9);
                assert!(told || length < 1e-9, "{length} {:?}", setting.lengths);
            }
        }
        let last = told.list.last().unwrap();
        assert_eq!(last.part, Part::Finish);
    }
}

#[test]
fn a_stage_grows_and_the_last_leaves_the_drawing_alone() {
    let s = room();
    for c in cameras() {
        let told = stages(&s, &c);
        let last = told.list.len() - 1;
        for (i, stage) in told.list.iter().enumerate() {
            let before = told.at(i, 0.0, true).lines.len();
            assert_eq!(told.at(i, 1.0, true).lines.len(), before + stage.lines.len());
            let half = told.at(i, 0.5, true);
            for (l, whole) in half.lines[before..].iter().zip(&stage.lines) {
                assert_eq!(l.a, whole.a);
                assert!(l.a.distance(l.b) < 1e-12 || lies_on(l, whole));
            }
        }
        let clean = told.at(last, 1.0, false);
        let aside = [Layer::Hidden, Layer::LightRays];
        let seen = |l: &&Line| !l.layer.group().is_construction() && !aside.contains(&l.layer);
        let expected = told.drawing().lines.iter().filter(seen).count();
        assert_eq!(clean.lines.len(), expected);
        assert!(clean.lines.iter().all(|l| seen(&l)));
        // Out of range, nothing.
        assert!(told.at(last + 1, 1.0, true).lines.is_empty());
    }
}

/// The line drawn from the eye to the picture, square to it.
fn sight(d: &Drawing) -> (Point2, Point2) {
    let l = d.layer(Layer::PrincipalLines).next().unwrap();
    (l.a, l.b)
}

/// Middles of the small strokes where sight lines cross the picture.
fn ticks(d: &Drawing) -> Vec<Point2> {
    let short = |l: &&Line| l.a.distance(l.b) < 0.13 * d.scale;
    let all = d.layer(Layer::GroundLine).filter(short);
    all.map(|l| (l.a + l.b) / 2.0).collect()
}

/// Read with a ruler on the plan and on the side view, the places where the sight lines cross the
/// picture are where the drawing has the corners.
#[test]
fn the_plan_and_the_side_view_give_the_drawing() {
    let s = room();
    let named = [(TABLE, "table".to_owned()), (SHELF, "shelf".to_owned())];
    for c in cameras() {
        let d = draw(&s, &c);
        let p = Projector::new(&c).unwrap();
        let (plan, side) = (
            setup_plan(&d, &s, &c, &named).unwrap(),
            setup_profile(&d, &s, &c, &named).unwrap(),
        );
        // Drawing millimetres for one measured on the picture of these views.
        let enlarged = p.focal() / (d.picture_plane * plan.scale);
        let tan = c.pitch.tan();
        let (sin, turn) = 0.5_f64.sin_cos();
        let corners = (0..4).map(|i| {
            let x = if i & 1 == 0 { -0.7 } else { 0.7 };
            let y = if i & 2 == 0 { -0.4 } else { 0.4 };
            Point3::new(3.3 + x * turn - y * sin, 2.7 + x * sin + y * turn, 0.0)
        });
        for foot in corners {
            let image = p.project(foot).unwrap();
            let (eye, middle) = sight(&plan);
            let right = -(middle - eye).normalize().perp();
            // Tilted, the plan gives a place on the horizon, and the corner is in line with it and PF3.
            let on_paper = ticks(&plan).into_iter().map(|t| (t - middle).dot(right));
            let found = on_paper.into_iter().any(|x| {
                if tan == 0.0 {
                    return (x * enlarged - image.x).abs() < 1e-6;
                }
                let on_horizon = Point2::new(x * enlarged, -p.focal() * tan);
                let down = p.vanishing_point(Vector3::Z).unwrap().finite().unwrap();
                Line2::through(on_horizon, down).unwrap().distance(image) < 1e-6
            });
            assert!(found, "{foot}");
        }
        // From the side: the nearest foot and head of the shelf's box.
        let (eye, middle) = sight(&side);
        let up = (middle - eye).normalize().perp();
        assert!((eye.y / side.scale - c.eye.z).abs() < 1e-9);
        let forward = p.basis().forward.with_z(0.0).normalize();
        let depth = |q: Point3| (q - c.eye).dot(forward);
        let feet = [(4.6, 0.9), (5.0, 0.9), (4.6, 2.1), (5.0, 2.1)].map(|(x, y)| Point3::new(x, y, 0.0));
        let near = feet
            .into_iter()
            .min_by(|a, b| depth(*a).total_cmp(&depth(*b)))
            .unwrap();
        for q in [near, near.with_z(1.9)] {
            let Some(image) = p.project(q) else { continue };
            let found = ticks(&side)
                .into_iter()
                .any(|t| ((t - middle).dot(up) * enlarged - image.y).abs() < 1e-6);
            assert!(found, "{q}");
        }
    }
}

#[test]
fn names_do_not_lie_on_each_other() {
    let mut s = room();
    for i in 0..6 {
        let at = Point3::new(3.0 + 0.05 * f64::from(i), 1.0, 0.0);
        let cup = shapes::standing(at, Vector3::splat(0.1), 0.0);
        s.objects
            .push(object("cup", Category::Furniture, shapes::block(&cup)));
    }
    let named: Vec<Named> = (TABLE..s.objects.len())
        .map(|i| (i, format!("Tasse {i}")))
        .collect();
    let c = &cameras()[1];
    let d = draw(&s, c);
    for flat in [
        setup_plan(&d, &s, c, &named).unwrap(),
        setup_profile(&d, &s, c, &named).unwrap(),
    ] {
        let names: Vec<&Mark> = flat.marks.iter().filter(|m| m.layer == Layer::Notes).collect();
        assert_eq!(names.len(), named.len());
        // Fitted in a picture 200 mm wide and 140 high, two names one over the other are a line apart.
        let size = flat.window.size();
        let paper = (200.0 / size.x).min(140.0 / size.y);
        for (i, a) in names.iter().enumerate() {
            for b in &names[..i] {
                let gap = (a.at - b.at).abs() * paper;
                assert!(
                    gap.y > a.height || gap.x > 7.0 * a.height,
                    "{} {}",
                    a.label,
                    b.label
                );
            }
        }
    }
}
