use crate::hands;
use egui::{Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use perspectiva_geometry::{Point2, UprightBox};
use perspectiva_project::{Document, Observer, Section};
use perspectiva_scene::Plan;

const CAMERA: Color32 = Color32::from_rgb(210, 50, 40);
const OTHERS: Color32 = Color32::from_rgb(110, 120, 135);
const ROOM: Color32 = Color32::from_rgb(60, 120, 200);
const CUT: Color32 = Color32::from_rgb(190, 95, 0);
/// How near a finger has to be to take a handle, points.
const REACH: f32 = 20.0;

/// What a click on the plan does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tool {
    #[default]
    Look,
    /// Places a camera: where it stands, then what it looks at. Holds the first point once given.
    Camera(Option<Point2>),
    /// Frames the room clicked.
    Room,
    /// Cuts the building open along a line, given by its two ends. Holds the first once given.
    Cut(Option<Point2>),
}

#[derive(Clone, Copy, PartialEq)]
enum Handle {
    Eye,
    Target,
    /// A cut, by its rank in the project.
    Cut(usize),
}

pub enum Change {
    /// A new camera, from the eye to the target.
    Place(Point2, Point2),
    /// The camera in use, moved.
    Move(Point2, Point2),
    Frame(Point2),
    Open(String),
    Cut(Point2, Point2),
    /// A cut to bring to a point.
    Slide(usize, Point2),
}

/// The plan of a storey, with the cameras on it.
#[derive(Default)]
pub struct PlanView {
    /// Point in the middle, metres, and screen points for a metre. None shows all of it, once: a
    /// plan that followed its camera would slip away under the hand moving it.
    placed: Option<(Point2, f64)>,
    /// The size all of it was shown in, until one moves it: a tablet that is turned shows it all again.
    whole: Vec2,
    pub tool: Tool,
    grabbed: Option<Handle>,
}

struct Map {
    view: Rect,
    centre: Point2,
    k: f64,
}

impl Map {
    fn at(&self, p: Point2) -> Pos2 {
        let d = (p - self.centre) * self.k;
        self.view.center() + Vec2::new(d.x as f32, -d.y as f32)
    }

    fn point(&self, p: Pos2) -> Point2 {
        let d = p - self.view.center();
        self.centre + Point2::new(f64::from(d.x), -f64::from(d.y)) / self.k
    }
}

impl PlanView {
    pub fn fit(&mut self) {
        self.placed = None;
    }

