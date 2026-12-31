#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Each construction against what it claims, worked out another way.
use perspectiva_camera::*;
use perspectiva_construction::*;
use perspectiva_geometry::{Line2, Point2, Point3, UprightBox, Vector3};
use perspectiva_projection::Projector;
use perspectiva_scene::{Category, Mesh, Object, Scene, shapes};
use std::collections::HashSet;

const VOLUME: UprightBox = UprightBox {
    origin: Point3::ZERO,
    yaw: 0.0,
    size: Vector3::new(5.0, 4.0, 2.5),
};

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
    let table = shapes::standing(Point3::new(2.6, 2.2, 0.0), Vector3::new(1.4, 0.8, 0.75), 0.0);
    objects.push(object("table", Category::Furniture, shapes::block(&table)));
    Scene {
        objects,
        interior: true,
        ..Scene::empty(VOLUME)
    }
}

fn oblique(volume: &UprightBox, side: Side, angle: f64) -> Camera {
    let preset = ViewPreset::Oblique { quarter: 0, angle };
    compose(volume, side, preset, 1.6, Lens::with_field_of_view(50.0, 1.414))
}

fn frontal() -> Camera {
    let preset = ViewPreset::Frontal {
        quarter: 1,
        placement: Placement::Cutaway,
    };
    compose(
        &VOLUME,
        Side::Interior,
        preset,
        1.6,
        Lens::with_field_of_view(50.0, 1.414),
    )
}

fn draw(scene: &Scene, camera: &Camera, options: ConstructionOptions) -> Drawing {
    let options = ConstructionOptions { grid: 0.5, ..options };
    build(scene, camera, options).unwrap()
}

fn point(d: &Drawing, label: &str) -> Point2 {
    d.mark(label).unwrap_or_else(|| panic!("no {label}")).at
}

/// Where two lines cross.
fn crossing(a: &Line2, b: &Line2) -> Option<Point2> {
    let det = a.direction.perp_dot(b.direction);
    (det.abs() > 1e-12).then(|| a.point + a.direction * ((b.point - a.point).perp_dot(b.direction) / det))
}

fn through(l: &Line) -> Line2 {
    Line2::through(l.a, l.b).unwrap()
}

#[test]
fn the_folded_eye_sees_both_points_at_a_right_angle() {
    for angle in [0.4, 0.785, 1.2] {
        let c = oblique(&VOLUME, Side::Interior, angle);
        let d = draw(&room(), &c, Default::default());
        let eye = d.marks.iter().find(|m| m.layer == Layer::Station).unwrap().at;
        let (u, v) = (point(&d, "PF1") - eye, point(&d, "PF2") - eye);
        assert!(u.dot(v).abs() < 1e-8 * u.length() * v.length());
        // The sight itself is seen from there at the angle it makes with the walls.
        let straight = Point2::Y;
        let turned = u.angle_to(straight).abs().min(v.angle_to(straight).abs());
        let expected = angle.min(std::f64::consts::FRAC_PI_2 - angle);
        assert!((turned - expected).abs() < 1e-9, "{turned} {expected}");
        // Thales: every point of the arc is as far from the middle of the two points.
        let (a, b) = (point(&d, "PF1"), point(&d, "PF2"));
        let (middle, radius) = ((a + b) / 2.0, (b - a).length() / 2.0);
        let on = |p: Point2| ((p - middle).length() - radius).abs() < 1e-9;
        assert!(d.layer(Layer::Station).filter(|l| on(l.a) && on(l.b)).count() >= 90);
    }
}

#[test]
fn measuring_points_carry_true_lengths_into_depth() {
    let c = oblique(&VOLUME, Side::Interior, 0.6);
    let d = draw(&room(), &c, Default::default());
    let eye = d.marks.iter().find(|m| m.layer == Layer::Station).unwrap().at;
    for (m, pf) in [("M1", "PF1"), ("M2", "PF2")] {
        let (m, pf) = (point(&d, m), point(&d, pf));
        assert!(((m - pf).length() - (eye - pf).length()).abs() < 1e-8);
    }
    // Two metres along the ground line, joined to M, cut the edge at two metres of its corner.
    let p = Projector::new(&c).unwrap();
    let corner = p.project(VOLUME.corner(3)).unwrap();
    let on_edge = p.project(VOLUME.corner(3) - Vector3::X * 2.0).unwrap();
    let ground = d.layer(Layer::GroundLine).next().unwrap();
    assert!((corner.y - ground.a.y).abs() < 1e-9);
    let found = ["M1", "M2"].into_iter().any(|m| {
        [-1.0, 1.0].into_iter().any(|side| {
            let mark = corner + Point2::X * side * 2.0 * d.scale;
            Line2::through(mark, point(&d, m)).unwrap().distance(on_edge) < 1e-8
        })
    });
    assert!(found);
}

