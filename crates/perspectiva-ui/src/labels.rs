//! Names shown to people.

use perspectiva_construction::{Layer, Level};
use perspectiva_export::{Fit, Paper};
use perspectiva_project::{OpeningKind, Shape, Template};
use perspectiva_projection::PerspectiveKind;

pub const WALLS: [&str; 4] = ["Est", "Nord", "Ouest", "Sud"];

pub fn template(t: Template) -> &'static str {
    match t {
        Template::Cube => "Cube",
        Template::SimpleRoom => "Pièce simple",
        Template::FurnishedRoom => "Pièce meublée",
    }
}

pub fn kind(k: PerspectiveKind) -> &'static str {
    match k {
        PerspectiveKind::OnePoint => "Perspective à 1 point de fuite",
        PerspectiveKind::TwoPoint => "Perspective à 2 points de fuite",
        PerspectiveKind::ThreePoint => "Perspective à 3 points de fuite",
    }
}

pub fn level(l: Level) -> &'static str {
    match l {
        Level::Simplified => "Simplifié",
        Level::Intermediate => "Intermédiaire",
        Level::Complete => "Complet",
    }
}

pub fn layer(l: Layer) -> &'static str {
    match l {
        Layer::FloorGrid => "Quadrillage du sol",
        Layer::WallGrid => "Quadrillage des murs",
        Layer::ProjectionGuides => "Diagonales et points de distance",
        Layer::VanishingLines => "Fuyantes",
        Layer::VerticalGuides => "Repères verticaux",
        Layer::GroundLine => "Ligne de terre (LT)",
        Layer::Horizon => "Ligne d'horizon (LH)",
        Layer::Hidden => "Arêtes cachées",
        Layer::SecondaryContours => "Contours secondaires",
        Layer::Section => "Coupe",
        Layer::PrimaryContours => "Contours principaux",
        Layer::Axes => "Axes",
        Layer::VanishingPoints => "Points de fuite (PF)",
    }
}

pub fn paper(p: Paper) -> &'static str {
    match p {
        Paper::A4Portrait => "A4 portrait",
        Paper::A4Landscape => "A4 paysage",
        Paper::A3Portrait => "A3 portrait",
        Paper::A3Landscape => "A3 paysage",
        Paper::Custom { .. } => "Personnalisé",
    }
}

pub fn fit(f: Fit) -> &'static str {
    match f {
        Fit::Frame => "Le cadre",
        Fit::Construction => "Toute la construction",
    }
}

pub fn shape(s: Shape) -> &'static str {
    match s {
        Shape::Block => "Bloc",
        Shape::Cylinder => "Cylindre",
        Shape::Table => "Table",
        Shape::Chair => "Chaise",
        Shape::Sofa => "Canapé",
        Shape::Bed => "Lit",
        Shape::Shelf => "Étagère",
    }
}

pub fn opening(k: OpeningKind) -> &'static str {
    match k {
        OpeningKind::Door => "Porte",
        OpeningKind::Window => "Fenêtre",
    }
}
