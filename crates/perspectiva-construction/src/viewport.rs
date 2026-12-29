use perspectiva_geometry::{Point3, Vector3};
use perspectiva_projection::Projector;

/// Segments that show an observer in a 3D view: the eye, the foot of the observer on the floor and
/// the pyramid of the picture, `reach` metres long.
pub fn observer_marks(projector: &Projector, floor_z: f64, reach: f64) -> Vec<[Point3; 2]> {
    let eye = projector.eye();
    let foot = Point3::new(eye.x, eye.y, floor_z);
    let mut out = vec![[eye, foot]];
    for axis in [Vector3::X, Vector3::Y] {
        out.push([foot - axis * 0.15, foot + axis * 0.15]);
        out.push([eye - axis * 0.05, eye + axis * 0.05]);
    }
    let w = projector.window();
    let forward = projector.basis().forward;
    let corners = [w.min, w.min.with_x(w.max.x), w.max, w.max.with_x(w.min.x)].map(|p| {
        let d = projector.sight(p).direction;
        eye + d * (reach / d.dot(forward))
    });
    for i in 0..4 {
        out.push([eye, corners[i]]);
        out.push([corners[i], corners[(i + 1) % 4]]);
    }
    out
}
