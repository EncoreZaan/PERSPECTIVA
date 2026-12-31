#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! What makes a sheet read as one made by hand: the squares and the sketch, checked with a ruler.
use perspectiva_camera::*;
use perspectiva_construction::*;
use perspectiva_geometry::{Line2, Point2, Point3, UprightBox, Vector3};
use perspectiva_scene::{Category, Object, Scene, shapes};
use std::f64::consts::{FRAC_PI_2, PI};

/// The room of a student's sheet: 8 m by 6 m under 4.80 m, in squares four by three.
fn volume(yaw: f64) -> UprightBox {
    UprightBox {
        origin: Point3::new(10.0, -4.0, 0.2),
        yaw,
        size: Vector3::new(8.0, 6.0, 4.8),
    }
}

/// Its table, 2 m by 1 m, 75 cm high, two metres from the first wall and one from the second.
fn room(yaw: f64) -> Scene {
    let volume = volume(yaw);
    let mut objects = Vec::new();
    for k in 0..4 {
        let mesh = shapes::wall(&shapes::WallFrame::new(&volume, k), &[]);
        objects.push(Object::new(
            format!("wall{k}"),
            format!("wall{k}"),
            Category::Wall,
            mesh,
        ));
    }
    let table = UprightBox {
        origin: volume.point(Vector3::new(2.0, 1.0, 0.0)),
        yaw,
        size: Vector3::new(2.0, 1.0, 0.75),
    };
    objects.push(Object::new(
        "table",
        "Table",
        Category::Furniture,
        shapes::block(&table),
    ));
    Scene {
        objects,
        interior: true,
        ..Scene::empty(volume)
    }
}

fn draw(scene: &Scene, camera: &Camera, sketch: bool, plan: bool, side: Option<f64>) -> Drawing {
    let named = [(4, "Table".to_owned())];
    let options = ConstructionOptions {
        grid: 0.5,
        side,
        sketch: sketch.then_some(&named[..]),
        plan,
        ..Default::default()
    };
    build(scene, camera, options).unwrap()
}

fn frontal(scene: &Scene, quarter: u8) -> Camera {
    let preset = ViewPreset::Frontal {
        quarter,
        placement: Placement::Cutaway,
    };
    let lens = Lens::with_field_of_view(55.0, 1.414);
    compose(&scene.volume, Side::Interior, preset, 1.6, lens)
}

fn oblique(scene: &Scene, angle: f64) -> Camera {
    let preset = ViewPreset::Oblique { quarter: 0, angle };
    let lens = Lens::with_field_of_view(55.0, 1.414);
    compose(&scene.volume, Side::Interior, preset, 1.6, lens)
}

fn through(l: &Line) -> Line2 {
    Line2::through(l.a, l.b).unwrap()
}

fn crossing(a: &Line2, b: &Line2) -> Option<Point2> {
    let det = a.direction.perp_dot(b.direction);
    (det.abs() > 1e-9).then(|| a.point + a.direction * ((b.point - a.point).perp_dot(b.direction) / det))
}

#[test]
fn diagonals_of_the_squares_give_the_depth_of_each_row() {
    let scene = room(0.0);
    let c = frontal(&scene, 1);
    let d = draw(&scene, &c, false, false, None);
    let at = |name: &str| d.mark(name).unwrap().at;
    let (pf, left, right) = (at("PF1"), at("45G"), at("45D"));
    // Squares: their diagonals leave the sight by 45°.
    let focal = c.lens.focal;
    let aside = focal;
    assert!((right.x - pf.x - aside).abs() < 1e-9 && (pf.x - left.x - aside).abs() < 1e-9);
    assert!(left.y == right.y || (left.y - right.y).abs() < 1e-9);

    // With a ruler: where a diagonal crosses the lines that go to PF1. By similar triangles, a row at
    // `depth` from the eye is as far under the horizon as the eye is high times focal over depth.
    let runs = |p: Point2, l: &&Line| l.a.distance(p) < 1e-6 || l.b.distance(p) < 1e-6;
    let away: Vec<Line2> = d
        .layer(Layer::Squares)
        .filter(|l| runs(pf, l))
        .map(through)
        .collect();
    let across: Vec<Line2> = d
        .layer(Layer::SquareDiagonals)
        .filter(|l| runs(right, l) && l.a.y.min(l.b.y) < pf.y - 0.1)
        .map(through)
        .collect();
    assert!(away.len() >= 4 && across.len() >= 4);
    let eye = c.eye;
    let rows: Vec<f64> = [0.0, 2.0, 4.0, 6.0]
        .iter()
        .map(|y| (eye.z - scene.volume.origin.z) * focal / (scene.volume.origin.y + y - eye.y))
        .collect();
    let mut met = [0; 4];
    for (a, b) in away.iter().flat_map(|a| across.iter().map(move |b| (a, b))) {
        let Some(p) = crossing(a, b).filter(|p| p.distance(pf) > 1e-3 && p.y < pf.y) else {
            continue;
        };
        if let Some(i) = rows.iter().position(|r| (pf.y - p.y - r).abs() < 1e-7) {
            met[i] += 1;
        }
    }
    assert!(met.iter().all(|n| *n >= 2), "{met:?}");
}

