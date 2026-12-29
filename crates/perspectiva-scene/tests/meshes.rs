#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_geometry::{Point3, UprightBox, Vector3, triangle_normal};
use perspectiva_scene::{Mesh, shapes::*};

const ROOM: UprightBox = UprightBox {
    origin: Point3::ZERO,
    yaw: 0.3,
    size: Vector3::new(5.0, 4.0, 2.5),
};

/// Signed volume by the divergence theorem: positive when a closed mesh faces outwards.
fn volume(m: &Mesh) -> f64 {
    m.faces().map(|[a, b, c]| a.dot(b.cross(c)) / 6.0).sum()
}

fn area(m: &Mesh) -> f64 {
    m.faces()
        .map(|[a, b, c]| (b - a).cross(c - a).length() / 2.0)
        .sum()
}

#[test]
fn a_block_is_closed_faces_out_and_has_twelve_edges() {
    let m = block(&ROOM);
    assert!((volume(&m) - 50.0).abs() < 1e-9);
    let edges = m.edges();
    assert_eq!(edges.len(), 12);
    assert!(
        edges
            .iter()
            .all(|e| e.is_crease() && !e.irregular && e.normals[1].is_some())
    );
}

#[test]
fn a_block_seen_at_an_angle_has_a_hexagonal_outline() {
    let m = block(&UprightBox { yaw: 0.0, ..ROOM });
    let outline = |eye| m.edges().iter().filter(|e| e.is_outline(eye)).count();
    assert_eq!(outline(Point3::new(20.0, 15.0, 9.0)), 6);
    assert_eq!(outline(Point3::new(20.0, 2.0, 1.0)), 4);
}

#[test]
fn a_cylinder_is_smooth_but_for_its_rims() {
    let m = cylinder(Point3::ZERO, 0.5, 2.0, 48);
    assert!((volume(&m) - std::f64::consts::PI * 0.5).abs() < 0.01);
    let edges = m.edges();
    assert_eq!(edges.iter().filter(|e| e.is_crease()).count(), 96);
    // Its sides show as two lines only.
    let sides = edges
        .iter()
        .filter(|e| !e.is_crease() && e.is_outline(Point3::new(5.0, 0.3, 1.0)));
    assert_eq!(sides.count(), 2);
}

#[test]
fn a_room_shell_faces_inwards() {
    let mut m = floor(&ROOM);
    m.append(&ceiling(&ROOM));
    for k in 0..4 {
        m.append(&wall(&WallFrame::new(&ROOM, k), &[]));
    }
    assert!((volume(&m) + 50.0).abs() < 1e-9);
    let centre = ROOM.center();
    for t in m.faces() {
        assert!(triangle_normal(t).unwrap().dot(centre - t[0]) > 0.0);
    }
}

#[test]
fn holes_are_cut_out_of_walls() {
    let frame = WallFrame::new(&ROOM, 1);
    assert_eq!((frame.length, frame.height), (5.0, 2.5));
    let hole = Hole {
        u: 1.0,
        v: 0.9,
        width: 1.5,
        height: 1.2,
        reveal: 0.2,
    };
    let m = wall(&frame, &[hole]);
    let expected = 5.0 * 2.5 - 1.5 * 1.2 + 2.0 * 0.2 * (1.5 + 1.2);
    assert!((area(&m) - expected).abs() < 1e-9);
    // Seen from the middle of the hole, its sides face it.
    let middle = frame.point(1.75, 1.5, 0.1);
    for t in m.faces().skip(m.triangles.len() - 8) {
        assert!(triangle_normal(t).unwrap().dot(middle - t[0]) > 0.0);
    }
    // No line shows where the flat of the wall is cut into cells.
    let on_wall = |p: Point3| (p - frame.origin).dot(frame.outward).abs() < 1e-9;
    let inside = m.edges().into_iter().filter(|e| {
        let mid = (e.a + e.b) / 2.0;
        let u = (mid - frame.origin).dot(frame.right);
        let v = mid.z;
        on_wall(e.a) && on_wall(e.b) && u > 0.01 && u < 0.99 && v > 0.01 && v < 2.49
    });
    assert_eq!(inside.count(), 0);
}

#[test]
fn slabs_stand_in_the_wall() {
    for k in 0..4 {
        let f = WallFrame::new(&ROOM, k);
        let b = f.slab([1.0, 0.5, 0.1], [0.8, 2.0, 0.04]);
        assert!((b.center() - f.point(1.4, 1.5, 0.12)).length() < 1e-12);
        assert!(volume(&block(&b)) > 0.0);
    }
}

#[test]
fn welding_finds_the_edges_of_a_triangle_soup() {
    let mut soup = Mesh::default();
    for t in block(&ROOM).faces() {
        let i = soup.positions.len() as u32;
        soup.positions.extend(t);
        soup.triangles.push([i, i + 1, i + 2]);
    }
    assert_eq!(soup.edges().len(), 36);
    assert_eq!(soup.welded(1e-6).edges().len(), 12);
}
