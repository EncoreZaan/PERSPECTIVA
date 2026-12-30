//! The buttons PERSPECTIVA adds to BIMCraft. They only prepare cameras and sheets, through BIMCraft's
//! own commands: the drawings are PERSPECTIVA's work, which sees the project through BIMCraft's
//! control port. See `docs/LINKS.md`.

use bimcraft_plugin_sdk::execute;
use serde_json::{Value, json};
use std::fmt::Write as _;

/// Begins the names of what PERSPECTIVA puts in a project.
const OURS: &str = "PERSPECTIVA ";
/// Before the name of a camera, asks PERSPECTIVA for its drawing. PERSPECTIVA looks for these words.
const WAITING: &str = "En attente de PERSPECTIVA : ";
/// Height of the eye above the floor, millimetres.
const EYE: f64 = 1600.0;
/// A camera this high above a level is one of a person standing there, millimetres.
const PERSON: std::ops::RangeInclusive<f64> = 300.0..=3000.0;

type Outcome = Result<Value, String>;
/// Runs a command of BIMCraft.
type Host<'a> = &'a mut dyn FnMut(&str, &Value) -> Outcome;

struct Camera {
    id: String,
    name: String,
    eye: [f64; 3],
    target: [f64; 3],
}

fn point(v: &Value) -> Option<[f64; 3]> {
    Some([v[0].as_f64()?, v[1].as_f64()?, v[2].as_f64()?])
}

fn list(host: Host, category: &str) -> Result<Vec<Value>, String> {
    let mut all = host("elements", &json!({ "category": category, "limit": 1000 }))?;
    Ok(match all["elements"].take() {
        Value::Array(v) => v,
        _ => Vec::new(),
    })
}

fn cameras(host: Host) -> Result<Vec<Camera>, String> {
    let one = |v: &Value| {
        Some(Camera {
            id: v["guid"].as_str()?.to_owned(),
            name: v["name"].as_str()?.to_owned(),
            eye: point(&v["camera"]["eye"])?,
            target: point(&v["camera"]["target"])?,
        })
    };
    let views = list(host, "view3d")?;
    let seen = views.iter().filter(|v| v["perspective"]["on"] == true);
    Ok(seen.filter_map(one).collect())
}

fn report(text: impl Into<String>) -> Outcome {
    Ok(json!({ "report": text.into() }))
}

const NO_CAMERA: &str = "Ce projet n'a pas encore de caméra.\n\n\
    Placez-en une avec View > Camera : un clic pour l'endroit où l'on se tient, un clic pour ce que l'on regarde.";

/// Makes a sheet for each camera that has none, with the note PERSPECTIVA answers.
fn sheets(host: Host) -> Outcome {
    let cameras = cameras(host)?;
    if cameras.is_empty() {
        return report(NO_CAMERA);
    }
    let sheets = list(host, "sheet")?;
    let groups = list(host, "detailgroup")?;
    let mut made = String::new();
    for c in &cameras {
        let drawing = format!("{OURS}{}", c.name);
        if sheets.iter().any(|s| s["name"] == *c.name) || groups.iter().any(|g| g["type"] == *drawing) {
            continue;
        }
        let sheet = host("sheet", &json!({ "name": c.name, "size": "A3" }))?;
        let number = sheet["number"].as_str().ok_or("la feuille n'a pas de numéro")?;
        host(
            "text",
            &json!({ "view": number, "at": [30, 280], "text": format!("{WAITING}{}", c.name) }),
        )?;
        let _ = writeln!(made, "    {number}  {}", c.name);
    }
    if made.is_empty() {
        return report(
            "Chaque caméra a déjà sa feuille.\n\n\
             Pour mettre un dessin à jour, choisissez dans PERSPECTIVA : BIMCraft et SketchCraft > \
             Mettre ce dessin sur une feuille.",
        );
    }
    report(format!(
        "Feuilles prêtes :\n\n{made}\nPERSPECTIVA y pose les dessins en quelques secondes s'il est ouvert et suit ce projet.\n\
         Sinon, ouvrez-le et choisissez : BIMCraft et SketchCraft > Ouvrir en direct."
    ))
}