#[test]
fn squares_of_the_side_asked_for_run_to_the_points_of_the_room() {
    let scene = room(0.35);
    for (side, across, deep) in [(None, 4, 3), (Some(1.0), 8, 6), (Some(2.5), 4, 3)] {
        assert_eq!(
            Cells::of(scene.volume.size, side),
            Cells {
                side: side.unwrap_or(2.0),
                across,
                deep,
                high: (4.8f64 / side.unwrap_or(2.0)).ceil() as usize,
            }
        );
        let d = draw(&scene, &oblique(&scene, 0.6), false, false, side);
        let points = ["PF1", "PF2"].map(|n| d.mark(n).unwrap().at);
        let to = |p: Point2| {
            d.layer(Layer::Squares)
                .filter(|l| l.a.distance(p).min(l.b.distance(p)) < 1e-6)
                .count()
        };
        let (one, other) = (to(points[0]), to(points[1]));
        assert!(one > 2 && other > 2, "{one} {other}");
        // Floor and ceiling: no more than one line for each row, its ends included.
        assert!(one + other <= 2 * (across + deep + 2));
        // Their own points are on the horizon, whatever the angle.
        let mut near = 0;
        for name in ["D1", "D2"] {
            let at = d.mark(name).unwrap().at;
            assert!((at.y - points[0].y).abs() < 1e-9);
            // Beyond two widths of the picture, lines stop at the frame.
            if at.x.abs() > 2.0 * d.window.size().x {
                continue;
            }
            near += 1;
            let own = d.layer(Layer::SquareDiagonals);
            assert!(
                own.filter(|l| l.a.distance(at).min(l.b.distance(at)) < 1e-6)
                    .count()
                    > 2
            );
        }
        assert!(near > 0);
    }
}

/// The four sides of a rectangle among lines, by its size.
fn rectangle(lines: &[&Line], width: f64, height: f64) -> Vec<Point2> {
    let close = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let level = |l: &&&Line| close(l.a.y, l.b.y) && close((l.a.x - l.b.x).abs(), width);
    let mut found: Vec<Point2> = Vec::new();
    for l in lines.iter().filter(level) {
        let low = l.a.min(l.b);
        let top = lines
            .iter()
            .filter(level)
            .any(|m| close(m.a.y, low.y + height) && close(m.a.min(m.b).x, low.x));
        if top && !found.iter().any(|f| f.distance(low) < 1e-6) {
            found.push(low);
        }
    }
    found
}

#[test]
fn the_sketch_is_the_plan_to_scale_seen_from_the_observer() {
    for yaw in [0.0, 0.3, -1.1] {
        for quarter in 0..4u8 {
            let scene = room(yaw);
            let c = frontal(&scene, quarter);
            let d = draw(&scene, &c, true, false, None);
            let place = d.sketch.unwrap();
            let lines: Vec<&Line> = d.layer(Layer::Sketch).collect();
            // Looking along the depth, the room is wide; along its width, it is deep.
            let wide = quarter % 2 == 1;
            let (across, deep) = if wide { (8.0, 6.0) } else { (6.0, 8.0) };
            let label = |s: &str| {
                let found: Vec<&Mark> = d
                    .marks
                    .iter()
                    .filter(|m| m.layer == Layer::Sketch && m.label == s)
                    .collect();
                assert_eq!(found.len(), 1, "{s} {yaw} {quarter}");
                found[0].at
            };
            // The largest scale that puts it in its place, found from the labels only.
            let k = (10.0f64 / across).min(7.0 / deep) * d.window.size().x / 36.0;
            let room_at = rectangle(&lines, across * k, deep * k);
            assert_eq!(room_at.len(), 1, "{yaw} {quarter}");
            let corner = room_at[0];
            assert!(label(if wide { "8 m" } else { "6 m" }).y > corner.y + deep * k);
            assert!(label(if wide { "6 m" } else { "8 m" }).x < corner.x);
            label("HSP : 480");
            label("Table, H 75");

            // The table, where one finds it turning the plan by hand until the wall faced is on top.
            let (x, y) = match quarter {
                0 => (6.0 - 1.0 - 1.0, 2.0),
                1 => (2.0, 1.0),
                2 => (1.0, 8.0 - 2.0 - 2.0),
                _ => (8.0 - 2.0 - 2.0, 6.0 - 1.0 - 1.0),
            };
            let (w, h) = if wide { (2.0, 1.0) } else { (1.0, 2.0) };
            let table = rectangle(&lines, w * k, h * k);
            let expected = corner + Point2::new(x, y) * k;
            assert!(
                table.iter().any(|t| t.distance(expected) < 1e-6),
                "{yaw} {quarter}: {table:?} for {expected}"
            );

            // Square to the wall, the sight goes straight up; the eye is as far as it says.
            let away = d.marks.iter().find(|m| m.label.starts_with("O à")).unwrap();
            let said: f64 = away.label[5..]
                .trim_end_matches(" m")
                .replace(',', ".")
                .parse()
                .unwrap();
            let middle = scene.volume.center().truncate();
            let real = (c.eye.truncate() - middle).length() - deep / 2.0;
            assert!((said - real).abs() < 0.051, "{said} {real}");

            // The wall faced, at the same scale, with the height of the eye.
            let wall = rectangle(&lines, across * k, 4.8 * k);
            assert!(!wall.is_empty());
            label(&format!("LH {:.0}", (c.eye.z - scene.volume.origin.z) * 100.0));
            label("480");
            label("200");
            label("400");
            label("0");

            // Everything is within its place, and no other line goes through it.
            let within = place.grown(1e-6);
            for l in d.lines.iter().filter(|l| l.layer.is_of_sketch()) {
                assert!(within.contains(l.a) && within.contains(l.b), "{l:?}");
            }
            let inner = place.grown(-1e-6);
            for l in d.lines.iter().filter(|l| !l.layer.is_of_sketch()) {
                assert!(inner.clip_segment([l.a, l.b]).is_none(), "{l:?}");
            }
            assert!(place.min.y > d.window.max.y);
        }
    }
}

