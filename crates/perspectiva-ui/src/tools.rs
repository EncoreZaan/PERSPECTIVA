//! What is done with a finger or a pointer on the drawing: choosing a line, measuring, writing,
//! drawing and rubbing out. Where things are and what they meet is asked of the drawing.

use crate::hands;
use crate::layers::{self, ink, strokes};
use crate::paper::{Page, line};
use crate::{
    labels,
    panels::{metres, number, written},
};
use egui::{Color32, Key, Order, Pos2, RichText, Shape, Slider, Stroke, Ui, Vec2};
use perspectiva_construction::{
    Circle, Drawing, Layer, LineStyle, Note, Retouch, RetouchKind, Touched, by_width, flowing,
    metres as length, outline, simplified,
};
use perspectiva_geometry::{Plane3, Point2, Point3, Vector3};
use perspectiva_project::{Annotation, Document, PlacedCircle};
use perspectiva_projection::Projector;
use perspectiva_scene::Scene;

/// How near a pointer has to come, in screen points: a mouse, a finger, which hides what it points at,
/// and a pen.
const REACH: [f64; 3] = [14.0, 24.0, 12.0];
/// How hard a pen presses when it writes, of what it can: its line has then the width chosen.
const WRITING: f32 = 0.24;
/// How much thinner and wider its line may be.
const SWELL: [f32; 2] = [0.35, 2.4];
/// How near the direction of a line has to be to that of a vanishing line, radians.
const AIM: f64 = 0.07;
const ACCENT: Color32 = Color32::from_rgb(230, 120, 0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    /// Chooses lines and moves the paper.
    #[default]
    Choose,
    Dimension,
    Text,
    Pencil,
    Line,
    Circle,
    Eraser,
}

impl Tool {
    const ALL: [(Self, &'static str, &'static str); 7] = [
        (
            Self::Choose,
            "Choisir",
            "Touchez un trait pour le régler ; tirez pour déplacer la feuille",
        ),
        (Self::Dimension, "Cote", "Mesure entre deux angles de la maquette"),
        (Self::Text, "Texte", "Écrit sur le dessin"),
        (Self::Pencil, "Crayon", "Trait à main levée"),
        (
            Self::Line,
            "Ligne",
            "Trait droit, attiré par les angles et les points de fuite",
        ),
        (
            Self::Circle,
            "Cercle",
            "Cercle posé sur une surface, dessiné en perspective",
        ),
        (
            Self::Eraser,
            "Gomme",
            "Efface ce qu'elle touche ; Annuler le ramène",
        ),
    ];

    /// Whether it draws, which a hand holding a pen leaves to it.
    fn draws(self) -> bool {
        matches!(self, Self::Pencil | Self::Line | Self::Circle | Self::Eraser)
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Choose => "Touchez un trait, une cote ou un texte pour le régler.",
            Self::Dimension => "Touchez un angle de la maquette, puis un autre.",
            Self::Text => "Touchez où écrire, ou tirez depuis ce que vous désignez.",
            Self::Pencil => "Dessinez. Deux doigts déplacent la feuille.",
            Self::Line => "Tirez d'un point à l'autre : la ligne suit les angles et les points de fuite.",
            Self::Circle => "Appuyez au centre, sur une surface, puis tirez jusqu'au bord.",
            Self::Eraser => "Frottez. Deux doigts déplacent la feuille.",
        }
    }
}

/// A text being written.
struct Writing {
    at: Point2,
    leader: Option<Point2>,
    text: String,
    /// The box has just opened.
    new: bool,
}

