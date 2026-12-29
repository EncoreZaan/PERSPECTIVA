//! The normalised scene every source of models is converted to: geometry plus, when known, what
//! each object is. World coordinates: Z up, metres.

mod mesh;
pub mod shapes;

pub use mesh::{Mesh, TopoEdge};

use perspectiva_geometry::{DAffine3, Plane3, Point3, Ray3, UprightBox, triangle_normal};

/// What an object is. `Unclassified` is what purely geometric formats give.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Category {
    #[default]
    Unclassified,
    Wall,
    Floor,
    Ceiling,
    Door,
    Window,
    Furniture,
    Fixture,
}

impl Category {
    /// Part of the building itself, whose creases are main contours.
    pub fn is_structure(self) -> bool {
        matches!(self, Self::Wall | Self::Floor | Self::Ceiling)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    /// Unique in its scene, and stable from one build of the scene to the next.
    pub id: String,
    pub name: String,
    pub category: Category,
    pub visible: bool,
    pub mesh: Mesh,
}

/// A model and the volume its construction lines are drawn on.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub objects: Vec<Object>,
    pub volume: UprightBox,
    /// Whether `volume` is a room, seen from within, or a body, seen from outside.
    pub interior: bool,
}

impl Scene {
    pub fn visible(&self) -> impl Iterator<Item = (usize, &Object)> {
        self.objects.iter().enumerate().filter(|(_, o)| o.visible)
    }

    /// The nearest visible object whose front a ray meets. Backs are looked through, as the 3D view
    /// does not draw them.
    pub fn pick(&self, ray: &Ray3) -> Option<&Object> {
        let hit = |[a, b, c]: [Point3; 3]| {
            let normal = triangle_normal([a, b, c])?;
            if normal.dot(ray.direction) >= 0.0 {
                return None;
            }
            let t = Plane3::through(a, normal)?.intersect(ray)?;
            let p = ray.at(t);
            let inside = [(a, b), (b, c), (c, a)]
                .iter()
                .all(|(u, v)| (*v - *u).cross(p - *u).dot(normal) >= 0.0);
            inside.then_some(t)
        };
        self.visible()
            .filter_map(|(_, o)| Some((o, o.mesh.faces().filter_map(hit).min_by(f64::total_cmp)?)))
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(o, _)| o)
    }

    /// Lowest and highest corners of all objects, hidden ones included.
    pub fn bounds(&self) -> Option<[Point3; 2]> {
        let mut points = self.objects.iter().flat_map(|o| &o.mesh.positions);
        let first = *points.next()?;
        Some(points.fold([first; 2], |[lo, hi], p| [lo.min(*p), hi.max(*p)]))
    }

    /// The same scene moved, and turned by `yaw` radians about the vertical.
    pub fn moved(&self, yaw: f64, by: Point3) -> Self {
        let m = DAffine3::from_translation(by) * DAffine3::from_rotation_z(yaw);
        let mut out = self.clone();
        for o in &mut out.objects {
            for p in &mut o.mesh.positions {
                *p = m.transform_point3(*p);
            }
        }
        out.volume.origin = m.transform_point3(self.volume.origin);
        out.volume.yaw += yaw;
        out
    }
}
