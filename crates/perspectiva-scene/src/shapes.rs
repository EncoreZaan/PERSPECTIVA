//! Meshes of simple bodies. All closed bodies face outwards; room shells face inwards.

use crate::Mesh;
use perspectiva_geometry::{Point3, UprightBox, Vector3, trig};
use std::f64::consts::{FRAC_PI_2, TAU};

/// A solid box.
pub fn block(b: &UprightBox) -> Mesh {
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    Mesh {
        positions: (0..8).map(|i| b.corner(i)).collect(),
        triangles: quads
            .iter()
            .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
            .collect(),
    }
}

/// An upright prism on a regular polygon, standing for a cylinder.
pub fn cylinder(base: Point3, radius: f64, height: f64, sides: u32) -> Mesh {
    let n = sides.max(3);
    let ring = |z: f64| {
        (0..n).map(move |i| {
            let a = TAU * f64::from(i) / f64::from(n);
            let (s, c) = trig::sin_cos(a);
            base + Vector3::new(radius * c, radius * s, z)
        })
    };
    let mut triangles = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        triangles.extend([[i, j, n + j], [i, n + j, n + i]]);
        if i > 0 && j > 0 {
            triangles.extend([[0, j, i], [n, n + i, n + j]]);
        }
    }
    Mesh {
        positions: ring(0.0).chain(ring(height)).collect(),
        triangles,
    }
}

/// The floor of a room, seen from above.
pub fn floor(room: &UprightBox) -> Mesh {
    let mut m = Mesh::default();
    m.add_quad([0, 1, 3, 2].map(|i| room.corner(i)));
    m
}

/// The ceiling of a room, seen from below.
pub fn ceiling(room: &UprightBox) -> Mesh {
    let mut m = Mesh::default();
    m.add_quad([4, 6, 7, 5].map(|i| room.corner(i)));
    m
}

/// The frame of a room's wall: walls are numbered by quarter turns from the room's X axis, wall `k`
/// being the one faced when looking that way. `u` runs from left to right seen from the room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallFrame {
    pub origin: Point3,
    pub right: Vector3,
    /// Out of the room.
    pub outward: Vector3,
    pub length: f64,
    pub height: f64,
}

impl WallFrame {
    pub fn new(room: &UprightBox, wall: u8) -> Self {
        let (origin, length) = match wall % 4 {
            0 => (room.corner(3), room.size.y),
            1 => (room.corner(2), room.size.x),
            2 => (room.corner(0), room.size.y),
            _ => (room.corner(1), room.size.x),
        };
        let [x, y, _] = room.axes();
        let (right, outward) = match wall % 4 {
            0 => (-y, x),
            1 => (x, y),
            2 => (y, -x),
            _ => (-x, -y),
        };
        Self {
            origin,
            right,
            outward,
            length,
            height: room.size.z,
        }
    }

    /// `depth` is counted outwards from the wall's inner face.
    pub fn point(&self, u: f64, v: f64, depth: f64) -> Point3 {
        self.origin + self.right * u + Vector3::Z * v + self.outward * depth
    }

    /// A box on the wall: from `u`, `v`, `depth` over `width`, `height` and `thickness` outwards.
    pub fn slab(&self, [u, v, depth]: [f64; 3], [width, height, thickness]: [f64; 3]) -> UprightBox {
        UprightBox {
            // Local X runs outwards and local Y to the left, which keeps the axes right-handed.
            origin: self.point(u + width, v, depth),
            yaw: trig::atan2(self.outward.y, self.outward.x),
            size: Vector3::new(thickness, width, height),
        }
    }
}

/// A hole through a wall, `u` and `v` being its lower left corner seen from the room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    pub u: f64,
    pub v: f64,
    pub width: f64,
    pub height: f64,
    /// How deep its sides go, metres.
    pub reveal: f64,
}

/// The inner face of a wall with its holes and their reveals.
pub fn wall(frame: &WallFrame, holes: &[Hole]) -> Mesh {
    let cuts = |end: f64, at: &dyn Fn(&Hole) -> [f64; 2]| {
        let mut c: Vec<f64> = holes
            .iter()
            .flat_map(at)
            .map(|x| x.clamp(0.0, end))
            .chain([0.0, end])
            .collect();
        c.sort_by(f64::total_cmp);
        c.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        c
    };
    let us = cuts(frame.length, &|h| [h.u, h.u + h.width]);
    let vs = cuts(frame.height, &|h| [h.v, h.v + h.height]);
    let columns = us.len() as u32;
    let mut m = Mesh::default();
    for v in &vs {
        m.positions.extend(us.iter().map(|u| frame.point(*u, *v, 0.0)));
    }
    for (j, v) in vs.windows(2).enumerate() {
        for (i, u) in us.windows(2).enumerate() {
            let (mu, mv) = ((u[0] + u[1]) / 2.0, (v[0] + v[1]) / 2.0);
            let open = |h: &Hole| mu > h.u && mu < h.u + h.width && mv > h.v && mv < h.v + h.height;
            if !holes.iter().any(open) {
                let a = j as u32 * columns + i as u32;
                m.triangles
                    .extend([[a, a + 1, a + columns + 1], [a, a + columns + 1, a + columns]]);
            }
        }
    }
    for h in holes {
        let p = |u: f64, v: f64, d: f64| frame.point(h.u + u * h.width, h.v + v * h.height, d * h.reveal);
        m.add_quad([p(0., 0., 0.), p(1., 0., 0.), p(1., 0., 1.), p(0., 0., 1.)]);
        m.add_quad([p(0., 1., 0.), p(0., 1., 1.), p(1., 1., 1.), p(1., 1., 0.)]);
        m.add_quad([p(0., 0., 0.), p(0., 0., 1.), p(0., 1., 1.), p(0., 1., 0.)]);
        m.add_quad([p(1., 0., 0.), p(1., 1., 0.), p(1., 1., 1.), p(1., 0., 1.)]);
    }
    m
}

/// Several boxes given in the local coordinates of `place`, as `[x, y, z, sx, sy, sz]` fractions of
/// its size: enough for schematic furniture.
pub fn composite(place: &UprightBox, parts: &[[f64; 6]]) -> Mesh {
    let mut m = Mesh::default();
    for [x, y, z, sx, sy, sz] in parts {
        m.append(&block(&UprightBox {
            origin: place.point(Vector3::new(*x, *y, *z) * place.size),
            yaw: place.yaw,
            size: Vector3::new(*sx, *sy, *sz) * place.size,
        }));
    }
    m
}

/// A box of the given size centred in plan on `center`, whose height is that of its base.
pub fn standing(center: Point3, size: Vector3, yaw: f64) -> UprightBox {
    let mut b = UprightBox {
        origin: center,
        yaw,
        size,
    };
    b.origin = b.point(Vector3::new(-size.x / 2.0, -size.y / 2.0, 0.0));
    b
}

/// Quarter turns to radians.
pub fn quarter(turns: u8) -> f64 {
    f64::from(turns) * FRAC_PI_2
}
