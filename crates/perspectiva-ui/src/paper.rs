use crate::strokes::{Strokes, Which};
use crate::{hands, layers::ink};
use eframe::egui_wgpu::RenderState;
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
/// Under what is lit.
pub const HALO: Color32 = Color32::from_rgba_premultiplied(110, 80, 0, 110);

/// How the drawing is looked at. Changes nothing in it.
#[derive(Default)]
pub struct PaperView {
    /// Drawing point at the middle of the view, and screen points for a picture millimetre. None
    /// follows the drawing.
    placed: Option<(Point2, f64)>,
    /// Whether following the drawing means its construction too.
    pub all: bool,
    strokes: Strokes,
}

/// From picture millimetres to the screen and back.
#[derive(Clone, Copy)]
pub struct Screen {
    pub view: Rect,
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

    /// What of the drawing is in the view, and a little around for the width of lines.
    pub fn visible(&self) -> Rect2 {
        let size = Point2::new(f64::from(self.view.width()), f64::from(self.view.height()));
        let margin = size * (0.5 / self.k);
        Rect2 {
            min: self.centre - margin,
            max: self.centre + margin,
        }
        .grown(4.0 / self.k)
    }
}

/// What is drawn, and what of it is lit.
pub struct Shown<'a> {
    pub drawing: &'a Drawing,
    /// Tells it from any other drawing.
    pub which: Which,
    pub document: &'a Document,
    /// The kind of line being set.
    pub layer: Option<Layer>,
    /// The line or text chosen on the drawing.
    pub touched: Option<Touched>,
    /// What to show when the construction is to be seen too, if not that of the drawing.
    pub whole: Option<Rect2>,
}

