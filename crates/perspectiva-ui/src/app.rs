use crate::paper::PaperView;
use crate::plan::{Change, PlanView, Tool};
use crate::space::{Click, Shown, SpaceView};
use crate::{labels, panels};
use egui::{Key, KeyboardShortcut, Modifiers, Panel, RichText, Ui};
use perspectiva_construction::{Drawing, Layer};
use perspectiva_export::Format;
use perspectiva_geometry::UprightBox;
use perspectiva_platform::{Event, Inbox};
use perspectiva_project::{
    BIMCRAFT_EXTENSIONS, Document, Maquette, ProjectError, Session, SharedSession, Step, Template, View,
    ViewRequest, lock, tenths,
};
use perspectiva_projection::Projector;
use perspectiva_scene::{Plan, Scene};
use std::time::Duration;

/// Where the first versions kept the project left last, as text.
const STORAGE: &str = "perspectiva.document";
/// A drawing that takes longer than this waits for the end of a gesture.
const SLOW: Duration = Duration::from_millis(60);
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);
/// Screens narrower than these, in points, show fewer things side by side.
const WIDE: f32 = 1250.0;
const MEDIUM: f32 = 700.0;

/// What the middle of a screen too narrow for everything shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    Drawing,
    Plan,
    Space,
    Model,
    Settings,
}

/// What is calculated from a revision of the document. Each part is only calculated again when what
/// it depends on has changed: a camera moved over a plan leaves the building as it is.
struct Built {
    revision: u64,
    document: Document,
    /// Everything there is, and how many times it has changed.
    world: Scene,
    state: u64,
    /// The storey shown in plan and, for an imported building, in 3D.
    floor: f64,
    plan: Plan,
    storey: Option<Scene>,
    /// The room drawn, and what is drawn of it.
    room: Option<UprightBox>,
    volume: UprightBox,
    observer: Option<Projector>,
    drawing: Result<Drawing, String>,
    took: Duration,
    /// The drawing is that of an older revision.
    late: bool,
}

impl Built {
    fn new(session: &Session) -> Self {
        let document = session.document().clone();
        let world = document.world();
        let mut built = Self {
            revision: session.revision(),
            floor: document.observer.floor,
            state: 0,
            plan: Plan::default(),
            storey: None,
            room: None,
            volume: world.volume,
            observer: None,
            drawing: Err(String::new()),
            took: Duration::ZERO,
            late: true,
            world,
            document,
        };
        built.look_at_floor(built.floor);
        built.draw();
        built
    }

    fn look_at_floor(&mut self, floor: f64) {
        self.floor = floor;
        self.plan = self.world.plan(floor);
        self.storey = self.document.maquette.is_some().then(|| self.world.storey(floor));
        self.state += 1;
    }

    /// Follows the document. True when the building is another one.
    fn update(&mut self, session: &Session, busy: bool) -> bool {
        let next = session.document();
        let old = std::mem::replace(&mut self.document, next.clone());
        self.revision = session.revision();
        let same = old.model == next.model && old.maquette == next.maquette && old.hidden == next.hidden;
        if !same {
            self.world = next.world();
        }
        let floor = next.observer.floor;
        let moved = floor != old.observer.floor || old.view != next.view;
        if !same || (moved && floor != self.floor) {
            self.look_at_floor(if moved { floor } else { self.floor });
        }
        self.observer = Projector::new(&next.camera()).ok();
        if busy && self.took > SLOW {
            self.late = true;
        } else {
            self.draw();
        }
        old.maquette != self.document.maquette
    }

    fn draw(&mut self) {
        let start = web_time::Instant::now();
        let d = &self.document;
        let (volume, room) = d.subject(&self.world);
        self.volume = volume;
        self.room = room.map(|r| r.volume);
        self.observer = Projector::new(&d.camera()).ok();
        self.drawing = d
            .drawing_of(&d.scene_of(self.world.clone()))
            .map_err(|e| e.to_string());
        self.took = start.elapsed();
        self.late = false;
    }

    /// What the 3D view shows: a building open at the storey, or the room made here whole.
    fn seen(&self) -> &Scene {
        self.storey.as_ref().unwrap_or(&self.world)
    }
}

enum Action {
    Undo,
    Redo,
    Replace(Box<Document>),
    Open,
    /// Takes a newer state of the model, keeping the views.
    Update,
    Save,
    Export(Format),
}

