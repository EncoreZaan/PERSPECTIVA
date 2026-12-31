use crate::{Document, ProjectError};
use perspectiva_construction::{Cells, Drawing, Layer, Mark, metres};
use perspectiva_export::Sheet;
use perspectiva_geometry::Point2;
use perspectiva_projection::Projector;
use schemars::JsonSchema;
use serde::Serialize;

/// A step to draw the perspective by hand, with the measurements to carry over.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Step {
    pub title: String,
    pub text: String,
}

/// One decimal, never "-0.0".
pub fn tenths(v: f64) -> String {
    format!("{:.1}", (v * 10.0).round() / 10.0 + 0.0)
}

impl Document {
    /// How to redraw the view by hand on the chosen paper. Every measurement, in millimetres from
    /// the lower left corner of the frame, is read from the drawing.
    pub fn steps(&self) -> Result<Vec<Step>, ProjectError> {
        self.steps_of(&self.drawing()?)
    }

    /// [`Document::steps`], from what [`Document::drawing`] gave.
    pub fn steps_of(&self, drawing: &Drawing) -> Result<Vec<Step>, ProjectError> {
        let projector = Projector::new(&self.camera())?;
        let sheet = Sheet::lay_out(drawing, &self.sheet_options(150.0))?;
        let volume = self.subject(&self.world()).0;
        let k = sheet.scale;
        let on_paper = |p: Point2| (p - drawing.window.min) * k;
        let place = |p: Point2| {
            let q = on_paper(p);
            let outside = if drawing.window.contains(p) {
                ""
            } else {
                ", hors du cadre"
            };
            format!("x = {} mm, y = {} mm{outside}", tenths(q.x), tenths(q.y))
        };
        let cells = Cells::of(volume.size, self.side);
        let mut steps = Vec::new();
        let mut step = |title: &str, text: String| {
            steps.push(Step {
                title: title.into(),
                text,
            })
        };

        if self.shows(Layer::Sketch) {
            step(
                "Croquis de plan",
                format!(
                    "Dans le coin de la feuille, dessiner le plan en petit : {} × {}, découpé en carrés de {}, avec leurs diagonales. Y placer l'observateur (O) et son regard, nommer ce qui s'y trouve, et mettre à côté les hauteurs du mur regardé, en centimètres.",
                    metres(volume.size.x),
                    metres(volume.size.y),
                    metres(cells.side)
                ),
            );
        }
        let size = sheet.frame.size();
        step(
            "Cadre",
            format!(
                "Tracer un cadre de {:.1} × {:.1} mm. Les cotes suivantes partent de son coin inférieur gauche, x vers la droite et y vers le haut.",
                size.x, size.y
            ),
        );
        if let Some(h) = projector.horizon() {
            step(
                "Ligne d'horizon (LH)",
                format!(
                    "Tracer une horizontale à y = {:.1} mm : c'est la hauteur de l'œil, {:.2} m au-dessus du sol.",
                    on_paper(h.point).y,
                    self.observer.eye_height
                ),
            );
        }
        let points: Vec<_> = drawing
            .marks
            .iter()
            .filter(|m| m.layer == Layer::VanishingPoints)
            .collect();
        if !points.is_empty() {
            let list: Vec<String> = points
                .iter()
                .map(|m| format!("{} : {}", m.label, place(m.at)))
                .collect();
            step("Points de fuite", format!("Placer {}.", list.join(" ; ")));
        }
        let ground = drawing.layer(Layer::GroundLine).next();
        if let Some(l) = ground {
            step(
                "Ligne de terre (LT)",
                format!(
                    "Tracer une horizontale à y = {:.1} mm et la graduer tous les {:.1} mm. Sur le plan du tableau, à {:.2} m de l'œil, 1 m mesure {:.1} mm.",
                    on_paper(l.a).y,
                    drawing.scale * k,
                    drawing.picture_plane,
                    drawing.scale * k
                ),
            );
        }
        // The uprights standing on the picture plane, where heights are true.
        let true_uprights: Vec<String> = volume
            .edges_along(2)
            .into_iter()
            .filter(|[foot, _]| (projector.depth(*foot) - drawing.picture_plane).abs() < 1e-6)
            .filter_map(|[foot, head]| Some([projector.project(foot)?, projector.project(head)?]))
            .map(|[foot, head]| format!("de ({}) à ({})", place(foot), place(head)))
            .collect();
        if ground.is_some() && !true_uprights.is_empty() {
            let measure = if self.observer.pitch == 0.0 {
                format!(
                    " ; sa hauteur est de {:.1} mm pour {:.2} m",
                    volume.size.z * drawing.scale * k,
                    volume.size.z
                )
            } else {
                String::new()
            };
            step(
                "Verticales en vraie grandeur",
                format!(
                    "Tracer l'arête du volume située sur le tableau : {}{measure}.",
                    true_uprights.join(" ; ")
                ),
            );
        }
        if !points.is_empty() {
            let names: Vec<&str> = points.iter().map(|m| m.label.as_str()).collect();
            step(
                "Fuyantes",
                format!(
                    "Relier les extrémités de ces arêtes à {} et prolonger les droites vers l'observateur : elles donnent les arêtes du sol et du plafond.",
                    names.join(", ")
                ),
            );
        }
        // Of the diagonals: at 45° when a wall is faced, in the middle when a corner is.
        let of_diagonals = |m: &&Mark| match (m.layer, drawing.mark("PF")) {
            (Layer::ProjectionGuides, _) => true,
            (Layer::VanishingPoints, Some(_)) => m.label == "PF",
            (Layer::VanishingPoints, None) => m.label.starts_with("45"),
            _ => false,
        };
        let distance: Vec<String> = drawing
            .marks
            .iter()
            .filter(of_diagonals)
            .map(|m| format!("{} : {}", m.label, place(m.at)))
            .collect();
        let drawn = |l: Layer| !distance.is_empty() && drawing.layer(l).next().is_some();
        if drawn(Layer::ProjectionGuides) {
            step(
                "Profondeurs",
                format!(
                    "Placer {}. Toute diagonale à 45° du sol y conduit : elle coupe les fuyantes aux profondeurs égales aux largeurs reportées. En déduire le quadrillage de {:.2} m.",
                    distance.join(" ; "),
                    self.grid
                ),
            );
        }
        let named = |layer: Layer| -> Vec<String> {
            let marks = drawing.marks.iter().filter(|m| m.layer == layer && m.cross());
            marks.map(|m| format!("{} : {}", m.label, place(m.at))).collect()
        };
        if drawn(Layer::SquareDiagonals) {
            step(
                "Carrés et diagonales",
                format!(
                    "Le sol est découpé en {} × {} carrés de {} de côté{}. Placer {}. Les diagonales des carrés y conduisent : elles coupent les fuyantes à la profondeur de chaque rang.",
                    cells.across,
                    cells.deep,
                    metres(cells.side),
                    if cells.whole(volume.size) {
                        ""
                    } else {
                        ", la dernière rangée étant coupée par le mur"
                    },
                    distance.join(" ; ")
                ),
            );
        }
        let measuring = named(Layer::Measuring);
        if !measuring.is_empty() {
            step(
                "Points de mesure",
                format!(
                    "Placer {}. Une longueur reportée sur LT depuis l'arête en vraie grandeur, puis jointe à son point de mesure, coupe la fuyante à sa profondeur exacte.",
                    measuring.join(" ; ")
                ),
            );
        }
        let slopes = named(Layer::Slopes);
        if !slopes.is_empty() {
            step(
                "Plans inclinés",
                format!(
                    "Placer {}. Les lignes de pente y conduisent : PFA pour celles qui montent en s'éloignant, PFT pour celles qui descendent. Chacun est à l'aplomb du point de fuite de la même direction prise à l'horizontale.",
                    slopes.join(" ; ")
                ),
            );
        }
        let light = named(Layer::LightRays);
        if !light.is_empty() {
            step(
                "Ombres",
                format!(
                    "Placer {}. L'ombre d'un point est à la rencontre du rayon qui passe par S et de la trace au sol qui passe par S'.",
                    light.join(" ; ")
                ),
            );
        }
        if !self.model.openings.is_empty() || !self.model.items.is_empty() {
            step(
                "Ouvertures et mobilier",
                "Reporter les emprises sur le quadrillage, élever les hauteurs depuis le tableau, puis joindre aux points de fuite.".into(),
            );
        }
        step("Mise au net", "Repasser les arêtes vues en trait fort, les arêtes cachées en tirets, et alléger la construction.".into());
        Ok(steps)
    }
}
