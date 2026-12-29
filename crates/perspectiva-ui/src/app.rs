use crate::paper::PaperView;
use crate::space::{Click, SpaceView};
use crate::{labels, panels};
use egui::{Key, KeyboardShortcut, Modifiers, Panel, RichText, Ui};
use perspectiva_construction::{Drawing, Layer};
use perspectiva_export::Format;
use perspectiva_platform::{Event, Inbox};
use perspectiva_project::{Document, Session, SharedSession, Template, View, ViewRequest, lock, tenths};
use perspectiva_projection::Projector;
use perspectiva_scene::Scene;

const STORAGE: &str = "perspectiva.document";
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);
/// Screens narrower than these, in points, show fewer things side by side.
const WIDE: f32 = 1250.0;
const MEDIUM: f32 = 700.0;

/// What the middle of a screen too narrow for everything shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    Drawing,
    Space,
    Model,
    Settings,
}

/// What is calculated from a revision of the document.
struct Built {
    revision: u64,
    scene: Scene,
    observer: Option<Projector>,
    drawing: Result<Drawing, String>,
}

impl Built {
    fn new(session: &Session) -> Self {
        let d = session.document();
        Self {
            revision: session.revision(),
            scene: d.scene(),
            observer: Projector::new(&d.camera()).ok(),
            drawing: d.drawing().map_err(|e| e.to_string()),
        }
    }
}

enum Action {
    Undo,
    Redo,
    Replace(Box<Document>),
    Open,
    Save,
    Export(Format),
}

