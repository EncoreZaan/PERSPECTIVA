use crate::{Point3, Vector3, trig};

/// A box standing on a horizontal floor, turned by `yaw` about the vertical. It is the construction
/// box of a drawing: a room's volume, or the volume around an object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UprightBox {
    /// The floor corner the local axes start from.
    pub origin: Point3,
    /// Angle of the local X axis from world X, radians, counter-clockwise seen from above.
    pub yaw: f64,
    /// Width (local X), depth (local Y) and height, metres.
    pub size: Vector3,
}

impl UprightBox {
    /// Local X, local Y and vertical unit vectors.
    pub fn axes(&self) -> [Vector3; 3] {
        let (s, c) = trig::sin_cos(self.yaw);
        [Vector3::new(c, s, 0.0), Vector3::new(-s, c, 0.0), Vector3::Z]
    }

    /// World position of local coordinates in metres from the origin corner.
    pub fn point(&self, local: Vector3) -> Point3 {
        let [x, y, z] = self.axes();
        self.origin + x * local.x + y * local.y + z * local.z
    }

    pub fn center(&self) -> Point3 {
        self.point(self.size / 2.0)
    }

    pub fn floor_z(&self) -> f64 {
        self.origin.z
    }

    /// The corner whose index's bits 0, 1, 2 choose the far end along X, Y and Z.
    pub fn corner(&self, i: usize) -> Point3 {
        let pick = |bit: usize, v: f64| if i >> bit & 1 == 1 { v } else { 0.0 };
        self.point(Vector3::new(
            pick(0, self.size.x),
            pick(1, self.size.y),
            pick(2, self.size.z),
        ))
    }

    /// The four edges parallel to local axis `axis` (0, 1 or 2), each along the positive axis.
    pub fn edges_along(&self, axis: usize) -> [[Point3; 2]; 4] {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        std::array::from_fn(|k| {
            let start = (k & 1) << u | (k >> 1) << v;
            [self.corner(start), self.corner(start | 1 << axis)]
        })
    }

    /// Whether a point is strictly inside the plan outline of the box, at any height.
    pub fn contains_in_plan(&self, p: Point3) -> bool {
        let [x, y, _] = self.axes();
        let d = p - self.origin;
        let (u, v) = (d.dot(x), d.dot(y));
        u > 0.0 && u < self.size.x && v > 0.0 && v < self.size.y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_have_the_size_and_direction_of_their_axis() {
        let b = UprightBox {
            origin: Point3::new(1.0, 2.0, 0.5),
            yaw: 0.7,
            size: Vector3::new(5.0, 4.0, 2.5),
        };
        for (axis, dir) in b.axes().into_iter().enumerate() {
            let edges = b.edges_along(axis);
            for [p, q] in edges {
                assert!((q - p - dir * b.size[axis]).length() < 1e-12);
            }
            for i in 0..4 {
                for j in 0..i {
                    assert!(
                        (edges[i][0] - edges[j][0]).length() > 1.0,
                        "edges must be distinct"
                    );
                }
            }
        }
        assert!((b.corner(7) - b.point(b.size)).length() < 1e-12);
        assert!(b.contains_in_plan(b.center()) && !b.contains_in_plan(b.point(Vector3::new(-0.1, 1.0, 0.0))));
    }
}
