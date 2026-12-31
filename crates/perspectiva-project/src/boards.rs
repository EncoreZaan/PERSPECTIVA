//! How each view was made, told on paper: where the observer stands in plan and from the side, then
//! every stage and every object in order. The same stages are played in the window.

use crate::{Document, ProjectError, Step};
use perspectiva_construction::{
    Drawing, Layer, Line, Part, Setting, Stage, Stages, metres, setup_plan, setup_profile,
};
use perspectiva_export::{Fit, Panel, Sheet, SheetOptions, boards, export_sheets, picture_of};
use perspectiva_geometry::spread;
use perspectiva_scene::{Category, Object, Scene};

/// Pictures on a sheet, once the whole construction has had its own.
const EACH: usize = 4;

/// What it is, as one says it: `Murs`.
pub fn category_name(c: Category) -> &'static str {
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

fn singular(c: Category) -> &'static str {
    match c {
        Category::Wall => "Mur",
        Category::Floor => "Sol",
        Category::Ceiling => "Plafond",
        Category::Roof => "Toiture",
        Category::Column => "Poteau ou poutre",
        Category::Stairs => "Escalier",
        Category::Site => "Terrain",
        Category::Door => "Porte",
        Category::Window => "Fenêtre",
        Category::Furniture => "Meuble",
        Category::Fixture => "Équipement",
        Category::Unclassified => "Objet",
    }
}

/// Its name, or what it is when it is only numbered, as `12` or the `door 12` of a BIM model.
pub fn object_name(o: &Object) -> String {
    let (kind, number) = o.name.split_once(' ').unwrap_or(("", &o.name));
    let bare = kind.chars().all(|c| c.is_ascii_lowercase()) && number.chars().all(|c| c.is_ascii_digit());
    if bare {
        format!("{} {number}", singular(o.category))
    } else {
        o.name.clone()
    }
}

/// A view and the stages it is drawn in.
#[derive(Clone, Debug)]
pub struct Making {
    pub stages: Stages,
    /// What to do in each.
    pub steps: Vec<Step>,
    /// The scene as the view cuts it.
    pub scene: Scene,
}

impl Making {
    /// Whether a stage builds outside the picture, up to the vanishing points, and is to be shown so.
    pub fn is_wide(&self, s: &Stage) -> bool {
        let window = self.stages.drawing().window;
        let seen = |l: &Line| l.layer == Layer::Horizon && window.clip_segment([l.a, l.b]).is_some();
        match s.part {
            Part::Sketch | Part::Plan | Part::Points | Part::Measures => true,
            Part::Sight => !s.lines.iter().any(seen),
            _ => false,
        }
    }
}

fn list(lengths: &[f64]) -> String {
    let all: Vec<String> = lengths.iter().map(|l| metres(*l)).collect();
    match all.split_last() {
        Some((last, before)) if !before.is_empty() => format!("{} et {last}", before.join(", ")),
        _ => all.concat(),
    }
}

pub(crate) fn placing(s: &Setting, name: &str) -> String {
    let [x, y] = &s.lengths;
    let turned = if s.turned {
        " Il est tourné par rapport aux murs : chacun de ses quatre angles se place à part."
    } else {
        ""
    };
    format!(
        "Depuis l'arête en vraie grandeur, porter sur la ligne de terre {} le long d'un mur et {} le long de l'autre. Conduire ces points vers les points de mesure jusqu'au bord du sol, puis mener les parallèles aux murs : elles se croisent aux angles de l'empreinte ({name}).{turned}",
        list(x),
        list(y),
    )
}

pub(crate) fn raising(s: &Setting) -> String {
    let [w, d, h] = s.size.map(metres);
    let heights = if s.heights.is_empty() {
        String::new()
    } else {
        format!(
            "Lire sur l'arête en vraie grandeur : {}. Conduire ces hauteurs le long des murs jusqu'à l'aplomb de l'empreinte. ",
            list(&s.heights)
        )
    };
    format!(
        "{heights}Fermer la boîte de {w} × {d}, haute de {h}. Ses diagonales donnent le milieu de chaque face."
    )
}

/// Looking up or down, uprights vanish too.
fn tilted(drawing: &Drawing) -> bool {
    drawing.vanishing[2].finite().is_some()
}