impl Shown<'_> {
    pub fn lit(&self, layer: Layer, object: Option<usize>) -> bool {
        match self.touched {
            Some(t) if t.object.is_some() => t == Touched { layer, object },
            Some(t) => t.layer == layer,
            None => self.layer == Some(layer),
        }
    }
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

    /// Shows the drawing. `pan` tells whether one finger, or the main button, moves the paper. Without
    /// a graphics card the lines are made one by one, for as long as that takes.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        render: Option<&RenderState>,
        shown: &Shown<'_>,
        pan: bool,
    ) -> Option<Page> {
        let Shown {
            drawing,
            document: d,
            whole,
            ..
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

        let touch = hands::pinch(ui, view);
        let mut zoom = 1.0;
        let mut drag = Vec2::ZERO;
        let mut around = view.center();
        let aside =
            response.dragged_by(PointerButton::Middle) || response.dragged_by(PointerButton::Secondary);
        if let Some(t) = touch {
            (zoom, drag, around) = (t.zoom, t.slide, t.around);
        } else if aside || (pan && response.dragged()) {
            drag = response.drag_delta();
        }
        if let Some(p) = response.hover_pos().filter(|_| touch.is_none()) {
            let slide;
            (slide, zoom) = hands::wheel(ui);
            drag += slide;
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
        let sheet = Rect::from_two_pos(at(drawing.window.min), at(drawing.window.max));
        let options = d.sheet_options(100.0);
        let scale = Sheet::scale_of(drawing, &options);
        // With the sketch, the whole sheet is drawn on, and not the frame alone.
        let white = if drawing.sketch.is_some() && d.shows(Layer::Sketch) {
            let paper = Sheet::paper_of(drawing, &options);
            Rect::from_two_pos(at(paper.min), at(paper.max))
        } else {
            sheet
        };
        painter.rect_filled(white, 0.0, Color32::WHITE);
        let lit = |layer: Layer, object: Option<usize>| shown.lit(layer, object);
        let mut strokes = render
            .and_then(|r| self.strokes.of(r, shown, &screen, ui.pixels_per_point()))
            .map(Vec::into_iter)
            .map(Iterator::peekable);
        let visible = screen.visible();
        let mut texts = Vec::new();
        let mut shapes = Vec::new();
        // LT, brought back in sight, can land on the metres it carries.
        let named = drawing.marks.iter().find(|m| m.layer == Layer::GroundLine);
        let ground = named
            .filter(|m| d.shows(m.layer))
            .map(|m| text(ui, view, at(m.at), m, [k / scale, scale], Color32::BLACK).0);
        for layer in Layer::ALL.into_iter().filter(|l| d.shows(*l)) {
            let s = d.style(layer);
            let color = ink(&s);
            let width = (s.width * LINE).max(0.5);
            let stroke = Stroke::new(width, color);
            if let Some(strokes) = &mut strokes {
                shapes.extend(strokes.next_if(|s| s.0 == layer).map(|s| s.1));
            }
            // Cut in f64 before they reach the screen: vanishing points can be very far.
            for l in drawing.layer(layer).filter(|_| strokes.is_none()) {
                let Some([a, b]) = visible.clip_segment([l.a, l.b]) else {
                    continue;
                };
                let mut ends = [at(a), at(b)];
                if lit(layer, l.object) {
                    shapes.push(Shape::line_segment(ends, Stroke::new(width + 5.0, HALO)));
                }
                if let Some([on, off]) = s.dash {
                    // Dashes are counted from the end of the line, not from the edge of the view.
                    let period = f64::from((on + off) * LINE);
                    let before = ((a - l.a).length() * screen.k).rem_euclid(period) as f32;
                    ends[0] -= (ends[1] - ends[0]).normalized() * before;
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
                if view.contains(p) || m.follows() {
                    let (area, shape) = text(ui, view, p, m, [k / scale, scale], color);
                    if layer == Layer::HeightScale && ground.is_some_and(|g| g.intersects(area)) {
                        continue;
                    }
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
        // Vanishing points out of sight: which way they are.
        let points = d.shows(Layer::VanishingPoints);
        for (p, names) in points.then(|| drawing.beyond(&visible)).into_iter().flatten() {
            let color = ink(&d.style(Layer::VanishingPoints));
            let left = p.x < visible.min.x;
            let (x, inward, anchor) = if left {
                (view.left() + 4.0, 1.0, Align2::LEFT_BOTTOM)
            } else {
                (view.right() - 4.0, -1.0, Align2::RIGHT_BOTTOM)
            };
            let tip = Pos2::new(x, at(p).y);
            for up in [5.0, -5.0] {
                let end = tip + Vec2::new(8.0 * inward, up);
                shapes.push(Shape::line_segment([tip, end], Stroke::new(1.5, color)));
            }
            let font = FontId::proportional(14.0);
            let galley = ui.fonts_mut(|f| f.layout_no_wrap(names, font, color));
            let place = anchor.anchor_size(tip + Vec2::new(4.0 * inward, -6.0), galley.size());
            shapes.push(Shape::galley(place.min, galley, color));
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
            pinched: touch.is_some() || hands::ask(ui.ctx(), |h| h.gathered()),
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
/// measured grows with the paper (`mm` screen points to one of its millimetres, `scale` of them to one of the picture); names do not.
fn text(ui: &Ui, view: Rect, at: Pos2, m: &Mark, [mm, scale]: [f64; 2], color: Color32) -> (Rect, Shape) {
    let written = matches!(m.place, Place::Along(_) | Place::Free);
    let size = if written {
        // Small when the whole sheet shows, but never too small to be read. The sketch keeps its texts
        // in their place.
        let least = if m.layer.is_of_sketch() { 1.0 } else { 10.0 };
        (m.height_at(scale) * EM * mm).clamp(least, 400.0) as f32
    } else if m.layer == Layer::HeightScale {
        // One for each metre: from afar they would lie on each other.
        (1.5 * m.height * EM * mm).clamp(5.0, 14.0) as f32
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

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use egui_kittest::Harness;
    use perspectiva_construction::Level;
    use perspectiva_project::Template;

    /// A page alone in its window, its lines drawn by the graphics card or one by one.
    struct Page {
        document: Document,
        drawing: Drawing,
        paper: PaperView,
        touched: Option<Touched>,
        by_card: bool,
    }

    impl eframe::App for Page {
        fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
            let shown = Shown {
                drawing: &self.drawing,
                which: Which::Drawing(1),
                document: &self.document,
                layer: None,
                touched: self.touched,
                whole: None,
            };
            let render = frame.wgpu_render_state().filter(|_| self.by_card);
            assert_eq!(render.is_some(), self.by_card);
            self.paper.show(ui, render, &shown, true);
        }
    }

    /// The same page both ways, looked at from near and far, moved as a hand would.
    #[test]
    fn the_graphics_card_draws_what_was_asked() {
        let mut document = Document::new(Template::Cube);
        document.level = Level::Complete;
        document.light = Some(document.default_light());
        let drawing = document.drawing().unwrap();
        let touched = Some(Touched {
            layer: Layer::VanishingLines,
            object: None,
        });
        let page = Page {
            document: document.clone(),
            drawing: drawing.clone(),
            paper: PaperView::default(),
            touched,
            by_card: true,
        };
        // One graphics device for both: the drivers of some machines fall with two.
        let mut window = Harness::builder()
            .with_size([600.0, 450.0])
            .with_pixels_per_point(2.0)
            .wgpu()
            .build_eframe(move |_| page);
        let mut agree = |what: &str, change: &dyn Fn(&mut Page)| {
            change(window.state_mut());
            let [card, shapes] = [true, false].map(|by_card| {
                window.state_mut().by_card = by_card;
                window.run_steps(2);
                window.render().unwrap()
            });
            let apart = |a: &[u8; 4], b: &[u8; 4]| (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap();
            let (mut inked, mut wrong) = (0_u32, 0_u32);
            for (a, b) in card.pixels().zip(shapes.pixels()) {
                inked += u32::from(apart(&b.0, &[255; 4]) > 40 && apart(&b.0, &[236; 4]) > 40);
                wrong += u32::from(apart(&a.0, &b.0) > 90);
            }
            // The edges of lines are not smoothed in quite the same way.
            assert!(
                inked > 2000 && wrong * 200 < inked,
                "{what}: {wrong} pixels of {inked}"
            );
        };
        let middle = drawing.window.center();
        let views = [
            (0.0, 5.0),
            (3.0, 5.0),
            (3.0, 6.0),
            (0.5, 90.0),
            (0.0, 1.0),
            (0.0, 1500.0),
        ];
        for (off, zoom) in views {
            agree(&format!("{off} mm, {zoom}"), &|p| {
                p.paper.placed = Some((middle + Point2::new(off, 0.2 * off), zoom));
            });
        }
        agree("nothing lit", &|p| {
            p.touched = None;
            p.paper.fit(true);
        });
        agree("a kind hidden", &|p| {
            p.document.layers.insert(Layer::VanishingLines, false);
        });
        agree("another width", &|p| {
            let mut style = p.document.style(Layer::PrimaryContours);
            style.width *= 3.0;
            p.document.styles.0.insert(Layer::PrimaryContours, style);
        });
    }
}
