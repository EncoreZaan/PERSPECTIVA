//! Cameras placed in BIMCraft or SketchCraft, as views of the project, and the other way round.

use crate::{Document, Maquette, Observer, ProjectError};
use perspectiva_camera::{Lens, PICTURE_WIDTH};
use perspectiva_geometry::{Point3, Ray3, trig};
use perspectiva_import::{Adjustment, Camera, Program, Sight};
use perspectiva_scene::{Category, Scene};

/// What was read of a model made in another program.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub maquette: Maquette,
    /// The cameras placed in it, when it comes from a program that has some.
    pub cameras: Option<(Program, Vec<Camera>)>,
}

impl Reading {
    /// The model and the cameras of a file whose unit or upright axis may have to be put right.
    pub fn adjusted(
        glb: &[u8],
        cameras: Option<(Program, Vec<Camera>)>,
        adjustment: Adjustment,
    ) -> Result<Self, ProjectError> {
        let right = |all: Vec<Camera>| all.into_iter().map(|c| c.adjusted(adjustment)).collect();
        Ok(Self {
            maquette: Maquette::adjusted(glb, adjustment)?,
            cameras: cameras.map(|(program, all)| (program, right(all))),
        })
    }
}

impl From<Maquette> for Reading {
    fn from(maquette: Maquette) -> Self {
        Self {
            maquette,
            cameras: None,
        }
    }
}

impl Observer {
    /// The same picture as a camera of another program gives: same eye, same sight, same width of
    /// field. `floor` is the height of what one stands on there; the frame keeps the proportions it has here.
    /// None for one that cannot be drawn: straight up or down, too narrow or too wide, or from too high.
    pub fn seen_by(self, camera: &Camera, floor: f64) -> Option<Self> {
        let (eye, target) = (Point3::from_array(camera.eye), Point3::from_array(camera.target));
        let d = target - eye;
        let along = d.truncate().length();
        if !eye.is_finite() || !d.is_finite() || d.length() < 1e-6 {
            return None;
        }
        // The angle a camera has in height says its width once the proportions are known.
        let focal = match camera.sight {
            Sight::Focal(f) => f,
            Sight::Upright(a) => PICTURE_WIDTH / self.aspect / 2.0 / trig::tan(a.to_radians() / 2.0),
        };
        let lens = Lens {
            focal,
            ..Lens::with_field_of_view(self.field_of_view, self.aspect)
        };
        let seen = Self {
            x: eye.x,
            y: eye.y,
            floor,
            eye_height: eye.z - floor,
            heading: trig::atan2(d.y, d.x).to_degrees(),
            pitch: trig::atan2(d.z, along).to_degrees(),
            field_of_view: lens.field_of_view(),
            target: Some(target.truncate().to_array()),
            framed: false,
            ..self
        };
        (focal > 0.0 && Document::check_observer(&seen).is_ok()).then_some(seen)
    }

    /// The camera that sees what the observer does. Programs have no way to say a picture was
    /// reframed without tilting: see [`Observer::is_reframed`].
    pub fn camera_for(&self, program: Program, name: &str) -> Camera {
        let (s, c) = trig::sin_cos(self.heading.to_radians());
        let eye = [self.x, self.y, self.floor + self.eye_height];
        let reach = (self.target() - self.eye()).length().clamp(0.5, 50.0);
        let up = trig::tan(self.pitch.to_radians()) * reach;
        let lens = Lens::with_field_of_view(self.field_of_view, self.aspect);
        let half = lens.picture_size().y / 2.0;
        Camera {
            program,
            id: String::new(),
            name: name.into(),
            eye,
            target: [eye[0] + c * reach, eye[1] + s * reach, eye[2] + up],
            sight: match program {
                Program::Bimcraft => Sight::Focal(lens.focal),
                Program::Sketchcraft => Sight::Upright(2.0 * trig::atan(half / lens.focal).to_degrees()),
            },
        }
    }

    /// Whether the picture is moved on its plane, which another program's camera cannot do.
    pub fn is_reframed(&self) -> bool {
        self.shift_x.abs() > 0.05 || self.shift_y.abs() > 0.05
    }
}

/// Whether two states of a camera give the same picture. Millimetres become metres, and a file is
/// written and read: what is under a thousandth of a millimetre is not a change.
fn same(a: &Camera, b: &Camera) -> bool {
    let near = |u: f64, v: f64| (u - v).abs() < 1e-6;
    let points = [(a.eye, b.eye), (a.target, b.target)];
    let placed = points
        .iter()
        .all(|(p, q)| p.iter().zip(q).all(|(u, v)| near(*u, *v)));
    placed
        && match (a.sight, b.sight) {
            (Sight::Focal(u), Sight::Focal(v)) | (Sight::Upright(u), Sight::Upright(v)) => near(u, v),
            _ => false,
        }
}

impl Document {
    /// What one can stand on: the building and its ground, without what is put in it.
    fn standing(&self) -> Scene {
        let mut world = self.world();
        for o in &mut world.objects {
            let put = matches!(
                o.category,
                Category::Furniture | Category::Fixture | Category::Column
            );
            o.visible = !put;
        }
        world
    }

