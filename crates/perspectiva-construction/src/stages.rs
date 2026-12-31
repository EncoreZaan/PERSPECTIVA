//! A finished drawing taken in the order one would draw it by hand: the eye and its horizon, the plan,
//! the points, the volume, then the objects one after the other.

use crate::build::alone;
use crate::{Drawing, Group, Layer, Line, Mark, Setting};
use perspectiva_camera::{Camera, CameraError};
use perspectiva_geometry::Point2;
use perspectiva_scene::Scene;
use std::collections::BTreeSet;

/// Objects taken one by one; the smallest beyond are drawn together.
pub const MOST_OBJECTS: usize = 60;

/// What is done in a stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The small plan in the corner of the sheet, and the heights.
    Sketch,
    /// The horizon, the principal point.
    Sight,
    /// The plan laid above, the eye and the sight lines.
    Plan,
    /// The vanishing points and the eye folded down.
    Points,
    /// The ground line and the true heights.
    Ground,
    /// Measuring and distance points.
    Measures,
    /// The room or the building: what the rest stands in.
    Volume,
    Grids,
    /// The cells and their diagonals, which give the depths.
    Squares,
    /// An object is put on the floor.
    Placing,
    /// It is raised to its height.
    Raising,
    /// Its edges are drawn towards where they vanish.
    Edges,
    /// The objects too many to be told one by one.
    Others,
    Slopes,
    Circles,
    Shadows,
    /// The drawing alone.
    Finish,
}

/// What a stage adds to the drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    pub part: Part,
    /// The object drawn, by rank in the scene.
    pub object: Option<usize>,
    /// The numbers it is set up from.
    pub setting: Option<Setting>,
    pub lines: Vec<Line>,
    pub marks: Vec<Mark>,
}

/// A drawing and the stages it is made in.
#[derive(Clone, Debug, PartialEq)]
pub struct Stages {
    drawing: Drawing,
    pub list: Vec<Stage>,
}

/// The stage a kind of line belongs to, but for the lines of objects.
fn part_of(layer: Layer) -> Part {
    match layer {
        Layer::Sketch | Layer::SketchGuides => Part::Sketch,
        Layer::Squares | Layer::SquareDiagonals => Part::Squares,
        Layer::Horizon | Layer::PrincipalLines | Layer::VisionCone => Part::Sight,
        Layer::PlanView | Layer::SightLines => Part::Plan,
        Layer::VanishingPoints | Layer::Station => Part::Points,
        Layer::GroundLine | Layer::HeightScale => Part::Ground,
        Layer::Measuring | Layer::ProjectionGuides => Part::Measures,
        Layer::VanishingLines | Layer::VerticalGuides | Layer::Axes => Part::Volume,
        Layer::FloorGrid | Layer::WallGrid | Layer::CeilingGrid | Layer::FaceDiagonals => Part::Grids,
        Layer::Slopes => Part::Slopes,
        Layer::CircleGuides | Layer::Circles => Part::Circles,
        Layer::Shade | Layer::CastShadow | Layer::ShadowOutlines | Layer::LightRays => Part::Shadows,
        Layer::ObjectMeasures | Layer::ObjectFootprints => Part::Placing,
        Layer::ObjectHeights | Layer::ObjectBoxes | Layer::ObjectDiagonals => Part::Raising,
        Layer::ObjectVanishing => Part::Edges,
        Layer::PrimaryContours | Layer::SecondaryContours | Layer::Section | Layer::Hidden => Part::Volume,
        Layer::Dimensions | Layer::Notes | Layer::Retouch => Part::Finish,
    }
}

/// Lines later stages are still read from.
fn lasts(layer: Layer) -> bool {
    match layer {
        Layer::Horizon | Layer::VanishingPoints | Layer::GroundLine => true,
        Layer::Hidden | Layer::LightRays => false,
        l => !l.group().is_construction(),
    }
}

