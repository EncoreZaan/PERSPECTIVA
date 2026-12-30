#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_geometry::{Point3, triangle_normal};
use perspectiva_import::*;
use perspectiva_scene::{Category, Mesh, Object};

fn read(bytes: &[u8], extension: &str) -> Vec<Object> {
    let glb = to_glb(bytes, extension, &|_| None).unwrap();
    read_glb(&glb, Adjustment::default()).unwrap().objects
}

fn bounds(objects: &[Object]) -> [Point3; 2] {
    objects
        .iter()
        .map(|o| o.bounds)
        .reduce(|[a, b], [c, d]| [a.min(c), b.max(d)])
        .unwrap()
}

fn close(a: Point3, b: [f64; 3]) -> bool {
    (a - Point3::from_array(b)).length() < 1e-5
}

/// Volume enclosed, positive when faces are turned outwards.
fn volume(m: &Mesh) -> f64 {
    m.faces().map(|[a, b, c]| a.dot(b.cross(c)) / 6.0).sum()
}

/// A box 4 × 3 × 2.5 m with Y up, in the given unit, its faces turned any way.
fn house(unit: f64, head: &str) -> String {
    let mut s = format!("{head}\n");
    for i in 0..8 {
        let v = |bit: usize, size: f64| if i >> bit & 1 == 1 { size * unit } else { 0.0 };
        s += &format!("v {} {} {}\n", v(0, 4.0), v(1, 2.5), -v(2, 3.0));
    }
    s += "o Mur_nord\nf 1 2 4 3\nf 5 6 8 7\nf 1/1/1 2/2/1 6/3/1 5/4/1\nf 3//1 4//1 8//1 7//1\nf 1 3 7 5\nf 2 4 8 6\n";
    s + "o Vitrage\nusemtl Clear_Glass\nf -8 -7 -5 -6\n"
}

#[test]
fn obj_units_and_axes_are_found() {
    for (unit, head) in [
        (1.0, ""),
        (100.0, ""),
        (1000.0, ""),
        (1.0 / 0.0254, "# File units = inches"),
        (1.0, "# unités : mètres, Y vers le haut"),
    ] {
        let objects = read(house(unit, head).as_bytes(), "OBJ");
        let [lo, hi] = bounds(&objects);
        assert!(
            close(lo, [0.0, 0.0, 0.0]) && close(hi, [4.0, 3.0, 2.5]),
            "{unit} {head}: {lo} {hi}"
        );
        assert_eq!(objects.len(), 2);
        let wall = &objects[0];
        assert_eq!((wall.name.as_str(), wall.category), ("Mur nord", Category::Wall));
        // Drawn either way, the faces of a closed body are turned outwards.
        assert!((volume(&wall.mesh) - 30.0).abs() < 1e-4, "{}", volume(&wall.mesh));
        assert_eq!(wall.edges.len(), 12);
        // Glass lets all the light through.
        assert!(wall.opaque.is_none());
        assert!(objects[1].opaque.as_ref().is_some_and(|m| m.triangles.is_empty()));
    }
    // Flat on the ground with Z up: a floor of 10 × 8 m and a wall 2.5 m high.
    let flat = "v 0 0 0\nv 10 0 0\nv 10 8 0\nv 0 8 0\nv 0 0 2.5\nv 10 0 2.5\nf 1 2 3 4\nf 1 2 6 5\n";
    let [_, hi] = bounds(&read(flat.as_bytes(), "obj"));
    assert!(close(hi, [10.0, 8.0, 2.5]), "{hi}");
}

#[test]
fn obj_materials_beside_the_file_say_what_is_clear() {
    let text = "mtllib a b.mtl\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nusemtl m1\nf 1 2 3\nusemtl m2\nf 1 3 4\n";
    let beside = |name: &str| (name == "a b.mtl").then(|| b"newmtl m1\nd 1\nnewmtl m2\nTr 0.6\n".to_vec());
    let glb = to_glb(text.as_bytes(), "obj", &beside).unwrap();
    let objects = read_glb(&glb, Adjustment::default()).unwrap().objects;
    let opaque: usize = objects
        .iter()
        .map(|o| o.opaque.as_ref().unwrap_or(&o.mesh).triangles.len())
        .sum();
    let all: usize = objects.iter().map(|o| o.mesh.triangles.len()).sum();
    assert_eq!((opaque, all), (1, 2));
}

#[test]
fn damaged_files_are_refused() {
    let no = |bytes: &[u8], kind| to_glb(bytes, kind, &|_| None).is_err();
    assert!(no(b"v 0 0\n", "obj") && no(b"v 0 0 0\nf 1 2 3\n", "obj") && no(b"", "obj"));
    assert!(no(b"v nan 0 0\nv 1 0 0\nv 1 1 0\nf 1 2 3\n", "obj"));
    assert!(no(b"{", "sketchcraft") && no(b"{}", "sketchcraft"));
    assert!(no(b"nothing", "skp"));
    assert!(matches!(
        to_glb(b"", "xyz", &|_| None),
        Err(ImportError::Unknown(_))
    ));
}

#[test]
fn sketchup_files_are_read() {
    // A window placed four levels deep, from the tests of the reader.
    let bytes = include_bytes!("../../../vendor/skp/tests/fixtures/placed-window.skp");
    let window = read(bytes, "skp");
    let area = |[a, b, c]: [Point3; 3]| (b - a).cross(c - a).length() / 2.0;
    let found: f64 = window.iter().flat_map(|o| o.mesh.faces()).map(area).sum();
    // The surface the reader's own way of cutting faces gives.
    let model = sketcraft_skp::import_skp(bytes, "Window").unwrap();
    let expected: f64 = model
        .faces
        .values()
        .flat_map(|f| model.face_triangles(f))
        .map(area)
        .sum();
    assert!(
        (found - expected).abs() < 1e-5 && found > 0.01,
        "{found} {expected}"
    );
    let [lo, hi] = bounds(&window);
    assert!(
        (hi - lo).max_element() < 10.0 && (hi - lo).max_element() > 0.1,
        "{lo} {hi}"
    );
}