#[test]
fn the_sight_of_the_sketch_is_that_of_the_view() {
    let scene = room(0.0);
    for turn in [-0.7, -0.2, 0.0, 0.4, 0.78, 1.3, 2.5] {
        let mut c = frontal(&scene, 1);
        c.eye = scene.volume.point(Vector3::new(4.0, 3.0, 1.6));
        c.heading = FRAC_PI_2 + turn;
        let d = draw(&scene, &c, true, false, None);
        // From the circle to the tip of the arrow: the longest line in the sketch from its middle.
        let k = (10.0f64 / 8.0).min(7.0 / 6.0).min(10.0) * d.window.size().x / 36.0;
        let ring: Vec<&Line> = d
            .layer(Layer::Sketch)
            .filter(|l| l.a.distance(l.b) < 0.03 * k)
            .collect();
        assert!(ring.len() >= 96);
        let eye = ring.iter().map(|l| l.a).sum::<Point2>() / ring.len() as f64;
        let radius = ring[0].a.distance(eye);
        let arrow = d
            .layer(Layer::Sketch)
            .find(|l| (l.a.distance(eye) - radius).abs() < 1e-6 && l.a.distance(l.b) > radius)
            .unwrap();
        let sight = arrow.b - arrow.a;
        // The plan is turned by whole quarters for the sight to go up.
        let quarters = (turn / FRAC_PI_2).round() * FRAC_PI_2;
        let expected = FRAC_PI_2 + turn - quarters;
        let real = sight.y.atan2(sight.x);
        assert!((real - expected).abs() < 1e-9, "{turn}: {real} {expected}");
        assert!((sight.angle_to(eye - arrow.b).abs() - PI).abs() < 1e-6);
    }
}

#[test]
fn the_sketch_leaves_its_place_to_the_plan_and_to_the_points() {
    let scene = room(0.0);
    let mut down = oblique(&scene, 0.7);
    down.pitch = -0.35;
    for c in [frontal(&scene, 1), oblique(&scene, 0.6), down] {
        for plan in [false, true] {
            let d = draw(&scene, &c, true, plan, None);
            let place = d.sketch.unwrap();
            if plan {
                let least = d
                    .layer(Layer::PlanView)
                    .flat_map(|l| [l.a.x, l.b.x])
                    .fold(f64::INFINITY, f64::min);
                assert!(place.max.x < least);
            }
            for m in d
                .marks
                .iter()
                .filter(|m| m.cross() && (plan || !m.layer.is_of_plan()))
            {
                assert!(!place.contains(m.at), "{} is under the sketch", m.label);
            }
            // Without it, the same lines, whole.
            let bare = draw(&scene, &c, false, plan, None);
            assert!(bare.sketch.is_none() && bare.layer(Layer::Sketch).count() == 0);
            let length = |d: &Drawing| -> f64 {
                let own = d.lines.iter().filter(|l| !l.layer.is_of_sketch());
                own.map(|l| l.a.distance(l.b)).sum()
            };
            let hidden: f64 = bare
                .lines
                .iter()
                .filter_map(|l| place.clip_segment([l.a, l.b]))
                .map(|[a, b]| a.distance(b))
                .sum();
            assert!((length(&bare) - hidden - length(&d)).abs() < 1e-6 * length(&bare));
        }
    }
}