impl Stages {
    /// `scene` and `camera` are those the drawing was built from.
    pub fn new(drawing: Drawing, scene: &Scene, camera: &Camera) -> Result<Self, CameraError> {
        let told: Vec<usize> = drawing.constructed.iter().copied().take(MOST_OBJECTS).collect();
        let rest: BTreeSet<usize> = drawing.constructed.iter().copied().skip(MOST_OBJECTS).collect();
        let one_by_one: BTreeSet<usize> = told.iter().copied().collect();
        let is_contour = |l: &Line| l.layer.group() == Group::Drawing && part_of(l.layer) == Part::Volume;
        let mut list = Vec::new();
        let mut add = |part, object, setting, lines: Vec<Line>, marks: Vec<Mark>| {
            if !lines.is_empty() || !marks.is_empty() || part == Part::Finish {
                list.push(Stage {
                    part,
                    object,
                    setting,
                    lines,
                    marks,
                });
            }
        };
        let general = |part: Part| {
            let lines = drawing.lines.iter().filter(|l| {
                let of_object = |set: &BTreeSet<usize>| l.object.is_some_and(|o| set.contains(&o));
                if is_contour(l) {
                    match part {
                        Part::Volume => !of_object(&one_by_one) && !of_object(&rest),
                        Part::Others => of_object(&rest),
                        _ => false,
                    }
                } else if l.layer.group() == Group::Objects {
                    // Walls have no stage of their own.
                    let own = of_object(&one_by_one) || of_object(&rest);
                    part == Part::Volume && !own || part == Part::Others && of_object(&rest)
                } else {
                    part_of(l.layer) == part
                }
            });
            let marks = drawing.marks.iter();
            let marks = marks.filter(|m| m.layer.group() != Group::Objects && part_of(m.layer) == part);
            (lines.copied().collect(), marks.cloned().collect())
        };
        for part in [
            Part::Sketch,
            Part::Sight,
            Part::Plan,
            Part::Points,
            Part::Ground,
            Part::Measures,
            Part::Volume,
            Part::Grids,
            Part::Squares,
        ] {
            let (lines, marks) = general(part);
            add(part, None, None, lines, marks);
        }
        for rank in told {
            let (lines, marks) = alone(scene, camera, rank, drawing.true_corner)?;
            for part in [Part::Placing, Part::Raising, Part::Edges] {
                let own = lines.iter().filter(|l| part_of(l.layer) == part).copied();
                let contours = drawing
                    .lines
                    .iter()
                    .filter(|l| l.object == Some(rank) && is_contour(l));
                let contours = contours.filter(|_| part == Part::Edges).copied();
                let named = marks.iter().filter(|m| part_of(m.layer) == part).cloned();
                let setting = drawing.true_corner.and_then(|c| Setting::of(scene, rank, c));
                add(
                    part,
                    Some(rank),
                    setting,
                    own.chain(contours).collect(),
                    named.collect(),
                );
            }
        }
        for part in [
            Part::Others,
            Part::Slopes,
            Part::Circles,
            Part::Shadows,
            Part::Finish,
        ] {
            let (lines, marks) = general(part);
            add(part, None, None, lines, marks);
        }
        Ok(Self { drawing, list })
    }

    /// The whole drawing they come from.
    pub fn drawing(&self) -> &Drawing {
        &self.drawing
    }

    /// The drawing during stage `rank`, `done` telling how much of it, from 0 to 1. `keep` leaves the
    /// construction of the stages before; without it only what is still used stays.
    pub fn at(&self, rank: usize, done: f64, keep: bool) -> Drawing {
        let d = &self.drawing;
        let mut out = Drawing {
            window: d.window,
            sketch: None,
            kind: d.kind,
            vanishing: d.vanishing,
            lines: Vec::new(),
            marks: Vec::new(),
            freehand: Vec::new(),
            corners: Vec::new(),
            picture_plane: d.picture_plane,
            scale: d.scale,
            true_corner: d.true_corner,
            constructed: Vec::new(),
        };
        let Some(now) = self.list.get(rank) else {
            return out;
        };
        let finish = now.part == Part::Finish;
        for s in self.list.iter().take(rank) {
            let stays = |l: Layer| keep || lasts(l) && !(finish && l.group().is_construction());
            out.lines.extend(s.lines.iter().filter(|l| stays(l.layer)));
            out.marks
                .extend(s.marks.iter().filter(|m| stays(m.layer)).cloned());
        }
        // Lines start one after the other and each takes a third of the time.
        const EACH: f64 = 0.3;
        let count = now.lines.len().max(1) as f64;
        for (i, l) in now.lines.iter().enumerate() {
            let start = i as f64 / count * (1.0 - EACH);
            let grown = ((done - start) / EACH).clamp(0.0, 1.0);
            if grown > 0.0 {
                let b: Point2 = if grown < 1.0 { l.a.lerp(l.b, grown) } else { l.b };
                out.lines.push(Line { b, ..*l });
            }
        }
        out.marks.extend(now.marks.iter().filter(|_| done > 0.5).cloned());
        out.sketch = d
            .sketch
            .filter(|_| out.lines.iter().any(|l| l.layer.is_of_sketch()));
        if finish && done >= 1.0 {
            out.freehand.clone_from(&self.drawing.freehand);
        }
        out
    }
}
