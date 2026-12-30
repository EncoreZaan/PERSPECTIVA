//! The observer: where the eye is, which way it looks and through which lens.
//!
//! The *orientation* of the view (for instance 45° to the walls) and its *field of view* are two
//! separate parameters: the first is [`Camera::heading`], the second belongs to [`Lens`].

mod orbit;
mod preset;

pub use orbit::Orbit;
pub use preset::{Placement, Side, ViewPreset, compose, frame};

use perspectiva_geometry::{Point2, Point3, Rect2, Vector3, trig};

/// Eye height above the finished floor, metres.
pub const DEFAULT_EYE_HEIGHT: f64 = 1.60;
/// From a view at floor level to one over the roofs.
pub const EYE_HEIGHT_RANGE: std::ops::RangeInclusive<f64> = 0.05..=100.0;
/// Horizontal field of view, degrees.
pub const DEFAULT_FIELD_OF_VIEW: f64 = 50.0;
/// Width of the picture, millimetres: that of 24 × 36 film, so focal lengths read as usual.
pub const PICTURE_WIDTH: f64 = 36.0;
/// The nearest the cutting plane may come to the eye, metres.
pub const MIN_NEAR: f64 = 0.01;
/// Beyond this pitch the horizontal axes of the picture lose their meaning.
pub const MAX_PITCH: f64 = 85.0 * std::f64::consts::PI / 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CameraError {
    #[error("a camera parameter is not a finite number")]
    NotFinite,
    #[error("the focal length and the picture must be larger than zero")]
    Lens,
    #[error("the cutting plane is too close to the eye")]
    Near,
    #[error("the view is too close to the vertical")]
    Pitch,
}

/// The picture plane, `focal` millimetres in front of the eye, and the window kept of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// Distance from the eye to the picture plane, mm.
    pub focal: f64,
    /// Width over height of the window.
    pub aspect: f64,
    /// Offset of the window's centre from the principal point, mm. Shifting reframes the picture
    /// without tilting the eye, so vertical lines stay parallel.
    pub shift: Point2,
}

impl Lens {
    /// A lens with a horizontal field of view given in degrees, measured without shift.
    pub fn with_field_of_view(degrees: f64, aspect: f64) -> Self {
        let focal = PICTURE_WIDTH / 2.0 / trig::tan(degrees.to_radians() / 2.0);
        Self {
            focal,
            aspect,
            shift: Point2::ZERO,
        }
    }

    pub fn field_of_view(&self) -> f64 {
        2.0 * trig::atan(PICTURE_WIDTH / 2.0 / self.focal).to_degrees()
    }

    pub fn picture_size(&self) -> Point2 {
        Point2::new(PICTURE_WIDTH, PICTURE_WIDTH / self.aspect)
    }

    /// The window in picture coordinates (origin at the principal point, y up, mm).
    pub fn window(&self) -> Rect2 {
        Rect2::centered(self.shift, self.picture_size())
    }
}

/// An observer. Verticals never lean sideways: there is no roll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: Point3,
    /// Direction of sight in plan, radians counter-clockwise from world X.
    pub heading: f64,
    /// Inclination of the sight, radians, positive upwards. Zero gives parallel verticals.
    pub pitch: f64,
    pub lens: Lens,
    /// Distance along the sight of the cutting plane: nothing nearer is drawn. Metres.
    pub near: f64,
}

/// Orthonormal axes of the camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Basis {
    pub right: Vector3,
    pub up: Vector3,
    pub forward: Vector3,
}

impl Camera {
    pub fn basis(&self) -> Basis {
        let (sh, ch) = trig::sin_cos(self.heading);
        let (sp, cp) = trig::sin_cos(self.pitch);
        let forward = Vector3::new(cp * ch, cp * sh, sp);
        let right = Vector3::new(sh, -ch, 0.0);
        Basis {
            right,
            up: right.cross(forward),
            forward,
        }
    }

    /// Turns the camera to a target. Does nothing when the target is at the eye.
    pub fn look_at(&mut self, target: Point3) {
        let d = target - self.eye;
        if d.length() > perspectiva_geometry::LENGTH_TOLERANCE {
            self.heading = trig::atan2(d.y, d.x);
            self.pitch = trig::atan2(d.z, d.truncate().length());
        }
    }

    pub fn validate(&self) -> Result<(), CameraError> {
        let numbers = [
            self.heading,
            self.pitch,
            self.near,
            self.lens.focal,
            self.lens.aspect,
        ];
        if !self.eye.is_finite() || !self.lens.shift.is_finite() || !numbers.iter().all(|v| v.is_finite()) {
            return Err(CameraError::NotFinite);
        }
        if self.lens.focal <= 0.0 || self.lens.aspect <= 0.0 {
            return Err(CameraError::Lens);
        }
        if self.near < MIN_NEAR {
            return Err(CameraError::Near);
        }
        if self.pitch.abs() > MAX_PITCH {
            return Err(CameraError::Pitch);
        }
        Ok(())
    }
}