#[test]
fn sight_lines_cross_the_picture_plane_above_what_they_show() {
    let c = oblique(&VOLUME, Side::Interior, 0.6);
    let d = draw(&room(), &c, Default::default());
    let eye = d
        .marks
        .iter()
        .find(|m| m.layer == Layer::PlanView && m.label == "O")
        .unwrap()
        .at;
    let trace = d.marks.iter().find(|m| m.label == "T").unwrap().at.y;
    let p = Projector::new(&c).unwrap();
    let image = p.project(VOLUME.corner(7)).unwrap();
    // The plan of that corner, found from the similar triangles of the plan alone.
    let k = d.scale;
    let q = VOLUME.corner(7) - c.eye;
    let (s, co) = c.heading.sin_cos();
    let plan = eye + Point2::new(s * q.x - co * q.y, co * q.x + s * q.y) * k;
    let ray = Line2::through(eye, plan).unwrap();
    let x = ray.point.x + ray.direction.x * (trace - ray.point.y) / ray.direction.y;
    assert!((x - image.x).abs() < 1e-9);
    assert!(
        d.layer(Layer::SightLines)
            .any(|l| (l.a - eye).length() < 1e-9 && through(l).distance(plan) < 1e-9)
    );
    assert!(
        d.layer(Layer::SightLines)
            .any(|l| (l.a.x - image.x).abs() < 1e-9 && (l.b.x - image.x).abs() < 1e-9)
    );
}

/// Looking down, the plan gives a place on the horizon, and the corner is between it and PF3.
#[test]
fn sight_lines_of_a_picture_that_leans_come_down_by_the_horizon() {
    for pitch in [-0.3, 0.2] {
        let mut c = oblique(&VOLUME, Side::Interior, 0.6);
        c.pitch = pitch;
        let d = draw(&room(), &c, Default::default());
        let p = Projector::new(&c).unwrap();
        let eye = d
            .marks
            .iter()
            .find(|m| m.layer == Layer::PlanView && m.label == "O");
        let eye = eye.unwrap().at;
        let trace = d.marks.iter().find(|m| m.label == "T").unwrap().at.y;
        let horizon = p.horizon().unwrap().point.y;
        let pf3 = p.vanishing_point(Vector3::Z).unwrap().finite().unwrap();
        let near = |a: Point2, b: Point2| a.distance(b) < 1e-6;
        let mut drawn = 0;
        // Those of the table, then the far one of the room.
        for (x, y) in [(1.9, 1.8), (3.3, 1.8), (3.3, 2.6), (1.9, 2.6), (5.0, 4.0)] {
            let foot = Point3::new(x, y, 0.0);
            let q = foot.truncate() - c.eye.truncate();
            let (s, co) = c.heading.sin_cos();
            let plan = eye + Point2::new(s * q.x - co * q.y, co * q.x + s * q.y) * d.scale;
            let ray = Line2::through(eye, plan).unwrap();
            let x = ray.point.x + ray.direction.x * (trace - ray.point.y) / ray.direction.y;
            let below = Point2::new(x, horizon);
            let upright = Line2::through(below, pf3).unwrap();
            for z in [0.0, 0.75] {
                let image = p.project(foot.with_z(z)).unwrap();
                assert!(upright.distance(image) < 1e-6);
            }
            let mut rays = d.layer(Layer::SightLines);
            if rays.any(|l| near(l.a, Point2::new(x, trace)) && near(l.b, below)) {
                let mut rays = d.layer(Layer::SightLines);
                assert!(rays.any(|l| near(l.a, below) && upright.distance(l.b) < 1e-6));
                drawn += 1;
            }
        }
        // Looking up, the table is out of the picture.
        assert!(drawn >= if pitch < 0.0 { 4 } else { 1 }, "{drawn}");
    }
}