#[test]
fn glass_painted_in_sketchup_lets_light_through() {
    for bytes in [
        &include_bytes!("../../../vendor/skp/tests/fixtures/glass-2017.skp")[..],
        &include_bytes!("../../../vendor/skp/tests/fixtures/glass-2021.skp")[..],
    ] {
        let objects = read(bytes, "skp");
        let all: usize = objects.iter().map(|o| o.mesh.triangles.len()).sum();
        let stops: usize = objects
            .iter()
            .map(|o| o.opaque.as_ref().unwrap_or(&o.mesh).triangles.len())
            .sum();
        // Counted by the reader's materials, not by the way they became glass.
        let model = sketcraft_skp::import_skp(bytes, "Glass").unwrap();
        let clear: usize = model
            .face_materials
            .iter()
            .filter(|(_, m)| model.materials[**m].name == "Glass30")
            .map(|(f, _)| model.face_triangles(&model.faces[f]).len())
            .sum();
        assert!(clear > 0);
        assert_eq!(all - stops, clear);
    }
}

const SKETCH: &str = r#"{
  "format": 1, "next_id": 99,
  "vertices": {
    "1": {"p": [0,0,0]}, "2": {"p": [4,0,0]}, "3": {"p": [4,3,0]}, "4": {"p": [0,3,0]},
    "5": {"p": [1,1,0]}, "6": {"p": [1,2,0]}, "7": {"p": [2,2,0]}, "8": {"p": [2,1,0]}
  },
  "edges": {},
  "faces": {
    "10": {"outer": [1,2,3,4], "holes": [[5,6,7,8]], "group": 20},
    "11": {"outer": [5,8,7,6], "group": 21},
    "12": {"outer": [5,8,7,6], "group": 22},
    "13": {"outer": [5,8,7,6], "group": 23, "material": "clear"}
  },
  "groups": {
    "20": {"name": "Dalle", "parent": null},
    "21": {"name": "Hidden", "hidden": true},
    "22": {"name": "In hidden", "parent": 21},
    "23": {"name": "x", "tag": "Off"}
  },
  "materials": {"clear": {"color": [1,1,1], "opacity": 0.3}},
  "tags": {"Off": false, "On": true},
  "definitions": {"30": {"name": "Pane", "model": {
    "next_id": 9,
    "vertices": {"1": {"p": [0,0,0]}, "2": {"p": [1,0,0]}, "3": {"p": [1,0,1]}},
    "edges": {}, "groups": {}, "materials": {},
    "faces": {"4": {"outer": [1,2,3], "material": "clear"}}
  }}},
  "instances": {
    "31": {"def": 30, "name": "Vantail", "transform": [0,1,0,0, -1,0,0,0, 0,0,1,0, 2,5,0.5,1]},
    "32": {"def": 30, "name": "Gone", "transform": [1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1], "tag": "Off"}
  },
  "classes": {"31": "IfcWindow"},
  "units": "ft"
}"#;

#[test]
fn sketchcraft_files_are_read() {
    let objects = read(SKETCH.as_bytes(), "sketchcraft");
    let names: Vec<_> = objects.iter().map(|o| (o.id.as_str(), o.category)).collect();
    assert_eq!(names, [("g20", Category::Floor), ("i31/", Category::Window)]);
    let slab = &objects[0];
    let area: f64 = slab
        .mesh
        .faces()
        .map(|[a, b, c]| (b - a).cross(c - a).length() / 2.0)
        .sum();
    assert!((area - 11.0).abs() < 1e-5, "the hole is cut out: {area}");
    // Turned a quarter turn and moved.
    let pane = &objects[1];
    assert!(close(pane.bounds[0], [2.0, 5.0, 0.5]) && close(pane.bounds[1], [2.0, 6.0, 1.5]));
    assert!(pane.opaque.as_ref().unwrap().triangles.is_empty());
}

#[test]
fn a_model_on_its_side_and_in_the_wrong_unit_is_put_right() {
    // Read as metres and with Y up, though it was in centimetres with Z up.
    let glb = to_glb(house(1.0, "# units = meters, y up").as_bytes(), "obj", &|_| None).unwrap();
    let adjustment = Adjustment {
        scale: 0.01,
        quarters: 3,
    };
    let read = read_glb(&glb, adjustment).unwrap();
    let [lo, hi] = bounds(&read.objects);
    let size = hi - lo;
    assert!((size - Point3::new(0.04, 0.025, 0.03)).length() < 1e-7, "{size}");
    assert!(volume(&read.objects[0].mesh) > 0.0, "it must not be mirrored");
    // Four quarter turns are none.
    let again = |quarters| {
        let r = read_glb(&glb, Adjustment { scale: 1.0, quarters }).unwrap();
        bounds(&r.objects)
    };
    assert_eq!(again(4), again(0));
}

#[test]
fn faces_are_wound_outwards_whatever_the_order() {
    let mut mesh = read(house(1.0, "").as_bytes(), "obj")[0].mesh.as_ref().clone();
    for i in [0, 3, 4, 7] {
        mesh.triangles[i].swap(0, 1);
    }
    mesh.outward();
    let middle = Point3::new(2.0, 1.5, 1.25);
    assert!(
        mesh.faces()
            .all(|t| triangle_normal(t).unwrap().dot(t[0] - middle) > 0.0)
    );
}