    /// Height of what someone whose eye is there stands on: the storey or the ground straight below,
    /// and the ground around the building where nothing is.
    fn floor_under(&self, standing: &Scene, eye: Point3) -> f64 {
        const THICKNESS: f64 = 0.1;
        const LOW: f64 = 1.5;
        let floors = self.maquette.as_ref().map_or(&[0.0][..], |m| &m.survey().floors);
        let ground = standing.volume.floor_z().max(0.0).min(eye.z);
        let down = Ray3 {
            origin: eye,
            direction: -Point3::Z,
        };
        let Some((o, at, _)) = standing.hit(&down) else {
            return ground;
        };
        if o.category == Category::Site {
            return at.z;
        }
        // A carpet lies on its storey, and so may something of no known kind. A roof is far above the
        // last one: seen from over it, one stands on the ground.
        let near = floors
            .iter()
            .copied()
            .filter(|f| *f - at.z < THICKNESS && at.z - *f < LOW);
        near.max_by(f64::total_cmp).unwrap_or(ground)
    }

    /// A project around what was read of a model: on the first of its cameras when it has some, and
    /// framed on its main room otherwise.
    pub fn from_reading(name: &str, reading: Reading) -> Self {
        let mut d = Self::from_maquette(name, reading.maquette);
        if let Some((program, cameras)) = reading.cameras {
            let own = d.view.clone();
            d.take_cameras(program, &cameras);
            let first = d.views.iter().find(|v| v.camera.is_some()).map(|v| v.id.clone());
            if let Some(first) = first {
                // Both views are there: neither can fail.
                let _ = d.open_view(&first);
                let _ = d.remove_view(&own);
            }
        }
        d
    }

    /// Takes a newer state of the model and of the cameras placed in it, keeping the views. The names
    /// of the cameras that cannot be drawn.
    pub fn update_from(&mut self, reading: Reading) -> Vec<String> {
        self.update_maquette(reading.maquette);
        let cameras = reading.cameras;
        cameras.map_or(Vec::new(), |(program, all)| self.take_cameras(program, &all))
    }

    /// Brings the views that come from the cameras of a program in line with these: a camera moved
    /// there moves its view, one just placed gets a view, which is drawn when it is the only one, and
    /// the view of one taken away stays by itself. What was changed here since stays while the camera
    /// does. The names of the cameras that cannot be drawn.
    pub fn take_cameras(&mut self, program: Program, seen: &[Camera]) -> Vec<String> {
        self.keep_view();
        let world = self.standing();
        let floor = |c: &Camera| self.floor_under(&world, Point3::from_array(c.eye));
        let floors: Vec<f64> = seen.iter().map(floor).collect();
        let under = |c: &Camera| {
            seen.iter()
                .zip(&floors)
                .find(|(s, _)| s.id == c.id)
                .map_or(0.0, |f| *f.1)
        };
        let mut left: Vec<&Camera> = seen.iter().collect();
        let mut apart = Vec::new();
        // By what the program knows them by first, then by name: a camera made anew keeps its view.
        let mut found: Vec<Option<&Camera>> = vec![None; self.views.len()];
        for by_name in [false, true] {
            for (v, found) in self.views.iter().zip(&mut found) {
                let Some(old) = v
                    .camera
                    .as_ref()
                    .filter(|c| c.program == program && found.is_none())
                else {
                    continue;
                };
                let is = |c: &&Camera| {
                    if by_name {
                        c.name == old.name
                    } else {
                        c.id == old.id
                    }
                };
                *found = left.iter().position(is).map(|i| left.remove(i));
            }
        }
        for (v, new) in self.views.iter_mut().zip(found) {
            let Some(old) = v.camera.as_ref().filter(|c| c.program == program) else {
                continue;
            };
            let Some(new) = new else {
                v.camera = None;
                continue;
            };
            if v.name == old.name {
                v.name.clone_from(&new.name);
            }
            if !same(old, new) {
                match v.observer.seen_by(new, under(new)) {
                    Some(o) => v.observer = o,
                    None => {
                        apart.push(new.name.clone());
                        continue;
                    }
                }
            }
            v.camera = Some(new.clone());
        }
        if let Some(v) = self.views.iter().find(|v| v.id == self.view) {
            self.observer = v.observer;
        }

        // Those whose view was taken away here stay away, until the camera itself is.
        self.left_out.retain(|id| seen.iter().any(|c| c.id == *id));
        left.retain(|c| !self.left_out.contains(&c.id));
        let drawn = self.view.clone();
        let mut made = Vec::new();
        for c in left {
            let plain = Observer {
                shift_x: 0.0,
                shift_y: 0.0,
                cut: 0.05,
                // The picture is that of the camera: no wall is cut away.
                open_room: false,
                ..self.observer
            };
            let Some(observer) = plain.seen_by(c, under(c)) else {
                apart.push(c.name.clone());
                continue;
            };
            let id = self.add_view(Some(c.name.clone()));
            if let Some(v) = self.views.iter_mut().find(|v| v.id == id) {
                (v.observer, v.camera) = (observer, Some(c.clone()));
            }
            made.push(id);
        }
        self.view = match made.as_slice() {
            [one] => one.clone(),
            _ => drawn,
        };
        if let Some(v) = self.views.iter().find(|v| v.id == self.view) {
            self.observer = v.observer;
        }
        apart
    }

    /// Says that a view has this camera in its program. A view already made of it, when it was seen
    /// there before this was said, goes.
    pub fn link_camera(&mut self, view: &str, camera: Camera) {
        let twin = |c: &Camera| c.program == camera.program && c.id == camera.id;
        let twins: Vec<String> = self
            .views
            .iter()
            .filter(|v| v.id != view && v.camera.as_ref().is_some_and(twin))
            .map(|v| v.id.clone())
            .collect();
        if self.views.iter().all(|v| v.id != view) {
            return;
        }
        for id in twins {
            // At least the view itself is left.
            let _ = self.remove_view(&id);
        }
        self.left_out.remove(&camera.id);
        if let Some(v) = self.views.iter_mut().find(|v| v.id == view) {
            v.camera = Some(camera);
        }
    }
}
