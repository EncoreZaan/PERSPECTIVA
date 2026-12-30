use crate::Sheet;
use pdf_writer::types::{LineCapStyle, LineJoinStyle};
use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str};
use perspectiva_construction::{Layer, LineStyle};
use perspectiva_geometry::{Point2, trig};
use std::collections::BTreeSet;

/// Points for a millimetre.
const POINT: f64 = 72.0 / 25.4;

fn pt(mm: f64) -> f32 {
    (mm * POINT) as f32
}

/// Opacities are told apart to a thousandth.
fn thousandths(opacity: f32) -> u16 {
    (opacity.clamp(0.0, 1.0) * 1000.0).round() as u16
}

fn state(thousandths: u16) -> String {
    format!("A{thousandths}")
}

/// A text in the encoding of the standard fonts.
fn encoded(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            '€' => 0x80,
            '…' => 0x85,
            'Œ' => 0x8c,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '–' => 0x96,
            '—' => 0x97,
            'œ' => 0x9c,
            _ => u8::try_from(u32::from(c))
                .ok()
                .filter(|b| !(0x7f..0xa0).contains(b))
                .unwrap_or(b'?'),
        })
        .collect()
}

/// All lines in one stroke, so that a light one is not darker where it crosses another.
fn stroke(c: &mut Content, lines: &[Vec<Point2>], style: &LineStyle) {
    let [r, g, b] = style.color.map(|v| f32::from(v) / 255.0);
    c.set_parameters(Name(state(thousandths(style.opacity)).as_bytes()));
    c.set_stroke_rgb(r, g, b).set_fill_rgb(r, g, b);
    c.set_line_width(pt(f64::from(style.width).max(0.0)));
    let dash = style.dash.map(|d| d.map(|v| pt(f64::from(v.max(0.05)))));
    c.set_dash_pattern(dash.into_iter().flatten(), 0.0);
    if lines.is_empty() {
        return;
    }
    for line in lines {
        for (i, p) in line.iter().enumerate() {
            if i == 0 {
                c.move_to(pt(p.x), pt(p.y));
            } else {
                c.line_to(pt(p.x), pt(p.y));
            }
        }
    }
    c.stroke();
}

/// What a page draws, and the opacities it uses.
fn draw(sheet: &Sheet) -> (Content, BTreeSet<u16>) {
    let mut c = Content::new();
    c.set_line_cap(LineCapStyle::RoundCap)
        .set_line_join(LineJoinStyle::RoundJoin);
    let frame = LineStyle {
        color: [153; 3],
        width: 0.13,
        opacity: 1.0,
        dash: None,
    };
    let sides: Vec<Vec<Point2>> = sheet.frame_sides().into_iter().map(Vec::from).collect();
    stroke(&mut c, &sides, &frame);
    for (layer, style) in &sheet.layers {
        stroke(&mut c, &sheet.paths(*layer), style);
        for t in sheet.texts_of(*layer) {
            let (s, k) = trig::sin_cos(t.angle);
            let (s, k) = (s as f32, k as f32);
            c.begin_text().set_font(Name(b"F1"), pt(t.height * 1.35));
            c.set_text_matrix([k, s, -s, k, pt(t.at.x), pt(t.at.y)])
                .show(Str(&encoded(&t.text)))
                .end_text();
        }
        if *layer == Layer::Retouch {
            for (line, style) in &sheet.freehand {
                stroke(&mut c, std::slice::from_ref(line), style);
            }
        }
    }
    let styles = sheet.layers.iter().map(|l| l.1.opacity);
    let hand = sheet.freehand.iter().map(|f| f.1.opacity);
    (c, styles.chain(hand).chain([1.0]).map(thousandths).collect())
}

/// Vector pages at true size, one for each sheet.
pub fn write(sheets: &[Sheet]) -> Vec<u8> {
    let mut numbers = (1..).map(Ref::new);
    let mut next = || numbers.next().unwrap_or(Ref::new(1));
    let [catalog, pages, font] = [next(), next(), next()];
    let drawn: Vec<(Content, BTreeSet<u16>)> = sheets.iter().map(draw).collect();
    let opacities: BTreeSet<u16> = drawn.iter().flat_map(|d| d.1.iter().copied()).collect();
    let states: Vec<(u16, Ref)> = opacities.into_iter().map(|o| (o, next())).collect();
    let leaves: Vec<[Ref; 2]> = sheets.iter().map(|_| [next(), next()]).collect();

    let mut pdf = Pdf::new();
    pdf.catalog(catalog).pages(pages);
    let count = i32::try_from(sheets.len()).unwrap_or(i32::MAX);
    pdf.pages(pages).kids(leaves.iter().map(|l| l[0])).count(count);
    for ((sheet, (content, _)), [page, contents]) in sheets.iter().zip(drawn).zip(leaves) {
        let mut p = pdf.page(page);
        p.media_box(Rect::new(0.0, 0.0, pt(sheet.size.x), pt(sheet.size.y)))
            .parent(pages)
            .contents(contents);
        let mut resources = p.resources();
        resources.fonts().pair(Name(b"F1"), font);
        let mut named = resources.ext_g_states();
        for (o, at) in &states {
            named.pair(Name(state(*o).as_bytes()), *at);
        }
        named.finish();
        resources.finish();
        p.finish();
        pdf.stream(contents, &content.finish());
    }
    for (o, at) in &states {
        let o = f32::from(*o) / 1000.0;
        pdf.ext_graphics(*at).stroking_alpha(o).non_stroking_alpha(o);
    }
    pdf.type1_font(font)
        .base_font(Name(b"Helvetica"))
        .encoding_predefined(Name(b"WinAnsiEncoding"));
    pdf.finish()
}
