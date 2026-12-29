use crate::Sheet;
use perspectiva_construction::Color;
use std::fmt::Write;

fn hex([r, g, b]: Color) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// One group for each layer, in millimetres, so that vector editors see the layers.
pub fn write(sheet: &Sheet) -> String {
    let (w, h) = (sheet.size.x, sheet.size.y);
    let mut s = String::new();
    // Writing to a String cannot fail.
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}">"#
    );
    let _ = writeln!(
        s,
        r##"<rect id="paper" width="{w}" height="{h}" fill="#ffffff"/>"##
    );
    let (min, size) = (sheet.frame.min, sheet.frame.size());
    let _ = writeln!(
        s,
        r##"<rect id="frame" x="{:.4}" y="{:.4}" width="{:.4}" height="{:.4}" fill="none" stroke="#999999" stroke-width="0.13"/>"##,
        min.x,
        h - min.y - size.y,
        size.x,
        size.y
    );
    for (layer, style) in &sheet.layers {
        let (key, color) = (layer.key(), hex(style.color));
        let dash = style.dash.map_or(String::new(), |[on, off]| {
            format!(r#" stroke-dasharray="{on} {off}""#)
        });
        let _ = writeln!(
            s,
            r#"<g id="{key}" inkscape:groupmode="layer" inkscape:label="{key}" fill="none" stroke="{color}" stroke-width="{}" stroke-linecap="round"{dash}>"#,
            style.width
        );
        for l in sheet.strokes.iter().filter(|l| l.layer == *layer) {
            let _ = writeln!(
                s,
                r#"<path d="M{:.4} {:.4}L{:.4} {:.4}"/>"#,
                l.a.x,
                h - l.a.y,
                l.b.x,
                h - l.b.y
            );
        }
        for t in sheet.texts.iter().filter(|t| t.layer == *layer) {
            let _ = writeln!(
                s,
                r#"<text x="{:.4}" y="{:.4}" font-family="sans-serif" font-size="{:.2}" fill="{color}" stroke="none">{}</text>"#,
                t.at.x,
                h - t.at.y,
                t.height * 1.35,
                t.text
            );
        }
        s.push_str("</g>\n");
    }
    s.push_str("</svg>\n");
    s
}