/// Moves each camera `place` gives other points for, and tells which.
fn change(
    host: Host,
    done: &str,
    nothing: &str,
    place: impl Fn(&Camera) -> Option<([f64; 3], [f64; 3])>,
) -> Outcome {
    let cameras = cameras(host)?;
    if cameras.is_empty() {
        return report(NO_CAMERA);
    }
    let mut names = String::new();
    for c in &cameras {
        if let Some((eye, target)) = place(c) {
            host("camera", &json!({ "view": c.id, "eye": eye, "target": target }))?;
            let _ = writeln!(names, "    {}", c.name);
        }
    }
    report(if names.is_empty() {
        nothing.to_owned()
    } else {
        format!("{done}\n\n{names}\nAnnuler (Ctrl+Z) les remet comme avant.")
    })
}

/// Puts the eye of the cameras a person could hold 1.60 m above their level, looking the same way.
fn eye(host: Host) -> Outcome {
    let levels = list(host, "level")?;
    let heights: Vec<f64> = levels.iter().filter_map(|l| l["elevation"].as_f64()).collect();
    change(
        host,
        "Œil mis à 1,60 m au-dessus du niveau :",
        "Aucune caméra à changer : celles à hauteur de personne ont déjà l'œil à 1,60 m, \
         et les vues d'en haut ne sont pas touchées.",
        |c| {
            let below = heights.iter().copied().filter(|h| *h <= c.eye[2]);
            let floor = below.fold(f64::NEG_INFINITY, f64::max);
            let up = floor + EYE - c.eye[2];
            if !PERSON.contains(&(c.eye[2] - floor)) || up.abs() < 0.5 {
                return None;
            }
            let raised = |[x, y, z]: [f64; 3]| [x, y, z + up];
            Some((raised(c.eye), raised(c.target)))
        },
    )
}

/// Makes the cameras look level, so that upright lines stay parallel in the drawing.
fn upright(host: Host) -> Outcome {
    change(
        host,
        "Regard mis à l'horizontale :",
        "Aucune caméra à changer : elles regardent déjà à l'horizontale, \
         et les vues d'en haut ne sont pas touchées.",
        |c| {
            let along = (c.target[0] - c.eye[0]).hypot(c.target[1] - c.eye[1]);
            let down = (c.target[2] - c.eye[2]).abs();
            // One that looks steeply down or up was meant to.
            let level = [c.target[0], c.target[1], c.eye[2]];
            (down > 0.5 && down < along).then_some((c.eye, level))
        },
    )
}

const HELP: &str = "De la caméra à la feuille :\n\n\
    1. Placez une caméra avec View > Camera : un clic où l'on se tient, un clic sur ce que l'on regarde.\n\
    2. Ouvrez PERSPECTIVA, puis BIMCraft et SketchCraft > Ouvrir en direct.\n\
       Chaque caméra y devient une perspective, avec son horizon, ses points de fuite et ses tracés.\n\
    3. Travaillez ici comme d'habitude : le dessin suit, même sans enregistrer.\n\
    4. Mettre les perspectives sur des feuilles prépare une feuille par caméra ; PERSPECTIVA y pose le dessin.\n\n\
    Œil à 1,60 m et Verticales droites règlent les caméras d'un clic.\n\n\
    PERSPECTIVA est un logiciel à part, gratuit : github.com/EncoreZaan/PERSPECTIVA";

fn run_sheets(_: &Value) -> Outcome {
    sheets(&mut execute)
}

fn run_eye(_: &Value) -> Outcome {
    eye(&mut execute)
}

fn run_upright(_: &Value) -> Outcome {
    upright(&mut execute)
}

fn run_help(_: &Value) -> Outcome {
    report(HELP)
}