#[test]
fn a_circle_goes_through_the_images_of_its_points() {
    let circle = Circle {
        center: Point3::new(1.0, 2.6, 0.0),
        normal: Vector3::Z,
        radius: 0.6,
    };
    let c = frontal();
    let d = draw(
        &room(),
        &c,
        ConstructionOptions {
            circles: &[circle],
            ..Default::default()
        },
    );
    let p = Projector::new(&c).unwrap();
    let drawn: Vec<&Line> = d.layer(Layer::Circles).collect();
    assert!(drawn.len() > 40);
    // Back from the picture to the floor, along the ray by the eye.
    for l in drawn {
        for q in [l.a, l.b] {
            let b = p.basis();
            let ray = b.forward * p.focal() + b.right * q.x + b.up * q.y;
            let hit = p.eye() - ray * (p.eye().z / ray.z);
            assert!(((hit - circle.center).length() - 0.6).abs() < 1e-6);
        }
    }
    // It touches the middles of its square.
    let guides = d.layer(Layer::CircleGuides).count();
    assert!(guides >= 10 + 16, "{guides}");
}

/// A gable roof over the volume, its ridge along x.
fn roof(rise: f64) -> Mesh {
    let mut m = Mesh::default();
    let (z, r) = (2.5, 2.5 + rise);
    let p = Point3::new;
    m.add_quad([p(0., 0., z), p(5., 0., z), p(5., 2., r), p(0., 2., r)]);
    m.add_quad([p(5., 4., z), p(0., 4., z), p(0., 2., r), p(5., 2., r)]);
    m
}

#[test]
fn slopes_vanish_above_and_below_the_horizon() {
    let mut scene = Scene::empty(VOLUME);
    scene
        .objects
        .push(object("body", Category::Wall, shapes::block(&VOLUME)));
    scene.objects.push(object("roof", Category::Roof, roof(1.5)));
    let c = oblique(&VOLUME, Side::Exterior, 0.6);
    let d = draw(&scene, &c, Default::default());
    let p = Projector::new(&c).unwrap();
    let horizon = p.horizon().unwrap().point.y;
    // The image of a point a hundred kilometres up the slope is as good as its vanishing point.
    let slope = Vector3::new(0.0, 2.0, 1.5).normalize();
    let ahead = if slope.dot(p.basis().forward) > 0.0 {
        slope
    } else {
        -slope
    };
    let far = p.project(p.eye() + ahead * 1e5 + Vector3::X * 2.0).unwrap();
    let marks: Vec<&Mark> = d.marks.iter().filter(|m| m.layer == Layer::Slopes).collect();
    assert!(
        marks.iter().any(|m| (m.at - far).length() < 0.05),
        "{marks:?} {far}"
    );
    for m in marks {
        assert_eq!(m.label.starts_with("PFA"), m.at.y > horizon, "{m:?}");
    }
    assert!(d.layer(Layer::Slopes).count() > 4);
}

#[test]
fn stairs_have_the_vanishing_point_of_their_flight() {
    let mut scene = Scene::empty(VOLUME);
    let mut mesh = Mesh::default();
    let (going, rise) = (0.28, 0.17);
    for i in 0..10 {
        let k = f64::from(i);
        mesh.append(&shapes::block(&UprightBox {
            origin: Point3::new(0.5, 0.2 + k * going, k * rise),
            yaw: 0.0,
            size: Vector3::new(1.0, going, rise),
        }));
    }
    scene.objects.push(object("stairs", Category::Stairs, mesh));
    let c = oblique(&VOLUME, Side::Exterior, 0.6);
    let d = draw(&scene, &c, Default::default());
    let p = Projector::new(&c).unwrap();
    let way = Vector3::new(0.0, going, rise).normalize();
    let ahead = if way.dot(p.basis().forward) > 0.0 {
        way
    } else {
        -way
    };
    let far = p.project(p.eye() + ahead * 1e5).unwrap();
    let marks: Vec<_> = d.marks.iter().filter(|m| m.layer == Layer::Slopes).collect();
    assert!(
        marks.iter().any(|m| (m.at - far).length() < 0.01),
        "{marks:?} {far}"
    );
}