pub struct Tools {
    pub tool: Tool,
    /// What was chosen on the drawing.
    pub touched: Option<Touched>,
    pen: LineStyle,
    /// Width of the eraser, millimetres on paper.
    rubber: f64,
    construction_only: bool,
    /// Height of the letters, millimetres on paper.
    letters: f64,
    stroke: Vec<Point2>,
    /// Width of the stroke at each of its points, as a pen presses.
    widths: Vec<f32>,
    /// Whether the line follows how hard the pen presses.
    swells: bool,
    /// Whether a finger draws too once there is a pen, instead of moving the paper.
    fingers: bool,
    /// How near what points now has to come, screen points.
    reach: f64,
    /// Two fingers came during a stroke: nothing more until they leave.
    dropped: bool,
    first: Option<(Point2, Point3)>,
    /// Middle of the circle being drawn, the normal of the face it is on, and its radius.
    circle: Option<(Point3, Vector3, f64)>,
    writing: Option<Writing>,
    /// The text being moved, and where the pointer was.
    moving: Option<(usize, Point2)>,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            tool: Tool::Choose,
            touched: None,
            pen: LineStyle {
                color: [0, 0, 0],
                width: 0.35,
                opacity: 1.0,
                dash: None,
            },
            rubber: 5.0,
            construction_only: false,
            letters: 3.0,
            stroke: Vec::new(),
            widths: Vec::new(),
            swells: true,
            fingers: false,
            reach: REACH[0],
            dropped: false,
            first: None,
            circle: None,
            writing: None,
            moving: None,
        }
    }
}

impl Tools {
    /// Leaves what was being done, and what was chosen in a drawing that is no more.
    pub fn rest(&mut self) {
        self.touched = None;
        self.stop();
    }

    fn stop(&mut self) {
        self.stroke.clear();
        (self.first, self.circle, self.writing, self.moving) = (None, None, None, None);
    }

    /// Whether one finger moves the paper.
    pub fn pans(&self, ctx: &egui::Context) -> bool {
        self.moving.is_none() && (self.tool == Tool::Choose || self.leaves(ctx))
    }

    /// Whether what points now is a finger that leaves drawing to the pen.
    fn leaves(&self, ctx: &egui::Context) -> bool {
        self.tool.draws() && !self.fingers && hands::ask(ctx, |h| h.has_pen() && h.by_finger())
    }

    /// What is only of use to those who have a pen.
    fn with_pen(&mut self, ui: &mut Ui) {
        if !hands::ask(ui.ctx(), |h| h.has_pen()) {
            return;
        }
        if self.tool == Tool::Pencil {
            ui.checkbox(&mut self.swells, "Suivre la pression")
                .on_hover_text("Plus le stylet appuie, plus le trait est épais");
        }
        ui.checkbox(&mut self.fingers, "Dessiner aussi au doigt")
            .on_hover_text("Sinon, un doigt déplace la feuille et seul le stylet dessine");
    }

    /// The tools, and the settings of the one in hand or of what was chosen.
    pub fn bar(&mut self, ui: &mut Ui, d: &mut Document, world: &Scene, layer: &mut Option<Layer>) {
        ui.horizontal_wrapped(|ui| {
            for (tool, name, about) in Tool::ALL {
                if ui
                    .selectable_label(self.tool == tool, name)
                    .on_hover_text(about)
                    .clicked()
                {
                    self.tool = tool;
                    self.rest();
                }
            }
        });
        ui.horizontal_wrapped(|ui| match self.tool {
            Tool::Choose if self.touched.is_some() => self.chosen(ui, d, world, layer),
            Tool::Pencil | Tool::Line => {
                strokes(ui, &mut self.pen);
                let mut percents = self.pen.opacity * 100.0;
                let drag = number(&mut percents)
                    .range(5.0..=100.0)
                    .max_decimals(0)
                    .suffix(" %");
                if ui.add(drag).on_hover_text("Opacité").changed() {
                    self.pen.opacity = percents / 100.0;
                }
                self.with_pen(ui);
            }
            Tool::Eraser => {
                let label = ui.label("Taille").id;
                ui.add(
                    Slider::new(&mut self.rubber, 1.0..=40.0)
                        .suffix(" mm")
                        .custom_parser(written)
                        .max_decimals(0),
                )
                .labelled_by(label);
                ui.checkbox(&mut self.construction_only, "La construction seulement")
                    .on_hover_text("Laisse le dessin, ses ombres, les cotes et les textes");
                self.with_pen(ui);
            }
            Tool::Text => {
                height(ui, &mut self.letters);
                ui.weak(self.tool.hint());
            }
            Tool::Circle if self.circle.is_some_and(|c| c.2 > 0.0) => {
                if let Some((_, _, r)) = self.circle {
                    ui.label(format!("Rayon {}", length(r)));
                }
            }
            Tool::Dimension if self.first.is_some() => {
                ui.weak("Touchez l'autre angle.");
            }
            _ => {
                ui.weak(self.tool.hint());
                if self.tool == Tool::Circle {
                    self.with_pen(ui);
                }
            }
        });
    }

