//! Shadows, as exactly as hidden lines: a point is in shadow when a face hides it from the light.
//! The sun's rays are parallel; those of a lamp leave a point, looked at from it through the six
//! sides of a cube.

use crate::{Beam, Faces, Occluder, SIDE_SLACK, Span, spans};
use perspectiva_geometry::{Point3, Vector3, clip_linear, gather};
use perspectiva_projection::{Basis, Projector};

/// Faces nearer than this to a lamp are its own body, metres.
const LAMP: f64 = 0.01;
/// A shadow starts this far from the edge that casts it, metres.
const APART: f64 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Light {
    /// Unit vector towards the sun.
    Sun(Vector3),
    Lamp(Point3),
}

impl Light {
    /// From a point to the light; a unit vector for the sun alone.
    pub fn toward(&self, p: Point3) -> Vector3 {
        match self {
            Self::Sun(d) => *d,
            Self::Lamp(at) => *at - p,
        }
    }

    /// Where the light, stopped by the edge from `a` to `b`, draws the end of the shadow on a face.
    pub fn border(&self, a: Point3, b: Point3, face: [Point3; 3]) -> Option<[Point3; 2]> {
        let (ra, rb) = (-self.toward(a), -self.toward(b));
        let normal = (b - a).cross(ra).try_normalize()?;
        let d = face.map(|p| normal.dot(p - a));
        let mut ends = [Point3::ZERO; 2];
        let mut count = 0;
        for i in 0..3 {
            let j = (i + 1) % 3;
            if (d[i] >= 0.0) != (d[j] >= 0.0) {
                *ends.get_mut(count)? = face[i].lerp(face[j], d[i] / (d[i] - d[j]));
                count += 1;
            }
        }
        if count != 2 {
            return None;
        }
        let toward = |n: Vector3, side: Vector3| if n.dot(side) < 0.0 { -n } else { n };
        let past_a = toward(normal.cross(ra), b - a);
        let past_b = toward(normal.cross(rb), a - b);
        let beyond = toward((b - a).cross(normal), ra).try_normalize()?;
        let [p, q] = ends;
        let range = clip_linear([0.0, 1.0], past_a.dot(p - a), past_a.dot(q - a))?;
        let range = clip_linear(range, past_b.dot(p - b), past_b.dot(q - b))?;
        let [t0, t1] = clip_linear(range, beyond.dot(p - a) - APART, beyond.dot(q - a) - APART)?;
        Some([p.lerp(q, t0), p.lerp(q, t1)])
    }
}

enum Part {
    Sun(Faces<Beam>),
    /// One side of the cube around a lamp.
    Side(Faces<Projector>),
}

/// Faces as a light sees them.
pub struct Shadows {
    light: Light,
    /// For each part, its faces and, for receivers, their places in the list they came from.
    parts: Vec<(Part, Vec<u32>)>,
}

fn beam(light: Vector3, origin: Point3) -> Beam {
    let x = light.any_orthonormal_vector();
    Beam {
        origin,
        along: -light,
        axes: [x, light.cross(x)],
    }
}

fn cube(at: Point3) -> [Projector; 6] {
    let (x, y, z) = (Vector3::X, Vector3::Y, Vector3::Z);
    [(x, z), (-x, z), (y, z), (-y, z), (z, x), (-z, x)].map(|(forward, up)| {
        let basis = Basis {
            right: forward.cross(up),
            up,
            forward,
        };
        Projector::square(at, basis, LAMP)
    })
}

impl Shadows {
    /// What `faces` keep from the light.
    pub fn new(light: Light, faces: &[[Point3; 3]]) -> Self {
        let mut out = Self::receivers(light, faces);
        out.parts = out
            .parts
            .into_iter()
            .map(|(part, places)| {
                let corners = |i: usize| faces.get(*places.get(i)? as usize).copied();
                let part = match part {
                    Part::Sun(f) => Part::Sun(f.thinned(corners)),
                    Part::Side(f) => Part::Side(f.thinned(corners)),
                };
                (part, Vec::new())
            })
            .collect();
        out
    }