pub struct App {
    session: SharedSession,
    built: Built,
    space: SpaceView,
    paper: PaperView,
    pane: Pane,
    view: ViewRequest,
    selected: Option<String>,
    inbox: Inbox,
    /// Changes made while a button is held down are one step to undo.
    gesture: u64,
    /// What to tell the person, and whether it is a problem.
    message: Option<(String, bool)>,
    /// Address of the MCP server, when this window has one.
    pub mcp: Option<String>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, session: SharedSession) -> Self {
        let mut message = None;
        // The document left last time, if any.
        if let Some(text) = cc.storage.and_then(|s| s.get_string(STORAGE)) {
            match Document::from_json(&text) {
                Ok(d) => {
                    *lock(&session) = Session::new(d);
                }
                Err(e) => message = Some((format!("Le dernier projet n'a pas pu être rouvert : {e}"), true)),
            }
        }
        let context = cc.egui_ctx.clone();
        let built = {
            let mut s = lock(&session);
            s.watch(move || context.request_repaint());
            Built::new(&s)
        };
        cc.egui_ctx.all_styles_mut(|s| {
            // Large enough for a finger.
            s.spacing.interact_size.y = 24.0;
            s.spacing.button_padding = egui::vec2(8.0, 4.0);
            s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        });
        let view = lock(&session)
            .document()
            .view_request(ViewRequest::new(View::OnePoint, 1));
        let space = SpaceView::new(cc.wgpu_render_state.as_ref(), &built.scene.volume);
        Self {
            session,
            built,
            space,
            paper: PaperView::default(),
            pane: Pane::Drawing,
            view,
            selected: None,
            inbox: Inbox::default(),
            gesture: 0,
            message,
            mcp: None,
        }
    }

    fn receive(&mut self, session: &mut Session) {
        while let Some(event) = self.inbox.next() {
            self.message = Some(match event {
                Event::Opened(name, bytes) => {
                    let opened = String::from_utf8(bytes)
                        .map_err(|_| "ce n'est pas un projet PERSPECTIVA".to_owned())
                        .and_then(|t| Document::from_json(&t).map_err(|e| e.to_string()))
                        .and_then(|d| session.replace(d, None).map_err(|e| e.to_string()));
                    match opened {
                        Ok(()) => (format!("{name} est ouvert"), false),
                        Err(e) => (format!("{name} ne s'ouvre pas : {e}"), true),
                    }
                }
                Event::Saved(name) => (format!("{name} est enregistré"), false),
                Event::Failed(e) => (format!("L'enregistrement a échoué : {e}"), true),
            });
        }
    }

    fn top(&mut self, ui: &mut Ui, d: &mut Document, session: &Session) -> Option<Action> {
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("PERSPECTIVA").strong());
            ui.menu_button("Projet", |ui| {
                for t in Template::ALL {
                    if ui.button(format!("Nouveau : {}", labels::template(t))).clicked() {
                        action = Some(Action::Replace(Box::new(Document::new(t))));
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("Ouvrir…").clicked() {
                    action = Some(Action::Open);
                    ui.close();
                }
                if ui.button("Enregistrer…").clicked() {
                    action = Some(Action::Save);
                    ui.close();
                }
            });
            ui.menu_button("Exporter", |ui| {
                for f in Format::ALL {
                    if ui.button(f.extension().to_uppercase()).clicked() {
                        action = Some(Action::Export(f));
                        ui.close();
                    }
                }
            });
            if ui
                .add_enabled(session.can_undo(), egui::Button::new("Annuler"))
                .clicked()
            {
                action = Some(Action::Undo);
            }
            if ui
                .add_enabled(session.can_redo(), egui::Button::new("Rétablir"))
                .clicked()
            {
                action = Some(Action::Redo);
            }
            ui.add(
                egui::TextEdit::singleline(&mut d.name)
                    .desired_width(140.0)
                    .hint_text("Nom du projet"),
            );
            if ui.available_width() > 0.0 && ui.ctx().content_rect().width() < WIDE {
                let mut panes = vec![
                    (Pane::Drawing, "Dessin"),
                    (Pane::Space, "3D"),
                    (Pane::Model, "Pièce"),
                ];
                if ui.ctx().content_rect().width() < MEDIUM {
                    panes.push((Pane::Settings, "Réglages"));
                }
                for (p, name) in panes {
                    ui.selectable_value(&mut self.pane, p, name);
                }
            }
        });
        action
    }

    fn drawing(&mut self, ui: &mut Ui, d: &Document) {
        ui.horizontal(|ui| {
            match &self.built.drawing {
                Ok(drawing) => ui.label(RichText::new(labels::kind(drawing.kind)).strong()),
                Err(_) => ui.label(""),
            };
            if ui
                .button("Cadre")
                .on_hover_text("Montrer le cadre de l'image")
                .clicked()
            {
                self.paper.fit(false);
            }
            if ui
                .button("Tout")
                .on_hover_text("Montrer aussi les points de fuite")
                .clicked()
            {
                self.paper.fit(true);
            }
        });
        match &self.built.drawing {
            Ok(drawing) => self.paper.show(ui, drawing, |l| d.shows(l), |l| d.styles.of(l)),
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
        }
    }

    fn space(&mut self, ui: &mut Ui, d: &mut Document, frame: &eframe::Frame) {
        ui.horizontal(|ui| {
            ui.toggle_value(&mut self.space.placing, "Placer l'observateur")
                .on_hover_text("Puis toucher le sol");
            if ui.button("Recentrer").clicked() {
                self.space.frame(&self.built.scene.volume);
            }
        });
        let click = self.space.show(
            ui,
            frame.wgpu_render_state(),
            &self.built.scene,
            self.built.observer.as_ref(),
            self.selected.as_deref(),
            self.built.revision,
        );
        match click {
            Some(Click::Select(id)) => self.selected = id,
            Some(Click::Place(p)) => {
                d.observer.x = p.x;
                d.observer.y = p.y;
                // From a new place, the cut of the former view would hide the room at random.
                d.observer.cut = 0.05;
            }
            None => {}
        }
    }

    fn model(&mut self, ui: &mut Ui, d: &mut Document) {
        panels::model(ui, d, &self.built.scene, &mut self.selected, &self.view);
    }

    fn settings(&mut self, ui: &mut Ui, d: &mut Document) {
        let current = d.clone();
        panels::settings(ui, d, &mut self.view, || current.steps().unwrap_or_default());
    }

    fn status(&mut self, ui: &mut Ui, d: &Document) {
        ui.horizontal_wrapped(|ui| {
            if let Some((text, problem)) = &self.message {
                let color = if *problem {
                    ui.visuals().error_fg_color
                } else {
                    ui.visuals().text_color()
                };
                ui.colored_label(color, text);
                ui.separator();
            }
            if let Ok(drawing) = &self.built.drawing {
                ui.label(format!("Œil à {:.2} m", d.observer.eye_height));
                for m in drawing.marks.iter().filter(|m| m.layer == Layer::VanishingPoints) {
                    let outside = if drawing.window.contains(m.at) {
                        ""
                    } else {
                        " (hors cadre)"
                    };
                    ui.label(format!(
                        "{} : {} ; {} mm{outside}",
                        m.label,
                        tenths(m.at.x),
                        tenths(m.at.y)
                    ));
                }
                ui.label(format!("Focale {:.1} mm", d.camera().lens.focal));
            }
            if let Some(address) = &self.mcp {
                ui.separator();
                ui.label(format!("MCP : {address}"));
            }
        });
    }

    fn apply(&mut self, ctx: &egui::Context, session: &mut Session, action: Action) {
        let wake = {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        };
        let base = {
            let name = session.document().name.trim();
            let safe: String = name
                .chars()
                .map(|c| if r#"\/:*?"<>|"#.contains(c) { '-' } else { c })
                .collect();
            if safe.is_empty() {
                "perspective".to_owned()
            } else {
                safe
            }
        };
        let result = match action {
            Action::Undo => {
                session.undo();
                Ok(())
            }
            Action::Redo => {
                session.redo();
                Ok(())
            }
            Action::Replace(d) => {
                self.selected = None;
                self.space.frame(&d.model.volume_box());
                self.paper.fit(false);
                session.replace(*d, None)
            }
            Action::Open => {
                self.inbox.open("PERSPECTIVA", &["json"], wake);
                Ok(())
            }
            Action::Save => session.document().to_json().map(|text| {
                self.inbox.save(
                    &format!("{base}.perspectiva.json"),
                    "json",
                    text.into_bytes(),
                    wake,
                );
            }),
            Action::Export(f) => session.document().export(f, 300.0).map(|bytes| {
                self.inbox
                    .save(&format!("{base}.{}", f.extension()), f.extension(), bytes, wake);
            }),
        };
        self.message = result.err().map(|e| (e.to_string(), true));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Held for the frame, so that what is shown and what is changed are the same document.
        let shared = self.session.clone();
        let mut session = lock(&shared);
        self.receive(&mut session);
        if self.built.revision != session.revision() {
            self.built = Built::new(&session);
            self.view = session.document().view_request(self.view);
        }
        let mut d = session.document().clone();
        let mut action = None;
        ctx.input_mut(|i| {
            if i.consume_shortcut(&REDO) {
                action = Some(Action::Redo);
            } else if i.consume_shortcut(&UNDO) {
                action = Some(Action::Undo);
            }
        });

        let width = ctx.content_rect().width();
        Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            action = self.top(ui, &mut d, &session).or(action.take());
            ui.add_space(4.0);
        });
        Panel::bottom("status").show(ui, |ui| self.status(ui, &d));
        if width >= WIDE {
            Panel::left("model")
                .default_size(250.0)
                .show(ui, |ui| self.model(ui, &mut d));
            Panel::right("settings")
                .default_size(320.0)
                .show(ui, |ui| self.settings(ui, &mut d));
            Panel::left("space")
                .default_size((width - 590.0) * 0.42)
                .show(ui, |ui| self.space(ui, &mut d, frame));
            egui::CentralPanel::default().show(ui, |ui| self.drawing(ui, &d));
        } else {
            if width >= MEDIUM {
                if self.pane == Pane::Settings {
                    self.pane = Pane::Drawing;
                }
                Panel::right("settings")
                    .default_size(320.0)
                    .show(ui, |ui| self.settings(ui, &mut d));
            }
            egui::CentralPanel::default().show(ui, |ui| match self.pane {
                Pane::Drawing => self.drawing(ui, &d),
                Pane::Space => self.space(ui, &mut d, frame),
                Pane::Model => self.model(ui, &mut d),
                Pane::Settings => self.settings(ui, &mut d),
            });
        }

        if let Some(action) = action {
            self.apply(&ctx, &mut session, action);
        } else if d != *session.document() {
            self.message = session
                .replace(d, Some(self.gesture))
                .err()
                .map(|e| (e.to_string(), true));
        }
        if self.built.revision != session.revision() {
            ctx.request_repaint();
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            self.gesture += 1;
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        match lock(&self.session).document().to_json() {
            Ok(text) => storage.set_string(STORAGE, text),
            Err(e) => tracing::error!("the project could not be kept: {e}"),
        }
    }
}