#[test]
fn dimensions_tell_lengths_in_space() {
    let c = frontal();
    let own = |a: Point3, b: Point3, text: Option<&str>| {
        let p = Projector::new(&c).unwrap();
        Dimension {
            view: String::new(),
            a: a.to_array(),
            b: b.to_array(),
            offset: natural_offset(a, b, &p).to_array(),
            text: text.map(String::from),
        }
    };
    let dimensions = [
        own(Point3::new(0.0, 4.0, 0.0), Point3::new(5.0, 4.0, 0.0), None),
        own(Point3::new(1.0, 1.0, 0.0), Point3::new(1.3, 1.4, 0.0), None),
        own(
            Point3::new(0.0, 4.0, 0.0),
            Point3::new(0.0, 4.0, 2.5),
            Some("HSP"),
        ),
    ];
    let d = draw(
        &room(),
        &c,
        ConstructionOptions {
            dimensions: &dimensions,
            ..Default::default()
        },
    );
    let texts: Vec<&str> = d
        .marks
        .iter()
        .filter(|m| m.layer == Layer::Dimensions)
        .map(|m| m.label.as_str())
        .collect();
    assert_eq!(texts, ["5,00 m", "0,50 m", "HSP"]);
}

#[test]
fn hatching_lies_in_the_dark_and_outlines_between_dark_and_light() {
    let scene = room();
    let c = frontal();
    let p = Projector::new(&c).unwrap();
    let lamp = Point3::new(1.0, 1.2, 2.2);
    let d = draw(
        &scene,
        &c,
        ConstructionOptions {
            lighting: Some(Lighting {
                light: Light::Lamp(lamp),
                hatch: 0.35,
            }),
            ..Default::default()
        },
    );
    // Back from the picture to the floor, and from there to the lamp: does the table stand between?
    let table = [Point3::new(1.9, 1.8, 0.0), Point3::new(3.3, 2.6, 0.75)];
    let on_floor = |q: Point2| {
        let b = p.basis();
        let ray = b.forward * p.focal() + b.right * q.x + b.up * q.y;
        p.eye() - ray * (p.eye().z / ray.z)
    };
    let dark = |q: Point3, grown: f64| {
        let (lo, hi) = (table[0] - grown, table[1] + grown);
        let d = lamp - q;
        // Slabs of the box, against the segment to the lamp.
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        for i in 0..3 {
            let (u, v) = ((lo[i] - q[i]) / d[i], (hi[i] - q[i]) / d[i]);
            (t0, t1) = (t0.max(u.min(v)), t1.min(u.max(v)));
        }
        t0 < t1
    };
    let floor = scene.objects.iter().position(|o| o.id == "floor").unwrap();
    let on = |layer| d.layer(layer).filter(move |l| l.object == Some(floor));
    let mut seen = 0;
    for l in on(Layer::CastShadow) {
        for t in [0.02, 0.5, 0.98] {
            seen += 1;
            assert!(
                dark(on_floor(l.a.lerp(l.b, t)), 1e-5),
                "{:?}",
                on_floor(l.a.lerp(l.b, t))
            );
        }
    }
    assert!(seen > 30, "{seen}");
    let mut edges = 0;
    for l in on(Layer::ShadowOutlines) {
        let q = on_floor(l.a.lerp(l.b, 0.5));
        edges += 1;
        assert!(dark(q, 2e-3) && !dark(q, -2e-3), "{q}");
    }
    assert!(edges >= 2, "{edges}");
}