/// How the walls stand before the observer.
enum Angle {
    Facing,
    /// By a corner, at 45° to both sides.
    Corner,
    Other,
}

fn angle_of(drawing: &Drawing) -> Angle {
    match (drawing.mark("45G"), drawing.mark("PF")) {
        (Some(_), Some(_)) => Angle::Corner,
        (Some(_), None) => Angle::Facing,
        _ => Angle::Other,
    }
}

/// What the points at 45° are here.
fn at_45(drawing: &Drawing) -> &'static str {
    match angle_of(drawing) {
        Angle::Facing => {
            " De l'œil, mener aussi une droite à 45° de chaque côté du regard : elles donnent 45G à gauche et 45D à droite, où fuiront les diagonales des carrés."
        }
        Angle::Corner => {
            " Les murs étant à 45° du regard, ce sont aussi 45G à gauche et 45D à droite ; les diagonales des carrés fuiront vers PF, au milieu."
        }
        Angle::Other => "",
    }
}

fn tell(d: &Document, stages: &Stages, scene: &Scene, s: &Stage) -> Step {
    let name = s
        .object
        .and_then(|i| scene.objects.get(i))
        .map(object_name)
        .unwrap_or_default();
    let own = s.marks.iter().any(|m| m.layer == Layer::ObjectVanishing);
    let drawing = stages.drawing();
    let tilted = tilted(drawing);
    let points = |flat: bool| {
        let marks = drawing.marks.iter().filter(|m| m.of_walls());
        let marks = marks.filter(|m| !(flat && m.label == "PF3"));
        let all: Vec<&str> = marks.map(|m| m.label.as_str()).collect();
        all.join(", ")
    };
    let room = scene.interior;
    let (title, text) = match s.part {
        Part::Sketch => (
            "Le croquis de plan".to_owned(),
            format!(
                "Dans le coin de la feuille, dessiner le plan en petit avec ses dimensions, le découper en carrés, y placer l'observateur et la direction de son regard, puis nommer ce qui s'y trouve. À côté, {} vu de face avec les hauteurs en centimètres.",
                if room { "le mur du fond" } else { "le côté regardé" }
            ),
        ),
        Part::Sight => (
            "L'œil et l'horizon".to_owned(),
            format!(
                "Tracer la ligne d'horizon (LH) à la hauteur de l'œil, {} au-dessus du sol, et marquer le point principal (P), là où le regard perce le tableau.{}",
                metres(d.observer.eye_height),
                if tilted {
                    " Le regard est penché : P n'est pas sur l'horizon."
                } else {
                    ""
                }
            ),
        ),
        Part::Plan => (
            "Le plan et les rayons visuels".to_owned(),
            format!(
                "Poser le plan au-dessus, le tableau (T) entre l'observateur (O) et le modèle. Joindre O à chaque angle : là où le rayon coupe le tableau, descendre une verticale{}",
                if tilted {
                    " jusqu'à l'horizon. De là, mener à PF3 : l'angle est sur cette ligne dans le dessin."
                } else {
                    ". L'angle est sur elle dans le dessin."
                }
            ),
        ),
        Part::Points => (
            "Les points de fuite".to_owned(),
            format!(
                "Rabattre l'œil sous l'horizon, à la distance du tableau. De là, mener les parallèles aux murs : elles coupent l'horizon en {}, où fuiront toutes les droites de ces directions.{}{}",
                points(true),
                at_45(drawing),
                if tilted {
                    " Le regard est penché : les verticales fuient aussi, vers PF3, à l'aplomb de P."
                } else {
                    ""
                }
            ),
        ),
        Part::Ground => (
            "La ligne de terre et les hauteurs vraies".to_owned(),
            format!(
                "Tracer la ligne de terre (LT), où le tableau coupe le sol, à {} de l'œil, et la graduer tous les mètres : c'est la seule où les longueurs se lisent. Élever l'arête qui touche le tableau : les hauteurs s'y lisent en vraie grandeur.",
                metres(drawing.picture_plane)
            ),
        ),
        Part::Measures => (
            "Les points de mesure et de distance".to_owned(),
            "Reporter sur l'horizon la distance de chaque point de fuite à l'œil rabattu : ce sont M1 et M2. Une longueur prise sur LT et conduite vers M se reporte à l'identique sur la fuyante. 45G et 45D, ou D1 et D2 quand la vue est d'un autre angle, servent aux diagonales à 45° des murs.".to_owned(),
        ),
        Part::Volume => (
            if room { "La pièce" } else { "Le volume" }.to_owned(),
            "Des extrémités de l'arête en vraie grandeur, mener les fuyantes : elles donnent les arêtes du sol et du haut. Les longueurs reportées par M1 et M2 les arrêtent, puis les verticales ferment.".to_owned(),
        ),
        Part::Grids => (
            "Les quadrillages et les milieux".to_owned(),
            format!(
                "Mener les fuyantes des graduations, tous les {}. La diagonale d'une face donne les profondeurs, et le croisement de ses deux diagonales, son milieu.",
                metres(d.grid)
            ),
        ),
        Part::Squares => (
            "Les carrés et leurs diagonales".to_owned(),
            format!(
                "Reprendre les carrés du croquis : mener leurs côtés aux points de fuite, puis les diagonales {}. Une diagonale coupe chaque fuyante à la profondeur d'un rang : le sol se trouve découpé sans rien mesurer. Faire de même sur les murs.",
                match angle_of(drawing) {
                    Angle::Facing => "vers 45G et 45D, sur l'horizon",
                    Angle::Corner => "vers PF, au milieu de l'horizon, et dans l'autre sens à l'horizontale",
                    Angle::Other => "vers D1 et D2, sur l'horizon",
                }
            ),
        ),
        Part::Placing => (
            format!("{name} : sa place au sol"),
            s.setting.as_ref().map(|s| placing(s, &name)).unwrap_or_default(),
        ),
        Part::Raising => (
            format!("{name} : sa hauteur et sa boîte"),
            s.setting.as_ref().map(raising).unwrap_or_default(),
        ),
        Part::Edges => (
            format!("{name} : ses arêtes"),
            format!(
                "Dans la boîte, mener chaque arête vers {} et repasser en fort ce qui se voit.",
                if own {
                    "ses propres points de fuite, sur l'horizon".to_owned()
                } else {
                    points(false)
                }
            ),
        ),
        Part::Others => (
            "Les plus petits objets".to_owned(),
            "Ils se construisent de la même façon : place au sol, hauteur, boîte, arêtes.".to_owned(),
        ),
        Part::Slopes => (
            "Les plans inclinés".to_owned(),
            "Leurs lignes de pente fuient au-dessus de l'horizon (PFA) si elles montent en s'éloignant, au-dessous (PFT) si elles descendent, à l'aplomb du point de fuite de la même direction prise à plat.".to_owned(),
        ),
        Part::Circles => (
            "Les cercles".to_owned(),
            "Construire le carré, ses diagonales et ses milieux : la courbe passe par quatre milieux et quatre points des diagonales, aux sept dixièmes environ depuis le centre.".to_owned(),
        ),
        Part::Shadows => (
            "Les ombres".to_owned(),
            "L'ombre d'un point est à la rencontre du rayon de lumière qui y passe et de la trace de ce rayon au sol.".to_owned(),
        ),
        Part::Finish => (
            "La mise au net".to_owned(),
            "Ne garder que ce qui se voit.".to_owned(),
        ),
    };
    Step { title, text }
}

