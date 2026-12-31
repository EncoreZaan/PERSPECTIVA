use crate::aside::{Aside, State};
use crate::hands::{self, Hands, Wish};
use crate::panels::Suggested;
use crate::paper::{PaperView, Shown as Drawn};
use crate::plan::{Change, PlanView, Tool};
use crate::space::{Click, Shown, SpaceView};
use crate::strokes::Which;
use crate::tools::Tools;
use crate::walk::Walk;
use crate::{labels, layers, panels};
use egui::{Key, KeyboardShortcut, Modifiers, Panel, RichText, Ui};
use perspectiva_construction::{Drawing, Group, Layer};
use perspectiva_export::Format;
use perspectiva_geometry::UprightBox;
use perspectiva_platform::{Computer, Event, File, Inbox, Model};
use perspectiva_project::{
    Adjustment, Document, ExerciseKind, LightSetup, LinesShown, Mirror, Origin, ProjectError, STRONGEST,
    Session, SharedSession, Step, Suggestion, Taken, Template, View, ViewRequest, file_name, lock, tenths,
};
use perspectiva_projection::Projector;
use perspectiva_scene::{Plan, Scene};
use std::time::Duration;

/// Where the first versions kept the project left last, as text.
const STORAGE: &str = "perspectiva.document";
/// The file the model of the project left last came from.
const LINK: &str = "perspectiva.link";
/// How long a change waits before it is kept: a tablet ends pages and applications without a word.
const KEEP_AFTER: Duration = Duration::from_secs(5);
/// A drawing that takes longer than this waits for the end of a gesture, where the window waits for it.
const SLOW: Duration = Duration::from_millis(60);
/// A drawing made in this time shows at once, without a frame of the one before; for one that takes longer
/// the window does not wait at all.
const AT_ONCE: Duration = Duration::from_millis(10);
/// One that takes longer than this is told to be coming.
const LONG: Duration = Duration::from_millis(250);
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);
/// The same on a Mac and an iPad.
const REDO_THERE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
/// Screens narrower than these, in points, show fewer things side by side.
const WIDE: f32 = 1250.0;
const MEDIUM: f32 = 700.0;
/// The same where buttons have the size of a finger.
const ROOMY_MEDIUM: f32 = 900.0;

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
    /// The drawing before what was done to it by hand, and after.
    plain: Result<Drawing, String>,
    drawing: Result<Drawing, String>,
    /// How many times it has changed.
    drawn: u64,
    took: Duration,
    /// The drawing is that of an older revision, since then.
    late: Option<web_time::Instant>,
    /// The drawing being made, and what it is of.
    coming: Option<(Document, Aside<Made>)>,
    context: egui::Context,
    /// How long the window waits for what is made beside it, if not as long as it should.
    patience: Option<Duration>,
}

/// A drawing before what is done to it by hand, and the time it took.
type Made = (Result<Drawing, String>, Duration);

impl Built {
    fn new(session: &Session, context: egui::Context) -> Self {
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
            plain: Err(String::new()),
            drawing: Err(String::new()),
            drawn: 0,
            took: Duration::ZERO,
            late: None,
            coming: None,
            context,
            patience: None,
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

    /// Follows the document. True when the building is another one, and not a newer state of it.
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
        if self.late.is_none() && old.draws_like(next) {
            // Colours, layers and names are read when the drawing is shown.
            if old.retouches != next.retouches {
                self.retouch();
            }
        } else if cfg!(target_arch = "wasm32") && busy && self.took > SLOW {
            self.late.get_or_insert_with(web_time::Instant::now);
        } else {
            self.draw();
        }
        old.maquette != self.document.maquette && old.views != self.document.views
    }

    fn retouch(&mut self) {
        self.drawing = self.plain.clone();
        if let Ok(drawing) = &mut self.drawing {
            self.document.retouch(drawing);
        }
        self.drawn += 1;
    }

    /// Has the document drawn, and shows the drawing if it is soon there.
    fn draw(&mut self) {
        let d = &self.document;
        let (volume, room) = d.subject(&self.world);
        self.volume = volume;
        self.room = room.map(|r| r.volume);
        self.observer = Projector::new(&d.camera()).ok();
        self.late.get_or_insert_with(web_time::Instant::now);
        // One at a time: what changes meanwhile is drawn after it.
        if self.coming.is_none() {
            self.begin();
        }
        self.receive(if self.took > AT_ONCE {
            Duration::ZERO
        } else {
            AT_ONCE
        });
    }

    fn begin(&mut self) {
        let (d, world) = (self.document.clone(), self.world.clone());
        let work = move || {
            let start = web_time::Instant::now();
            let plain = d.plain_drawing_of(world).map_err(|e| e.to_string());
            (plain, start.elapsed())
        };
        self.coming = Some((self.document.clone(), Aside::begin(&self.context, work)));
    }

    /// Takes the drawing that was being made, if it is there.
    fn receive(&mut self, wait: Duration) {
        while let Some((of, made)) = &mut self.coming {
            let (plain, took) = match made.take(self.patience.unwrap_or(wait)) {
                State::Working => return,
                State::Done(made) => made,
                State::Lost => (Err("le dessin n'a pas pu être calculé".into()), Duration::ZERO),
            };
            let now = &self.document;
            let current = of.draws_like(now);
            // While a camera moves, the drawing follows it as well as it can.
            let follows = of.view == now.view && of.model == now.model && of.maquette == now.maquette;
            self.coming = None;
            self.took = took;
            if current || follows {
                self.plain = plain;
                self.retouch();
            }
            if current {
                self.late = None;
            } else {
                self.begin();
            }
        }
    }

    /// Whether the drawing shown is not yet that of the document.
    fn is_late(&self) -> bool {
        self.late.is_some()
    }

    /// What the 3D view shows: a building open at the storey, or the room made here whole.
    fn seen(&self) -> &Scene {
        self.storey.as_ref().unwrap_or(&self.world)
    }
}

/// Makes a file of a document.
type Export = dyn FnOnce(&Document) -> Result<Vec<u8>, ProjectError> + Send;

enum Action {
    Undo,
    Redo,
    Replace(Box<Document>),
    Open,
    /// Takes a newer state of the model, keeping the views.
    Update,
    Save,
    Export(Format),
    /// All the views in one file.
    ExportViews(Format),
    /// How the view is made, or every view, told on paper.
    ExportBoards(bool),
    /// A question on the view and its answer; the object to set up, if that is what it asks.
    ExportExercise(ExerciseKind, Option<String>),
    /// Reads the model again with another unit or upright axis.
    Adjust(Adjustment),
    Follow(bool),
    /// Goes back to what the computer that gave this page shows.
    ComeBack,
    /// Shows the project on a tablet, or no more.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    Share(bool),
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    KeepSheets(bool),
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    Programs(Programs),
}

