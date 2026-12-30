//! The letters of the names, numbers and notes: those of the interface.

use perspectiva_geometry::Point2;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};

/// Size of the font over the height of its capitals.
const EM: f64 = 1.44;

/// Calls `each` with every letter of a text: its outline, in millimetres, and where it starts.
fn letters(text: &str, height: f64, mut each: impl FnMut(&FontRef, skrifa::GlyphId, f64)) -> f64 {
    let Ok(font) = FontRef::new(epaint_default_fonts::UBUNTU_LIGHT) else {
        return 0.0;
    };
    let size = Size::new((height * EM) as f32);
    let (map, metrics) = (font.charmap(), font.glyph_metrics(size, LocationRef::default()));
    let mut at = 0.0;
    for c in text.chars() {
        let glyph = map.map(c).or_else(|| map.map('?')).unwrap_or_default();
        each(&font, glyph, at);
        at += f64::from(metrics.advance_width(glyph).unwrap_or_default());
    }
    at
}

/// Millimetres a text takes on its line.
pub fn width(text: &str, height: f64) -> f64 {
    letters(text, height, |_, _, _| {})
}

/// Draws a text with a pen that is told where each letter starts.
pub fn draw<P: OutlinePen>(text: &str, height: f64, mut pen: impl FnMut(f64) -> P, mut done: impl FnMut(P)) {
    let size = Size::new((height * EM) as f32);
    letters(text, height, |font, glyph, at| {
        if let Some(outline) = font.outline_glyphs().get(glyph) {
            let mut p = pen(at);
            if outline
                .draw(DrawSettings::unhinted(size, LocationRef::default()), &mut p)
                .is_ok()
            {
                done(p);
            }
        }
    });
}

/// The outline of a letter as straight lines, moved along the text.
struct Flat {
    from: f64,
    lines: Vec<Vec<Point2>>,
}

impl Flat {
    /// Lines a curve is drawn with: letters are a few millimetres high.
    const STEPS: u32 = 4;

    fn at(&self, x: f32, y: f32) -> Point2 {
        Point2::new(self.from + f64::from(x), f64::from(y))
    }

    fn curve(&mut self, points: &[Point2]) {
        let Some(line) = self.lines.last_mut() else { return };
        let Some(start) = line.last().copied() else { return };
        for i in 1..=Self::STEPS {
            let t = f64::from(i) / f64::from(Self::STEPS);
            // De Casteljau: halfway points of halfway points, whatever the degree.
            let mut all = vec![start];
            all.extend(points);
            while all.len() > 1 {
                all = all.windows(2).map(|w| w[0].lerp(w[1], t)).collect();
            }
            line.extend(all);
        }
    }
}

impl OutlinePen for Flat {
    fn move_to(&mut self, x: f32, y: f32) {
        self.lines.push(vec![self.at(x, y)]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        if let Some(line) = self.lines.last_mut() {
            line.push(p);
        }
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.curve(&[self.at(cx, cy), self.at(x, y)]);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.curve(&[self.at(ax, ay), self.at(bx, by), self.at(x, y)]);
    }

    fn close(&mut self) {
        if let Some(line) = self.lines.last_mut()
            && line.first() != line.last()
        {
            line.extend(line.first().copied());
        }
    }
}

/// The outlines of the letters of a text that starts at the origin.
pub fn outlines(text: &str, height: f64) -> Vec<Vec<Point2>> {
    let mut all = Vec::new();
    draw(
        text,
        height,
        |from| Flat {
            from,
            lines: Vec::new(),
        },
        |f| all.extend(f.lines),
    );
    all
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_closed_lines_of_their_height() {
        let all = outlines("HO", 10.0);
        // An H is one outline, an O two.
        assert_eq!(all.len(), 3);
        assert!(all.iter().all(|l| l.first() == l.last() && l.len() > 4));
        let top = all[0].iter().map(|p| p.y).fold(0.0, f64::max);
        assert!((top - 10.0).abs() < 0.2, "{top}");
        let right = all.iter().flatten().map(|p| p.x).fold(0.0, f64::max);
        assert!(right > 10.0 && right < width("HO", 10.0));
        // The hole of the O turns the other way, inside it.
        let area = |l: &[Point2]| l.windows(2).map(|w| w[0].perp_dot(w[1])).sum::<f64>();
        assert!(area(&all[1]) * area(&all[2]) < 0.0);
    }
}
