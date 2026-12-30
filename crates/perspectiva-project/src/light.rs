use crate::{Document, ProjectError, within};
use perspectiva_construction::{Light, Lighting};
use perspectiva_geometry::{LENGTH_TOLERANCE, Plane3, Point3, Vector3, trig};
use perspectiva_scene::Scene;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LightSource {
    /// Parallel rays.
    Sun {
        /// Where the sun is, degrees counter-clockwise from east: 270 is south.
        azimuth: f64,
        /// Height of the sun over the horizon, degrees.
        elevation: f64,
    },
    /// Rays from a point.
    Lamp {
        /// Metres in space.
        position: [f64; 3],
    },
}

fn hatch() -> f64 {
    0.35
}

/// The light shadows are drawn for.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LightSetup {
    pub source: LightSource,
    /// Between two lines of hatching, millimetres on a picture 36 mm wide.
    #[serde(default = "hatch")]
    pub hatch: f64,
    /// In a room, let the sun in from above and through the walls cut away, as in a sectional view.
    /// Otherwise it only enters where the building lets it: by its windows.
    #[serde(default)]
    pub open: bool,
}

impl LightSetup {
    pub(crate) fn check(&self) -> Result<(), ProjectError> {
        within("the hatching", self.hatch, 0.05, 10.0)?;
        match self.source {
            LightSource::Sun { azimuth, elevation } => {
                within("the sun's azimuth", azimuth, -3600.0, 3600.0)?;
                within("the sun's elevation", elevation, 1.0, 90.0)
            }
            LightSource::Lamp { position } => position
                .iter()
                .try_for_each(|v| within("the lamp's position", *v, -60_000.0, 60_000.0)),
        }
    }

    pub(crate) fn lighting(&self) -> Lighting {
        let light = match self.source {
            LightSource::Sun { azimuth, elevation } => {
                let (s, c) = trig::sin_cos(azimuth.to_radians());
                let (up, level) = trig::sin_cos(elevation.to_radians());
                Light::Sun(Vector3::new(c * level, s * level, up).normalize())
            }
            LightSource::Lamp { position } => Light::Lamp(Point3::from_array(position)),
        };
        Lighting {
            light,
            hatch: self.hatch,
        }
    }

    /// What stops the light in place of the whole of `world`, when it is let in.
    pub(crate) fn opened(&self, scene: &Scene) -> Option<Scene> {
        let sun = matches!(self.source, LightSource::Sun { .. });
        (sun && self.open && scene.interior).then(|| {
            let top = scene.volume.floor_z() + scene.volume.size.z;
            let mut open = scene.cut(&[Plane3 {
                normal: -Vector3::Z,
                distance: 0.01 - top,
            }]);
            // Where something was cut, light now passes by a new edge.
            for (o, whole) in open.objects.iter_mut().zip(&scene.objects) {
                if o.mesh != whole.mesh {
                    let left = o.opaque.as_ref().unwrap_or(&o.mesh);
                    o.opaque = Some(left.welded(10.0 * LENGTH_TOLERANCE).into());
                }
            }
            open
        })
    }
}

impl Document {
    /// A light to begin with: a lamp under the ceiling of the room drawn, or the sun behind the
    /// observer's left shoulder.
    pub fn default_light(&self) -> LightSetup {
        let (volume, room) = self.subject(&self.world());
        let source = if room.is_some() {
            let mut p = volume.center();
            p.z = volume.floor_z() + volume.size.z * 0.88;
            LightSource::Lamp {
                position: p.to_array().map(|v| (v * 100.0).round() / 100.0),
            }
        } else {
            LightSource::Sun {
                azimuth: (self.observer.heading + 180.0 - 50.0).rem_euclid(360.0).round(),
                elevation: 40.0,
            }
        };
        LightSetup {
            source,
            hatch: hatch(),
            open: true,
        }
    }
}
