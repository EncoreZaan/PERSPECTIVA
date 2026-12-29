use crate::Sheet;
use pdf_writer::types::LineCapStyle;
use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str};

/// Points for a millimetre.
const POINT: f64 = 72.0 / 25.4;

/// A single vector page at true size.
pub fn write(sheet: &Sheet) -> Vec<u8> {
    let [catalog, pages, page, contents, font] = [1, 2, 3, 4, 5].map(Ref::new);
    let pt = |mm: f64| (mm * POINT) as f32;
    let mut c = Content::new();
    c.set_line_cap(LineCapStyle::RoundCap);
    c.set_stroke_rgb(0.6, 0.6, 0.6).set_line_width(pt(0.13));
    for [a, b] in sheet.frame_sides() {
        c.move_to(pt(a.x), pt(a.y)).line_to(pt(b.x), pt(b.y)).stroke();
    }
    for (layer, style) in &sheet.layers {
        let [r, g, b] = style.color.map(|v| f32::from(v) / 255.0);
        c.set_stroke_rgb(r, g, b)
            .set_line_width(pt(f64::from(style.width).max(0.0)));
        let dash = style.dash.map(|d| d.map(|v| pt(f64::from(v.max(0.05)))));
        c.set_dash_pattern(dash.into_iter().flatten(), 0.0);
        for l in sheet.strokes.iter().filter(|l| l.layer == *layer) {
            c.move_to(pt(l.a.x), pt(l.a.y))
                .line_to(pt(l.b.x), pt(l.b.y))
                .stroke();
        }
        c.set_fill_rgb(r, g, b);
        for t in sheet.texts.iter().filter(|t| t.layer == *layer) {
            c.begin_text().set_font(Name(b"F1"), pt(t.height * 1.35));
            c.next_line(pt(t.at.x), pt(t.at.y))
                .show(Str(t.text.as_bytes()))
                .end_text();
        }
    }

    let mut pdf = Pdf::new();
    pdf.catalog(catalog).pages(pages);
    pdf.pages(pages).kids([page]).count(1);
    let mut p = pdf.page(page);
    p.media_box(Rect::new(0.0, 0.0, pt(sheet.size.x), pt(sheet.size.y)))
        .parent(pages)
        .contents(contents);
    p.resources().fonts().pair(Name(b"F1"), font);
    p.finish();
    pdf.type1_font(font).base_font(Name(b"Helvetica"));
    pdf.stream(contents, &c.finish());
    pdf.finish()
}
