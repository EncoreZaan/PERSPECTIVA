use crate::{ExportError, Sheet, font};
use perspectiva_construction::{Layer, LineStyle};
use perspectiva_geometry::{Point2, trig};
use skrifa::outline::OutlinePen;
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, StrokeDash, Transform,
};

/// Largest side of a picture, pixels.
const MAX_SIDE: f64 = 12_000.0;

/// Takes the outline of a letter to its place in the picture.
struct Pen<F: Fn(f32, f32) -> (f32, f32)> {
    path: PathBuilder,
    at: F,
}

impl<F: Fn(f32, f32) -> (f32, f32)> OutlinePen for Pen<F> {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = (self.at)(x, y);
        self.path.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = (self.at)(x, y);
        self.path.line_to(x, y);
    }

    fn quad_to(&mut self, u: f32, v: f32, x: f32, y: f32) {
        let ((u, v), (x, y)) = ((self.at)(u, v), (self.at)(x, y));
        self.path.quad_to(u, v, x, y);
    }

    fn curve_to(&mut self, a: f32, b: f32, u: f32, v: f32, x: f32, y: f32) {
        let ((a, b), (u, v), (x, y)) = ((self.at)(a, b), (self.at)(u, v), (self.at)(x, y));
        self.path.cubic_to(a, b, u, v, x, y);
    }

    fn close(&mut self) {
        self.path.close();
    }
}

fn paint(style: &LineStyle) -> Paint<'static> {
    let [r, g, b] = style.color;
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, (style.opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
    paint.anti_alias = true;
    paint
}

pub fn write(sheet: &Sheet, dpi: f64) -> Result<Vec<u8>, ExportError> {
    let k = dpi / 25.4;
    let size = (sheet.size * k).round();
    if !(size.min_element() >= 1.0 && size.max_element() <= MAX_SIDE) {
        return Err(ExportError::TooLarge);
    }
    let mut map = Pixmap::new(size.x as u32, size.y as u32).ok_or(ExportError::TooLarge)?;
    map.fill(tiny_skia::Color::WHITE);
    let at = |p: Point2| ((p.x * k) as f32, ((sheet.size.y - p.y) * k) as f32);
    let path_of = |lines: &[Vec<Point2>]| -> Option<Path> {
        let mut b = PathBuilder::new();
        for line in lines {
            for (i, p) in line.iter().enumerate() {
                let (x, y) = at(*p);
                if i == 0 {
                    b.move_to(x, y);
                } else {
                    b.line_to(x, y);
                }
            }
        }
        b.finish()
    };
    // The lines of a layer are one stroke: a light one is not darker where it crosses another.
    let draw = |map: &mut Pixmap, lines: &[Vec<Point2>], style: &LineStyle| {
        let Some(path) = path_of(lines) else { return };
        let dash = style.dash.and_then(|d| {
            let lengths = d.map(|v| (v * k as f32).max(0.5)).to_vec();
            StrokeDash::new(lengths, 0.0)
        });
        // Never thinner than most of a pixel, so that light lines show on screens.
        let stroke = Stroke {
            width: (style.width * k as f32).max(0.8),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            dash,
            ..Stroke::default()
        };
        map.stroke_path(&path, &paint(style), &stroke, Transform::identity(), None);
    };

    let frame = LineStyle {
        color: [150; 3],
        width: 0.13,
        opacity: 1.0,
        dash: None,
    };
    let sides: Vec<Vec<Point2>> = sheet.frame_sides().into_iter().map(Vec::from).collect();
    draw(&mut map, &sides, &frame);
    for (layer, style) in &sheet.layers {
        draw(&mut map, &sheet.paths(*layer), style);
        for t in sheet.texts_of(*layer) {
            let (s, c) = trig::sin_cos(t.angle);
            let way = Point2::new(c, s);
            let pen = |start: f64| Pen {
                path: PathBuilder::new(),
                at: move |x: f32, y: f32| at(t.at + way * (start + f64::from(x)) + way.perp() * f64::from(y)),
            };
            font::draw(&t.text, t.height, pen, |p| {
                if let Some(path) = p.path.finish() {
                    map.fill_path(
                        &path,
                        &paint(style),
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            });
        }
        if *layer == Layer::Retouch {
            for (line, style) in &sheet.freehand {
                draw(&mut map, std::slice::from_ref(line), style);
            }
        }
    }
    map.encode_png().map_err(|e| ExportError::Encoding(e.to_string()))
}