bimcraft_plugin_sdk::export! {
    "sheets" => run_sheets,
    "eye" => run_eye,
    "upright" => run_upright,
    "help" => run_help,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project with an answer to each list, that keeps what is asked of it.
    struct Fake {
        lists: Value,
        asked: Vec<(String, Value)>,
    }

    impl Fake {
        fn new(lists: Value) -> Self {
            Self {
                lists,
                asked: Vec::new(),
            }
        }

        fn run(&mut self, button: fn(Host) -> Outcome) -> String {
            let answer = button(&mut |command, params| {
                if command == "elements" {
                    let all = &self.lists[params["category"].as_str().unwrap()];
                    return Ok(json!({ "elements": all }));
                }
                self.asked.push((command.into(), params.clone()));
                Ok(json!({ "number": format!("A{}", 100 + self.asked.len()) }))
            });
            answer.unwrap()["report"].as_str().unwrap().to_owned()
        }
    }

    fn camera(name: &str, eye: [f64; 3], target: [f64; 3]) -> Value {
        json!({ "guid": format!("g-{name}"), "name": name, "camera": { "eye": eye, "target": target },
                "perspective": { "lens": 35.0, "on": true } })
    }

    fn house() -> Value {
        json!({
            "level": [{ "elevation": 0.0 }, { "elevation": 3000.0 }],
            "view3d": [
                { "guid": "3d", "name": "{3D}", "perspective": { "lens": 35.0, "on": false } },
                camera("Salon", [1000.0, 1000.0, 1750.0], [5000.0, 1000.0, 1150.0]),
                camera("Chambre", [1000.0, 1000.0, 4600.0], [5000.0, 1000.0, 4600.0]),
                camera("Oiseau", [0.0, 0.0, 20000.0], [5000.0, 5000.0, 0.0]),
            ],
        })
    }

    #[test]
    fn each_camera_gets_one_sheet_and_no_second() {
        let mut p = Fake::new(house());
        p.lists["sheet"] = json!([{ "name": "Chambre" }]);
        p.lists["detailgroup"] = json!([{ "type": "PERSPECTIVA Oiseau" }]);
        assert!(p.run(sheets).contains("A101  Salon"));
        assert_eq!(p.asked.len(), 2);
        assert_eq!(
            p.asked[0],
            ("sheet".into(), json!({ "name": "Salon", "size": "A3" }))
        );
        assert_eq!(p.asked[1].1["view"], "A101");
        assert_eq!(p.asked[1].1["text"], "En attente de PERSPECTIVA : Salon");
        p.lists["sheet"] = json!([{ "name": "Chambre" }, { "name": "Salon" }]);
        assert!(p.run(sheets).starts_with("Chaque caméra a déjà sa feuille"));
        assert_eq!(p.asked.len(), 2);
    }

    #[test]
    fn eyes_go_to_1_60_m_above_their_own_level() {
        let mut p = Fake::new(house());
        assert!(p.run(eye).contains("Salon"));
        // The bedroom's is right already, and the bird stays up.
        let moved =
            json!({ "view": "g-Salon", "eye": [1000.0, 1000.0, 1600.0], "target": [5000.0, 1000.0, 1000.0] });
        assert_eq!(p.asked, [("camera".into(), moved)]);
    }

    #[test]
    fn sights_are_levelled_but_those_from_above() {
        let mut p = Fake::new(house());
        p.run(upright);
        let moved =
            json!({ "view": "g-Salon", "eye": [1000.0, 1000.0, 1750.0], "target": [5000.0, 1000.0, 1750.0] });
        assert_eq!(p.asked, [("camera".into(), moved)]);
    }

    #[test]
    fn a_project_without_a_camera_is_told_how_to_place_one() {
        for button in [sheets, eye, upright] {
            let mut p = Fake::new(json!({}));
            assert!(p.run(button).starts_with("Ce projet n'a pas encore de caméra"));
            assert!(p.asked.is_empty());
        }
    }

    #[test]
    fn the_manifest_has_a_button_for_each_function() {
        let m: Value = serde_json::from_str(include_str!("../plugin.json")).unwrap();
        assert_eq!(m["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(m["abi"], bimcraft_plugin_sdk::ABI);
        let ids: Vec<_> = m["functions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| &f["id"])
            .collect();
        assert_eq!(ids, ["sheets", "eye", "upright", "help"]);
    }
}
