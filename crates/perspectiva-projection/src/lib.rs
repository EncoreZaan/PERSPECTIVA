//! Central projection: the mathematical source of truth of every drawing.
//!
//! Camera space has x to the right, y up and z *along the sight*, so a point projects at
//! `x' = f·x/z`, `y' = f·y/z`, in millimetres from the principal point. See `docs/PROJECTION.md`.

pub use perspectiva_camera::Basis;
use perspectiva_camera::{Camera, CameraError};
use perspectiva_geometry::{
    ANGLE_TOLERANCE, DMat4, DVec2, DVec4, Line2, Point2, Point3, Ray3, Rect2, UprightBox, Vector3,
    clip_linear,
};

/// Where the images of all lines of one direction meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VanishingPoint {
    /// Picture coordinates, mm. It may well be outside the window.
    Finite(Point2),
    /// The direction is parallel to the picture plane: the images are parallel to this unit vector.
    Infinite(DVec2),
}

impl VanishingPoint {
    pub fn finite(self) -> Option<Point2> {
        match self {
            Self::Finite(p) => Some(p),
            Self::Infinite(_) => None,
        }
    }
}

/// How many of a box's three directions have a vanishing point at a finite distance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PerspectiveKind {
    OnePoint,
    TwoPoint,
    ThreePoint,
}

/// A camera made ready to project many points.
#[derive(Clone, Copy, Debug)]
pub struct Projector {
    eye: Point3,
    basis: Basis,
    focal: f64,
    near: f64,
    window: Rect2,
}

impl Projector {
    pub fn new(camera: &Camera) -> Result<Self, CameraError> {
        camera.validate()?;
        Ok(Self {
            eye: camera.eye,
            basis: camera.basis(),
            focal: camera.lens.focal,
            near: camera.near,
            window: camera.lens.window(),
        })
    }

    /// The view from a point through a square of 90°, whatever the direction: a light sees so.
    pub fn square(eye: Point3, basis: Basis, near: f64) -> Self {
        Self {
            eye,
            basis,
            focal: 1.0,
            near,
            window: Rect2::centered(Point2::ZERO, Point2::splat(2.0)),
        }
    }

    pub fn eye(&self) -> Point3 {
        self.eye
    }

    pub fn basis(&self) -> &Basis {
        &self.basis
    }

    pub fn near(&self) -> f64 {
        self.near
    }

    pub fn focal(&self) -> f64 {
        self.focal
    }

    pub fn window(&self) -> Rect2 {
        self.window
    }

    fn turn(&self, v: Vector3) -> Vector3 {
        Vector3::new(
            v.dot(self.basis.right),
            v.dot(self.basis.up),
            v.dot(self.basis.forward),
        )
    }

    /// World to camera space, metres.
    pub fn to_camera(&self, p: Point3) -> Point3 {
        self.turn(p - self.eye)
    }

    /// Distance along the sight.
    pub fn depth(&self, p: Point3) -> f64 {
        (p - self.eye).dot(self.basis.forward)
    }

    fn image(&self, c: Point3) -> Point2 {
        Point2::new(c.x, c.y) * (self.focal / c.z)
    }

    /// The image of a point, `None` when it is in front of the cutting plane or behind the eye.
    pub fn project(&self, p: Point3) -> Option<Point2> {
        let c = self.to_camera(p);
        // Points computed to be on the cutting plane may fall a rounding error short of it.
        (c.z >= self.near * (1.0 - 1e-9)).then(|| self.image(c))
    }

    /// The part of a segment beyond the cutting plane, as parameters from `a` to `b`.
    pub fn clip_near(&self, a: Point3, b: Point3) -> Option<[f64; 2]> {
        let r = clip_linear([0.0, 1.0], self.depth(a) - self.near, self.depth(b) - self.near)?;
        (r[1] > r[0]).then_some(r)
    }

    /// The image of the part of a segment beyond the cutting plane.
    pub fn project_segment(&self, a: Point3, b: Point3) -> Option<[Point2; 2]> {
        let [t0, t1] = self.clip_near(a, b)?;
        Some([self.project(a.lerp(b, t0))?, self.project(a.lerp(b, t1))?])
    }

    /// The vanishing point of a direction, `None` for a null vector. Opposite directions share it.
    pub fn vanishing_point(&self, direction: Vector3) -> Option<VanishingPoint> {
        let c = self.turn(direction.try_normalize()?);
        Some(if c.z.abs() <= ANGLE_TOLERANCE {
            VanishingPoint::Infinite(DVec2::new(c.x, c.y).try_normalize()?)
        } else {
            VanishingPoint::Finite(self.image(c))
        })
    }

    /// The vanishing line of all horizontal planes. `None` when the sight is vertical.
    pub fn horizon(&self) -> Option<Line2> {
        // World up in camera space: horizontal directions (x, y, f) satisfy up · (x, y, f) = 0.
        let up = self.turn(Vector3::Z);
        let normal = DVec2::new(up.x, up.y);
        let square = normal.length_squared();
        if square <= ANGLE_TOLERANCE * ANGLE_TOLERANCE {
            return None;
        }
        let point = normal * (-up.z * self.focal / square);
        Some(Line2 {
            point,
            direction: Point2::new(normal.y, -normal.x).normalize(),
        })
    }

    /// The ray from the eye through a point of the picture.
    pub fn sight(&self, p: Point2) -> Ray3 {
        let b = &self.basis;
        Ray3 {
            origin: self.eye,
            direction: (b.right * p.x + b.up * p.y + b.forward * self.focal).normalize(),
        }
    }

    /// Classifies the perspective a box is seen in, from its vanishing points alone.
    pub fn kind(&self, volume: &UprightBox) -> PerspectiveKind {
        let finite = |d: &Vector3| matches!(self.vanishing_point(*d), Some(VanishingPoint::Finite(_)));
        match volume.axes().iter().filter(|d| finite(d)).count() {
            0 | 1 => PerspectiveKind::OnePoint,
            2 => PerspectiveKind::TwoPoint,
            _ => PerspectiveKind::ThreePoint,
        }
    }

    /// The matrix that gives a graphics card the same picture: the window maps to `[-1, 1]²` and
    /// depths from the cutting plane to `far` to `[0, 1]`.
    pub fn clip_matrix(&self, far: f64) -> DMat4 {
        let (b, w) = (&self.basis, &self.window);
        let (size, mid) = (w.size(), w.center());
        let row = |v: Vector3| DVec4::new(v.x, v.y, v.z, -v.dot(self.eye));
        let view = DMat4::from_cols(row(b.right), row(b.up), row(b.forward), DVec4::W).transpose();
        let far = far.max(self.near * 2.0);
        let k = far / (far - self.near);
        let clip = DMat4::from_cols(
            DVec4::new(2.0 * self.focal / size.x, 0.0, 0.0, 0.0),
            DVec4::new(0.0, 2.0 * self.focal / size.y, 0.0, 0.0),
            DVec4::new(-2.0 * mid.x / size.x, -2.0 * mid.y / size.y, k, 1.0),
            DVec4::new(0.0, 0.0, -k * self.near, 0.0),
        );
        clip * view
    }
}