    fn chosen(&mut self, ui: &mut Ui, d: &mut Document, world: &Scene, layer: &mut Option<Layer>) {
        let Some(touched) = self.touched else { return };
        let which = d.annotation(touched);
        let mut remove = false;
        let mut delete = |ui: &mut Ui| remove |= ui.button("Supprimer").clicked();
        match which {
            Some(Annotation::Dimension(i)) => {
                let Some(m) = d.dimensions.get_mut(i) else { return };
                let measured = Point3::from_array(m.a).distance(Point3::from_array(m.b));
                let mut text = m.text.clone().unwrap_or_default();
                ui.label(RichText::new("Cote").strong());
                let edit = egui::TextEdit::singleline(&mut text)
                    .desired_width(90.0)
                    .align(egui::Align2::LEFT_CENTER)
                    .hint_text(length(measured));
                if ui.add(edit).on_hover_text("Vide : la longueur mesurée").changed() {
                    m.text = Some(text).filter(|t| !t.is_empty());
                }
                let offset = Vector3::from_array(m.offset);
                let mut away = offset.length();
                let label = ui.label("Écart").id;
                let changed = ui
                    .add(metres(&mut away, 0.02..=20.0))
                    .labelled_by(label)
                    .changed();
                if let Some(way) = offset.try_normalize().filter(|_| changed) {
                    m.offset = (way * away).to_array();
                }
                if ui.button("Autre côté").clicked() {
                    m.offset = (-offset).to_array();
                }
                delete(ui);
            }
            Some(Annotation::Note(i)) => {
                let Some(n) = d.notes.get_mut(i) else { return };
                ui.label(RichText::new("Texte").strong());
                ui.add(
                    egui::TextEdit::singleline(&mut n.text)
                        .align(egui::Align2::LEFT_CENTER)
                        .desired_width(180.0),
                );
                height(ui, &mut n.height);
                delete(ui);
            }
            Some(Annotation::Circle(i)) => {
                let Some(c) = d.circles.get_mut(i) else { return };
                let label = ui.label(RichText::new("Rayon du cercle").strong()).id;
                ui.add(metres(&mut c.radius, 0.01..=1000.0)).labelled_by(label);
                delete(ui);
            }
            Some(Annotation::Retouch(_)) => {
                ui.label(RichText::new("Trait à la main").strong());
                delete(ui);
            }
            None => self.scene_line(ui, d, world, touched, layer),
        }
        let key = ui.memory(|m| m.focused().is_none())
            && ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace));
        if let Some(which) = which.filter(|_| remove || key) {
            d.remove_annotation(which);
            self.touched = None;
        }
    }

    /// A line of the model or of the construction.
    fn scene_line(
        &mut self,
        ui: &mut Ui,
        d: &mut Document,
        world: &Scene,
        touched: Touched,
        layer: &mut Option<Layer>,
    ) {
        let l = touched.layer;
        let object = touched.object.and_then(|i| world.objects.get(i));
        ui.label(RichText::new(labels::layer(l)).strong())
            .on_hover_text(labels::about(l));
        let mut style = d.styles.of(l, d.palette);
        let slider = Slider::new(&mut style.opacity, 0.0..=1.0)
            .step_by(0.01)
            .show_value(false);
        if ui.add(slider).on_hover_text("Opacité de ces traits").changed() {
            d.styles.0.insert(l, style);
        }
        if ui.button("Masquer ces traits").clicked() {
            d.show_layer(l, false);
            self.touched = None;
            *layer = None;
        }
        if let Some(o) = object {
            ui.separator();
            ui.label(labels::object(o));
            layers::alone(ui, d, &o.id);
            if ui.button("Masquer l'objet").clicked() {
                d.hidden.insert(o.id.clone());
                self.touched = None;
            }
        }
    }

    /// Works with the pointer on the page. `scene` gives what is drawn, for what is put on its faces.
    pub fn work(
        &mut self,
        ui: &Ui,
        page: &Page,
        drawing: &Drawing,
        d: &mut Document,
        layer: &mut Option<Layer>,
        scene: impl FnOnce() -> Scene,
    ) {
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.stop();
            self.touched = None;
            self.tool = Tool::Choose;
        }
        let leaves = self.leaves(ui.ctx());
        let down =
            page.response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down()) && !leaves;
        if ui.input(|i| i.pointer.primary_pressed()) {
            // A pen takes over from the hand that came first.
            self.stroke.clear();
            self.circle = None;
        }
        self.reach = hands::ask(ui.ctx(), |h| match (h.by_finger(), h.path().is_empty()) {
            (true, _) => REACH[1],
            (false, false) => REACH[2],
            _ => REACH[0],
        })
        .max(REACH[2]);
        if page.pinched {
            self.stroke.clear();
            self.circle = None;
            self.dropped = true;
        } else if !ui.input(|i| i.pointer.any_down()) {
            // The frame a finger leaves in ends what it did, unless there were two.
            if std::mem::take(&mut self.dropped) {
                return;
            }
        }
        if self.dropped {
            return;
        }
        let pointer = page.response.interact_pointer_pos().or(page.response.hover_pos());
        let pointer = pointer.filter(|_| !leaves);
        let reach = self.reach / page.screen.k;
        match self.tool {
            Tool::Choose => self.choose(ui, page, drawing, d, layer, down),
            Tool::Dimension => self.measure(page, drawing, d, pointer),
            Tool::Text => self.write(ui, page, d, down),
            Tool::Pencil => {
                if down {
                    self.follow(ui, page);
                    let mut shapes = Vec::new();
                    for (points, style) in by_width(&self.stroke, &self.widths, self.pen) {
                        let pen = Stroke::new((style.width * crate::paper::LINE).max(0.5), ink(&style));
                        let points: Vec<Pos2> = points.iter().map(|p| page.screen.at(*p)).collect();
                        line(&mut shapes, &points, pen, style.dash);
                    }
                    page.painter.extend(shapes);
                } else if !self.stroke.is_empty() {
                    let widths = std::mem::take(&mut self.widths);
                    let all = widths.iter().map(|w| f64::from(*w)).chain(std::iter::repeat(0.0));
                    let told: Vec<_> = std::mem::take(&mut self.stroke).into_iter().zip(all).collect();
                    let (points, thick): (Vec<Point2>, Vec<f64>) =
                        flowing(&told, 0.3 / page.screen.k).into_iter().unzip();
                    if points.len() > 1 {
                        self.keep(d, &points, RetouchKind::Stroke(self.pen));
                        if let Some(r) = d.retouches.last_mut().filter(|_| widths.len() == told.len()) {
                            r.widths = thick.into_iter().map(|w| w as f32).collect();
                        }
                    }
                }
            }
            Tool::Line => self.straight(page, drawing, d, down, reach),
            Tool::Circle => self.round(page, d, down, scene),
            Tool::Eraser => {
                let radius = self.rubber / page.scale / 2.0;
                if let Some(p) = pointer {
                    let size = (radius * page.screen.k) as f32;
                    page.painter.circle(
                        p,
                        size,
                        Color32::from_white_alpha(120),
                        Stroke::new(1.0, Color32::GRAY),
                    );
                }
                if down {
                    self.follow(ui, page);
                    let points = self.stroke.iter().map(|p| page.screen.at(*p)).collect();
                    let width = (2.0 * radius * page.screen.k) as f32;
                    let wiped = Stroke::new(width, Color32::from_white_alpha(170));
                    page.painter.add(Shape::line(points, wiped));
                } else if !self.stroke.is_empty() {
                    let points = simplified(&std::mem::take(&mut self.stroke), radius / 20.0);
                    let construction_only = self.construction_only;
                    let kind = RetouchKind::Eraser {
                        radius,
                        construction_only,
                    };
                    self.keep(d, &points, kind);
                }
            }
        }
    }

    /// Adds where the pointer went since the last frame to the stroke.
    fn follow(&mut self, ui: &Ui, page: &Page) {
        let mut went = hands::ask(ui.ctx(), |h| h.path().to_vec());
        if went.is_empty() {
            went = ui.input(|i| {
                let moves = i.events.iter().filter_map(|e| match e {
                    egui::Event::PointerMoved(p) => Some(*p),
                    _ => None,
                });
                moves.chain(i.pointer.interact_pos()).map(|p| (p, None)).collect()
            });
            // What came before the button was pressed is not of the stroke.
            let from = usize::from(self.stroke.is_empty()) * went.len().saturating_sub(1);
            went.drain(..from);
        }
        if self.stroke.is_empty() {
            self.widths.clear();
        }
        for (p, force) in went {
            let p = page.screen.back(p);
            let far = |l: &Point2| l.distance(p) * page.screen.k > 0.5;
            if !self.stroke.last().is_none_or(far) {
                continue;
            }
            if let Some(f) = force.filter(|_| self.swells && self.widths.len() == self.stroke.len()) {
                let swell = (SWELL[0] + (1.0 - SWELL[0]) * f / WRITING).min(SWELL[1]);
                let wide = (self.pen.width * swell).clamp(0.01, 10.0);
                // A sensor trembles: half of each step, as the hand has no time to make them.
                let last = self.widths.last().map_or(wide, |l| (l + wide) / 2.0);
                self.widths.push(last);
            }
            self.stroke.push(p);
        }
    }

    /// From a point to what is written of it: out from under a finger.
    fn beside(&self) -> Vec2 {
        if self.reach > REACH[0] {
            Vec2::new(-20.0, -56.0)
        } else {
            Vec2::new(12.0, -12.0)
        }
    }

    fn keep(&self, d: &mut Document, points: &[Point2], kind: RetouchKind) {
        d.show_layer(Layer::Retouch, true);
        d.retouches.push(Retouch {
            view: d.view.clone(),
            points: points.iter().map(|p| p.to_array()).collect(),
            widths: Vec::new(),
            kind,
        });
    }

    fn choose(
        &mut self,
        ui: &Ui,
        page: &Page,
        drawing: &Drawing,
        d: &mut Document,
        layer: &mut Option<Layer>,
        down: bool,
    ) {
        let text_at = |p: Pos2| page.texts.iter().rev().find(|(r, _)| r.contains(p)).map(|t| t.1);
        if let Some((i, from)) = self.moving {
            let to = page.response.interact_pointer_pos().filter(|_| down);
            let Some(to) = to else {
                self.moving = None;
                return;
            };
            let to = page.screen.back(to);
            if let Some(n) = d.notes.get_mut(i) {
                n.at = (Point2::from_array(n.at) + to - from).to_array();
            }
            self.moving = Some((i, to));
            return;
        }
        // A press on a text takes hold of it.
        if down
            && ui.input(|i| i.pointer.any_pressed())
            && let Some(p) = page.response.interact_pointer_pos()
            && let Some(t) = text_at(p)
            && let Some(Annotation::Note(i)) = d.annotation(t)
        {
            self.touched = Some(t);
            self.moving = Some((i, page.screen.back(p)));
            return;
        }
        let Some(p) = page
            .response
            .interact_pointer_pos()
            .filter(|_| page.response.clicked())
        else {
            return;
        };
        let near = self.reach * 0.7 / page.screen.k;
        let line = || drawing.touched(page.screen.back(p), near, |l| d.shows(l));
        self.touched = text_at(p).or_else(line);
        *layer = self.touched.map(|t| t.layer);
    }

    fn measure(&mut self, page: &Page, drawing: &Drawing, d: &mut Document, pointer: Option<Pos2>) {
        let near =
            pointer.and_then(|p| drawing.corner_near(page.screen.back(p), 1.6 * self.reach / page.screen.k));
        let ring = Stroke::new(2.0, ACCENT);
        if let Some((at, _)) = near {
            page.painter.circle_stroke(page.screen.at(at), 7.0, ring);
        }
        if let Some((from, start)) = self.first {
            if let Some((at, end)) = near {
                page.painter.text(
                    page.screen.at(at) + self.beside(),
                    egui::Align2::LEFT_BOTTOM,
                    length(start.distance(end)),
                    egui::FontId::proportional(15.0),
                    ACCENT,
                );
            }
            let from = page.screen.at(from);
            page.painter.circle_filled(from, 4.0, ACCENT);
            if let Some(to) = near.map(|n| page.screen.at(n.0)).or(pointer) {
                page.painter.line_segment([from, to], ring);
            }
        }
        let Some(corner) = near.filter(|_| page.response.clicked()) else {
            return;
        };
        match self.first.take() {
            None => self.first = Some(corner),
            Some((_, a)) if a.distance(corner.1) > 1e-4 => {
                d.show_layer(Layer::Dimensions, true);
                // The camera was just drawn from: it is sound.
                let _ = d.add_dimension(a.to_array(), corner.1.to_array(), None, None);
            }
            Some(_) => {}
        }
    }

    fn write(&mut self, ui: &Ui, page: &Page, d: &mut Document, down: bool) {
        if let Some(w) = &mut self.writing {
            let size = (self.letters * 1.44 * page.screen.k / page.scale).clamp(12.0, 60.0) as f32;
            let mut at = page.screen.at(w.at) - Vec2::new(4.0, size);
            if hands::ask(ui.ctx(), |h| h.touched()) {
                // The keyboard of a tablet covers the lower half of the screen.
                at.y = at.y.min(ui.ctx().content_rect().height() * 0.4);
            }
            if let Some(from) = w.leader {
                let ends = [page.screen.at(from), page.screen.at(w.at)];
                page.painter.line_segment(ends, Stroke::new(1.0, Color32::BLACK));
            }
            let area = egui::Area::new(egui::Id::unique("writing"))
                .order(Order::Foreground)
                .fixed_pos(at);
            let done = area.show(ui.ctx(), |ui| {
                let edit = egui::TextEdit::singleline(&mut w.text)
                    .font(egui::FontId::proportional(size))
                    .desired_width(220.0)
                    .hint_text("Texte");
                let r = ui.add(edit);
                if std::mem::take(&mut w.new) {
                    r.request_focus();
                    return false;
                }
                // The key that ends it is only known to have at the next frame, which on a tablet nothing
                // else brings.
                if ui.input(|i| !i.events.is_empty()) {
                    ui.ctx().request_repaint();
                }
                r.lost_focus()
            });
            if done.inner
                && let Some(w) = self.writing.take()
                && !w.text.trim().is_empty()
            {
                d.show_layer(Layer::Notes, true);
                d.notes.push(Note {
                    view: d.view.clone(),
                    at: w.at.to_array(),
                    text: w.text.trim().to_owned(),
                    height: self.letters,
                    leader: w.leader.map(|p| p.to_array()),
                });
            }
            return;
        }
        if down {
            let Some(p) = page.response.interact_pointer_pos() else {
                return;
            };
            let p = page.screen.back(p);
            self.stroke.truncate(1);
            self.stroke.push(p);
            if let [from, to] = self.stroke[..] {
                let ends = [page.screen.at(from), page.screen.at(to)];
                page.painter.line_segment(ends, Stroke::new(1.0, Color32::BLACK));
            }
            return;
        }
        let stroke = std::mem::take(&mut self.stroke);
        let (Some(from), Some(to)) = (stroke.first(), stroke.last()) else {
            return;
        };
        self.writing = Some(Writing {
            at: *to,
            leader: (from.distance(*to) * page.screen.k > self.reach).then_some(*from),
            text: String::new(),
            new: true,
        });
    }

    fn straight(&mut self, page: &Page, drawing: &Drawing, d: &mut Document, down: bool, reach: f64) {
        let snap = |p: Point2| {
            let points = drawing.marks.iter().filter(|m| m.cross()).map(|m| m.at);
            let mark = points
                .filter(|q| q.distance(p) <= reach)
                .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)));
            drawing.corner_near(p, reach).map(|c| c.0).or(mark)
        };
        if down {
            let Some(p) = page.response.interact_pointer_pos() else {
                return;
            };
            let p = page.screen.back(p);
            let from = *self.stroke.first().unwrap_or(&snap(p).unwrap_or(p));
            let (to, name) = match snap(p).filter(|q| *q != from) {
                Some(q) => (q, None),
                None => drawing.aimed(from, p, AIM),
            };
            self.stroke = vec![from, to];
            let ends = [page.screen.at(from), page.screen.at(to)];
            let pen = Stroke::new((self.pen.width * crate::paper::LINE).max(0.5), ink(&self.pen));
            let mut shapes = Vec::new();
            line(&mut shapes, &ends, pen, self.pen.dash);
            page.painter.extend(shapes);
            if let Some(name) = name {
                page.painter.text(
                    ends[1] + self.beside(),
                    egui::Align2::LEFT_BOTTOM,
                    name,
                    egui::FontId::proportional(15.0),
                    ACCENT,
                );
            }
            return;
        }
        if let [from, to] = std::mem::take(&mut self.stroke)[..]
            && from.distance(to) * page.screen.k > 4.0
        {
            self.keep(d, &[from, to], RetouchKind::Stroke(self.pen));
        }
    }

    fn round(&mut self, page: &Page, d: &mut Document, down: bool, scene: impl FnOnce() -> Scene) {
        let Ok(projector) = Projector::new(&d.camera()) else {
            return;
        };
        if !down {
            if let Some((center, normal, radius)) = self.circle.take()
                && radius >= 0.01
            {
                d.show_layer(Layer::Circles, true);
                // It is on the model: every view shows it.
                d.circles.push(PlacedCircle {
                    view: String::new(),
                    center: center.to_array(),
                    normal: normal.to_array(),
                    radius,
                });
            }
            return;
        }
        let Some(p) = page.response.interact_pointer_pos() else {
            return;
        };
        let ray = projector.sight(page.screen.back(p));
        let Some((center, normal, radius)) = &mut self.circle else {
            self.circle = scene().hit(&ray).map(|(_, at, normal)| (at, normal, 0.0));
            return;
        };
        if let Some(t) = Plane3::through(*center, *normal).and_then(|f| f.intersect(&ray)) {
            // To the centimetre, as furniture is.
            *radius = (ray.at(t).distance(*center) * 100.0).round() / 100.0;
        }
        if let Some(c) = projector.project(*center) {
            page.painter.circle_filled(page.screen.at(c), 3.0, ACCENT);
        }
        if *radius > 0.0 {
            let circle = Circle {
                center: *center,
                normal: *normal,
                radius: *radius,
            };
            let pieces = outline(&circle, &projector).into_iter();
            let ends =
                pieces.map(|s| Shape::line_segment(s.map(|p| page.screen.at(p)), Stroke::new(2.0, ACCENT)));
            page.painter.extend(ends);
        }
    }
}

fn height(ui: &mut Ui, letters: &mut f64) {
    let label = ui.label("Hauteur").id;
    let drag = number(letters)
        .range(1.0..=50.0)
        .speed(0.1)
        .max_decimals(1)
        .suffix(" mm");
    ui.add(drag)
        .on_hover_text("Hauteur des lettres sur le papier")
        .labelled_by(label);
}
