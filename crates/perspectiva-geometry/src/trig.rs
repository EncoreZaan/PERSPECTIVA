//! Trigonometry computed the same way everywhere. The standard library leaves these functions to
//! each platform, whose last digits differ: the same project would not give the same drawing on
//! Windows, Linux and in a browser.

/// Sine and cosine of an angle in radians.
pub fn sin_cos(angle: f64) -> (f64, f64) {
    libm::sincos(angle)
}

pub fn tan(angle: f64) -> f64 {
    libm::tan(angle)
}

pub fn atan(x: f64) -> f64 {
    libm::atan(x)
}

/// Angle of the vector `(x, y)` from the X axis, radians.
pub fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}
