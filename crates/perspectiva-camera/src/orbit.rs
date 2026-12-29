use crate::{Camera, Lens, MIN_NEAR};
use perspectiva_geometry::{Point3, Vector3, trig};

/// Navigation of the 3D viewport: a camera turning around a target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    pub target: Point3,
    pub distance: f64,
    /// Radians, counter-clockwise from world X, of where the viewer stands.
    pub azimuth: f64,
    /// Radians above the horizon of where the viewer stands.
    pub elevation: f64,
}

impl Orbit {
    pub fn turn(&mut self, azimuth: f64, elevation: f64) {
        self.azimuth += azimuth;
        self.elevation = (self.elevation + elevation).clamp(-1.45, 1.45);
    }

    pub fn zoom(&mut self, factor: f64) {
        self.distance = (self.distance / factor).clamp(0.2, 500.0);
    }

    /// Slides the target in the plane of the screen by fractions of the visible width.
    pub fn pan(&mut self, right: f64, up: f64) {
        let b = self.camera(1.0).basis();
        self.target += (b.right * right + b.up * up) * self.distance;
    }

    pub fn camera(&self, aspect: f64) -> Camera {
        let (se, ce) = trig::sin_cos(self.elevation);
        let (sa, ca) = trig::sin_cos(self.azimuth);
        let eye = self.target + Vector3::new(ce * ca, ce * sa, se) * self.distance;
        Camera {
            eye,
            heading: self.azimuth + std::f64::consts::PI,
            pitch: -self.elevation,
            lens: Lens::with_field_of_view(45.0, aspect),
            near: (self.distance * 0.01).max(MIN_NEAR),
        }
    }
}
