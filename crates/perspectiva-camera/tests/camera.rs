#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_camera::*;
use perspectiva_geometry::{Point3, UprightBox, Vector3};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

fn camera(heading: f64, pitch: f64) -> Camera {
    Camera {
        eye: Point3::ZERO,
        heading,
        pitch,
        lens: Lens::with_field_of_view(50.0, 1.5),
        near: 0.05,
    }
}

#[test]
fn basis_looking_north() {
    let b = camera(FRAC_PI_2, 0.0).basis();
    assert!((b.forward - Vector3::Y).length() < 1e-15);
    assert!((b.right - Vector3::X).length() < 1e-15);
    assert!((b.up - Vector3::Z).length() < 1e-15);
}

#[test]
fn basis_is_orthonormal_and_never_rolls() {
    for h in 0..24 {
        for p in -8..=8 {
            let b = camera(f64::from(h) * 0.27, f64::from(p) * 0.18).basis();
            assert!((b.right.cross(b.forward) - b.up).length() < 1e-12);
            for v in [b.right, b.up, b.forward] {
                assert!((v.length() - 1.0).abs() < 1e-12);
            }
            assert_eq!(b.right.z, 0.0);
            assert!(b.up.z > 0.0);
        }
    }
}

#[test]
fn field_of_view_and_focal_agree() {
    // 90 degrees: the focal length is half the picture's width.
    assert!((Lens::with_field_of_view(90.0, 1.0).focal - 18.0).abs() < 1e-12);
    for d in [20.0, 50.0, 75.0, 110.0] {
        assert!((Lens::with_field_of_view(d, 1.4).field_of_view() - d).abs() < 1e-10);
    }
}

#[test]
fn heading_does_not_depend_on_field_of_view() {
    let room = UprightBox {
        origin: Point3::ZERO,
        yaw: 0.0,
        size: Vector3::new(5.0, 4.0, 2.5),
    };
    for fov in [30.0, 50.0, 80.0] {
        let lens = Lens::with_field_of_view(fov, 1.4);
        let c = compose(
            &room,
            Side::Interior,
            ViewPreset::Oblique {
                quarter: 0,
                angle: FRAC_PI_4,
            },
            1.6,
            lens,
        );
        assert!((c.heading.to_degrees() - 45.0).abs() < 1e-12);
        assert!((c.lens.field_of_view() - fov).abs() < 1e-10);
    }
}

#[test]
fn look_at_points_forward_to_the_target() {
    let mut c = camera(0.0, 0.0);
    c.eye = Point3::new(1.0, 2.0, 1.6);
    let target = Point3::new(-3.0, 5.0, 0.2);
    c.look_at(target);
    assert!((c.basis().forward - (target - c.eye).normalize()).length() < 1e-12);
}

#[test]
fn every_preset_keeps_the_eye_height_and_is_valid() {
    let boxes = [
        UprightBox {
            origin: Point3::ZERO,
            yaw: 0.0,
            size: Vector3::new(5.0, 4.0, 2.5),
        },
        UprightBox {
            origin: Point3::new(3.0, -2.0, 3.1),
            yaw: 0.6,
            size: Vector3::new(2.0, 7.0, 3.0),
        },
    ];
    for room in boxes {
        for side in [Side::Interior, Side::Exterior] {
            for quarter in 0..4 {
                for preset in [
                    ViewPreset::Frontal {
                        quarter,
                        placement: Placement::Cutaway,
                    },
                    ViewPreset::Frontal {
                        quarter,
                        placement: Placement::Inside,
                    },
                    ViewPreset::Oblique {
                        quarter,
                        angle: FRAC_PI_4,
                    },
                    ViewPreset::Inclined {
                        quarter,
                        angle: FRAC_PI_4,
                    },
                ] {
                    let c = compose(&room, side, preset, 1.6, Lens::with_field_of_view(50.0, 1.4));
                    assert_eq!(c.validate(), Ok(()));
                    assert!((c.eye.z - room.floor_z() - 1.6).abs() < 1e-12);
                    let inside = side == Side::Interior
                        && !matches!(
                            preset,
                            ViewPreset::Frontal {
                                placement: Placement::Cutaway,
                                ..
                            }
                        );
                    assert_eq!(room.contains_in_plan(c.eye), inside, "{side:?} {preset:?}");
                }
            }
        }
    }
}

#[test]
fn bad_cameras_are_refused() {
    let good = camera(0.0, 0.0);
    assert_eq!(good.validate(), Ok(()));
    assert_eq!(Camera { near: 0.0, ..good }.validate(), Err(CameraError::Near));
    assert_eq!(Camera { pitch: 1.55, ..good }.validate(), Err(CameraError::Pitch));
    assert_eq!(
        Camera {
            heading: f64::NAN,
            ..good
        }
        .validate(),
        Err(CameraError::NotFinite)
    );
    let lens = Lens {
        focal: 0.0,
        ..good.lens
    };
    assert_eq!(Camera { lens, ..good }.validate(), Err(CameraError::Lens));
}

#[test]
fn a_framed_volume_fills_the_picture() {
    let volume = UprightBox {
        origin: Point3::new(12.0, -3.0, 2.8),
        yaw: 0.3,
        size: Vector3::new(6.0, 3.0, 2.6),
    };
    for (heading, pitch, height) in [(0.3 + FRAC_PI_4, 0.0, 1.6), (2.0, 0.0, 2.0), (-1.0, -0.4, 5.0)] {
        let lens = Lens::with_field_of_view(50.0, 1.414);
        let c = frame(&volume, heading, pitch, height, lens);
        assert_eq!(c.validate(), Ok(()));
        assert!((c.eye.z - 2.8 - height).abs() < 1e-12);
        assert_eq!((c.heading, c.pitch), (heading, pitch));
        // Projected here by hand: every corner is within the window, and one side is filled.
        let b = c.basis();
        let w = lens.picture_size();
        let mut reach = [0.0_f64; 2];
        for i in 0..8 {
            let d = volume.corner(i) - c.eye;
            let x = lens.focal * d.dot(b.right) / d.dot(b.forward) - c.lens.shift.x;
            let y = lens.focal * d.dot(b.up) / d.dot(b.forward) - c.lens.shift.y;
            reach = [reach[0].max(x.abs() / w.x), reach[1].max(y.abs() / w.y)];
        }
        let most = reach[0].max(reach[1]);
        assert!((0.4599..=0.4601).contains(&most), "{reach:?}");
    }
}