/// What is done with BIMCraft and SketchCraft.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
enum Programs {
    OpenPath(std::path::PathBuf),
    /// Opens what one has open, and follows it.
    OpenLive(perspectiva_project::Program),
    /// Draws the view on a sheet there.
    Sheet,
    /// Puts the camera of the view there.
    Camera,
    /// Adds our buttons to one, or takes them away.
    Buttons(perspectiva_project::Extension, bool),
    /// Has PERSPECTIVA open by itself when a button there asks for a drawing, or no more.
    Attend(perspectiva_project::Startup, bool),
}

/// What the menu of BIMCraft and SketchCraft lists, looked for while it is open.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
#[derive(Default)]
struct Listed {
    at: Option<web_time::Instant>,
    recent: Vec<perspectiva_project::Recent>,
    open: Vec<perspectiva_project::OpenModel>,
    extensions: Vec<(perspectiva_project::Extension, bool)>,
    startup: Option<(perspectiva_project::Startup, bool)>,
}

/// What to do with the model being read.
#[derive(Clone, Copy, PartialEq)]
enum Reading {
    /// Makes a project around it.
    New,
    /// Renews that of the project, keeping the views.
    Renewed,
    Adjusted(Adjustment),
}

pub struct App {
    session: SharedSession,
    built: Built,
    /// Buttons have the size of a finger.
    roomy: bool,
    space: SpaceView,
    paper: PaperView,
    tools: Tools,
    /// The drawing told stage by stage.
    walk: Walk,
    /// The kind of line being set.
    layer: Option<Layer>,
    /// The light put out, to light it again as it was.
    light: Option<LightSetup>,
    plan: PlanView,
    /// Whether the plan is shown rather than the 3D view, where only one of them has room.
    flat: bool,
    pane: Pane,
    /// The drawing takes the place of the plan too.
    large: bool,
    /// The drawing takes the place of the settings, where there is no plan beside it.
    bare: bool,
    /// The lines that showed before all of them were asked for, and whether the drawing was large.
    lines: Option<(LinesShown, bool)>,
    view: ViewRequest,
    selected: Option<String>,
    inbox: Inbox,
    /// Changes made while a button is held down are one step to undo.
    gesture: u64,
    /// What to tell the person, and whether it is a problem.
    message: Option<(String, bool)>,
    /// The file about to be chosen only renews the model.
    updating: bool,
    /// The model being read, and what for.
    reading: Option<(String, Reading)>,
    /// File of the model of the project left last, until that project is back.
    recalled: Option<std::path::PathBuf>,
    /// The file followed at the last save, and how many times it was taken anew at the last frame.
    linked: Option<std::path::PathBuf>,
    renewed: u32,
    /// How many sheets were drawn on because they waited for it, at the last frame.
    placed: usize,
    /// What the panel of the model asks for.
    adjusting: Option<Adjustment>,
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    listed: Listed,
    /// To be opened live once the project left last is back.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    live: Option<perspectiva_project::Program>,
    recalling: bool,
    steps: Option<(u64, Vec<Step>)>,
    /// Objects that can be asked for in an exercise, of a revision.
    placeable: Option<(u64, Vec<(String, String)>)>,
    /// Views proposed for a state of the building.
    suggested: Option<(u64, Suggested)>,
    looking: Option<Aside<Vec<Suggestion>>>,
    /// Revision kept for the next start.
    kept: u64,
    /// What the computer that gave this page shows, and whether it answers.
    mirror: Mirror,
    computer: Option<bool>,
    /// Shows the project on tablets.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    pub share: perspectiva_share::Share,
    /// Whether the window that tells how to join is open.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    inviting: bool,
    /// Address of the MCP server, when this window has one.
    pub mcp: Option<String>,
}

