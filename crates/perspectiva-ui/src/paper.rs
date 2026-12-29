use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use perspectiva_construction::{Drawing, Layer, LineStyle};
use perspectiva_geometry::{Point2, Rect2};

/// Screen points for a millimetre of line width or dash.
const LINE: f32 = 3.0;

/// How the drawing is looked at. Changes nothing in it.
#[derive(Default)]
pub struct PaperView {
    /// Drawing point at the middle of the view, and screen points for a picture millimetre. None
    /// follows the drawing.
    placed: Option<(Point2, f64)>,
    /// Whether following the drawing means its construction too.
    pub all: bool,
}

impl PaperView {
    pub fn fit(&mut self, all: bool) {
        self.placed = None;
        self.all = all;
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        drawing: &Drawing,
        shown: impl Fn(Layer) -> bool,
        style: impl Fn(Layer) -> LineStyle,
    ) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let view = response.rect;
        painter.rect_filled(view, 0.0, Color32::from_gray(236));
        if view.width() < 20.0 || view.height() < 20.0 {
            return;
        }
        let whole = if self.all {
            drawing.extent(&shown)
        } else {
            drawing.window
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
        if let Some(t) = touch {
            (zoom, drag, around) = (t.zoom_delta, t.translation_delta, t.center_pos);
        } else if response.dragged() {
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
        if response.double_clicked() {
            self.placed = None;
        }

        let at = |p: Point2| {
            let d = (p - centre) * k;
            view.center() + Vec2::new(d.x as f32, -d.y as f32)
        };
        // Lines are cut in f64 before reaching the screen: vanishing points can be very far.
        let margin = Point2::new(f64::from(view.width()), f64::from(view.height())) * (0.5 / k);
        let visible = Rect2 {
            min: centre - margin,
            max: centre + margin,
        }
        .grown(4.0 / k);
        let sheet = Rect::from_two_pos(at(drawing.window.min), at(drawing.window.max));
        painter.rect_filled(sheet, 0.0, Color32::WHITE);

        let mut shapes = Vec::new();
        for layer in Layer::ALL.into_iter().filter(|l| shown(*l)) {
            let s = style(layer);
            let [r, g, b] = s.color;
            let color = Color32::from_rgb(r, g, b);
            let stroke = Stroke::new((s.width * LINE).max(0.5), color);
            for l in drawing.layer(layer) {
                let Some([a, b]) = visible.clip_segment([l.a, l.b]) else {
                    continue;
                };
                let ends = [at(a), at(b)];
                match s.dash {
                    Some([on, off]) => {
                        shapes.extend(Shape::dashed_line(&ends, stroke, on * LINE, off * LINE))
                    }
                    None => shapes.push(Shape::line_segment(ends, stroke)),
                }
            }
            for m in drawing.marks.iter().filter(|m| m.layer == layer) {
                let p = at(m.at);
                if m.cross && view.contains(p) {
                    let d = Vec2::splat(5.0);
                    let e = Vec2::new(5.0, -5.0);
                    shapes.push(Shape::line_segment([p - d, p + d], stroke));
                    shapes.push(Shape::line_segment([p - e, p + e], stroke));
                }
                // Names of lines stay in view when their end is not.
                if !m.cross || view.contains(p) {
                    label(ui, &mut shapes, view, p, m.label, color, m.cross);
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
    }
}

/// Points are named above, lines below: LH and PF1 can start at the same place.
fn label(ui: &Ui, shapes: &mut Vec<Shape>, view: Rect, at: Pos2, text: &str, color: Color32, above: bool) {
    let inside = view.shrink2(Vec2::new(28.0, 12.0));
    let (dy, anchor) = if above {
        (-6.0, Align2::LEFT_BOTTOM)
    } else {
        (4.0, Align2::LEFT_TOP)
    };
    let at = (at + Vec2::new(6.0, dy)).clamp(inside.min, inside.max);
    ui.fonts_mut(|f| {
        shapes.push(Shape::text(
            f,
            at,
            anchor,
            text,
            FontId::proportional(14.0),
            color,
        ));
    });
}

fn scale_to_fit(r: &Rect2, view: Rect) -> f64 {
    let room = view.shrink(24.0).size().max(Vec2::splat(10.0));
    (f64::from(room.x) / r.size().x).min(f64::from(room.y) / r.size().y)
}