#[test]
fn rubbing_out_takes_what_is_near_the_stroke_and_nothing_else() {
    let c = oblique(&VOLUME, Side::Interior, 0.6);
    let whole = draw(&room(), &c, Default::default());
    let stroke = vec![[-9.0, -4.0], [2.0, 3.0], [6.0, -5.0]];
    let distance = |q: Point2| {
        let points: Vec<Point2> = stroke.iter().map(|p| Point2::from_array(*p)).collect();
        points
            .windows(2)
            .map(|w| {
                let d = w[1] - w[0];
                let t = ((q - w[0]).dot(d) / d.length_squared()).clamp(0.0, 1.0);
                (q - w[0] - d * t).length()
            })
            .fold(f64::INFINITY, f64::min)
    };
    for construction_only in [false, true] {
        let mut d = whole.clone();
        d.retouch(&[Retouch {
            view: String::new(),
            points: stroke.clone(),
            widths: Vec::new(),
            kind: RetouchKind::Eraser {
                radius: 0.8,
                construction_only,
            },
        }]);
        let kept = |l: &Line| construction_only && !l.layer.group().is_construction();
        for l in d.lines.iter().filter(|l| !kept(l)) {
            for t in [0.001, 0.25, 0.5, 0.75, 0.999] {
                assert!(distance(l.a.lerp(l.b, t)) > 0.8 - 1e-6);
            }
        }
        // What is left and what is gone make up the whole.
        let mut gone = 0.0;
        for l in whole.lines.iter().filter(|l| !kept(l)) {
            let n = 400;
            let inside = (0..n)
                .filter(|i| distance(l.a.lerp(l.b, (f64::from(*i) + 0.5) / f64::from(n))) < 0.8)
                .count();
            gone += (l.b - l.a).length() * inside as f64 / f64::from(n);
        }
        let length = |d: &Drawing| -> f64 { d.lines.iter().map(|l| (l.b - l.a).length()).sum() };
        let lost = length(&whole) - length(&d);
        assert!(gone > 10.0 && (lost - gone).abs() < 0.01 * gone, "{lost} {gone}");
    }
}

#[test]
fn every_layer_has_one_name_one_group_and_a_style() {
    let mut names = HashSet::new();
    for l in Layer::ALL {
        assert!(names.insert(l.key()));
        assert_eq!(serde_json::to_string(&l).unwrap(), format!("\"{}\"", l.key()));
        assert_eq!(
            Group::ALL.iter().filter(|g| g.layers().any(|m| m == l)).count(),
            1
        );
        for palette in [Palette::Colour, Palette::Graphite] {
            let s = l.default_style(palette);
            assert!(s.width > 0.0 && (0.1..=1.0).contains(&s.opacity), "{l:?}");
        }
    }
    // Every construction of a corner of a room at 45° is there.
    let c = oblique(&VOLUME, Side::Interior, 0.785);
    let options = ConstructionOptions {
        sketch: Some(&[]),
        ..Default::default()
    };
    let d = draw(&room(), &c, options);
    for g in [Group::References, Group::Vanishing, Group::Measures, Group::Plan] {
        for l in g.layers().filter(|l| *l != Layer::Slopes) {
            let there = d.layer(l).count() + d.marks.iter().filter(|m| m.layer == l).count();
            assert!(there > 0, "{l:?}");
        }
    }
}

#[test]
fn what_the_pointer_meets_is_what_is_nearest() {
    let c = oblique(&VOLUME, Side::Interior, 0.6);
    let notes = [Note {
        view: String::new(),
        at: [3.0, 3.0],
        text: "Mur".into(),
        height: 3.0,
        leader: Some([-3.0, 1.0]),
    }];
    let options = ConstructionOptions {
        notes: &notes,
        ..Default::default()
    };
    let d = draw(&room(), &c, options);
    let all = |_: Layer| true;
    let distance = |p: Point2, l: &Line| {
        // By sampling, where the code under test projects on the line.
        (0..=2000)
            .map(|i| l.a.lerp(l.b, f64::from(i) / 2000.0).distance(p))
            .fold(f64::INFINITY, f64::min)
    };
    let mut met = 0;
    for i in 0..40 {
        let p = Point2::new(f64::from(i % 8) * 4.1 - 14.0, f64::from(i / 8) * 4.3 - 9.0);
        let only = |l: Layer| l == Layer::PrimaryContours;
        let least = d
            .layer(Layer::PrimaryContours)
            .map(|l| distance(p, l))
            .fold(f64::INFINITY, f64::min);
        let touched = d.touched(p, 1.0, only);
        if (least - 1.0).abs() > 0.02 {
            assert_eq!(touched.is_some(), least < 1.0, "{p} {least}");
        }
        met += usize::from(touched.is_some());
    }
    assert!(met > 3, "{met}");
    // What is written goes before the rest, and is told by its rank.
    let on_leader = Point2::new(0.0, 2.0);
    let t = d.touched(on_leader, 0.5, all).unwrap();
    assert_eq!((t.layer, t.object), (Layer::Notes, Some(0)));
    assert_ne!(
        d.touched(on_leader, 0.5, |l| l != Layer::Notes).map(|t| t.layer),
        Some(Layer::Notes)
    );
}

