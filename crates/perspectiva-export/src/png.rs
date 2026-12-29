use crate::{ExportError, Sheet};
use perspectiva_construction::Color;
use perspectiva_geometry::Point2;
use tiny_skia::{LineCap, Paint, Path, PathBuilder, Pixmap, Stroke, StrokeDash, Transform};

/// Largest side of a picture, pixels.
const MAX_SIDE: f64 = 12_000.0;

/// The few letters labels are made of, as strokes in a box 0.6 wide and 1 high. It spares the
/// exporter a font for ten letters.
fn letter(c: char) -> &'static [&'static [[f32; 2]]] {
    match c {
        'L' => &[&[[0., 1.], [0., 0.], [0.55, 0.]]],
        'H' => &[
            &[[0., 0.], [0., 1.]],
            &[[0.6, 0.], [0.6, 1.]],
            &[[0., 0.5], [0.6, 0.5]],
        ],
        'T' => &[&[[0., 1.], [0.6, 1.]], &[[0.3, 1.], [0.3, 0.]]],
        'P' => &[&[
            [0., 0.],
            [0., 1.],
            [0.45, 1.],
            [0.6, 0.88],
            [0.6, 0.62],
            [0.45, 0.5],
            [0., 0.5],
        ]],
        'F' => &[&[[0., 0.], [0., 1.], [0.6, 1.]], &[[0., 0.52], [0.45, 0.52]]],
        'D' => &[&[
            [0., 0.],
            [0., 1.],
            [0.35, 1.],
            [0.6, 0.75],
            [0.6, 0.25],
            [0.35, 0.],
            [0., 0.],
        ]],
        'X' => &[&[[0., 0.], [0.6, 1.]], &[[0., 1.], [0.6, 0.]]],
        'Y' => &[&[[0., 1.], [0.3, 0.5], [0.6, 1.]], &[[0.3, 0.5], [0.3, 0.]]],
        'Z' => &[&[[0., 1.], [0.6, 1.], [0., 0.], [0.6, 0.]]],
        '1' => &[&[[0.1, 0.78], [0.32, 1.], [0.32, 0.]]],
        '2' => &[&[
            [0., 0.8],
            [0.15, 1.],
            [0.45, 1.],
            [0.6, 0.82],
            [0.55, 0.6],
            [0., 0.],
            [0.6, 0.],
        ]],
        '3' => &[&[
            [0., 0.9],
            [0.15, 1.],
            [0.45, 1.],
            [0.6, 0.85],
            [0.55, 0.6],
            [0.25, 0.53],
            [0.6, 0.42],
            [0.6, 0.15],
            [0.45, 0.],
            [0.15, 0.],
            [0., 0.1],
        ]],
        _ => &[],
    }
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
    let path_of = |lines: &mut dyn Iterator<Item = [Point2; 2]>| -> Option<Path> {
        let mut b = PathBuilder::new();
        for [p, q] in lines {
            let (p, q) = (at(p), at(q));
            b.move_to(p.0, p.1);
            b.line_to(q.0, q.1);
        }
        b.finish()
    };
    let mut draw = |path: Option<Path>, [r, g, b]: Color, width: f32, dash: Option<[f32; 2]>| {
        let Some(path) = path else { return };
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, 255);
        paint.anti_alias = true;
        let dash = dash.and_then(|d| StrokeDash::new(d.map(|v| (v * k as f32).max(0.5)).to_vec(), 0.0));
        // Never thinner than most of a pixel, so that light lines show on screens.
        let stroke = Stroke {
            width: (width * k as f32).max(0.8),
            line_cap: LineCap::Round,
            dash,
            ..Stroke::default()
        };
        map.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    };

    draw(
        path_of(&mut sheet.frame_sides().into_iter()),
        [150; 3],
        0.13,
        None,
    );
    for (layer, style) in &sheet.layers {
        let mut strokes = sheet
            .strokes
            .iter()
            .filter(|l| l.layer == *layer)
            .map(|l| [l.a, l.b]);
        draw(path_of(&mut strokes), style.color, style.width, style.dash);
        let mut letters = Vec::new();
        for t in sheet.texts.iter().filter(|t| t.layer == *layer) {
            for (i, c) in t.text.chars().enumerate() {
                let origin = t.at + Point2::X * (i as f64 * 0.85 * t.height);
                let to = |[x, y]: [f32; 2]| origin + Point2::new(f64::from(x), f64::from(y)) * t.height;
                letters.extend(
                    letter(c)
                        .iter()
                        .flat_map(|l| l.windows(2).map(|w| [to(w[0]), to(w[1])])),
                );
            }
        }
        draw(path_of(&mut letters.into_iter()), style.color, 0.35, None);
    }
    map.encode_png().map_err(|e| ExportError::Encoding(e.to_string()))
}
