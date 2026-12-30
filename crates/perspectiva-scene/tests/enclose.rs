#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_geometry::{Point3, Vector3};
use perspectiva_scene::{Category, Mesh, Object, shapes::*};

fn object(mesh: Mesh) -> Object {
    Object::new("o", "", Category::Furniture, mesh)
}

#[test]
fn the_box_turns_with_what_it_holds() {
    let house = 0.3;
    let size = Vector3::new(2.0, 0.8, 0.75);
    for turn in [0.0, 0.2, 0.7, 1.2, 2.5, -1.0] {
        let own = standing(Point3::new(3.0, -2.0, 0.4), size, house + turn);
        let b = object(block(&own)).enclosing(house);
        let mut sides = [b.size.x, b.size.y];
        sides.sort_by(f64::total_cmp);
        assert!(
            (sides[0] - 0.8).abs() < 1e-9 && (sides[1] - 2.0).abs() < 1e-9,
            "{turn} {b:?}"
        );
        assert!((b.size.z - 0.75).abs() < 1e-12 && (b.origin.z - 0.4).abs() < 1e-12);
        // The same eight corners, whichever comes first.
        for i in 0..8 {
            let near = |k| b.corner(k).distance(own.corner(i)) < 1e-9;
            assert!((0..8).any(near), "{turn}");
        }
    }
}

#[test]
fn what_is_round_or_has_no_side_stands_as_the_walls_do() {
    let house = 0.3;
    let round = object(cylinder(Point3::ZERO, 0.5, 1.0, 32)).enclosing(house);
    assert_eq!(round.yaw, house);
    let nothing = object(Mesh::default()).enclosing(house);
    assert!(nothing.size.is_finite());
}