#[test]
fn lines_are_aimed_at_vanishing_points() {
    let c = oblique(&VOLUME, Side::Interior, 0.6);
    let d = draw(&room(), &c, Default::default());
    let v = d.mark("PF2").unwrap().at;
    let from = Point2::new(-6.0, -5.0);
    let nearly = Point2::from_angle(0.03).rotate(v - from).normalize() * 9.0 + from;
    let (to, name) = d.aimed(from, nearly, 0.07);
    assert_eq!(name.as_deref(), Some("PF2"));
    let on = Line2::through(from, v).unwrap();
    assert!((to - on.point).perp_dot(on.direction).abs() < 1e-9 * v.length());
    assert!((to.distance(from) - 9.0).abs() < 0.01);
    // Level and upright lines need no point; elsewhere the hand is left free.
    assert_eq!(d.aimed(from, from + Point2::new(0.1, 6.0), 0.05).0.x, from.x);
    let free = from + Point2::new(3.0, -3.0);
    assert_eq!(d.aimed(from, free, 0.02), (free, None));
}

#[test]
fn a_simplified_stroke_stays_on_its_points() {
    let wave: Vec<Point2> = (0..400)
        .map(|i| f64::from(i) * 0.05)
        .map(|x| Point2::new(x, (x * 1.3).sin() * 2.0))
        .collect();
    let few = simplified(&wave, 0.02);
    assert!(few.len() < 80 && few.len() > 10, "{}", few.len());
    assert_eq!((few[0], few[few.len() - 1]), (wave[0], wave[399]));
    for p in &wave {
        let near = few
            .windows(2)
            .any(|w| (0..=100).any(|i| w[0].lerp(w[1], f64::from(i) / 100.0).distance(*p) < 0.025));
        assert!(near, "{p}");
    }
    assert!(simplified(&[], 1.0).is_empty());
    assert_eq!(simplified(&wave[..1], 1.0).len(), 1);
}

#[test]
fn a_stroke_told_by_few_places_is_a_curve() {
    // A quarter of a circle of 10 mm told by seven places, pressed harder and harder.
    let at = |a: f64| Point2::new(a.cos(), a.sin()) * 10.0;
    let turn = |i: i32| f64::from(i) / 6.0 * std::f64::consts::FRAC_PI_2;
    let told: Vec<(Point2, f64)> = (0..7).map(|i| (at(turn(i)), 0.3 + 0.05 * f64::from(i))).collect();
    let drawn = flowing(&told, 0.01);
    assert!(drawn.len() > 7 && drawn.len() < 60, "{}", drawn.len());
    for (p, _) in &told {
        let on = |w: &[(Point2, f64)]| {
            (0..=200)
                .map(|i| w[0].0.lerp(w[1].0, f64::from(i) / 200.0))
                .collect::<Vec<_>>()
        };
        let near = drawn
            .windows(2)
            .flat_map(on)
            .map(|q| q.distance(*p))
            .fold(f64::MAX, f64::min);
        assert!(near < 0.015, "{near}");
    }
    // Straight lines between the places told would be 0.085 mm inside the circle.
    for w in drawn.windows(2) {
        let middle = w[0].0.lerp(w[1].0, 0.5).length();
        // The ends have a neighbour on one side only.
        let inside = (2.7..9.6).contains(&w[0].0.x) && (2.7..9.6).contains(&w[1].0.x);
        let most = if inside { 0.02 } else { 0.06 };
        assert!((middle - 10.0).abs() < most, "{middle} at {}", w[0].0);
        assert!(w[1].1 >= w[0].1 - 1e-9);
    }
    // A stroke that stays in place or has one point makes no point out of nothing.
    let still = [(Point2::X, 0.3); 4];
    assert_eq!(flowing(&still, 0.1), [(Point2::X, 0.3)]);
    assert!(flowing(&[], 0.1).is_empty());
    // A straight one stays straight, its width going from one to the other.
    let line: Vec<_> = (0..9)
        .map(f64::from)
        .map(|i| (Point2::X * i, 0.3 + 0.1 * i))
        .collect();
    assert_eq!(flowing(&line, 0.01), [line[0], line[8]]);
}