    /// Faces to be found again with [`Self::facing`], all of them kept.
    pub fn receivers(light: Light, faces: &[[Point3; 3]]) -> Self {
        fn part<S: crate::Source + Sync>(
            source: S,
            faces: &[[Point3; 3]],
            keep: impl Fn(&Occluder) -> bool + Sync,
        ) -> (Faces<S>, Vec<u32>) {
            let ranked: Vec<(u32, &[Point3; 3])> = (0..).zip(faces).collect();
            let found = gather(&ranked, |(i, t), out| {
                let f = Faces::occluder(&source, **t);
                out.extend(f.filter(&keep).map(|f| (f, *i)));
            });
            let (faces, places) = found.into_iter().unzip();
            (Faces::new(source, faces), places)
        }
        let parts = match light {
            Light::Sun(d) => {
                let origin = faces.first().map_or(Point3::ZERO, |f| f[0]);
                let (f, places) = part(beam(d, origin), faces, |_| true);
                vec![(Part::Sun(f), places)]
            }
            Light::Lamp(at) => cube(at)
                .into_iter()
                .map(|p| {
                    let window = p.window().grown(1e-3);
                    let (f, places) = part(p, faces, |f| f.image.overlaps(&window));
                    (Part::Side(f), places)
                })
                .collect(),
        };
        Self { light, parts }
    }

    /// The part of a segment a side of the cube sees.
    fn wedge(p: &Projector, a: Point3, b: Point3) -> Option<[f64; 2]> {
        let (a, b) = (p.to_camera(a), p.to_camera(b));
        [
            (a.z - a.x, b.z - b.x),
            (a.z + a.x, b.z + b.x),
            (a.z - a.y, b.z - b.y),
            (a.z + a.y, b.z + b.y),
            (a.z - LAMP, b.z - LAMP),
        ]
        .iter()
        .try_fold([0.0, 1.0], |r, (u, v)| clip_linear(r, *u, *v))
    }

    fn cut(&self, a: Point3, b: Point3, slack: f64) -> Vec<Span> {
        let mut hidden = Vec::new();
        for (part, _) in &self.parts {
            match part {
                Part::Sun(f) => f.hidden([0.0, 1.0], a, b, slack, &mut hidden),
                Part::Side(f) => {
                    if let Some(r) = Self::wedge(&f.source, a, b) {
                        f.hidden(r, a, b, slack, &mut hidden);
                    }
                }
            }
        }
        spans([0.0, 1.0], hidden, (b - a).length())
    }

    /// Cuts a segment where it goes in and out of the shadow of the faces. `visible` is lit.
    pub fn split(&self, a: Point3, b: Point3) -> Vec<Span> {
        self.cut(a, b, SIDE_SLACK)
    }

    /// The same, where what lies on the border of a shadow is lit.
    pub fn split_borders(&self, a: Point3, b: Point3) -> Vec<Span> {
        self.cut(a, b, -1e-6)
    }

    /// Whether the light does not reach a point.
    pub fn hides(&self, p: Point3) -> bool {
        self.parts.iter().any(|(part, _)| match part {
            Part::Sun(f) => f.hides(p),
            Part::Side(f) => Self::wedge(&f.source, p, p).is_some() && f.hides(p),
        })
    }

    /// Whether a single face keeps the light from the whole of a convex figure given by its corners,
    /// and so from all that is behind it.
    pub fn covers(&self, corners: &[Point3]) -> bool {
        self.parts.iter().any(|(part, _)| match part {
            Part::Sun(f) => f.covers(corners),
            Part::Side(f) => f.covers(corners),
        })
    }

    /// Calls `each` with the places of the faces that may be in line with the light and the segment,
    /// before or after it. A face may come up twice.
    pub fn facing(&self, a: Point3, b: Point3, mut each: impl FnMut(usize)) {
        for (part, places) in &self.parts {
            let mut found = |i: usize| {
                if let Some(p) = places.get(i) {
                    each(*p as usize);
                }
            };
            match part {
                Part::Sun(f) => f.along(a, b, &mut found),
                Part::Side(f) => {
                    if let Some(r) = Self::wedge(&f.source, a, b) {
                        f.along(a.lerp(b, r[0]), a.lerp(b, r[1]), &mut found);
                    }
                }
            }
        }
    }

    pub fn light(&self) -> Light {
        self.light
    }
}
