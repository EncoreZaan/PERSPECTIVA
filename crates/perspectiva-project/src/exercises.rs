//! Exercises made from the view drawn: a sheet with what is given, and its answer at the same scale.

use crate::boards::{placing, raising};
use crate::{Document, ProjectError, object_name};
use perspectiva_construction::{Drawing, Layer, Setting, metres};
use perspectiva_export::{Fit, Panel, Sheet, SheetOptions, boards, export_sheets};
use perspectiva_scene::{Category, Scene};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What is to be found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExerciseKind {
    /// The vanishing points and the horizon, from the finished drawing.
    VanishingPoints,
    /// The folded eye and the measuring points, then the size of the room. For a level view at an angle.
    Measuring,
    /// An object, set up in the empty room from its measures.
    Placing,
}

/// An exercise and its answer.
#[derive(Clone, Debug)]
pub struct Exercise {
    pub title: String,
    /// In French, for students.
    pub question: String,
    pub answer: String,
    /// What is given, then what was to be found.
    pub sheets: Vec<Sheet>,
}

/// Paper wider than this many pictures would leave them too small to be drawn on.
const MOST_PICTURES: f64 = 5.0;

const CONTOURS: [Layer; 3] = [Layer::PrimaryContours, Layer::SecondaryContours, Layer::Section];
const GIVEN: [Layer; 2] = [Layer::Horizon, Layer::VanishingPoints];

/// Leaves the measuring points without how they were found.
fn strip(drawing: &mut Drawing) {
    drawing.lines.retain(|l| l.layer != Layer::Measuring);
}

impl Document {
    /// Objects of the view that can be put in place as an exercise: identifier and name.
    pub fn placeable(&self, scene: &Scene, drawing: &Drawing) -> Vec<(String, String)> {
        if drawing.true_corner.is_none() {
            return Vec::new();
        }
        let ranks = drawing.constructed.iter();
        let all = ranks.filter_map(|i| scene.objects.get(*i));
        all.map(|o| (o.id.clone(), object_name(o))).collect()
    }