#[test]
fn a_pressed_stroke_widens_without_a_step() {
    let style = Layer::Retouch.default_style(perspectiva_construction::Palette::Colour);
    let points = [Point2::ZERO, Point2::new(10.0, 0.0), Point2::new(10.0, 5.0)];
    let pieces = by_width(&points, &[0.2, 0.8, 0.8], style);
    assert!(pieces.len() > 10);
    assert_eq!(pieces[0].0[0], points[0]);
    assert_eq!(pieces[pieces.len() - 1].0.last(), Some(&points[2]));
    for w in pieces.windows(2) {
        assert_eq!(w[0].0.last(), w[1].0.first(), "no hole");
        assert!((w[1].1.width / w[0].1.width - 1.08).abs() < 0.01);
    }
    // Half way, the width is between the two; it is never out of them by more than a step.
    let all: Vec<f32> = pieces.iter().map(|p| p.1.width).collect();
    assert!(all.iter().all(|w| (0.19..0.87).contains(w)), "{all:?}");
    // Its pieces would show through one another: it is drawn whole.
    let thin = LineStyle {
        opacity: 0.5,
        ..style
    };
    assert_eq!(
        by_width(&points, &[0.2, 0.8, 0.8], thin),
        [(points.to_vec(), thin)]
    );
    assert_eq!(by_width(&points, &[], style), [(points.to_vec(), style)]);
}

/// The room with a table turned 30° from the walls. Its corners are worked out here by hand.
fn turned_table() -> (Scene, [Point3; 8]) {
    let mut s = room();
    let (at, size, turn) = (
        Point2::new(4.3, 3.45),
        Point2::new(1.0, 0.6),
        30.0_f64.to_radians(),
    );
    let corner = |i: usize| {
        let x = if i & 1 == 0 { -0.5 } else { 0.5 } * size.x;
        let y = if i & 2 == 0 { -0.5 } else { 0.5 } * size.y;
        let z = if i & 4 == 0 { 0.0 } else { 0.75 };
        let (sin, cos) = turn.sin_cos();
        Point3::new(at.x + x * cos - y * sin, at.y + x * sin + y * cos, z)
    };
    let table = shapes::standing(at.extend(0.0), size.extend(0.75), turn);
    s.objects.pop();
    s.objects
        .push(object("table", Category::Furniture, shapes::block(&table)));
    (s, std::array::from_fn(corner))
}

#[test]
fn every_edge_of_an_object_runs_to_its_vanishing_point() {
    let (s, corners) = turned_table();
    for c in [oblique(&VOLUME, Side::Interior, 0.6), frontal()] {
        let d = draw(&s, &c, Default::default());
        let p = Projector::new(&c).unwrap();
        let table = Some(s.objects.len() - 1);
        for (i, a) in corners.iter().enumerate() {
            for bit in [1, 2] {
                let b = corners[i ^ bit];
                let v = p.vanishing_point(b - *a).unwrap().finite().unwrap();
                let ends = [p.project(*a).unwrap(), p.project(b).unwrap()];
                // Seen or behind the table itself, it is drawn as far as the point.
                let drawn = d.layer(Layer::ObjectVanishing).any(|l| {
                    let line = through(l);
                    l.object == table
                        && ends.iter().all(|e| line.distance(*e) < 1e-6)
                        && (l.a.distance(v) < 1e-6 || l.b.distance(v) < 1e-6)
                });
                assert!(drawn, "{i} {bit}");
            }
        }
        // Neither of its directions is one of the walls: it has two points of its own.
        let own = d.marks.iter().filter(|m| m.layer == Layer::ObjectVanishing);
        let horizon = p.horizon().unwrap();
        assert_eq!(own.filter(|m| horizon.distance(m.at) < 1e-6).count(), 2);
    }
}

