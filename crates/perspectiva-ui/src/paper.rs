use crate::layers::ink;
use egui::{
    Align2, Color32, FontId, Painter, PointerButton, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind,
    Ui, Vec2, emath::Rot2, epaint::TextShape,
};
use perspectiva_construction::{Drawing, Layer, Mark, Place, Touched};
use perspectiva_export::Sheet;
use perspectiva_geometry::{Point2, Rect2};
use perspectiva_project::Document;

/// Screen points for a millimetre of line width or dash.
pub const LINE: f32 = 3.0;
/// Size of a font over the height of its capitals, and what of it is over the line it stands on.
const EM: f64 = 1.44;
const ASCENT: f32 = 0.93;
const HALO: Color32 = Color32::from_rgba_premultiplied(110, 80, 0, 110);

/// How the drawing is looked at. Changes nothing in it.
#[derive(Default)]
pub struct PaperView {
    /// Drawing point at the middle of the view, and screen points for a picture millimetre. None
    /// follows the drawing.
    placed: Option<(Point2, f64)>,
    /// Whether following the drawing means its construction too.
    pub all: bool,
}

/// From picture millimetres to the screen and back.
#[derive(Clone, Copy)]
pub struct Screen {
    view: Rect,
    centre: Point2,
    /// Screen points for a picture millimetre.
    pub k: f64,
}

impl Screen {
    pub fn at(&self, p: Point2) -> Pos2 {
        let d = (p - self.centre) * self.k;
        self.view.center() + Vec2::new(d.x as f32, -d.y as f32)
    }

    pub fn back(&self, p: Pos2) -> Point2 {
        let d = p - self.view.center();
        self.centre + Point2::new(f64::from(d.x), -f64::from(d.y)) / self.k
    }
}

/// What is drawn, and what of it is lit.
pub struct Shown<'a> {
    pub drawing: &'a Drawing,
    pub document: &'a Document,
    /// The kind of line being set.
    pub layer: Option<Layer>,
    /// The line or text chosen on the drawing.
    pub touched: Option<Touched>,
    /// What to show when the construction is to be seen too, if not that of the drawing.
    pub whole: Option<Rect2>,
}

/// The drawing as it was shown, for the tools to work on.
pub struct Page {
    pub screen: Screen,
    pub painter: Painter,
    pub response: Response,
    /// Where texts are, the last drawn last.
    pub texts: Vec<(Rect, Touched)>,
    /// Paper millimetres for a picture millimetre.
    pub scale: f64,
    /// Two fingers move the paper: what one of them began is not a stroke.
    pub pinched: bool,
}

impl PaperView {
    pub fn fit(&mut self, all: bool) {
        self.placed = None;
        self.all = all;
    }

    /// Shows the drawing. `pan` tells whether one finger, or the main button, moves the paper.
    pub fn show(&mut self, ui: &mut Ui, shown: &Shown<'_>, pan: bool) -> Option<Page> {
        let Shown {
            drawing,
            document: d,
            layer: chosen,
            touched,
            whole,
        } = *shown;
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let view = response.rect;
        painter.rect_filled(view, 0.0, Color32::from_gray(236));
        if view.width() < 20.0 || view.height() < 20.0 {
            return None;
        }
        let whole = if self.all {
            whole.unwrap_or_else(|| drawing.extent(|l| d.shows(l)))
        } else {
            drawing.framed(|l| d.shows(l))
        };
        let (mut centre, mut k) = self
            .placed
            .unwrap_or_else(|| (whole.center(), scale_to_fit(&whole, view)));

        let touch = ui
            .input(|i| i.multi_touch())
            .filter(|t| view.contains(t.center_pos));
        let mut zoom = 1.0;
        let mut drag = Vec2::ZERO;
        let mut around = view.center();
        let aside =
            response.dragged_by(PointerButton::Middle) || response.dragged_by(PointerButton::Secondary);
        if let Some(t) = touch {
            (zoom, drag, around) = (t.zoom_delta, t.translation_delta, t.center_pos);
        } else if aside || (pan && response.dragged()) {
            drag = response.drag_delta();
        }
        if let Some(p) = response.hover_pos().filter(|_| touch.is_none()) {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            zoom = pinch * (scroll * 0.003).exp();
            around = p;
        }
        if zoom != 1.0 || drag != Vec2::ZERO {
            let next = (k * f64::from(zoom)).clamp(1e-3, 1e4);
            // The point under the fingers stays there.
            let offset = around - view.center();
            let hold = Point2::new(f64::from(offset.x), -f64::from(offset.y));
            centre += hold / k - hold / next;
            k = next;
            centre -= Point2::new(f64::from(drag.x), -f64::from(drag.y)) / k;
            self.placed = Some((centre, k));
        }
        if pan && response.double_clicked() {
            self.placed = None;
        }

        let screen = Screen { view, centre, k };
        let at = |p: Point2| screen.at(p);
        // Lines are cut in f64 before reaching the screen: vanishing points can be very far.
        let margin = Point2::new(f64::from(view.width()), f64::from(view.height())) * (0.5 / k);
        let visible = Rect2 {
            min: centre - margin,
            max: centre + margin,
        }
        .grown(4.0 / k);
        let sheet = Rect::from_two_pos(at(drawing.window.min), at(drawing.window.max));
        painter.rect_filled(sheet, 0.0, Color32::WHITE);

        let scale = Sheet::scale_of(drawing, &d.sheet_options(100.0));
        let lit = |layer: Layer, object: Option<usize>| match touched {
            Some(t) if t.object.is_some() => t == Touched { layer, object },
            Some(t) => t.layer == layer,
            None => chosen == Some(layer),
        };
        let mut texts = Vec::new();
        let mut shapes = Vec::new();
        for layer in Layer::ALL.into_iter().filter(|l| d.shows(*l)) {
            let s = d.style(layer);
            let color = ink(&s);
            let width = (s.width * LINE).max(0.5);
            let stroke = Stroke::new(width, color);
            for l in drawing.layer(layer) {
                let Some([a, b]) = visible.clip_segment([l.a, l.b]) else {
                    continue;
                };
                let ends = [at(a), at(b)];
                if lit(layer, l.object) {
                    shapes.push(Shape::line_segment(ends, Stroke::new(width + 5.0, HALO)));
                }
                line(&mut shapes, &ends, stroke, s.dash);
            }
            for m in drawing.marks.iter().filter(|m| m.layer == layer) {
                let p = at(m.at);
                if m.cross() && view.contains(p) {
                    let d = Vec2::splat(5.0);
                    let e = Vec2::new(5.0, -5.0);
                    shapes.push(Shape::line_segment([p - d, p + d], stroke));
                    shapes.push(Shape::line_segment([p - e, p + e], stroke));
                }
                // Names of lines stay in view when their end is not.
                if view.contains(p) || m.place == Place::Line {
                    let (area, shape) = text(ui, view, p, m, k / scale, color);
                    if lit(layer, m.object) && m.object.is_some() {
                        shapes.push(Shape::rect_filled(area.expand(3.0), 3.0, HALO));
                    }
                    shapes.push(shape);
                    let object = m.object;
                    texts.push((area, Touched { layer, object }));
                }
            }
            if layer == Layer::Retouch {
                for f in &drawing.freehand {
                    let mut own = f.style;
                    own.opacity *= s.opacity;
                    let stroke = Stroke::new((own.width * LINE).max(0.5), ink(&own));
                    let points: Vec<Pos2> = f.points.iter().map(|p| at(*p)).collect();
                    if lit(layer, Some(f.rank)) {
                        let halo = Stroke::new(stroke.width + 5.0, HALO);
                        shapes.push(Shape::line(points.clone(), halo));
                    }
                    line(&mut shapes, &points, stroke, own.dash);
                }
            }
        }
        painter.extend(shapes);
        painter.rect_stroke(
            sheet,
            0.0,
            Stroke::new(1.0, Color32::from_gray(150)),
            StrokeKind::Outside,
        );
        Some(Page {
            screen,
            painter,
            response,
            texts,
            scale,
            pinched: touch.is_some(),
        })
    }
}