pub struct App {
    session: SharedSession,
    built: Built,
    space: SpaceView,
    paper: PaperView,
    plan: PlanView,
    /// Whether the plan is shown rather than the 3D view, where only one of them has room.
    flat: bool,
    pane: Pane,
    view: ViewRequest,
    selected: Option<String>,
    inbox: Inbox,
    /// Changes made while a button is held down are one step to undo.
    gesture: u64,
    /// What to tell the person, and whether it is a problem.
    message: Option<(String, bool)>,
    /// The file being opened only renews the model.
    updating: bool,
    /// Name of the file BIMCraft is converting.
    converting: Option<String>,
    steps: Option<(u64, Vec<Step>)>,
    /// Revision kept for the next start.
    kept: u64,
    /// Address of the MCP server, when this window has one.
    pub mcp: Option<String>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, session: SharedSession) -> Self {
        let mut message = None;
        let inbox = Inbox::default();
        // The project left last time, if any. Nothing is kept without a storage: a test, say.
        if let Some(storage) = cc.storage {
            let context = cc.egui_ctx.clone();
            inbox.recall(move || context.request_repaint());
            if let Some(text) = storage.get_string(STORAGE).filter(|t| !t.is_empty()) {
                match Document::from_json(&text) {
                    Ok(d) => *lock(&session) = Session::new(d),
                    Err(e) => {
                        message = Some((format!("Le dernier projet n'a pas pu être rouvert : {e}"), true));
                    }
                }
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
        let space = SpaceView::new(cc.wgpu_render_state.as_ref(), &built.world.volume);
        let kept = built.revision;
        Self {
            session,
            built,
            space,
            paper: PaperView::default(),
            plan: PlanView::default(),
            flat: true,
            pane: Pane::Drawing,
            view,
            selected: None,
            inbox,
            gesture: 0,
            message,
            updating: false,
            converting: None,
            steps: None,
            kept,
            mcp: None,
        }
    }

    /// Reads a project, or makes one around a model.
    fn read(&self, name: &str, bytes: &[u8], current: &Document) -> Result<Document, ProjectError> {
        if !name.to_lowercase().ends_with(".glb") {
            return Document::from_bytes(bytes);
        }
        let maquette = Maquette::from_glb(bytes)?;
        if self.updating && current.maquette.is_some() {
            let mut d = current.clone();
            d.update_maquette(maquette);
            return Ok(d);
        }
        let stem = name.rsplit_once('.').map_or(name, |n| n.0);
        Ok(Document::from_maquette(stem, maquette))
    }

    fn open(&mut self, name: &str, bytes: &[u8], session: &mut Session) {
        let shown = name.trim_end_matches(".glb").to_owned();
        let read = self.read(name, bytes, session.document());
        self.message = Some(match read.and_then(|d| session.replace(d, None)) {
            Err(e) => (format!("{shown} ne s'ouvre pas : {}", labels::problem(&e)), true),
            Ok(()) => {
                self.show_whole(session.document());
                let d = session.document();
                match &d.maquette {
                    Some(m) if self.updating => (
                        format!("Maquette mise à jour ({} objets)", m.objects().len()),
                        false,
                    ),
                    Some(m) => (
                        format!(
                            "{shown} est ouvert : {} objets. Placez vos caméras sur le plan.",
                            m.objects().len()
                        ),
                        false,
                    ),
                    None => (format!("{shown} est ouvert"), false),
                }
            }
        });
        self.updating = false;
    }

    fn show_whole(&mut self, d: &Document) {
        self.selected = None;
        self.space.frame(&d.world().volume);
        self.paper.fit(false);
        self.plan.fit();
        self.plan.tool = Tool::Look;
    }

    /// Opens a file by its extension, after a stay with BIMCraft for its projects.
    fn take(&mut self, ctx: &egui::Context, name: String, bytes: Vec<u8>, session: &mut Session) {
        let extension = name
            .rsplit_once('.')
            .map(|n| n.1.to_lowercase())
            .unwrap_or_default();
        let foreign = BIMCRAFT_EXTENSIONS.contains(&extension.as_str())
            // The BIMCraft of a computer reads these too.
            || (cfg!(not(target_arch = "wasm32")) && ["ifc", "rvt"].contains(&extension.as_str()));
        if !foreign {
            return self.open(&name, &bytes, session);
        }
        self.converting = Some(name.clone());
        self.message = None;
        let ctx = ctx.clone();
        self.inbox.convert(name, bytes, move || ctx.request_repaint());
    }

    fn receive(&mut self, ctx: &egui::Context, session: &mut Session) {
        for file in ctx.input(|i| i.raw.dropped_files.clone()) {
            let name = file.path().file_name().unwrap_or_default();
            let name = name.to_string_lossy().into_owned();
            #[cfg(target_arch = "wasm32")]
            let read = async move { file.bytes_async().await };
            #[cfg(not(target_arch = "wasm32"))]
            let read = async move { file.bytes() };
            let ctx = ctx.clone();
            self.inbox.load(name, read, move || ctx.request_repaint());
        }
        while let Some(event) = self.inbox.next() {
            match event {
                Event::Opened(name, bytes) => self.take(ctx, name, bytes, session),
                Event::Converted(name, glb) => {
                    self.converting = None;
                    let stem = name.rsplit_once('.').map_or(name.as_str(), |n| n.0);
                    self.open(&format!("{stem}.glb"), &glb, session);
                }
                Event::Unreadable(name, why) => {
                    self.converting = None;
                    self.updating = false;
                    self.message = Some((format!("{name} ne s'ouvre pas : {why}"), true));
                }
                // Someone who has begun something else meanwhile keeps it.
                Event::Recalled(bytes) if session.revision() == 0 => {
                    if let Ok(d) = Document::from_bytes(&bytes) {
                        self.show_whole(&d);
                        // It is where the work starts: there is nothing to undo before it.
                        if session.start_from(d).is_err() {
                            self.message = Some(("Le dernier projet n'a pas pu être rouvert".into(), true));
                        }
                    }
                }
                Event::Recalled(_) => {}
                Event::Saved(name) => self.message = Some((format!("{name} est enregistré"), false)),
                Event::Failed(e) => self.message = Some((format!("L'enregistrement a échoué : {e}"), true)),
            }
        }
    }

    fn top(&mut self, ui: &mut Ui, d: &mut Document, session: &Session) -> Option<Action> {
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("PERSPECTIVA").strong());
            if ui
                .button(RichText::new("Ouvrir…").strong())
                .on_hover_text("Une maquette BIMCraft (.bimc) ou GLB, ou un projet PERSPECTIVA")
                .clicked()
            {
                action = Some(Action::Open);
            }
            ui.menu_button("Projet", |ui| {
                for t in Template::ALL {
                    if ui.button(format!("Nouveau : {}", labels::template(t))).clicked() {
                        action = Some(Action::Replace(Box::new(Document::new(t))));
                        ui.close();
                    }
                }
                ui.separator();
                if d.maquette.is_some()
                    && ui
                        .button("Mettre à jour la maquette…")
                        .on_hover_text("Reprend la maquette modifiée et garde toutes les vues")
                        .clicked()
                {
                    action = Some(Action::Update);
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
                    (Pane::Plan, "Plan"),
                    (Pane::Space, "3D"),
                    (Pane::Model, "Vues"),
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
            if self.built.late {
                ui.spinner();
            }
        });
        match &self.built.drawing {
            Ok(drawing) => self.paper.show(ui, drawing, |l| d.shows(l), |l| d.styles.of(l)),
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
        }
    }

    /// The plan and the 3D view where only one of them has room.
    fn site(&mut self, ui: &mut Ui, d: &mut Document, frame: &eframe::Frame) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.flat, true, "Plan");
            ui.selectable_value(&mut self.flat, false, "3D");
        });
        if self.flat {
            self.plan(ui, d);
        } else {
            self.space(ui, d, frame);
        }
    }

    fn plan(&mut self, ui: &mut Ui, d: &mut Document) {
        let mut floor = self.built.floor;
        ui.horizontal_wrapped(|ui| {
            let camera = matches!(self.plan.tool, Tool::Camera(_));
            if ui
                .add(egui::Button::new(RichText::new("Caméra").strong()).selected(camera))
                .on_hover_text("Une nouvelle vue : touchez où se tient l'observateur, puis ce qu'il regarde")
                .clicked()
            {
                self.plan.tool = if camera { Tool::Look } else { Tool::Camera(None) };
            }
            let room = self.plan.tool == Tool::Room;
            if ui
                .add(egui::Button::new("Cadrer une pièce").selected(room))
                .on_hover_text("Une nouvelle vue où la pièce touchée se voit entière")
                .clicked()
            {
                self.plan.tool = if room { Tool::Look } else { Tool::Room };
            }
            if let Some(m) = &d.maquette {
                let floors = &m.survey().floors;
                let label = ui.label("Niveau").id;
                egui::ComboBox::from_id_salt("floor")
                    .selected_text(labels::floor(floors, floor))
                    .show_ui(ui, |ui| {
                        for f in floors.iter().rev() {
                            ui.selectable_value(&mut floor, *f, labels::floor(floors, *f));
                        }
                    })
                    .response
                    .labelled_by(label);
            }
            if ui.button("Tout voir").clicked() {
                self.plan.fit();
            }
        });
        if floor != self.built.floor {
            self.built.look_at_floor(floor);
            self.plan.fit();
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.plan.tool = Tool::Look;
        }
        let same = (d.observer.floor - floor).abs() < 0.5;
        let room = self.built.room.filter(|_| same);
        match self.plan.show(ui, &self.built.plan, room.as_ref(), d) {
            Some(Change::Place(eye, target)) => {
                d.add_view(None);
                d.place_camera(eye, target, floor);
                self.paper.fit(false);
                // Where only one pane shows, the new view opens by itself.
                self.pane = Pane::Drawing;
            }
            Some(Change::Move(eye, target)) => d.place_camera(eye, target, d.observer.floor),
            Some(Change::Frame(at)) => {
                let mut next = d.clone();
                next.add_view(None);
                if next.frame_room(at, floor) {
                    *d = next;
                    self.paper.fit(false);
                    self.pane = Pane::Drawing;
                } else {
                    self.message = Some(("Aucune pièce fermée par des murs à cet endroit".into(), true));
                }
            }
            Some(Change::Open(id)) => {
                // The list it comes from is that of this document.
                let _ = d.open_view(&id);
            }
            None => {}
        }
    }

    fn space(&mut self, ui: &mut Ui, d: &mut Document, frame: &eframe::Frame) {
        ui.horizontal(|ui| {
            ui.toggle_value(&mut self.space.placing, "Déplacer l'observateur")
                .on_hover_text("Puis touchez le sol");
            if ui.button("Recentrer").clicked() {
                self.space.frame(&self.built.world.volume);
            }
        });
        let click = self.space.show(
            ui,
            frame.wgpu_render_state(),
            &Shown {
                scene: self.built.seen(),
                state: self.built.state,
                observer: self.built.observer.as_ref(),
                floor: d.observer.floor,
                selected: self.selected.as_deref(),
            },
        );
        match click {
            Some(Click::Select(id)) => self.selected = id,
            Some(Click::Place(p)) => {
                d.place_camera(p.truncate(), d.observer.target(), d.observer.floor);
            }
            None => {}
        }
    }

    fn model(&mut self, ui: &mut Ui, d: &mut Document) {
        panels::model(ui, d, &self.built.world, &mut self.selected, &self.view);
    }

    fn settings(&mut self, ui: &mut Ui, d: &mut Document) {
        let built = &self.built;
        let steps = &mut self.steps;
        let steps = || {
            if steps.as_ref().is_none_or(|s| s.0 != built.revision) && !built.late {
                *steps = Some((built.revision, built.document.steps().unwrap_or_default()));
            }
            steps.as_ref().map(|s| s.1.clone()).unwrap_or_default()
        };
        panels::settings(ui, d, &mut self.view, built.room.is_some(), steps);
    }

    fn status(&mut self, ui: &mut Ui, d: &Document) {
        ui.horizontal_wrapped(|ui| {
            if let Some(name) = &self.converting {
                ui.spinner();
                ui.label(format!("BIMCraft prépare {name}…"));
                ui.separator();
            }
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
                self.show_whole(&d);
                session.replace(*d, None)
            }
            Action::Open => {
                self.updating = false;
                self.inbox
                    .open("Maquettes et projets", &labels::openable(true), wake);
                Ok(())
            }
            Action::Update => {
                self.updating = true;
                self.inbox.open("Maquettes", &labels::openable(false), wake);
                Ok(())
            }
            Action::Save => session.document().to_bytes().map(|bytes| {
                self.inbox
                    .save(&format!("{base}.perspectiva"), "perspectiva", bytes, wake);
            }),
            Action::Export(f) => session.document().export(f, 300.0).map(|bytes| {
                self.inbox
                    .save(&format!("{base}.{}", f.extension()), f.extension(), bytes, wake);
            }),
        };
        self.message = result.err().map(|e| (labels::problem(&e), true));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Held for the frame, so that what is shown and what is changed are the same document.
        let shared = self.session.clone();
        let mut session = lock(&shared);
        self.receive(&ctx, &mut session);
        let busy = ctx.input(|i| i.pointer.any_down());
        if self.built.revision != session.revision() {
            // An AI may have opened it, or an undo brought it back.
            if self.built.update(&session, busy) {
                self.space.frame(&self.built.world.volume);
                self.paper.fit(false);
                self.plan.fit();
            }
            self.view = session.document().view_request(self.view);
        }
        if self.built.late && !busy {
            self.built.draw();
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
                .default_size((width - 590.0) * 0.48)
                .show(ui, |ui| self.site(ui, &mut d, frame));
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
                Pane::Plan => self.plan(ui, &mut d),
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
                .map(|e| (labels::problem(&e), true));
        }
        if self.built.revision != session.revision() {
            ctx.request_repaint();
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            self.gesture += 1;
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let session = lock(&self.session);
        if self.kept == session.revision() {
            return;
        }
        match session.document().to_bytes() {
            Ok(bytes) => {
                self.kept = session.revision();
                // Kept in a file of its own, as a model may be large; the former place is left empty.
                storage.set_string(STORAGE, String::new());
                perspectiva_platform::keep(bytes);
            }
            Err(e) => tracing::error!("the project could not be kept: {e}"),
        }
    }

    fn auto_save_interval(&self) -> Duration {
        // A tablet ends pages without a word.
        Duration::from_secs(5)
    }
}