#[test]
fn an_object_is_set_up_by_ruler_from_the_ground_line() {
    let (s, corners) = turned_table();
    let c = oblique(&VOLUME, Side::Interior, 0.6);
    let d = draw(&s, &c, Default::default());
    let p = Projector::new(&c).unwrap();
    let start = VOLUME.corner(3);
    let o = p.project(start).unwrap();
    // The point the edge of the floor along each wall runs to, and the measuring point beside it: as
    // far from it as the folded eye.
    let eye = d.marks.iter().find(|m| m.layer == Layer::Station).unwrap().at;
    let pf = |d: Vector3| p.vanishing_point(d).unwrap().finite().unwrap();
    let points = [Vector3::X, Vector3::Y].map(pf);
    let measuring = points.map(|v| {
        let all = ["M1", "M2"].map(|m| point(&d, m));
        let far = |m: &Point2| ((*m - v).length() - (eye - v).length()).abs();
        *all.iter().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap()
    });
    let measures: Vec<&Line> = d.layer(Layer::ObjectMeasures).collect();
    for foot in &corners[..4] {
        let lengths = [start.x - foot.x, start.y - foot.y];
        // On paper alone: mark the length on the ground line, carry it to M as far as the edge.
        let on_edge: [Point2; 2] = std::array::from_fn(|i| {
            let edge = Line2::through(o, points[i]).unwrap();
            [-1.0, 1.0]
                .into_iter()
                .filter_map(|side| {
                    let mark = o + Point2::X * side * lengths[i] * d.scale;
                    let at = Line2::through(mark, measuring[i])?;
                    let at = crossing(&at, &edge)?;
                    let drawn = |l: &&Line| {
                        let ends = [l.a, l.b];
                        ends.iter().any(|e| e.distance(mark) < 1e-6)
                            && ends.iter().any(|e| e.distance(at) < 1e-6)
                    };
                    measures.iter().copied().find(drawn).map(|_| at)
                })
                .next()
                .unwrap()
        });
        // Then the parallels to the walls from there cross at the corner.
        let a = Line2::through(on_edge[0], points[1]).unwrap();
        let b = Line2::through(on_edge[1], points[0]).unwrap();
        let found = crossing(&a, &b).unwrap();
        assert!(found.distance(p.project(*foot).unwrap()) < 1e-6);
        for l in [a, b] {
            assert!(
                measures
                    .iter()
                    .any(|m| l.distance(m.a) < 1e-6 && l.distance(m.b) < 1e-6)
            );
        }
    }
    // Its height is read on the upright at the scale of the picture plane, and comes to it by two
    // lines that run to the points of the walls.
    let mark = o + Point2::Y * 0.75 * d.scale;
    let heights: Vec<&Line> = d.layer(Layer::ObjectHeights).collect();
    let next = |from: Point2, v: Point2| {
        let mut out = heights.iter().filter_map(|l| {
            let to = [(l.a, l.b), (l.b, l.a)]
                .into_iter()
                .find(|e| e.0.distance(from) < 1e-6)?
                .1;
            (through(l).distance(v) < 1e-6).then_some(to)
        });
        out.next().unwrap()
    };
    let end = next(next(mark, points[1]), points[0]);
    assert!(
        corners[4..]
            .iter()
            .any(|c| p.project(*c).unwrap().distance(end) < 1e-6)
    );
}

#[test]
fn an_object_has_its_box_its_plan_and_its_middles() {
    let (s, corners) = turned_table();
    let c = oblique(&VOLUME, Side::Interior, 0.6);
    let d = draw(&s, &c, Default::default());
    let p = Projector::new(&c).unwrap();
    let image = |q: Point3| p.project(q).unwrap();
    let has = |layer, a: Point3, b: Point3| {
        let (a, b) = (image(a), image(b));
        d.layer(layer).any(|l| {
            let near = |u: Point2, v: Point2| u.distance(a) < 1e-6 && v.distance(b) < 1e-6;
            near(l.a, l.b) || near(l.b, l.a)
        })
    };
    for i in 0..8 {
        for bit in [1, 2, 4] {
            assert!(has(Layer::ObjectBoxes, corners[i], corners[i ^ bit]));
        }
    }
    assert_eq!(d.layer(Layer::ObjectBoxes).count(), 12);
    for i in 0..4 {
        assert!(has(Layer::ObjectFootprints, corners[i], corners[i | 4]));
    }
    assert!(has(Layer::ObjectDiagonals, corners[4], corners[7]));
    assert!(has(Layer::ObjectDiagonals, corners[5], corners[6]));

    // One may ask for the construction of some objects only.
    let none = std::collections::BTreeSet::new();
    let options = ConstructionOptions {
        only: Some(&none),
        ..Default::default()
    };
    let bare = draw(&s, &c, options);
    let own = |d: &Drawing| Group::Objects.layers().map(|l| d.layer(l).count()).sum::<usize>();
    assert!(own(&bare) == 0 && own(&d) > 60);
    assert_eq!(
        bare.layer(Layer::PrimaryContours).count(),
        d.layer(Layer::PrimaryContours).count()
    );
}