    /// Makes an exercise of the view drawn. `object` is the one to set up, the first piece of
    /// furniture of [`Document::placeable`] when left out. Refused when the view does not lend itself to it.
    pub fn exercise(&self, kind: ExerciseKind, object: Option<&str>) -> Result<Exercise, ProjectError> {
        let mut whole = self.clone();
        // Light, cuts by objects and the sketch would tell the answer or hide what is given.
        (whole.light, whole.constructed, whole.sketch) = (None, None, false);
        let world = whole.world();
        let scene = whole.scene_of(world.clone());
        let mut drawing = whole.plain_drawing_of(world)?;
        let points: Vec<&str> = drawing
            .marks
            .iter()
            .filter(|m| m.layer == Layer::VanishingPoints)
            .map(|m| m.label.as_str())
            .collect();
        let listed = points.join(", ");
        let level = !points.contains(&"PF3");
        let height = scene.volume.size.z;
        let eye = whole.observer.eye_height + whole.observer.floor - scene.volume.floor_z();

        let (title, question, answer, given, found): (_, _, _, Vec<Layer>, Vec<Layer>) = match kind {
            ExerciseKind::VanishingPoints => {
                let above = if level && scene.interior && eye > 0.0 && eye < height {
                    format!(
                        " La pièce a {} sous plafond : à quelle hauteur est l'œil ?",
                        metres(height)
                    )
                } else {
                    String::new()
                };
                let read = if above.is_empty() {
                    String::new()
                } else {
                    format!(
                        " L'horizon coupe chaque angle de la pièce aux {:.0} centièmes de sa hauteur : l'œil est à {} du sol.",
                        eye / height * 100.0,
                        metres(eye)
                    )
                };
                (
                    "Retrouver l'horizon et les points de fuite".to_owned(),
                    format!(
                        "Prolonger les arêtes parallèles entre elles dans la réalité jusqu'à ce qu'elles se rejoignent, puis tracer la ligne d'horizon. Combien de points de fuite y a-t-il ?{above}"
                    ),
                    format!(
                        "{} : {listed}.{read}",
                        match points.len() {
                            1 => "Un point de fuite".to_owned(),
                            n => format!("{n} points de fuite"),
                        }
                    ),
                    CONTOURS.to_vec(),
                    [&GIVEN[..], &[Layer::VanishingLines]].concat(),
                )
            }
            ExerciseKind::Measuring => {
                if !level || points.len() != 2 || drawing.true_corner.is_none() {
                    return Err(ProjectError::NoExercise);
                }
                let [w, d, _] = scene.volume.size.to_array().map(metres);
                (
                    "Mesurer la pièce sur le dessin".to_owned(),
                    format!(
                        "L'arête marquée en vraie grandeur mesure {}. Tracer la ligne de terre par son pied et la graduer à la même échelle. Trouver l'œil rabattu, à l'aplomb de P, sur le demi-cercle de diamètre PF1–PF2, puis les points de mesure M1 et M2 au compas. Combien mesurent les deux côtés du sol ?",
                        metres(height)
                    ),
                    format!(
                        "M1 est sur LH, aussi loin de son point de fuite que l'œil rabattu, et M2 de même. Les deux côtés du sol mesurent {w} et {d}."
                    ),
                    [
                        &CONTOURS[..],
                        &GIVEN,
                        &[Layer::PrincipalLines, Layer::HeightScale],
                    ]
                    .concat(),
                    vec![Layer::GroundLine, Layer::Station, Layer::Measuring],
                )
            }
            ExerciseKind::Placing => {
                let known = whole.placeable(&scene, &drawing);
                let id = match object {
                    Some(id) => id.to_owned(),
                    None => {
                        let furniture = |k: &&(String, String)| {
                            let mut all = scene.objects.iter();
                            all.any(|o| o.id == k.0 && o.category == Category::Furniture)
                        };
                        let first = known.iter().find(furniture).or(known.first());
                        first.ok_or(ProjectError::NoExercise)?.0.clone()
                    }
                };
                let rank = scene.objects.iter().position(|o| o.id == id);
                let rank = rank.ok_or_else(|| ProjectError::UnknownObject(id.clone()))?;
                let set = drawing
                    .true_corner
                    .filter(|_| drawing.constructed.contains(&rank));
                let set = set.and_then(|c| Setting::of(&scene, rank, c));
                let set = set.ok_or(ProjectError::NoExercise)?;
                let name = scene.objects.get(rank).map(object_name).unwrap_or_default();
                let mut own = whole.clone();
                own.constructed = Some([id.clone()].into());
                drawing = own.plain_drawing_of(own.world())?;
                strip(&mut drawing);
                whole.hidden.insert(id);
                let [w, d, h] = set.size.map(metres);
                (
                    format!("Mettre en place : {name}"),
                    format!(
                        "La pièce est donnée sans cet objet. Construire la boîte où il tient, {w} × {d}, haute de {h}. {}",
                        placing(&set, &name)
                    ),
                    raising(&set),
                    [
                        &CONTOURS[..],
                        &GIVEN,
                        &[Layer::GroundLine, Layer::HeightScale, Layer::Measuring],
                    ]
                    .concat(),
                    vec![
                        Layer::ObjectMeasures,
                        Layer::ObjectFootprints,
                        Layer::ObjectHeights,
                        Layer::ObjectBoxes,
                    ],
                )
            }
        };

        // Both sheets show the same part of the drawing, so that one can be laid over the other.
        let all: Vec<Layer> = given.iter().chain(&found).copied().collect();
        let on_marks = drawing.marks.iter().filter(|m| all.contains(&m.layer));
        let mut area = on_marks.fold(drawing.window, |r, m| r.including(m.at));
        if kind != ExerciseKind::VanishingPoints {
            let near =
                |l: &&perspectiva_construction::Line| l.layer != Layer::Horizon && all.contains(&l.layer);
            area = drawing
                .lines
                .iter()
                .filter(near)
                .fold(area, |r, l| r.including(l.a).including(l.b));
        }
        let area = area.grown(drawing.window.size().x * 0.03);
        if (area.size() / drawing.window.size()).max_element() > MOST_PICTURES {
            return Err(ProjectError::NoExercise);
        }

        let mut blank = if kind == ExerciseKind::Placing {
            whole.plain_drawing_of(whole.world())?
        } else {
            drawing.clone()
        };
        if kind == ExerciseKind::Placing {
            strip(&mut blank);
        }
        let panel = |mut drawing: Drawing, layers: &[Layer], what: &str, text: &str| {
            drawing.lines.retain(|l| layers.contains(&l.layer));
            drawing.marks.retain(|m| layers.contains(&m.layer));
            Panel {
                drawing,
                fit: Fit::Construction,
                area: Some(area),
                title: format!("{title} – {what}"),
                text: text.into(),
            }
        };
        // One is not told the marks of the ground line before it is drawn.
        if kind == ExerciseKind::Measuring {
            blank
                .marks
                .retain(|m| m.layer != Layer::HeightScale || m.label.ends_with('m'));
        }
        let panels = [
            panel(blank, &given, "Énoncé", &question),
            panel(drawing, &all, "Corrigé", &answer),
        ];
        let name = self.views.iter().find(|v| v.id == self.view);
        let name = name.map(|v| v.name.as_str()).unwrap_or_default();
        let options = SheetOptions {
            layers: all.iter().map(|l| (*l, self.style(*l))).collect(),
            ..self.sheet_options(150.0)
        };
        let sheets = boards(&panels, 1, &format!("{} – {name}", self.name), &options)?;
        Ok(Exercise {
            title,
            question,
            answer,
            sheets,
        })
    }

    /// The question and its answer as a PDF of two pages.
    pub fn export_exercise(&self, kind: ExerciseKind, object: Option<&str>) -> Result<Vec<u8>, ProjectError> {
        Ok(export_sheets(&self.exercise(kind, object)?.sheets))
    }
}
