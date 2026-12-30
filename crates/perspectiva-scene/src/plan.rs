use crate::Scene;
use perspectiva_geometry::{Plane3, Point2, Point3, Vector3, clip_linear};

/// Height above the floor at which plans are cut, metres: through windows, above tables.
pub const PLAN_CUT: f64 = 1.20;
/// How far under the floor a plan still looks.
const BELOW: f64 = 0.10;

/// A storey seen from above, in world coordinates; the height of the points is of no use.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// What the cutting plane goes through.
    pub cut: Vec<[Point3; 2]>,
    /// Edges between the floor and the cutting plane.
    pub below: Vec<[Point3; 2]>,
}

impl Plan {
    /// Lowest and highest x and y of what is cut, or of what is under when nothing is.
    pub fn bounds(&self) -> Option<[Point2; 2]> {
        let lines = if self.cut.is_empty() {
            &self.below
        } else {
            &self.cut
        };
        let points = lines.iter().flatten().map(|p| p.truncate());
        points.fold(None, |r, p| {
            Some(r.map_or([p; 2], |[a, b]: [Point2; 2]| [a.min(p), b.max(p)]))
        })
    }
}

impl Scene {
    /// The storey whose floor is at `floor` alone and without its ceiling, to look into it from above.
    pub fn storey(&self, floor: f64) -> Scene {
        /// Over doors, under ceilings.
        const HEIGHT: f64 = 2.2;
        let plane = |normal, distance| Plane3 { normal, distance };
        self.cut(&[
            plane(-Vector3::Z, -(floor + HEIGHT)),
            plane(Vector3::Z, floor - 0.35),
        ])
    }

    /// The plan of the storey whose floor is at `floor`.
    pub fn plan(&self, floor: f64) -> Plan {
        let top = floor + PLAN_CUT;
        let up = Plane3 {
            normal: -Vector3::Z,
            distance: -top,
        };
        let mut plan = Plan::default();
        for (_, o) in self.visible() {
            let [lo, hi] = o.bounds;
            if lo.z > top || hi.z < floor - BELOW {
                continue;
            }
            if hi.z > top {
                let one = Scene {
                    objects: vec![o.clone()],
                    ..Scene::empty(self.volume)
                };
                plan.cut
                    .extend(one.cut(&[up]).section.into_iter().map(|(_, s)| s));
            }
            for e in o.edges.iter().filter(|e| e.is_crease()) {
                let range = clip_linear([0.0, 1.0], top - e.a.z, top - e.b.z)
                    .and_then(|r| clip_linear(r, e.a.z - floor + BELOW, e.b.z - floor + BELOW));
                let Some([t0, t1]) = range else { continue };
                let ends = [e.a.lerp(e.b, t0), e.a.lerp(e.b, t1)];
                // Uprights are points in a plan.
                if (ends[1] - ends[0]).truncate().length() > 1e-3 {
                    plan.below.push(ends);
                }
            }
        }
        plan
    }
}
