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
        Group::Measures => "Mesures et quadrillages",
        Group::Plan => "Construction depuis le plan",
        Group::Shapes => "Cercles et diagonales",
        Group::Annotations => "Cotes, textes et retouches",
    }
}

/// The name of a kind of line, and what it is for.
#[rustfmt::skip]
fn told(l: Layer) -> (&'static str, &'static str) {
    match l {
        Layer::PrimaryContours => ("Contours principaux", "Silhouettes et rencontres des murs, du sol et du plafond"),
        Layer::SecondaryContours => ("Contours secondaires", "Les plis à l'intérieur de chaque objet"),
        Layer::Section => ("Coupe", "Là où le plan de coupe traverse la maquette"),
        Layer::Hidden => ("Arêtes cachées", "Ce qui est derrière autre chose, en tirets"),
        Layer::Circles => ("Cercles tracés", "Vos cercles posés sur la maquette, comme on les voit"),
        Layer::Shade => ("Ombre propre", "Hachures des faces tournées à l'opposé de la lumière"),
        Layer::CastShadow => ("Ombre portée", "Hachures des ombres sur les faces éclairées"),
        Layer::ShadowOutlines => ("Contours des ombres", "Le bord exact des ombres portées"),
        Layer::LightRays => ("Rayons lumineux", "Du point à son ombre, avec le point de fuite des rayons et son pied"),
        Layer::Horizon => ("Ligne d'horizon (LH)", "À la hauteur de l'œil : les horizontales y fuient"),
        Layer::VanishingPoints => ("Points de fuite (PF)", "PF1, PF2 et PF3 : là où se rejoignent les parallèles"),
        Layer::GroundLine => ("Ligne de terre (LT)", "Où le tableau coupe le sol ; un trait par mètre, à l'échelle vraie"),
        Layer::PrincipalLines => ("Point principal (P)", "Là où le regard perce le tableau, et la verticale qui y passe"),
        Layer::VerticalGuides => ("Repères verticaux", "Les angles du volume prolongés sur toute la hauteur"),
        Layer::Axes => ("Axes", "Largeur, profondeur et hauteur depuis un angle"),
        Layer::VisionCone => ("Cercle de vision", "60° autour du regard : au-delà, les formes se déforment"),
        Layer::VanishingLines => ("Fuyantes du volume", "Les arêtes de la pièce prolongées jusqu'à leur point de fuite"),
        Layer::ObjectVanishing => ("Fuyantes des objets", "Les arêtes de niveau de chaque objet prolongées jusqu'à leur point de fuite"),
        Layer::Slopes => ("Plans inclinés", "Toits, escaliers, rampes : points de fuite aériens (PFA) et terrestres (PFT)"),
        Layer::FloorGrid => ("Quadrillage du sol", "À la maille choisie"),
        Layer::WallGrid => ("Quadrillage des murs", "Sur les murs que l'on voit"),
        Layer::CeilingGrid => ("Quadrillage du plafond", "À la maille choisie"),
        Layer::ProjectionGuides => ("Points de distance (D)", "Les diagonales à 45° du sol, qui reportent les profondeurs"),
        Layer::Measuring => ("Points de mesure (M)", "Ils reportent une longueur de la ligne de terre sur une fuyante"),
        Layer::HeightScale => ("Échelle des hauteurs", "Les hauteurs vraies, lues sur l'arête du tableau"),
        Layer::Station => ("Œil rabattu", "L'observateur couché dans le dessin, et son angle droit vers les points de fuite"),
        Layer::PlanView => ("Plan au-dessus", "Le plan posé sur le tableau, avec l'œil"),
        Layer::SightLines => ("Rayons visuels", "De l'œil à chaque angle du plan, puis descendus dans le dessin"),
        Layer::FaceDiagonals => ("Diagonales et milieux", "Elles donnent le milieu de chaque face"),
        Layer::CircleGuides => ("Cercles en perspective", "Le carré, ses diagonales et les huit points de chaque cercle"),
        Layer::Dimensions => ("Cotes", "Les longueurs mesurées dans l'espace"),
        Layer::Notes => ("Textes", "Ce qui est écrit sur le dessin"),
        Layer::Retouch => ("Retouches", "Les traits tracés à la main"),
    }
}

pub fn layer(l: Layer) -> &'static str {
    told(l).0
}

pub fn about(l: Layer) -> &'static str {
    told(l).1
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
        ProjectError::Missing(path) => format!("le fichier n'est plus là : {path}"),
        ProjectError::Newer { .. } => "ce projet vient d'une version plus récente de PERSPECTIVA".into(),
        ProjectError::Format(_) | ProjectError::Archive(_) => "ce n'est pas un projet PERSPECTIVA".into(),
        _ => e.to_string(),
    }
}
