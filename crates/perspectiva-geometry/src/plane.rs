use crate::{ANGLE_TOLERANCE, Point3, Vector3};

/// A half-line. `direction` need not be a unit vector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray3 {
    pub origin: Point3,
    pub direction: Vector3,
}

impl Ray3 {
    pub fn at(&self, t: f64) -> Point3 {
        self.origin + self.direction * t
    }
}

/// The plane of points `p` with `normal · p = distance`, `normal` being a unit vector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane3 {
    pub normal: Vector3,
    pub distance: f64,
}

impl Plane3 {
    /// `None` when `normal` has no direction.
    pub fn through(point: Point3, normal: Vector3) -> Option<Self> {
        let normal = normal.try_normalize()?;
        Some(Self {
            normal,
            distance: normal.dot(point),
        })
    }

    /// Signed distance, positive on the side the normal points to.
    pub fn signed_distance(&self, p: Point3) -> f64 {
        self.normal.dot(p) - self.distance
    }

    /// The parameter at which the ray meets the plane; `None` when parallel or behind the origin.
    pub fn intersect(&self, ray: &Ray3) -> Option<f64> {
        let slope = self.normal.dot(ray.direction);
        if slope.abs() <= ANGLE_TOLERANCE * ray.direction.length() {
            return None;
        }
        let t = -self.signed_distance(ray.origin) / slope;
        (t >= 0.0).then_some(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_meets_floor() {
        let floor = Plane3::through(Point3::ZERO, Vector3::Z * 3.0).unwrap();
        let ray = Ray3 {
            origin: Point3::new(0.0, 0.0, 1.6),
            direction: Vector3::new(1.0, 0.0, -0.5),
        };
        let t = floor.intersect(&ray).unwrap();
        assert!((ray.at(t) - Point3::new(3.2, 0.0, 0.0)).length() < 1e-12);
    }

    #[test]
    fn parallel_and_receding_rays_miss() {
        let floor = Plane3::through(Point3::ZERO, Vector3::Z).unwrap();
        let origin = Point3::Z;
        assert_eq!(
            floor.intersect(&Ray3 {
                origin,
                direction: Vector3::X
            }),
            None
        );
        assert_eq!(
            floor.intersect(&Ray3 {
                origin,
                direction: Vector3::Z
            }),
            None
        );
        assert!(Plane3::through(origin, Vector3::ZERO).is_none());
    }
}
