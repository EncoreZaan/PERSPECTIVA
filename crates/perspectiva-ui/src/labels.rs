//! Names shown to people.

use perspectiva_construction::{Layer, Level};
use perspectiva_export::{Fit, Paper};
use perspectiva_import::ImportError;
use perspectiva_project::{BIMCRAFT_EXTENSIONS, OpeningKind, ProjectError, Shape, Template};
use perspectiva_projection::PerspectiveKind;
use perspectiva_scene::{Category, Object};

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

/// Files that can be opened: models, and projects too if `projects`.
pub fn openable(projects: bool) -> Vec<&'static str> {
    let mut all = BIMCRAFT_EXTENSIONS.to_vec();
    all.push("glb");
    if cfg!(not(target_arch = "wasm32")) {
        all.extend(["ifc", "rvt"]);
    }
    if projects {
        all.extend(["perspectiva", "json"]);
    }
    all
}

/// A storey by its place among the others: the ground floor is the one nearest to height zero.
pub fn floor(floors: &[f64], z: f64) -> String {
    let nearest = |z: f64| {
        (0i32..)
            .zip(floors)
            .min_by(|a, b| (a.1 - z).abs().total_cmp(&(b.1 - z).abs()))
            .map_or(0, |f| f.0)
    };
    // A floor a hair under zero is at zero.
    let z = (z * 100.0).round() / 100.0 + 0.0;
    let height = format!("{z:+.2}").replace('.', ",");
    match nearest(z) - nearest(0.0) {
        0 => format!("Rez-de-chaussée ({height})"),
        n if n > 0 => format!("Étage {n} ({height})"),
        n => format!("Sous-sol {} ({height})", -n),
    }
}

pub fn category(c: Category) -> &'static str {
    match c {
        Category::Wall => "Murs",
        Category::Floor => "Sols",
        Category::Ceiling => "Plafonds",
        Category::Roof => "Toitures",
        Category::Column => "Poteaux et poutres",
        Category::Stairs => "Escaliers et garde-corps",
        Category::Site => "Terrain",
        Category::Door => "Portes",
        Category::Window => "Fenêtres",
        Category::Furniture => "Mobilier",
        Category::Fixture => "Équipements",
        Category::Unclassified => "Objets",
    }
}

/// Its name, or what it is when it is only numbered.
pub fn object(o: &Object) -> String {
    if o.name.chars().all(|c| c.is_ascii_digit()) {
        format!("{} {}", category(o.category), o.name)
    } else {
        o.name.clone()
    }
}

/// What went wrong, in French when it can happen to anyone.
pub fn problem(e: &ProjectError) -> String {
    match e {
        ProjectError::Import(ImportError::Empty) => "la maquette ne contient aucune surface".into(),
        ProjectError::Import(ImportError::TooLarge) => {
            "la maquette est trop lourde ; n'exportez que la partie à dessiner".into()
        }
        ProjectError::Import(ImportError::External) => {
            "la maquette renvoie à d'autres fichiers ; exportez-la en un seul fichier .glb".into()
        }
        ProjectError::Import(ImportError::Extension(_)) => {
            "la maquette est compressée ; exportez-la sans compression".into()
        }
        ProjectError::Newer { .. } => "ce projet vient d'une version plus récente de PERSPECTIVA".into(),
        ProjectError::Format(_) | ProjectError::Archive(_) => "ce n'est pas un projet PERSPECTIVA".into(),
        _ => e.to_string(),
    }
}
