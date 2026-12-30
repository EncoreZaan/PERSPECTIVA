//! Names shown to people.

use perspectiva_construction::{Group, Layer, Level, Palette};
use perspectiva_export::{Fit, Paper};
use perspectiva_import::ImportError;
use perspectiva_project::{BIMCRAFT_EXTENSIONS, OpeningKind, ProjectError, READ_EXTENSIONS, Shape, Template};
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

pub fn palette(p: Palette) -> &'static str {
    match p {
        Palette::Colour => "En couleurs",
        Palette::Graphite => "Crayon noir",
    }
}

pub fn group(g: Group) -> &'static str {
    match g {
        Group::Drawing => "Le dessin",
        Group::Shadows => "Ombres",
        Group::References => "Repères",
        Group::Vanishing => "Fuyantes",
        Group::Objects => "Construction des objets",
        Group::Measures => "Mesures et quadrillages",
        Group::Plan => "Construction depuis le plan",
        Group::Shapes => "Cercles et diagonales",
        Group::Annotations => "Cotes, textes et retouches",
    }
}

pub fn layer(l: Layer) -> &'static str {
    l.name()
}

pub fn about(l: Layer) -> &'static str {
    l.about()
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
    let mut all = READ_EXTENSIONS.to_vec();
    // The BIMCraft of a computer reads these two; its engine for browsers does not.
    let here = |e: &&str| cfg!(not(target_arch = "wasm32")) || !["ifc", "rvt"].contains(e);
    all.extend(BIMCRAFT_EXTENSIONS.into_iter().filter(here));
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
#[cfg(not(target_arch = "wasm32"))]
fn link_problem(e: &perspectiva_project::LinkError) -> String {
    use perspectiva_project::LinkError;
    match e {
        LinkError::NoWindow => {
            "BIMCraft ne répond pas : ouvrez-le, et cochez File > Settings > Agents > Listen".into()
        }
        LinkError::Closed => "BIMCraft s'est fermé".into(),
        LinkError::ReadOnly => {
            "BIMCraft ne laisse que lire : cochez File > Settings > Agents > Allow agents to edit".into()
        }
        LinkError::Refused(program, why) => format!("{program} refuse : {why}"),
        LinkError::Unclear(program, why) => format!("la réponse de {program} ne se comprend pas ({why})"),
        LinkError::NoSketchcraft => {
            "SketchCraft n'est pas sur cet ordinateur, ou n'a encore rien ouvert".into()
        }
        LinkError::TooManyLines(n, most) => {
            format!(
                "le dessin a {n} traits, et une feuille en prend {most} : masquez des tracés ou des objets"
            )
        }
        LinkError::File(e) => e.to_string(),
    }
}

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
        ProjectError::Import(ImportError::Sketchup(why)) => {
            format!("ce fichier SketchUp ne se lit pas ({why}) ; enregistrez-le dans une version récente")
        }
        ProjectError::Import(ImportError::Sketchcraft(_)) => "ce n'est pas un fichier SketchCraft".into(),
        ProjectError::Import(ImportError::Unknown(e)) => format!("les fichiers .{e} ne se lisent pas ici"),
        ProjectError::Import(ImportError::NoBimcraft) => {
            "BIMCraft n'est pas installé sur cet ordinateur, et lui seul sait lire ses projets. Exportez plutôt la maquette en .glb depuis BIMCraft".into()
        }
        ProjectError::Import(ImportError::Bimcraft(said)) => format!("BIMCraft répond : {said}"),
        #[cfg(not(target_arch = "wasm32"))]
        ProjectError::Program(e) => link_problem(e),
        ProjectError::NotOpen(name) => {
            format!("{name} n'est pas ce qui est ouvert dans BIMCraft ou SketchCraft : ouvrez-le là-bas, puis ici par « Ouvrir en direct »")
        }
        ProjectError::Undrawable(name) => {
            format!("la caméra {name} ne se dessine pas : elle regarde trop vers le haut ou le bas, de trop haut, ou son angle est hors de 10 à 120°")
        }
        ProjectError::Missing(path) => format!("le fichier n'est plus là : {path}"),
        ProjectError::Newer { .. } => "ce projet vient d'une version plus récente de PERSPECTIVA".into(),
        ProjectError::Format(_) | ProjectError::Archive(_) => "ce n'est pas un projet PERSPECTIVA".into(),
        _ => e.to_string(),
    }
}

/// Why the project cannot be shown on a tablet.
#[cfg(not(target_arch = "wasm32"))]
pub fn not_shown(e: &perspectiva_share::ShareError) -> String {
    use perspectiva_share::ShareError;
    match e {
        ShareError::NoPage(_) | ShareError::Damaged(_) => {
            "La page pour iPad (ipad.zip) n'est pas à côté du programme : réinstallez PERSPECTIVA".into()
        }
        ShareError::NoNetwork => {
            "Cet ordinateur n'est sur aucun réseau : reliez-le au Wi-Fi de l'iPad".into()
        }
        e => format!("Le projet ne peut pas être montré : {e}"),
    }
}
