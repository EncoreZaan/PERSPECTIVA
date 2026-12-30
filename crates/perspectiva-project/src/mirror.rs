//! A project shown on another screen: what a computer tells of it, and how a tablet takes it. See
//! `docs/IPAD.md`.

use crate::{Document, Maquette, ProjectError, Session};
use perspectiva_import::Adjustment;
use serde::{Deserialize, Serialize};

/// One state of a project. Its model travels apart: it is large, and seldom changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Told {
    pub revision: u64,
    /// Which model it has.
    pub model: Option<String>,
    project: String,
}

/// What a model is asked for by.
fn name(m: &Maquette) -> String {
    format!("{:016x}", m.print())
}

impl Told {
    pub fn of(session: &Session) -> Result<Self, ProjectError> {
        let d = session.document();
        Ok(Self {
            revision: session.revision(),
            model: d.maquette.as_ref().map(name),
            project: d.to_json()?,
        })
    }

    /// The model of this name, as it travels, if the project still has it.
    pub fn model(document: &Document, wanted: &str) -> Option<Vec<u8>> {
        let own = document.maquette.as_ref().filter(|m| name(m) == wanted);
        own.map(|m| m.archive().to_vec())
    }

    /// Reads a model that travelled.
    pub fn read_model(&self, bytes: &[u8]) -> Result<Maquette, ProjectError> {
        #[derive(Deserialize)]
        struct Header {
            #[serde(default)]
            adjustment: Adjustment,
        }
        let Header { adjustment } = serde_json::from_str(&self.project)?;
        Maquette::from_archive(bytes, adjustment)
    }

    pub fn document(&self, model: Option<Maquette>) -> Result<Document, ProjectError> {
        Document::from_json_with(&self.project, model)
    }
}

/// Shows the project of a computer until something is changed here. From then on what is here stays,
/// and only the model still follows.
#[derive(Default)]
pub struct Mirror {
    latest: Option<Document>,
}

/// What a new state of the computer changed here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// The first state: another project is here.
    First,
    Whole,
    /// The views here are one's own: only the model was renewed.
    Model,
    Nothing,
}

impl Mirror {
    /// Whether what is here is no longer what the computer shows.
    pub fn is_apart(&self, session: &Session) -> bool {
        self.latest.as_ref().is_some_and(|l| l != session.document())
    }

    pub fn take(&mut self, next: Document, session: &mut Session) -> Result<Taken, ProjectError> {
        let Some(before) = self.latest.clone() else {
            session.start_from(next.clone())?;
            self.latest = Some(next);
            return Ok(Taken::First);
        };
        if before == *session.document() {
            session.start_from(next.clone())?;
            self.latest = Some(next);
            return Ok(Taken::Whole);
        }
        // A model opened here instead is not to be replaced.
        let here = &session.document().maquette;
        let follows = here.is_some() && *here == before.maquette && next.maquette != before.maquette;
        let renewed = next.maquette.clone().filter(|_| follows);
        let adjustment = next.adjustment;
        self.latest = Some(next);
        let Some(m) = renewed else {
            return Ok(Taken::Nothing);
        };
        session.edit(|d| {
            d.adjustment = adjustment;
            d.update_maquette(m);
            Ok(())
        })?;
        Ok(Taken::Model)
    }

    /// Goes back to what the computer shows. One step to undo.
    pub fn come_back(&self, session: &mut Session) -> Result<(), ProjectError> {
        match &self.latest {
            Some(l) => session.put(l.clone()),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::Template;

    const HOUSE: &[u8] = include_bytes!("../../../fixtures/bimcraft/maison.glb");

    /// What a tablet reads of what a computer tells.
    fn sent(from: &Session, known: &Option<Maquette>) -> Document {
        let text = serde_json::to_string(&Told::of(from).unwrap()).unwrap();
        let told: Told = serde_json::from_str(&text).unwrap();
        let model = told.model.as_ref().map(|wanted| match known {
            Some(m) if name(m) == *wanted => m.clone(),
            _ => {
                let bytes = Told::model(from.document(), wanted).unwrap();
                told.read_model(&bytes).unwrap()
            }
        });
        told.document(model).unwrap()
    }

    #[test]
    fn a_tablet_shows_what_the_computer_does_until_it_is_touched() {
        let house = |scale| {
            let adjustment = Adjustment { scale, quarters: 0 };
            Maquette::adjusted(HOUSE, adjustment).unwrap()
        };
        let mut computer = Session::new(Document::from_maquette("Maison", house(1.0)));
        let mut tablet = Session::new(Document::new(Template::Cube));
        let mut mirror = Mirror::default();
        let first = sent(&computer, &None);
        assert_eq!(first, *computer.document());
        assert_eq!(mirror.take(first, &mut tablet).unwrap(), Taken::First);
        assert!(!tablet.can_undo() && !mirror.is_apart(&tablet));

        let step = |s: &mut Session, height| {
            s.edit(|d| {
                d.observer.eye_height = height;
                Ok(())
            })
            .unwrap();
        };
        step(&mut computer, 1.2);
        let known = tablet.document().maquette.clone();
        assert_eq!(
            mirror.take(sent(&computer, &known), &mut tablet).unwrap(),
            Taken::Whole
        );
        assert_eq!(tablet.document().observer.eye_height, 1.2);

        // Touched, it keeps its eye; a new state of the model comes all the same.
        step(&mut tablet, 1.75);
        assert!(mirror.is_apart(&tablet));
        step(&mut computer, 1.5);
        assert_eq!(
            mirror.take(sent(&computer, &known), &mut tablet).unwrap(),
            Taken::Nothing
        );
        computer
            .edit(|d| {
                d.adjustment.scale = 1.1;
                d.update_maquette(house(1.1));
                Ok(())
            })
            .unwrap();
        assert_eq!(
            mirror.take(sent(&computer, &known), &mut tablet).unwrap(),
            Taken::Model
        );
        assert_eq!(tablet.document().observer.eye_height, 1.75);
        assert_eq!(tablet.document().maquette, computer.document().maquette);

        mirror.come_back(&mut tablet).unwrap();
        assert!(!mirror.is_apart(&tablet));
        assert_eq!(tablet.document(), computer.document());
        assert!(tablet.undo() && mirror.is_apart(&tablet));

        // Another project opened on the tablet is left alone.
        tablet.replace(Document::new(Template::Cube), None).unwrap();
        computer
            .edit(|d| {
                d.adjustment.scale = 1.0;
                d.update_maquette(house(1.0));
                Ok(())
            })
            .unwrap();
        assert_eq!(
            mirror.take(sent(&computer, &None), &mut tablet).unwrap(),
            Taken::Nothing
        );
        assert!(tablet.document().maquette.is_none());
    }

    #[test]
    fn a_model_is_given_by_its_name_only() {
        let d = Document::from_maquette("Maison", Maquette::from_glb(HOUSE).unwrap());
        assert!(Told::model(&d, "0").is_none());
        assert!(Told::model(&Document::new(Template::Cube), "0").is_none());
    }
}