    /// `room` is the outline to show as the one drawn.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        plan: &Plan,
        room: Option<&UprightBox>,
        d: &Document,
    ) -> Option<Change> {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let view = response.rect;
        painter.rect_filled(view, 0.0, Color32::WHITE);
        if view.width() < 20.0 || view.height() < 20.0 {
            return None;
        }
        let o = &d.observer;
        let (eye, target) = (o.eye(), o.target());
        let turned = self.whole != Vec2::ZERO && self.whole != view.size();
        let (centre, k) = self.placed.filter(|_| !turned).unwrap_or_else(|| {
            self.whole = view.size();
            let [lo, hi] = plan.bounds().unwrap_or([eye, target]);
            // The camera is part of what is looked for.
            let (lo, hi) = (lo.min(eye), hi.max(eye));
            let size = (hi - lo).max(Point2::splat(1.0));
            let space = view.shrink(28.0).size().max(Vec2::splat(20.0));
            let k = (f64::from(space.x) / size.x).min(f64::from(space.y) / size.y);
            ((lo + hi) / 2.0, k)
        });
        self.placed = Some((centre, k));
        let mut map = Map { view, centre, k };
        self.navigate(ui, &response, &mut map);

        let pointer = response.interact_pointer_pos().or(response.hover_pos());
        let change = match self.tool {
            Tool::Look => self.move_handles(ui, &response, &map, d),
            Tool::Camera(from) | Tool::Cut(from) => self.place(ui, &response, &map, from, d),
            Tool::Room => {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                pointer.filter(|_| response.clicked()).map(|p| {
                    self.tool = Tool::Look;
                    Change::Frame(map.point(p))
                })
            }
        };

        self.lines(&painter, &map, plan);
        if let Some(b) = room {
            let corners = [0, 1, 3, 2].map(|i| map.at(b.corner(i).truncate()));
            painter.add(Shape::convex_polygon(
                corners.to_vec(),
                ROOM.gamma_multiply(0.12),
                Stroke::new(1.5, ROOM),
            ));
        }
        for v in d
            .views
            .iter()
            .filter(|v| v.id != d.view && v.observer.floor == o.floor)
        {
            let at = map.at(v.observer.eye());
            camera(&painter, at, &map, v.observer.field(), OTHERS);
            painter.text(
                at + Vec2::new(9.0, -9.0),
                Align2::LEFT_BOTTOM,
                &v.name,
                FontId::proportional(12.0),
                OTHERS,
            );
        }
        for (_, c) in d.cuts() {
            cut(&painter, &map, c, CUT);
        }
        let placing = matches!(self.tool, Tool::Camera(_));
        active(&painter, &map, o, !placing);
        if let (Tool::Camera(Some(from)), Some(p)) = (self.tool, pointer) {
            // The camera being placed, as it will be.
            let mut next = d.observer;
            next.aim(from, d.aligned(from, map.point(p)));
            active(&painter, &map, &next, true);
        }
        if let (Tool::Cut(Some(from)), Some(p)) = (self.tool, pointer) {
            let to = d.aligned(from, map.point(p));
            if let Ok(c) = d.section_along(from, to) {
                cut(&painter, &map, &c, CUT.gamma_multiply(0.6));
            }
            painter.line_segment([map.at(from), map.at(to)], Stroke::new(2.5, CUT));
        }
        let hint = match self.tool {
            Tool::Look => None,
            Tool::Camera(None) => Some("Touchez l'endroit où se tient l'observateur"),
            Tool::Camera(Some(_)) => Some("Touchez maintenant ce qu'il regarde"),
            Tool::Room => Some("Touchez la pièce à cadrer"),
            Tool::Cut(None) => Some("Touchez un point de la ligne de coupe"),
            Tool::Cut(Some(_)) => Some("Touchez un autre point de la ligne"),
        };
        if let Some(text) = hint {
            let at = view.center_top() + Vec2::new(0.0, 12.0);
            let font = FontId::proportional(15.0);
            let galley = painter.layout_no_wrap(text.into(), font, Color32::WHITE);
            let r = Align2::CENTER_TOP
                .anchor_size(at, galley.size())
                .expand2(Vec2::new(10.0, 5.0));
            painter.rect_filled(r, 6.0, Color32::from_black_alpha(200));
            painter.galley(r.min + Vec2::new(10.0, 5.0), galley, Color32::WHITE);
        }
        change
    }

    fn navigate(&mut self, ui: &Ui, response: &egui::Response, map: &mut Map) {
        let touch = hands::pinch(ui, map.view);
        let (mut zoom, mut drag, mut around) = (1.0, Vec2::ZERO, map.view.center());
        if let Some(t) = touch {
            (zoom, drag, around) = (t.zoom, t.slide, t.around);
            self.grabbed = None;
        } else if let Some(p) = response.hover_pos() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            (zoom, around) = (pinch * (scroll * 0.003).exp(), p);
        }
        let free = self.tool == Tool::Look && self.grabbed.is_none();
        let second = response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary);
        // The frame a handle is taken in is not one the plan moves in.
        if touch.is_none() && response.dragged() && !response.drag_started() && (free || second) {
            drag = response.drag_delta();
        }
        if zoom == 1.0 && drag == Vec2::ZERO {
            return;
        }
        // The point under the fingers stays there.
        let hold = map.point(around);
        map.k = (map.k * f64::from(zoom)).clamp(0.5, 5000.0);
        map.centre += hold - map.point(around + drag);
        self.placed = Some((map.centre, map.k));
        self.whole = Vec2::ZERO;
    }

    fn move_handles(
        &mut self,
        ui: &Ui,
        response: &egui::Response,
        map: &Map,
        d: &Document,
    ) -> Option<Change> {
        let (eye, target) = (d.observer.eye(), d.observer.target());
        let under = |p: Pos2| {
            [(Handle::Target, target), (Handle::Eye, eye)]
                .into_iter()
                .map(|(h, at)| (h, map.at(at).distance(p)))
                .filter(|(_, far)| *far < REACH)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(h, _)| h)
                .or_else(|| {
                    let at = map.point(p);
                    let reach = f64::from(REACH) / 2.0 / map.k;
                    let near = |c: &Section| {
                        c.plane()
                            .is_some_and(|q| q.signed_distance(at.extend(0.0)).abs() < reach)
                    };
                    let mut cuts = d.cuts().filter(|(_, c)| !c.is_level());
                    cuts.find(|(_, c)| near(c)).map(|(i, _)| Handle::Cut(i))
                })
        };
        if response.drag_started()
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
        {
            self.grabbed = under(p);
        }
        if response.drag_stopped() {
            self.grabbed = None;
        }
        if response.hover_pos().and_then(under).is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        let p = response.interact_pointer_pos()?;
        if response.clicked() {
            let near = |v: &&perspectiva_project::SavedView| {
                v.id != d.view
                    && v.observer.floor == d.observer.floor
                    && map.at(v.observer.eye()).distance(p) < REACH
            };
            return d.views.iter().find(near).map(|v| Change::Open(v.id.clone()));
        }
        if !response.dragged() || response.drag_delta() == Vec2::ZERO {
            return None;
        }
        match self.grabbed? {
            Handle::Eye => Some(Change::Move(map.point(p), target)),
            Handle::Target => Some(Change::Move(eye, d.aligned(eye, map.point(p)))),
            Handle::Cut(i) => Some(Change::Slide(i, map.point(p))),
        }
    }

    /// Two clicks, or one stroke from the eye to the target, or from an end of a cut to the other.
    fn place(
        &mut self,
        ui: &Ui,
        response: &egui::Response,
        map: &Map,
        from: Option<Point2>,
        d: &Document,
    ) -> Option<Change> {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        let p = response.interact_pointer_pos()?;
        let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(p);
        let cutting = matches!(self.tool, Tool::Cut(_));
        let started = |at| {
            if cutting {
                Tool::Cut(Some(at))
            } else {
                Tool::Camera(Some(at))
            }
        };
        if response.drag_started() && from.is_none() {
            self.tool = started(map.point(origin));
            return None;
        }
        let from = match from {
            None if response.clicked() => {
                self.tool = started(map.point(p));
                return None;
            }
            None => return None,
            Some(f) => f,
        };
        let far = map.at(from).distance(p) > 12.0;
        if far && (response.clicked() || response.drag_stopped()) {
            self.tool = Tool::Look;
            let to = d.aligned(from, map.point(p));
            return Some(if cutting {
                Change::Cut(from, to)
            } else {
                Change::Place(from, to)
            });
        }
        None
    }

    fn lines(&self, painter: &egui::Painter, map: &Map, plan: &Plan) {
        let mut shapes = Vec::new();
        for (lines, stroke) in [
            (&plan.below, Stroke::new(0.7, Color32::from_gray(170))),
            (&plan.cut, Stroke::new(1.6, Color32::from_gray(30))),
        ] {
            for ends in lines {
                let [a, b] = ends.map(|p| map.at(p.truncate()));
                // Too short to be seen, or out of sight.
                let near = Rect::from_two_pos(a, b).expand(1.0).intersects(map.view);
                if near && (b - a).abs().max_elem() > 0.6 {
                    shapes.push(Shape::line_segment([a, b], stroke));
                }
            }
        }
        painter.extend(shapes);
    }
}