impl Document {
    /// The stages the view drawn is made in. `world` is what [`Document::world`] gave.
    pub fn making(&self, world: Scene) -> Result<Making, ProjectError> {
        self.making_of(self.drawing_of(world.clone())?, world)
    }

    /// [`Document::making`], from what [`Document::drawing_of`] gave.
    pub fn making_of(&self, drawing: Drawing, world: Scene) -> Result<Making, ProjectError> {
        let scene = self.scene_of(world);
        let stages = Stages::new(drawing, &scene, &self.camera())?;
        let steps = stages
            .list
            .iter()
            .map(|s| tell(self, &stages, &scene, s))
            .collect();
        Ok(Making { stages, steps, scene })
    }

    /// Every line, whatever the view shows on the screen.
    fn board_options(&self) -> SheetOptions {
        SheetOptions {
            layers: Layer::ALL.into_iter().map(|l| (l, self.style(l))).collect(),
            ..self.sheet_options(150.0)
        }
    }

    /// The boards of the view drawn: all of its construction, the observer in plan and from the side,
    /// then each stage.
    fn boards_of(&self, world: Scene) -> Result<Vec<Sheet>, ProjectError> {
        // The sheet of the whole construction goes out to every point, with the plan and the sketch.
        let mut whole = self.clone();
        (whole.plan, whole.sketch, whole.sheet.fit) = (true, true, Fit::Construction);
        let making = whole.making(world)?;
        let Making { stages, steps, scene } = &making;
        let drawing = stages.drawing();
        let name = self.views.iter().find(|v| v.id == self.view);
        let name = name.map(|v| v.name.as_str()).unwrap_or_default();
        let heading = |what: &str| format!("{} – {name} – {what}", self.name);
        let options = self.board_options();

        let panel = |drawing, fit, title: &str, text: &str| Panel {
            drawing,
            fit,
            area: None,
            title: title.into(),
            text: text.into(),
        };
        let mut sheets = boards(
            &[panel(
                drawing.clone(),
                Fit::Construction,
                "Toute la construction",
                "Chaque trait, jusqu'aux points de fuite. Les pages suivantes les reprennent dans l'ordre.",
            )],
            1,
            &heading("Construction complète"),
            &options,
        )?;

        let named: Vec<(usize, String)> = stages
            .list
            .iter()
            .filter(|s| s.part == Part::Placing)
            .filter_map(|s| Some((s.object?, object_name(scene.objects.get(s.object?)?))))
            .collect();
        let camera = self.camera();
        let mut panels = vec![
            panel(
                setup_plan(drawing, scene, &camera, &named)?,
                Fit::Frame,
                "En plan",
                &if !tilted(drawing) {
                    format!(
                        "L'observateur (O), le tableau et le modèle vus de dessus. Le tableau passe à {} de l'œil. Chaque rayon visuel coupe le tableau à l'aplomb de l'angle qu'il montre ; les parallèles aux murs menées de O le coupent à l'aplomb des points de fuite.",
                        metres(drawing.picture_plane)
                    )
                } else {
                    "L'observateur (O), le tableau et le modèle vus de dessus. Le regard est penché : le tableau est tracé là où il coupe la hauteur de l'œil, sur l'horizon. Chaque rayon y donne un point de l'horizon ; l'angle est sur la ligne menée de ce point à PF3.".to_owned()
                },
            ),
            panel(
                setup_profile(drawing, scene, &camera, &named)?,
                Fit::Frame,
                "De côté",
                &format!(
                    "L'œil est à {} du sol. L'horizon est à sa hauteur : ce qui est plus haut se dessine au-dessus de LH, ce qui est plus bas, au-dessous.",
                    metres(self.observer.eye_height)
                ),
            ),
        ];
        for (i, (s, step)) in stages.list.iter().zip(steps).enumerate() {
            let far = making.is_wide(s);
            let fit = if far { Fit::Construction } else { Fit::Frame };
            panels.push(Panel {
                drawing: stages.at(i, 1.0, false),
                fit,
                area: None,
                title: format!("{}. {}", i + 1, step.title),
                text: step.text.clone(),
            });
        }
        sheets.extend(boards(
            &panels,
            EACH,
            &heading("Construction pas à pas"),
            &options,
        )?);
        Ok(sheets)
    }

    /// The boards of the view drawn, or of every view, as one PDF.
    pub fn export_boards(&self, every: bool) -> Result<Vec<u8>, ProjectError> {
        let world = self.world();
        if !every {
            return Ok(export_sheets(&self.boards_of(world)?));
        }
        let all = spread(&self.views, |v| {
            let mut d = self.clone();
            d.open_view(&v.id)?;
            d.boards_of(world.clone())
        });
        let all = all.into_iter().collect::<Result<Vec<_>, ProjectError>>()?;
        Ok(export_sheets(&all.concat()))
    }

    /// One board of the view drawn as a picture, and how many there are.
    pub fn board_picture(&self, page: usize, dpi: f64) -> Result<(Vec<u8>, usize), ProjectError> {
        let sheets = self.boards_of(self.world())?;
        let count = sheets.len();
        let sheet = sheets
            .get(page)
            .ok_or_else(|| ProjectError::Invalid(format!("there are {count} boards, numbered from 1")))?;
        Ok((picture_of(sheet, dpi)?, count))
    }
}
