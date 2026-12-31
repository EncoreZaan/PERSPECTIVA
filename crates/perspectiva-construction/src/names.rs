//! Names of the kinds of lines, as people read them: in the interface, and in the lists of styles of
//! the programs a drawing is sent to.

use crate::Layer;

impl Layer {
    pub fn name(self) -> &'static str {
        told(self).0
    }

    /// What it is for.
    pub fn about(self) -> &'static str {
        told(self).1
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
        Layer::VanishingPoints => ("Points de fuite (PF)", "PF1, PF2 et PF3, là où se rejoignent les parallèles ; 45G et 45D, à gauche et à droite, pour les droites à 45°"),
        Layer::GroundLine => ("Ligne de terre (LT)", "Où le tableau coupe le sol ; un trait par mètre, à l'échelle vraie"),
        Layer::PrincipalLines => ("Point principal (P)", "Là où le regard perce le tableau, et la verticale qui y passe"),
        Layer::VerticalGuides => ("Repères verticaux", "Les angles du volume prolongés sur toute la hauteur"),
        Layer::Axes => ("Axes", "Largeur, profondeur et hauteur depuis un angle"),
        Layer::VisionCone => ("Cercle de vision", "60° autour du regard : au-delà, les formes se déforment"),
        Layer::VanishingLines => ("Fuyantes du volume", "Les arêtes de la pièce prolongées jusqu'à leur point de fuite"),
        Layer::ObjectVanishing => ("Fuyantes des objets", "Chaque arête de chaque objet, vue ou cachée, prolongée jusqu'à son point de fuite"),
        Layer::ObjectBoxes => ("Boîtes des objets", "La boîte dans laquelle on dessine chaque objet"),
        Layer::ObjectFootprints => ("Empreintes au sol", "Le plan de chaque objet posé au sol, et les verticales qui le montent à sa place"),
        Layer::ObjectHeights => ("Hauteurs reportées", "Chaque hauteur, lue sur l'arête à l'échelle vraie puis amenée à l'objet le long des murs"),
        Layer::ObjectMeasures => ("Mise en place au sol", "La place de chaque angle : mesurée sur la ligne de terre, puis conduite vers M1 et M2"),
        Layer::ObjectDiagonals => ("Diagonales des boîtes", "Elles donnent le milieu de chaque face des boîtes"),
        Layer::Slopes => ("Plans inclinés", "Toits, escaliers, rampes : points de fuite aériens (PFA) et terrestres (PFT)"),
        Layer::FloorGrid => ("Quadrillage du sol", "À la maille choisie"),
        Layer::WallGrid => ("Quadrillage des murs", "Sur les murs que l'on voit"),
        Layer::CeilingGrid => ("Quadrillage du plafond", "À la maille choisie"),
        Layer::ProjectionGuides => ("Points de distance (D)", "Les diagonales à 45° du sol, qui reportent les profondeurs. De face, ce sont 45G et 45D"),
        Layer::Measuring => ("Points de mesure (M)", "Ils reportent une longueur de la ligne de terre sur une fuyante"),
        Layer::HeightScale => ("Échelle des hauteurs", "Les hauteurs vraies, lues sur l'arête du tableau"),
        Layer::Station => ("Œil rabattu", "L'observateur couché dans le dessin, et son angle droit vers les points de fuite"),
        Layer::Sketch => ("Croquis de plan", "Le petit plan dans le coin de la feuille, avec l'observateur, et les hauteurs à côté"),
        Layer::SketchGuides => ("Carrés du croquis", "Les carrés et leurs diagonales, dans le petit plan et les hauteurs"),
        Layer::PlanView => ("Plan au-dessus", "Le plan posé sur le tableau, avec l'œil"),
        Layer::SightLines => ("Rayons visuels", "De l'œil à chaque angle du plan, puis descendus dans le dessin"),
        Layer::Squares => ("Carrés", "Le sol, le plafond et les murs découpés en carrés, menés jusqu'aux points de fuite"),
        Layer::SquareDiagonals => ("Diagonales des carrés", "Elles donnent les profondeurs, et fuient vers 45G et 45D quand la vue est de face, vers PF au centre quand elle est à 45°"),
        Layer::FaceDiagonals => ("Diagonales et milieux", "Elles donnent le milieu de chaque face"),
        Layer::CircleGuides => ("Cercles en perspective", "Le carré, ses diagonales et les huit points de chaque cercle"),
        Layer::Dimensions => ("Cotes", "Les longueurs mesurées dans l'espace"),
        Layer::Notes => ("Textes", "Ce qui est écrit sur le dessin"),
        Layer::Retouch => ("Retouches", "Les traits tracés à la main"),
    }
}