/// The camera in use, or being placed: `whole` with its handles.
fn active(painter: &egui::Painter, map: &Map, o: &Observer, whole: bool) {
    let (eye, target) = (o.eye(), o.target());
    let color = if whole { CAMERA } else { CAMERA.gamma_multiply(0.4) };
    let reach = (target - eye).length().max(0.5);
    let field = o.field();
    let edges = field.map(|f| map.at(eye + f * reach * 1.15));
    let at = map.at(eye);
    painter.add(Shape::convex_polygon(
        vec![at, edges[0], edges[1]],
        color.gamma_multiply(0.10),
        Stroke::NONE,
    ));
    for e in edges {
        painter.line_segment([at, e], Stroke::new(1.2, color));
    }
    camera(painter, at, map, field, color);
    if whole {
        let t = map.at(target);
        painter.extend(Shape::dashed_line(&[at, t], Stroke::new(1.0, color), 5.0, 4.0));
        painter.circle(at, 7.0, Color32::WHITE, Stroke::new(2.0, color));
        painter.circle(t, 7.0, Color32::WHITE, Stroke::new(2.0, color));
        painter.circle_filled(t, 2.5, color);
    }
}

/// A standing cut, all across the plan, with arrows towards what is kept.
fn cut(painter: &egui::Painter, map: &Map, c: &Section, color: Color32) {
    let kept = Vec2::new(c.kept[0] as f32, -c.kept[1] as f32);
    if c.is_level() || kept.length() < 1e-6 {
        return;
    }
    let kept = kept.normalized();
    let along = kept.rot90();
    let through = map.at(Point2::new(c.through[0], c.through[1]));
    // The point of the line nearest to the middle, from where it goes out of sight both ways.
    let from = through + along * (map.view.center() - through).dot(along);
    let reach = map.view.size().length();
    painter.extend(Shape::dashed_line(
        &[from - along * reach, from + along * reach],
        Stroke::new(2.0, color),
        12.0,
        5.0,
    ));
    let side = 0.3 * map.view.size().min_elem();
    for at in [from - along * side, from + along * side] {
        painter.arrow(at, kept * 22.0, Stroke::new(2.0, color));
    }
}

/// A camera seen from above.
fn camera(painter: &egui::Painter, at: Pos2, map: &Map, field: [Point2; 2], color: Color32) {
    let middle = map.centre;
    let edge = |f: Point2| {
        let to = map.at(middle + f) - map.at(middle);
        at + to.normalized() * 14.0
    };
    painter.add(Shape::convex_polygon(
        vec![at, edge(field[0]), edge(field[1])],
        color.gamma_multiply(0.5),
        Stroke::new(1.0, color),
    ));
    painter.circle_filled(at, 3.5, color);
}
