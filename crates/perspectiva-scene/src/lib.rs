//! The normalised scene every source of models is converted to: geometry plus, when known, what
//! each object is. World coordinates: Z up, metres.

mod caps;
mod enclose;
mod features;
mod mesh;
mod plan;
mod section;
pub mod shapes;
mod survey;

pub use features::{Circle, Features, Flight, Slope};
pub use mesh::{Mesh, TopoEdge, weld};
pub use plan::{PLAN_CUT, Plan};
pub use survey::{Room, Survey};

use perspectiva_geometry::{DAffine3, Plane3, Point3, Ray3, UprightBox, Vector3, triangle_normal};
use std::sync::Arc;

/// What an object is. `Unclassified` is what purely geometric formats give.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Category {
    #[default]
    Unclassified,
    Wall,
    Floor,
    Ceiling,
    Roof,
    Column,
    Stairs,
    /// The ground around a building, trees, cars.
    Site,
    Door,
    Window,
    Furniture,
    Fixture,
}

impl Category {
    pub const ALL: [Self; 12] = [
        Self::Wall,
        Self::Door,
        Self::Window,
        Self::Floor,
        Self::Ceiling,
        Self::Roof,
        Self::Stairs,
        Self::Column,
        Self::Furniture,
        Self::Fixture,
        Self::Unclassified,
        Self::Site,
    ];

    /// Part of the building itself, whose creases are main contours.
    pub fn is_structure(self) -> bool {
        matches!(
            self,
            Self::Wall | Self::Floor | Self::Ceiling | Self::Roof | Self::Column | Self::Stairs
        )
    }

    /// Whether it stands in a room or around the building, and closes nothing.
    pub fn is_loose(self) -> bool {
        matches!(
            self,
            Self::Furniture | Self::Fixture | Self::Site | Self::Stairs | Self::Column
        )
    }

    /// Whether it closes a room on its sides.
    pub fn is_side(self) -> bool {
        matches!(self, Self::Wall | Self::Door | Self::Window)
    }

    /// Whether it closes a room under or over.
    pub fn is_level(self) -> bool {
        matches!(self, Self::Floor | Self::Ceiling | Self::Roof)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    /// Unique in its scene, and stable from one build of the scene to the next.
    pub id: String,
    pub name: String,
    pub category: Category,
    pub visible: bool,
    pub mesh: Arc<Mesh>,
    /// The mesh's edges, found once: finding them again for every view would be most of the work.
    pub edges: Arc<[TopoEdge]>,
    /// Lowest and highest corners.
    pub bounds: [Point3; 2],
    /// Its circles, slopes and steps, found once too, on the whole object.
    pub features: Arc<Features>,
    /// What of it stops light, when some of it is glass.
    pub opaque: Option<Arc<Mesh>>,
}

impl Object {
    pub fn new(id: impl Into<String>, name: impl Into<String>, category: Category, mesh: Mesh) -> Self {
        let edges: Arc<[TopoEdge]> = mesh.edges().into();
        let features = Features::of(&mesh, &edges).into();
        let bounds = mesh.bounds();
        Self {
            id: id.into(),
            name: name.into(),
            category,
            visible: true,
            mesh: Arc::new(mesh),
            edges,
            bounds,
            features,
            opaque: None,
        }
    }
}

/// A model and the volume its construction lines are drawn on.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub objects: Vec<Object>,
    pub volume: UprightBox,
    /// Whether `volume` is a room, seen from within, or a body, seen from outside.
    pub interior: bool,
    /// Where the scene was cut open: segments, and the object each belongs to.
    pub section: Vec<(usize, [Point3; 2])>,
    /// The faces cutting gave to the solids. They only hide what is behind them.
    pub caps: Vec<(usize, [Point3; 3])>,
}

impl Scene {
    pub fn empty(volume: UprightBox) -> Self {
        Self {
            objects: Vec::new(),
            volume,
            interior: false,
            section: Vec::new(),
            caps: Vec::new(),
        }
    }

    /// The faces of the cut of the objects shown.
    pub fn shown_caps(&self) -> impl Iterator<Item = [Point3; 3]> + '_ {
        let shown = |i: usize| self.objects.get(i).is_some_and(|o| o.visible);
        self.caps.iter().filter(move |c| shown(c.0)).map(|c| c.1)
    }

    pub fn visible(&self) -> impl Iterator<Item = (usize, &Object)> {
        self.objects.iter().enumerate().filter(|(_, o)| o.visible)
    }

    /// The nearest visible object whose front a ray meets, where it does, and which way the face there
    /// is turned. Backs are looked through, as the 3D view does not draw them.
    pub fn hit(&self, ray: &Ray3) -> Option<(&Object, Point3, Vector3)> {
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
            inside.then_some((t, normal))
        };
        let reached = |o: &Object| {
            let [lo, hi] = o.bounds;
            let (a, b) = (
                (lo - ray.origin) / ray.direction,
                (hi - ray.origin) / ray.direction,
            );
            a.min(b).max_element().max(0.0) <= a.max(b).min_element() * (1.0 + 1e-9) + 1e-9
        };
        self.visible()
            .filter(|(_, o)| reached(o))
            .filter_map(|(_, o)| {
                let (t, n) = o
                    .mesh
                    .faces()
                    .filter_map(hit)
                    .min_by(|x, y| x.0.total_cmp(&y.0))?;
                Some((o, t, n))
            })
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(o, t, n)| (o, ray.at(t), n.normalize_or(Vector3::Z)))
    }

    /// [`Scene::hit`], for who only wants the object.
    pub fn pick(&self, ray: &Ray3) -> Option<&Object> {
        self.hit(ray).map(|h| h.0)
    }

    /// Lowest and highest corners of all objects, hidden ones included.
    pub fn bounds(&self) -> Option<[Point3; 2]> {
        self.objects
            .iter()
            .filter(|o| !o.mesh.positions.is_empty())
            .map(|o| o.bounds)
            .reduce(|[a, b], [c, d]| [a.min(c), b.max(d)])
    }

    /// The same scene moved, and turned by `yaw` radians about the vertical.
    pub fn moved(&self, yaw: f64, by: Point3) -> Self {
        let m = DAffine3::from_translation(by) * DAffine3::from_rotation_z(yaw);
        let mut out = self.clone();
        let place = |mesh: &Mesh| {
            let mut mesh = mesh.clone();
            for p in &mut mesh.positions {
                *p = m.transform_point3(*p);
            }
            mesh
        };
        for o in &mut out.objects {
            *o = Object {
                visible: o.visible,
                opaque: o.opaque.as_ref().map(|m| place(m).into()),
                ..Object::new(&*o.id, &*o.name, o.category, place(&o.mesh))
            };
        }
        for p in out.section.iter_mut().flat_map(|(_, s)| s) {
            *p = m.transform_point3(*p);
        }
        for p in out.caps.iter_mut().flat_map(|(_, t)| t) {
            *p = m.transform_point3(*p);
        }
        out.volume.origin = m.transform_point3(self.volume.origin);
        out.volume.yaw += yaw;
        out
    }
}