/// A line from point to point, dashed if it is.
pub fn line(shapes: &mut Vec<Shape>, points: &[Pos2], stroke: Stroke, dash: Option<[f32; 2]>) {
    match (dash, points) {
        (Some([on, off]), _) => {
            shapes.extend(Shape::dashed_line(points, stroke, on * LINE, off * LINE));
        }
        (None, [a, b]) => shapes.push(Shape::line_segment([*a, *b], stroke)),
        (None, _) => shapes.push(Shape::line(points.to_vec(), stroke)),
    }
}

/// Points are named above, lines below: LH and PF1 can start at the same place. What people wrote and
/// measured grows with the paper (`mm` screen points to one of its millimetres); names do not.
fn text(ui: &Ui, view: Rect, at: Pos2, m: &Mark, mm: f64, color: Color32) -> (Rect, Shape) {
    let written = matches!(m.place, Place::Along(_) | Place::Free);
    let size = if written {
        // Small when the whole sheet shows, but never too small to be read.
        (m.height * EM * mm).clamp(10.0, 400.0) as f32
    } else {
        14.0
    };
    let galley = ui.fonts_mut(|f| f.layout_no_wrap(m.label.clone(), FontId::proportional(size), color));
    let extent = galley.size();
    let inside = view.shrink2(Vec2::new(28.0, 12.0));
    let named = |dy: f32, anchor: Align2| {
        let at = (at + Vec2::new(6.0, dy)).clamp(inside.min, inside.max);
        anchor.anchor_size(at, extent).min
    };
    let start = match m.place {
        Place::Above => named(-6.0, Align2::LEFT_BOTTOM),
        Place::Below | Place::Line => named(4.0, Align2::LEFT_TOP),
        Place::Free => at - Vec2::new(0.0, size * ASCENT),
        Place::Along(angle) => {
            // Its line is just over the dimension's, its middle at the middle.
            let turn = Rot2::from_angle(-angle as f32);
            let foot = Vec2::new(extent.x / 2.0, size * ASCENT + 0.8 * mm as f32);
            let start = at - turn * foot;
            let corners = [Vec2::ZERO, extent, extent * Vec2::X, extent * Vec2::Y].map(|c| start + turn * c);
            let area = Rect::from_points(&corners);
            let shape = TextShape::new(start, galley, color).with_angle(-angle as f32);
            return (area, shape.into());
        }
    };
    let area = Rect::from_min_size(start, extent);
    (area, Shape::galley(start, galley, color))
}

fn scale_to_fit(r: &Rect2, view: Rect) -> f64 {
    let room = view.shrink(24.0).size().max(Vec2::splat(10.0));
    (f64::from(room.x) / r.size().x).min(f64::from(room.y) / r.size().y)
}