/// Makes what is touched large enough for a finger: 44 points from one to the next, as Apple asks.
fn make_room(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        s.spacing.interact_size = egui::vec2(48.0, 36.0);
        s.spacing.button_padding = egui::vec2(11.0, 8.0);
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.icon_width = 22.0;
        s.spacing.icon_width_inner = 14.0;
        s.spacing.icon_spacing = 8.0;
        s.spacing.slider_width = 130.0;
        s.interaction.interact_radius = 8.0;
        s.interaction.resize_grab_radius_side = 12.0;
    });
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, session: SharedSession) -> Self {
        let mut message = None;
        let inbox = Inbox::default();
        let mut recalled = None;
        #[cfg(target_os = "ios")]
        {
            let context = cc.egui_ctx.clone();
            inbox.follow_arrivals(move || context.request_repaint());
        }
        #[cfg(target_arch = "wasm32")]
        let computer = {
            let context = cc.egui_ctx.clone();
            inbox.follow_computer(move || context.request_repaint())
        };
        #[cfg(not(target_arch = "wasm32"))]
        let computer = false;
        // The project left last time, if any. Nothing is kept without a storage: a test, say.
        // A page given by a computer starts from what that computer shows.
        let storage = cc.storage.filter(|_| !computer);
        if let Some(storage) = storage {
            let context = cc.egui_ctx.clone();
            inbox.recall(move || context.request_repaint());
            recalled = storage.get_string(LINK).filter(|p| !p.is_empty()).map(Into::into);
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
            Built::new(&s, cc.egui_ctx.clone())
        };
        cc.egui_ctx.add_plugin(Hands::default());
        cc.egui_ctx.all_styles_mut(|s| {
            s.spacing.interact_size.y = 24.0;
            s.spacing.button_padding = egui::vec2(8.0, 4.0);
            s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        });
        let roomy = perspectiva_platform::is_touched();
        if roomy {
            make_room(&cc.egui_ctx);
        }
        let view = lock(&session)
            .document()
            .view_request(ViewRequest::new(View::OnePoint, 1));
        let space = SpaceView::new(cc.wgpu_render_state.as_ref(), &built.world.volume);
        let kept = built.revision;
        Self {
            session,
            built,
            roomy,
            space,
            paper: PaperView::default(),
            tools: Tools::default(),
            walk: Walk::default(),
            layer: None,
            light: None,
            lines: None,
            plan: PlanView::default(),
            flat: true,
            pane: Pane::Drawing,
            // Buttons for fingers leave a plan and a drawing side by side too little.
            large: roomy,
            bare: false,
            view,
            selected: None,
            inbox,
            gesture: 0,
            message,
            updating: false,
            reading: None,
            linked: recalled.clone(),
            recalled,
            renewed: 0,
            placed: 0,
            adjusting: None,
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            listed: Listed::default(),
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            live: None,
            recalling: storage.is_some(),
            steps: None,
            placeable: None,
            suggested: None,
            looking: None,
            kept,
            mirror: Mirror::default(),
            computer: computer.then_some(true),
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            share: perspectiva_share::Share::default(),
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            inviting: false,
            mcp: None,
        }
    }

    /// Has the window wait for all that is made beside it, for what it shows not to depend on the speed of
    /// the computer: for tests.
    #[must_use]
    pub fn waiting(mut self) -> Self {
        self.built.patience = Some(Duration::from_secs(120));
        self
    }

    /// The narrowest screen that shows the settings beside the drawing.
    fn medium(&self) -> f32 {
        if self.roomy { ROOMY_MEDIUM } else { MEDIUM }
    }

    /// Opens a file of this computer.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_path(&self, ctx: &egui::Context, path: std::path::PathBuf) {
        let ctx = ctx.clone();
        self.inbox.load_path(path, move || ctx.request_repaint());
    }

    /// Follows what a program has open, once the project left last is back.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    pub fn open_live(&mut self, program: perspectiva_project::Program) {
        self.live = Some(program);
    }

    /// Opens a project, or has a model read.
    fn open(&mut self, ctx: &egui::Context, file: File, session: &mut Session) {
        if !file.is_model() {
            let read = Document::from_bytes(&file.bytes).and_then(|d| session.replace(d, None));
            if let Err(e) = read {
                let why = labels::problem(&e);
                self.message = Some((format!("{} ne s'ouvre pas : {why}", file.name), true));
                return;
            }
            session.unlink();
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            if let Some(model) = file.path.and_then(|p| perspectiva_project::remembered_link(&p)) {
                // Read again at once: it may have changed since.
                session.link_to(Origin::unread(model));
            }
            self.show_whole(session.document());
            self.message = Some((format!("{} est ouvert", file.name), false));
            return;
        }
        if self.reading.is_some() {
            self.message = Some(("Une maquette est déjà en cours de lecture".into(), true));
            return;
        }
        let d = session.document();
        let renews = std::mem::take(&mut self.updating) && d.maquette.is_some();
        let (what, adjustment) = if renews {
            (Reading::Renewed, d.adjustment)
        } else {
            (Reading::New, Adjustment::default())
        };
        self.reading = Some((file.name.clone(), what));
        self.message = None;
        let ctx = ctx.clone();
        self.inbox
            .read_model(file, adjustment, move || ctx.request_repaint());
    }

    fn take(&mut self, model: Model, session: &mut Session) {
        let Some((_, what)) = self.reading.take() else {
            return;
        };
        let (name, origin) = (model.name, model.origin);
        let live = origin.as_ref().and_then(|o| o.live);
        let put = |r: perspectiva_project::Reading, session: &mut Session| {
            let mut d = session.document().clone();
            match what {
                Reading::New => {
                    let stem = name.rsplit_once('.').map_or(name.as_str(), |n| n.0);
                    d = Document::from_reading(origin.as_ref().map_or(stem, |o| o.title()), r);
                }
                Reading::Renewed => {
                    d.update_from(r);
                }
                Reading::Adjusted(a) => d.take_adjusted(r.maquette, a),
            }
            session.replace(d, None)?;
            match origin {
                Some(o) => session.link_to(o),
                None if what == Reading::New => session.unlink(),
                None => session.keep_link(),
            }
            Ok::<_, ProjectError>(())
        };
        if let Err(e) = model.read.and_then(|m| put(m, session)) {
            let why = labels::problem(&e);
            self.message = Some((format!("{name} ne s'ouvre pas : {why}"), true));
            return;
        }
        (self.renewed, self.placed) = (0, 0);
        let cameras = session.document().views.iter().filter(|v| v.camera.is_some());
        let cameras = cameras.count();
        let count = session
            .document()
            .maquette
            .as_ref()
            .map_or(0, |m| m.objects().len());
        self.message = Some((
            match what {
                Reading::New => {
                    let open = if live.is_some() {
                        "ouvert en direct"
                    } else {
                        "ouvert"
                    };
                    let next = match cameras {
                        0 => "Placez vos caméras sur le plan.".to_owned(),
                        1 => "Sa caméra est devenue une vue.".to_owned(),
                        n => format!("Ses {n} caméras sont devenues des vues."),
                    };
                    format!("{name} est {open} : {count} objets. {next}")
                }
                Reading::Renewed => format!("Maquette mise à jour ({count} objets)"),
                Reading::Adjusted(_) => "Maquette remise à sa taille".into(),
            },
            false,
        ));
        if what == Reading::Renewed {
            self.tools.rest();
        } else {
            self.show_whole(session.document());
        }
    }

    /// Takes what the computer that gave this page does.
    fn hear(&mut self, news: Computer, session: &mut Session) {
        self.computer = Some(matches!(news, Computer::Shows(_) | Computer::Unreadable(_)));
        let taken = match news {
            Computer::Shows(d) => self.mirror.take(*d, session),
            Computer::Silent => return,
            Computer::Gone => {
                let said = "L'ordinateur ne montre plus son projet. Ce qui est ici reste : enregistrez-le pour le garder";
                self.message = Some((said.into(), false));
                return;
            }
            Computer::Unreadable(e) => Err(e),
        };
        match taken {
            Ok(Taken::First) => self.show_whole(&session.document().clone()),
            Ok(Taken::Model) => {
                self.message = Some(("La maquette a changé : votre dessin est à jour".into(), false));
            }
            Ok(Taken::Whole | Taken::Nothing) => {}
            Err(e) => {
                let why = labels::problem(&e);
                self.message = Some((format!("Le projet de l'ordinateur ne s'ouvre pas : {why}"), true));
            }
        }
    }

    fn show_whole(&mut self, d: &Document) {
        self.selected = None;
        self.tools.rest();
        self.space.frame(&d.world().volume);
        self.paper.fit(false);
        self.plan.fit();
        self.plan.tool = Tool::Look;
    }

    fn receive(&mut self, ctx: &egui::Context, session: &mut Session) {
        for file in ctx.input(|i| i.raw.dropped_files.clone()) {
            #[cfg(not(target_arch = "wasm32"))]
            self.open_path(ctx, file.path().to_owned());
            #[cfg(target_arch = "wasm32")]
            {
                let name = file.path().file_name().unwrap_or_default();
                let name = name.to_string_lossy().into_owned();
                let ctx = ctx.clone();
                let read = async move { file.bytes_async().await };
                self.inbox.load(name, read, move || ctx.request_repaint());
            }
        }
        while let Some(event) = self.inbox.next() {
            match event {
                Event::Opened(file) => self.open(ctx, file, session),
                Event::Model(model) => self.take(*model, session),
                Event::Unreadable(name, why) => {
                    self.updating = false;
                    self.message = Some((format!("{name} ne s'ouvre pas : {why}"), true));
                }
                // Someone who has begun something else meanwhile keeps it.
                Event::Recalled(bytes) if session.revision() == 0 => {
                    self.recalling = false;
                    if let Some(Ok(d)) = bytes.map(|b| Document::from_bytes(&b)) {
                        self.show_whole(&d);
                        // It is where the work starts: there is nothing to undo before it.
                        if session.start_from(d).is_err() {
                            self.message = Some(("Le dernier projet n'a pas pu être rouvert".into(), true));
                        } else if let Some(p) = self.recalled.take().filter(|p| p.is_file()) {
                            session.link_to(Origin::unread(p));
                        }
                    }
                }
                Event::Recalled(_) => self.recalling = false,
                Event::Computer(news) => self.hear(news, session),
                Event::Made(name, extension, made) => match made {
                    Ok(bytes) => {
                        self.message = None;
                        let ctx = ctx.clone();
                        self.inbox
                            .save(&name, &extension, bytes, move || ctx.request_repaint());
                    }
                    Err(e) => self.message = Some((labels::problem(&e), true)),
                },
                Event::Saved(name, path) => {
                    self.message = Some((format!("{name} est enregistré"), false));
                    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
                    if let Some(p) = path.filter(|_| name.to_lowercase().ends_with(".perspectiva")) {
                        let model = session.link().and_then(|l| l.origin.path.as_deref());
                        if let Err(e) = perspectiva_project::remember_link(&p, model) {
                            tracing::warn!("the model of {name} is not remembered: {e}");
                        }
                    }
                    #[cfg(any(target_arch = "wasm32", target_os = "ios"))]
                    drop(path);
                }
                #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
                Event::Open(models) => self.listed.open = models,
                #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
                Event::Followed => self.reading = None,
                Event::Done(done) => {
                    self.message = Some(match done {
                        Ok(said) => (said, false),
                        Err(e) => (labels::problem(&e), true),
                    });
                }
                Event::Failed(e) => self.message = Some((format!("L'enregistrement a échoué : {e}"), true)),
            }
        }
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
        if !self.recalling
            && self.reading.is_none()
            && let Some(program) = self.live.take()
        {
            self.work_with(ctx, session, Programs::OpenLive(program));
        }
        // Another thread takes what is done in BIMCraft and draws on its sheets; here it is only said.
        let (renewed, placed) = session.link().map_or((0, 0), |l| (l.renewed, l.placed.len()));
        if let Some(l) = session.link() {
            if renewed > self.renewed {
                self.message = Some((format!("{} a changé : le dessin est à jour", l.name()), false));
            }
            if placed > self.placed {
                let sheets = l.placed.get(self.placed..).unwrap_or_default().join(", ");
                self.message = Some((format!("Dessin posé sur la feuille {sheets}"), false));
            }
        }
        (self.renewed, self.placed) = (renewed, placed);
    }

    fn top(&mut self, ui: &mut Ui, d: &mut Document, session: &Session) -> Option<Action> {
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("PERSPECTIVA").strong());
            if ui
                .button(RichText::new("Ouvrir…").strong())
                .on_hover_text(
                    "Une maquette BIMCraft, IFC, Revit, SketchUp (.skp), SketchCraft, OBJ ou GLB, ou un projet PERSPECTIVA",
                )
                .clicked()
            {
                action = Some(Action::Open);
            }
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            if let Some(asked) = self.programs(ui, session) {
                action = Some(asked);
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
                if let Some(link) = session.link() {
                    let mut follow = link.follow;
                    if ui
                        .checkbox(&mut follow, format!("Suivre {}", link.name()))
                        .on_hover_text("Reprend la maquette à chaque changement et garde les vues")
                        .changed()
                    {
                        action = Some(Action::Follow(follow));
                        ui.close();
                    }
                }
                if ui.button("Enregistrer…").clicked() {
                    action = Some(Action::Save);
                    ui.close();
                }
                #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
                {
                    ui.separator();
                    if ui
                        .button("Montrer sur un iPad…")
                        .on_hover_text("L'iPad, sur le même Wi-Fi, montre le dessin et suit ce que vous faites ici")
                        .clicked()
                    {
                        self.inviting = true;
                        if self.share.invitation().is_none() {
                            action = Some(Action::Share(true));
                        }
                        ui.close();
                    }
                }
            });
            ui.menu_button("Exporter", |ui| {
                for f in Format::ALL {
                    if ui.button(f.extension().to_uppercase()).clicked() {
                        action = Some(Action::Export(f));
                        ui.close();
                    }
                }
                if ui
                    .button("Planches de construction (PDF)")
                    .on_hover_text("Comment cette vue est faite : le plan, l'observateur, puis chaque étape et chaque objet")
                    .clicked()
                {
                    action = Some(Action::ExportBoards(false));
                    ui.close();
                }
                if let Some(asked) = self.exercises(ui) {
                    action = Some(asked);
                }
                if d.views.len() > 1 {
                    ui.separator();
                    ui.weak(format!("Les {} vues d'un coup", d.views.len()));
                    if ui.button("Planches de construction de chaque vue (PDF)").clicked() {
                        action = Some(Action::ExportBoards(true));
                        ui.close();
                    }
                    for f in Format::ALL {
                        let name = match f {
                            Format::Pdf => "PDF, une page par vue".into(),
                            f => format!("{} (archive .zip)", f.extension().to_uppercase()),
                        };
                        if ui.button(name).clicked() {
                            action = Some(Action::ExportViews(f));
                            ui.close();
                        }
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
                    .align(egui::Align2::LEFT_CENTER)
                    .hint_text("Nom du projet"),
            );
            if ui.available_width() > 0.0 && ui.ctx().content_rect().width() < WIDE {
                let mut panes = vec![
                    (Pane::Drawing, "Dessin"),
                    (Pane::Plan, "Plan"),
                    (Pane::Space, "3D"),
                    (Pane::Model, "Vues"),
                ];
                if ui.ctx().content_rect().width() < self.medium() {
                    panes.push((Pane::Settings, "Réglages"));
                }
                for (p, name) in panes {
                    ui.selectable_value(&mut self.pane, p, name);
                }
            }
        });
        action
    }

    /// Exercises on the view drawn, each with its answer on a second page.
    fn exercises(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut asked = None;
        ui.menu_button("Exercice avec corrigé (PDF)", |ui| {
            for (kind, name) in [
                (
                    ExerciseKind::VanishingPoints,
                    "Retrouver l'horizon et les points de fuite",
                ),
                (ExerciseKind::Measuring, "Mesurer la pièce sur le dessin"),
            ] {
                if ui.button(name).clicked() {
                    asked = Some(Action::ExportExercise(kind, None));
                }
            }
            let built = &self.built;
            if self.placeable.as_ref().is_none_or(|p| p.0 != built.revision) && !built.is_late() {
                let all = built.drawing.as_ref().map_or(Vec::new(), |drawing| {
                    let scene = built.document.scene_of(built.world.clone());
                    built.document.placeable(&scene, drawing)
                });
                self.placeable = Some((built.revision, all));
            }
            let all = self.placeable.iter().flat_map(|p| &p.1);
            if all.clone().next().is_some() {
                ui.separator();
                ui.weak("Mettre en place un objet");
            }
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for (id, name) in all {
                    if ui.button(name).clicked() {
                        asked = Some(Action::ExportExercise(ExerciseKind::Placing, Some(id.clone())));
                    }
                }
            });
            if asked.is_some() {
                ui.close();
            }
        });
        asked
    }

    /// What BIMCraft and SketchCraft have open or had lately, and what is sent to them.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    fn programs(&mut self, ui: &mut Ui, session: &Session) -> Option<Action> {
        use perspectiva_project::{Folders, Program, open_models, recent_models};
        const FRESH: Duration = Duration::from_secs(3);
        let (mut asked, mut keep) = (None, None);
        ui.menu_button("BIMCraft et SketchCraft", |ui| {
            if self.listed.at.is_none_or(|t| t.elapsed() > FRESH) {
                self.listed.at = Some(web_time::Instant::now());
                self.listed.recent = recent_models();
                let startup = perspectiva_project::Startup::of_this_computer();
                self.listed.startup = startup.map(|s| (s.clone(), s.enabled()));
                let all = Folders::of_this_computer().extensions();
                self.listed.extensions = all.into_iter().map(|e| (e.clone(), e.installed())).collect();
                let ctx = ui.ctx().clone();
                self.inbox
                    .ask(|| Event::Open(open_models()), move || ctx.request_repaint());
            }
            for o in &self.listed.open {
                let text = match o.program {
                    Program::Bimcraft => format!("Ouvrir en direct : {}", o.name),
                    Program::Sketchcraft => "Ouvrir en direct le modèle de SketchCraft".into(),
                };
                let button = ui
                    .button(RichText::new(text).strong())
                    .on_hover_text("Le dessin suit ce que vous y faites, même sans enregistrer. Les caméras placées là-bas deviennent des vues");
                if button.clicked() {
                    asked = Some(Programs::OpenLive(o.program));
                    ui.close();
                }
            }
            if session.link().is_some_and(|l| l.origin.can_receive()) {
                ui.separator();
                if ui
                    .button("Mettre ce dessin sur une feuille")
                    .on_hover_text("Dans le projet d'où vient la maquette, ouvert dans son logiciel. Un dessin déjà posé est remplacé là où il est")
                    .clicked()
                {
                    asked = Some(Programs::Sheet);
                    ui.close();
                }
                let mut on = session.link().is_some_and(|l| l.keep_sheets);
                if ui
                    .checkbox(&mut on, "Garder les feuilles à jour")
                    .on_hover_text("Les dessins déjà posés sont refaits quand ils changent, après 10 secondes sans rien faire. Chacun s'annule là-bas en un pas")
                    .changed()
                {
                    keep = Some(Action::KeepSheets(on));
                    ui.close();
                }
                if ui
                    .button("Y placer la caméra de cette vue")
                    .on_hover_text("Ou déplacer celle d'où vient la vue")
                    .clicked()
                {
                    asked = Some(Programs::Camera);
                    ui.close();
                }
            }
            for program in Program::ALL {
                let mut own = self.listed.recent.iter().filter(|r| r.program == program.name()).peekable();
                if own.peek().is_some() {
                    ui.separator();
                    ui.weak(format!("{}, derniers fichiers", program.name()));
                }
                for r in own {
                    let name = r.path.file_name().unwrap_or_default().to_string_lossy();
                    let button = ui.button(name).on_hover_text(r.path.display().to_string());
                    if button.clicked() {
                        asked = Some(Programs::OpenPath(r.path.clone()));
                        ui.close();
                    }
                }
            }
            if self.listed.recent.is_empty() && self.listed.open.is_empty() {
                ui.weak("Aucune maquette récente");
            }
            if !self.listed.extensions.is_empty() {
                ui.separator();
            }
            for (e, installed) in &mut self.listed.extensions {
                if ui
                    .checkbox(installed, format!("Boutons PERSPECTIVA dans {}", e.program.name()))
                    .on_hover_text(format!(
                        "Une extension de {}, à voir à son prochain démarrage : caméras à hauteur d'œil, dessins demandés de là-bas",
                        e.program.name()
                    ))
                    .changed()
                {
                    asked = Some(Programs::Buttons(e.clone(), *installed));
                    ui.close();
                }
            }
            // Of use to the buttons only.
            let buttons = self.listed.extensions.iter().any(|e| e.1);
            if let Some((startup, on)) = self.listed.startup.as_mut().filter(|s| buttons || s.1)
                && ui
                    .checkbox(on, "Ouvrir PERSPECTIVA quand un bouton le demande")
                    .on_hover_text("Une petite partie de PERSPECTIVA démarre avec Windows, sans fenêtre, et attend les demandes de dessin")
                    .changed()
            {
                asked = Some(Programs::Attend(startup.clone(), *on));
                ui.close();
            }
        });
        asked.map(Action::Programs).or(keep)
    }

    fn drawing(&mut self, ui: &mut Ui, d: &mut Document, frame: &eframe::Frame) {
        ui.horizontal_wrapped(|ui| {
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
            let mut all = d.shows_everything();
            if !all {
                self.lines = None;
            }
            if ui
                .toggle_value(&mut all, "Tous les traits")
                .on_hover_text("Absolument toute la construction, de chaque objet, jusqu'aux points de fuite, avec le plan et le croquis. Un second appui revient aux traits d'avant")
                .clicked()
            {
                // They take room: the drawing has that of the plan meanwhile.
                if all {
                    self.lines = Some((d.lines_shown(), self.large));
                    d.show_everything();
                    self.large = true;
                } else {
                    let (lines, large) = self.lines.take().unwrap_or_default();
                    d.show_lines(lines);
                    self.large = large;
                }
                self.paper.fit(all);
            }
            let width = ui.ctx().content_rect().width();
            if width >= WIDE {
                ui.toggle_value(&mut self.large, "Agrandir")
                    .on_hover_text("Le dessin prend aussi la place du plan");
            } else if width >= self.medium() {
                ui.toggle_value(&mut self.bare, "Agrandir")
                    .on_hover_text("Le dessin prend aussi la place des réglages");
            }
            let mut told = self.walk.on;
            if ui
                .toggle_value(&mut told, "Pas à pas")
                .on_hover_text("Refait le dessin sous vos yeux, étape par étape et objet par objet")
                .clicked()
            {
                self.tools.rest();
                if told {
                    self.walk.start();
                } else {
                    self.walk.on = false;
                    self.paper.fit(false);
                }
            }
            match self.built.late.map(|since| since.elapsed()) {
                Some(late) if late > LONG => {
                    ui.spinner();
                }
                Some(late) => ui.ctx().request_repaint_after(LONG - late),
                None => {}
            }
        });
        let render = frame.wgpu_render_state();
        let world = &self.built.world;
        if self.walk.on {
            let built = &self.built;
            if let (false, Ok(drawing)) = (built.is_late(), &built.drawing) {
                let wait = built.patience.unwrap_or_default();
                self.walk
                    .follow(ui.ctx(), built.revision, &built.document, (drawing, world), wait);
            }
            self.walk.show(ui, render, &mut self.paper);
            return;
        }
        Self::opacities(ui, d);
        self.tools.bar(ui, d, world, &mut self.layer);
        let drawing = match &self.built.drawing {
            Ok(drawing) => drawing,
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
                return;
            }
        };
        let shown = Drawn {
            drawing,
            which: Which::Drawing(self.built.drawn),
            document: d,
            layer: self.layer,
            touched: self.tools.touched,
            whole: None,
        };
        if let Some(page) = self.paper.show(ui, render, &shown, self.tools.pans(ui.ctx())) {
            let from = d.clone();
            let scene = || from.scene_of(world.clone());
            self.tools.work(ui, &page, drawing, d, &mut self.layer, scene);
        }
    }

    /// How strongly the construction and the drawing show, at hand over the paper: the one is read by
    /// fading the other.
    fn opacities(ui: &mut Ui, d: &mut Document) {
        /// What the names and the numbers of both sliders take.
        const WRITTEN: f32 = 330.0;
        let room = (ui.available_width() - WRITTEN) / 2.0;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().slider_width = room.clamp(50.0, 140.0);
            let label = ui.label("Construction").id;
            ui.add(layers::percent(&mut d.strength, STRONGEST))
                .labelled_by(label)
                .on_hover_text(
                    "Opacité de tous les traits de construction ; un par un dans « Traits de construction »",
                );
            let label = ui.label("Dessin fini").id;
            let mut own = d.strength_of(Group::Drawing);
            let slider = ui.add(layers::percent(&mut own, 1.0)).labelled_by(label);
            if slider.changed() {
                d.set_strength_of(Group::Drawing, own);
            }
            slider.on_hover_text(
                "Opacité du dessin lui-même : plus bas, on voit mieux comment il est construit",
            );
        });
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
            let cut = matches!(self.plan.tool, Tool::Cut(_));
            if ui
                .add(egui::Button::new("Couper").selected(cut))
                .on_hover_text(
                    "Ouvre le bâtiment le long d'une ligne : ce qui est devant disparaît du dessin",
                )
                .clicked()
            {
                self.plan.tool = if cut { Tool::Look } else { Tool::Cut(None) };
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
            Some(Change::Cut(a, b)) => {
                if let Err(e) = d.cut_along(a, b) {
                    self.message = Some((labels::problem(&e), true));
                }
            }
            Some(Change::Slide(i, to)) => {
                if let Some(c) = d.sections.get_mut(i) {
                    c.slide_to(to.extend(c.through[2]));
                }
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
        let asked = panels::model(ui, d, &self.built.world, &mut self.selected, &self.view);
        self.adjusting = asked.or(self.adjusting);
    }

    fn settings(&mut self, ui: &mut Ui, d: &mut Document) {
        let built = &self.built;
        let mut cutting = false;
        // Another building has other views.
        let mut suggested = match self.suggested.take() {
            Some((state, found)) if state == built.state => found,
            _ => Suggested::No,
        };
        let steps = &mut self.steps;
        let steps = || {
            if steps.as_ref().is_none_or(|s| s.0 != built.revision)
                && let (false, Ok(drawing)) = (built.is_late(), &built.drawing)
            {
                *steps = Some((
                    built.revision,
                    built.document.steps_of(drawing).unwrap_or_default(),
                ));
            }
            steps.as_ref().map(|s| s.1.clone()).unwrap_or_default()
        };
        let chosen = panels::Chosen {
            view: &mut self.view,
            layer: &mut self.layer,
            light: &mut self.light,
            cutting: &mut cutting,
            suggested: &mut suggested,
        };
        panels::settings(ui, d, chosen, built.room.is_some(), steps);
        if matches!(suggested, Suggested::Asked) {
            let looking = self.looking.get_or_insert_with(|| {
                let d = built.document.clone();
                Aside::begin(ui.ctx(), move || d.suggest_views().unwrap_or_default())
            });
            match looking.take(built.patience.unwrap_or_default()) {
                State::Working => {}
                State::Done(found) => suggested = Suggested::Found(found),
                State::Lost => suggested = Suggested::No,
            }
        }
        if !matches!(suggested, Suggested::Asked) {
            self.looking = None;
        }
        self.suggested = Some((self.built.state, suggested));
        if cutting {
            self.plan.tool = Tool::Cut(None);
            (self.flat, self.large, self.pane) = (true, false, Pane::Plan);
        }
    }

    /// How a tablet joins, while the project is shown.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    fn invitation(&mut self, ctx: &egui::Context) -> Option<Action> {
        let invitation = self.share.invitation().filter(|_| self.inviting)?;
        let (mut open, mut action) = (true, None);
        egui::Window::new("Montrer sur un iPad")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_max_width(320.0);
                ui.label("Avec l'appareil photo d'un iPad ou d'un téléphone du même Wi-Fi, visez ce carré :");
                ui.vertical_centered(|ui| panels::squares(ui, &invitation.squares()));
                ui.label("Ou tapez cette adresse dans son navigateur :");
                ui.add(egui::Label::new(RichText::new(&invitation.url).monospace()).selectable(true));
                if !invitation.others.is_empty() {
                    ui.collapsing("Si elle ne répond pas", |ui| {
                        ui.label("Autres adresses de cet ordinateur :");
                        for a in &invitation.others {
                            ui.add(egui::Label::new(RichText::new(a).monospace()).selectable(true));
                        }
                    });
                }
                ui.weak("La première fois, Windows demande s'il autorise PERSPECTIVA sur le réseau : acceptez pour les réseaux privés. Qui a cette adresse voit le projet, sans pouvoir le changer : ne la donnez que chez vous.");
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(match self.share.watching() {
                        0 => "Personne ne regarde encore".into(),
                        1 => "Un appareil regarde".into(),
                        n => format!("{n} appareils regardent"),
                    });
                    if ui.button("Ne plus montrer").clicked() {
                        action = Some(Action::Share(false));
                    }
                });
            });
        self.inviting = open;
        // Tablets come and go without a word to this window.
        ctx.request_repaint_after(Duration::from_secs(1));
        action
    }

    fn status(&mut self, ui: &mut Ui, d: &Document, session: &Session) -> Option<Action> {
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            if let Some(answers) = self.computer {
                let apart = self.mirror.is_apart(session);
                match (answers, apart) {
                    (false, _) => ui.colored_label(ui.visuals().warn_fg_color, "L'ordinateur ne répond pas"),
                    (true, false) => ui
                        .label("Montre le dessin de l'ordinateur")
                        .on_hover_text("Dès que vous changez quelque chose ici, vos vues restent et seule la maquette suit"),
                    (true, true) => ui.label("Vos vues ; la maquette suit l'ordinateur"),
                };
                if apart && ui.button("Revenir au dessin de l'ordinateur").clicked() {
                    action = Some(Action::ComeBack);
                }
                ui.separator();
            }
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            if self.share.invitation().is_some() {
                let text = match self.share.watching() {
                    0 => "Montré sur le Wi-Fi".to_owned(),
                    n => format!("Montré sur {n} appareil{}", if n > 1 { "s" } else { "" }),
                };
                if ui.link(text).clicked() {
                    self.inviting = true;
                }
                ui.separator();
            }
            if let Some((name, _)) = &self.reading {
                ui.spinner();
                ui.label(format!("Lecture de {name}…"));
                ui.separator();
            }
            if let Some(l) = session.link() {
                match &l.problem {
                    Some(e) => {
                        let why = format!("{} ne se relit pas : {}", l.name(), labels::problem(e));
                        ui.colored_label(ui.visuals().error_fg_color, why)
                    }
                    None if l.follow => match l.origin.live {
                        Some(p) => ui
                            .label(format!("En direct avec {} : {}", p.name(), l.name()))
                            .on_hover_text("Ce que vous y changez se voit ici, même sans enregistrer"),
                        None => ui
                            .label(format!("Suit {}", l.name()))
                            .on_hover_text("Enregistrez la maquette : le dessin se met à jour tout seul"),
                    },
                    None => ui.weak(format!("Ne suit plus {}", l.name())),
                };
                if !l.apart.is_empty() {
                    ui.weak(format!("Caméras laissées de côté : {}", l.apart.join(", ")))
                        .on_hover_text("Elles regardent trop vers le haut ou le bas, de trop haut, ou leur angle est hors de 10 à 120°");
                }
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
                // 45G and 45D can be PF1 and PF2.
                let named = |m: &&perspectiva_construction::Mark| {
                    let mut walls = drawing.marks.iter().filter(|o| o.of_walls());
                    m.of_walls()
                        || m.layer == Layer::VanishingPoints && !walls.any(|o| o.at.distance(m.at) < 1e-6)
                };
                for m in drawing.marks.iter().filter(named) {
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
        action
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    fn work_with(&mut self, ctx: &egui::Context, session: &Session, asked: Programs) {
        use perspectiva_project::{has_open, read_open, send_camera, send_sheet};
        let wake = {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        };
        let (shared, view) = (self.session.clone(), session.document().view.clone());
        self.message = None;
        match asked {
            Programs::OpenPath(path) => {
                self.updating = false;
                self.open_path(ctx, path);
            }
            Programs::OpenLive(_) if self.reading.is_some() => {
                self.message = Some(("Une maquette est déjà en cours de lecture".into(), true));
            }
            Programs::OpenLive(program) => {
                self.reading = Some((program.name().into(), Reading::New));
                let followed = session.link().filter(|l| l.follow);
                let followed = followed.and_then(|l| l.origin.path.clone());
                let work = move || {
                    // The views and everything set on them stay.
                    if followed.is_some_and(|p| has_open(program, &p)) {
                        return Event::Followed;
                    }
                    let (origin, read) = match read_open(program, Adjustment::default()) {
                        Ok((origin, reading)) => (Some(origin), Ok(reading)),
                        Err(e) => (None, Err(e)),
                    };
                    let name = origin.as_ref().map_or(program.name(), |o| &o.name).to_owned();
                    Event::Model(Box::new(Model { name, origin, read }))
                };
                self.inbox.ask(work, wake);
            }
            Programs::Sheet => {
                self.message = Some(("Le dessin part sur sa feuille…".into(), false));
                let work = move || {
                    Event::Done(send_sheet(&shared, &view).map(|p| {
                        let done = if p.renewed { "remplacé" } else { "posé" };
                        format!("Dessin {done} sur la feuille {}", p.sheet)
                    }))
                };
                self.inbox.ask(work, wake);
            }
            Programs::Camera => {
                let shifted = session.document().observer.is_reframed();
                let work = move || {
                    Event::Done(send_camera(&shared, &view).map(|c| {
                        let frame = if shifted {
                            ". Son cadrage décalé n'existe pas là-bas : l'œil et le regard sont les mêmes"
                        } else {
                            ""
                        };
                        format!("Caméra {} placée dans {}{frame}", c.name, c.program.name())
                    }))
                };
                self.inbox.ask(work, wake);
            }
            Programs::Attend(startup, wanted) => {
                self.listed.at = None;
                let done = if wanted {
                    startup.enable()
                } else {
                    startup.disable()
                };
                self.message = Some(match done {
                    Ok(()) if wanted => (
                        "PERSPECTIVA s'ouvrira quand un bouton de BIMCraft ou SketchCraft le demande".into(),
                        false,
                    ),
                    Ok(()) => ("PERSPECTIVA ne s'ouvrira plus tout seul".into(), false),
                    Err(e) => (labels::problem(&e.into()), true),
                });
            }
            Programs::Buttons(extension, wanted) => {
                self.listed.at = None;
                let name = extension.program.name();
                let done = if wanted {
                    extension.install()
                } else {
                    extension.remove()
                };
                self.message = Some(match done {
                    Ok(()) if wanted => (
                        format!("Boutons installés : redémarrez {name} pour les voir"),
                        false,
                    ),
                    Ok(()) => (format!("Boutons retirés de {name}"), false),
                    Err(e) => (labels::problem(&e.into()), true),
                });
            }
        }
    }

    fn apply(&mut self, ctx: &egui::Context, session: &mut Session, action: Action) {
        let wake = {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        };
        let base = {
            let safe = file_name(&session.document().name);
            if safe.is_empty() {
                "perspective".to_owned()
            } else {
                safe
            }
        };
        let export = |name: String, extension: &str, work: Box<Export>| {
            let d = session.document().clone();
            let said = Some((format!("Préparation de {name}…"), false));
            self.inbox
                .make(name, extension.into(), move || work(&d), wake.clone());
            said
        };
        let result = match action {
            Action::Undo => {
                self.tools.rest();
                session.undo();
                Ok(())
            }
            Action::Redo => {
                self.tools.rest();
                session.redo();
                Ok(())
            }
            Action::Replace(d) => {
                self.show_whole(&d);
                session.replace(*d, None).map(|()| session.unlink())
            }
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            Action::Programs(asked) => {
                self.work_with(ctx, session, asked);
                return;
            }
            Action::Follow(follow) => {
                session.follow_link(follow);
                Ok(())
            }
            Action::ComeBack => {
                let done = self.mirror.come_back(session);
                self.show_whole(&session.document().clone());
                done
            }
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            Action::Share(false) => {
                self.share.stop();
                self.inviting = false;
                Ok(())
            }
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            Action::Share(true) => {
                self.message = self.share.start(&self.session).err().map(|e| {
                    self.inviting = false;
                    (labels::not_shown(&e), true)
                });
                return;
            }
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            Action::KeepSheets(keep) => session.keep_sheets(keep),
            Action::Adjust(adjustment) => match &session.document().maquette {
                Some(m) if self.reading.is_none() => m.glb().map(|glb| {
                    let name = session.document().name.clone();
                    self.reading = Some((name.clone(), Reading::Adjusted(adjustment)));
                    self.inbox.adjust(name, glb, adjustment, wake);
                }),
                _ => Ok(()),
            },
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
            Action::Export(f) => {
                let name = format!("{base}.{}", f.extension());
                self.message = export(name, f.extension(), Box::new(move |d| d.export(f, 300.0)));
                return;
            }
            Action::ExportBoards(every) => {
                let name = format!("{base} - construction.pdf");
                self.message = export(name, "pdf", Box::new(move |d| d.export_boards(every)));
                return;
            }
            Action::ExportExercise(kind, object) => {
                let name = format!("{base} - exercice.pdf");
                let work = move |d: &Document| d.export_exercise(kind, object.as_deref());
                self.message = export(name, "pdf", Box::new(work));
                return;
            }
            Action::ExportViews(f) => {
                let extension = Document::views_extension(f);
                let name = format!("{base} - vues {}.{extension}", f.extension());
                self.message = export(
                    name,
                    extension,
                    Box::new(move |d| Ok(d.export_views(f, 300.0)?.0)),
                );
                return;
            }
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
            if self.built.document.view != session.document().view {
                self.tools.rest();
            }
            let (old, new) = (&self.built.document, session.document());
            if (old.plan, old.sketch) != (new.plan, new.sketch) {
                self.paper.fit(new.shows_everything());
            }
            // An AI may have opened it, or an undo brought it back.
            if self.built.update(&session, busy) {
                self.space.frame(&self.built.world.volume);
                self.paper.fit(false);
                self.plan.fit();
            }
            self.view = session.document().view_request(self.view);
        }
        self.built.receive(Duration::ZERO);
        if self.built.is_late() && self.built.coming.is_none() && !busy {
            self.built.draw();
        }
        let mut d = session.document().clone();
        let mut action = None;
        ctx.input_mut(|i| {
            // The one with one more key first: the other would take it.
            if i.consume_shortcut(&REDO_THERE) || i.consume_shortcut(&REDO) {
                action = Some(Action::Redo);
            } else if i.consume_shortcut(&UNDO) {
                action = Some(Action::Undo);
            } else if i.consume_shortcut(&OPEN) {
                action = Some(Action::Open);
            } else if i.consume_shortcut(&SAVE) {
                action = Some(Action::Save);
            }
        });

        let (touched, wish) = hands::ask(&ctx, |h| (h.touched() && h.rests(), h.wish()));
        action = match wish {
            Some(Wish::Undo) => Some(Action::Undo),
            Some(Wish::Redo) => Some(Action::Redo),
            None => action,
        };
        if touched && !self.roomy {
            // Not under a finger: it would leave from another button than the one it came to.
            ctx.request_repaint();
        }
        if touched && !self.roomy && !busy && !ctx.input(|i| i.pointer.any_released()) {
            (self.roomy, self.large) = (true, true);
            make_room(&ctx);
        }

        // What an iPad keeps for itself: its clock above, the bar that leads home below.
        let (whole, ours) = (ctx.viewport_rect(), ctx.content_rect());
        for (panel, kept) in [
            (Panel::top("above"), ours.top() - whole.top()),
            (Panel::bottom("below"), whole.bottom() - ours.bottom()),
            (Panel::left("before"), ours.left() - whole.left()),
            (Panel::right("after"), whole.right() - ours.right()),
        ] {
            if kept > 0.0 {
                let bare = egui::Frame::new().fill(ctx.global_style().visuals.panel_fill);
                panel
                    .exact_size(kept)
                    .frame(bare)
                    .show_separator_line(false)
                    .show(ui, |_| {});
            }
        }
        let width = ours.width();
        Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            action = self.top(ui, &mut d, &session).or(action.take());
            ui.add_space(4.0);
        });
        Panel::bottom("status").show(ui, |ui| {
            action = self.status(ui, &d, &session).or(action.take());
        });
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
        {
            action = self.invitation(&ctx).or(action.take());
        }
        if width >= WIDE {
            Panel::left("model")
                .default_size(250.0)
                .show(ui, |ui| self.model(ui, &mut d));
            Panel::right("settings")
                .default_size(320.0)
                .show(ui, |ui| self.settings(ui, &mut d));
            if !self.large {
                Panel::left("space")
                    .default_size((width - 590.0) * 0.48)
                    .show(ui, |ui| self.site(ui, &mut d, frame));
            }
            egui::CentralPanel::default().show(ui, |ui| self.drawing(ui, &mut d, frame));
        } else {
            if width >= self.medium() && self.pane == Pane::Settings {
                self.pane = Pane::Drawing;
            }
            if width >= self.medium() && !(self.bare && self.pane == Pane::Drawing) {
                Panel::right("settings")
                    .default_size(320.0)
                    .show(ui, |ui| self.settings(ui, &mut d));
            }
            egui::CentralPanel::default().show(ui, |ui| match self.pane {
                Pane::Drawing => self.drawing(ui, &mut d, frame),
                Pane::Plan => self.plan(ui, &mut d),
                Pane::Space => self.space(ui, &mut d, frame),
                Pane::Model => self.model(ui, &mut d),
                Pane::Settings => self.settings(ui, &mut d),
            });
        }

        action = action.or(self.adjusting.take().map(Action::Adjust));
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
        if self.kept != session.revision() && frame.storage().is_some() {
            // What is not kept yet is at the next frame after a while, which nothing else may bring.
            ctx.request_repaint_after(KEEP_AFTER);
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            self.gesture += 1;
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let session = lock(&self.session);
        let linked = session.link().and_then(|l| l.origin.path.clone());
        if linked != self.linked && self.recalled.is_none() {
            let path = linked.as_deref().and_then(|p| p.to_str());
            storage.set_string(LINK, path.unwrap_or_default().into());
            self.linked = linked;
        }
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
        KEEP_AFTER
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use perspectiva_project::Maquette;

    fn house() -> Document {
        let glb = include_bytes!("../../../fixtures/bimcraft/maison.glb");
        Document::from_maquette("maison", Maquette::from_glb(glb).unwrap())
    }

    /// What is changed faster than it is drawn: the window is never held, and ends with the drawing of
    /// the last state, as if it had been waited for each time.
    #[test]
    fn the_last_drawing_asked_for_is_the_one_shown() {
        let mut session = Session::new(house());
        let mut built = Built::new(&session, egui::Context::default());
        built.patience = Some(Duration::ZERO);
        let mut behind = 0;
        for step in 0..12 {
            let mut d = session.document().clone();
            let mut o = d.observer;
            (o.x, o.y) = (o.x + 0.05 * f64::from(step), o.y - 0.03);
            d.observer = o;
            if step % 4 == 3 {
                d.light = Some(d.default_light());
            }
            session.replace(d, None).unwrap();
            built.update(&session, step % 2 == 0);
            behind += usize::from(built.is_late());
        }
        assert!(behind > 0, "nothing was made beside the window");
        built.receive(Duration::from_secs(60));
        built.patience = None;
        while built.is_late() {
            built.receive(Duration::from_secs(60));
        }
        let shown = built.drawing.as_ref().unwrap();
        assert_eq!(*shown, session.document().drawing().unwrap());
    }

    /// The drawing of a building closed meanwhile is not shown in the next one.
    #[test]
    fn a_drawing_of_another_model_is_left_aside() {
        let mut session = Session::new(house());
        let mut built = Built::new(&session, egui::Context::default());
        built.patience = Some(Duration::ZERO);
        let mut d = session.document().clone();
        d.light = Some(d.default_light());
        session.replace(d, None).unwrap();
        built.update(&session, false);
        session.replace(Document::new(Template::Cube), None).unwrap();
        built.update(&session, false);
        built.patience = None;
        while built.is_late() {
            built.receive(Duration::from_secs(60));
        }
        assert_eq!(
            *built.drawing.as_ref().unwrap(),
            session.document().drawing().unwrap()
        );
    }
}
