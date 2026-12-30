//! The letters of the names, numbers and notes: those of the interface.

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
