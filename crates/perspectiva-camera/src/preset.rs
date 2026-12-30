use crate::{Camera, Lens, MIN_NEAR};
use perspectiva_geometry::{Point2, Rect2, UprightBox, Vector3, trig};
use std::f64::consts::FRAC_PI_2;

/// Whether the construction box is a room seen from within or a volume seen from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Interior,
    Exterior,
}

/// Where a frontal view of a room is taken from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// Behind the wall the observer turns their back to, which is cut away: the whole room shows.
    Cutaway,
    /// In the room, their back to the wall.
    Inside,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ViewPreset {
    /// One vanishing point: the sight is square to the wall. `quarter` picks the wall, by turns of
    /// 90° from the box's X axis.
    Frontal { quarter: u8, placement: Placement },
    /// Two vanishing points: the sight makes `angle` radians with the box's axis `quarter`.
    Oblique { quarter: u8, angle: f64 },
    /// Three vanishing points: as [`ViewPreset::Oblique`], with the eye inclined.
    Inclined { quarter: u8, angle: f64 },
}

/// Share of the picture a framed volume takes.
const FILL: f64 = 0.92;
/// Distance kept from the wall behind the observer, metres.
const BACK_CLEARANCE: f64 = 0.30;
/// Inclination of the eye for a three-point view of a room.
const ROOM_PITCH: f64 = -20.0 * std::f64::consts::PI / 180.0;

/// Places an observer, `eye_height` metres above the floor of `volume`.
pub fn compose(volume: &UprightBox, side: Side, preset: ViewPreset, eye_height: f64, lens: Lens) -> Camera {
    let (quarter, angle) = match preset {
        ViewPreset::Frontal { quarter, .. } => (quarter, 0.0),
        ViewPreset::Oblique { quarter, angle } | ViewPreset::Inclined { quarter, angle } => (quarter, angle),
    };
    let heading = volume.yaw + f64::from(quarter % 4) * FRAC_PI_2 + angle;
    let mut camera = Camera {
        eye: volume.center(),
        heading,
        pitch: 0.0,
        lens: Lens {
            shift: Point2::ZERO,
            ..lens
        },
        near: 0.05,
    };
    camera.eye.z = volume.floor_z() + eye_height;
    let forward = camera.basis().forward;
    let picture = lens.picture_size();
    // Height of the volume's middle above the eye: what the shift has to bring to the centre.
    let rise = volume.center().z - camera.eye.z;

    match (side, preset) {
        (Side::Interior, ViewPreset::Frontal { quarter, placement }) => {
            let (depth, width) = if quarter % 2 == 0 {
                (volume.size.x, volume.size.y)
            } else {
                (volume.size.y, volume.size.x)
            };
            match placement {
                Placement::Cutaway => {
                    let fit = (width / picture.x).max(volume.size.z / picture.y) * lens.focal / FILL;
                    camera.eye -= forward * (depth / 2.0 + fit);
                    // Just behind the inner face of the wall that is cut away.
                    camera.near = fit + 0.01;
                    camera.lens.shift.y = lens.focal * rise / fit;
                }
                Placement::Inside => {
                    camera.eye -= forward * (depth / 2.0 - BACK_CLEARANCE).max(0.0);
                }
            }
        }
        (Side::Interior, _) => {
            // Facing the far corner, as far from it as the room allows.
            let [x, y, _] = volume.axes();
            let (fx, fy) = (forward.dot(x), forward.dot(y));
            let far = Vector3::new(
                if fx > 0.0 { volume.size.x } else { 0.0 },
                if fy > 0.0 { volume.size.y } else { 0.0 },
                eye_height,
            );
            let reach = |room: f64, slope: f64| (room - BACK_CLEARANCE).max(0.0) / slope.abs().max(1e-12);
            let distance = reach(volume.size.x, fx).min(reach(volume.size.y, fy));
            camera.eye = volume.point(far) - forward * distance;
            if matches!(preset, ViewPreset::Inclined { .. }) {
                camera.pitch = ROOM_PITCH;
            } else {
                camera.lens.shift.y = lens.focal * rise / distance.max(MIN_NEAR);
            }
        }
        (Side::Exterior, _) => {
            let radius = volume.size.length() / 2.0;
            let distance = radius + radius * lens.focal / (0.5 * picture.min_element() * FILL);
            camera.eye -= forward * distance;
            if matches!(preset, ViewPreset::Inclined { .. }) {
                camera.pitch = trig::atan2(rise, distance);
            } else {
                camera.lens.shift.y = lens.focal * rise / distance;
            }
        }
    }
    camera
}

/// Stands back, looking along `heading` and `pitch`, just far enough for the whole of `volume` to
/// fill the picture. The picture is shifted, not the sight turned, to centre it.
pub fn frame(volume: &UprightBox, heading: f64, pitch: f64, eye_height: f64, lens: Lens) -> Camera {
    let mut camera = Camera {
        eye: volume.center(),
        heading,
        pitch,
        lens: Lens {
            shift: Point2::ZERO,
            ..lens
        },
        near: 0.05,
    };
    let b = camera.basis();
    let level = Vector3::new(b.forward.x, b.forward.y, 0.0).normalize_or_zero();
    let place = |back: f64| (volume.center() - level * back).with_z(volume.floor_z() + eye_height);
    // The picture of the volume from `back` metres behind its middle; none while part of it is
    // beside or behind the eye.
    let picture = |back: f64| {
        let eye = place(back);
        (0..8).try_fold(None, |r: Option<Rect2>, i| {
            let d = volume.corner(i) - eye;
            let z = d.dot(b.forward);
            let p = Point2::new(d.dot(b.right), d.dot(b.up)) * (lens.focal / z);
            (z > 0.05).then(|| Some(r.map_or(Rect2 { min: p, max: p }, |r| r.including(p))))
        })?
    };
    let room = lens.picture_size() * FILL;
    let fits = |back: f64| picture(back).is_some_and(|r| r.size().cmple(room).all());
    let mut far = volume.size.length().max(1.0);
    while !fits(far) && far < 1e5 {
        far *= 2.0;
    }
    let mut near = 0.0;
    for _ in 0..60 {
        let middle = (near + far) / 2.0;
        if fits(middle) { far = middle } else { near = middle }
    }
    camera.eye = place(far);
    if let Some(r) = picture(far) {
        camera.lens.shift = (r.min + r.max) / 2.0;
    }
    camera
}
