use crate::Sheet;
use perspectiva_construction::{Color, Layer, LineStyle};
use perspectiva_geometry::Point2;
use std::fmt::Write;

fn hex([r, g, b]: Color) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The attributes of a style. The opacity is that of the group: lines that cross are not darker there.
fn look(style: &LineStyle) -> String {
    let mut s = format!(
        r#"fill="none" stroke="{}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round""#,
        hex(style.color),
        style.width
    );
    // Writing to a String cannot fail.
    if let Some([on, off]) = style.dash {
        let _ = write!(s, r#" stroke-dasharray="{on} {off}""#);
    }
    if style.opacity < 1.0 {
        let _ = write!(s, r#" opacity="{:.3}""#, style.opacity.max(0.0));
    }
    s
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn path(s: &mut String, points: &[Point2], height: f64, attributes: &str) {
    s.push_str(r#"<path d=""#);
    for (i, p) in points.iter().enumerate() {
        let command = if i == 0 { 'M' } else { 'L' };
        let _ = write!(s, "{command}{:.4} {:.4}", p.x, height - p.y);
    }
    let _ = writeln!(s, r#""{attributes}/>"#);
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
        let key = layer.key();
        let _ = writeln!(
            s,
            r#"<g id="{key}" inkscape:groupmode="layer" inkscape:label="{key}" {}>"#,
            look(style)
        );
        for p in sheet.paths(*layer) {
            path(&mut s, &p, h, "");
        }
        for t in sheet.texts_of(*layer) {
            let (x, y) = (t.at.x, h - t.at.y);
            let turn = if t.angle == 0.0 {
                String::new()
            } else {
                format!(
                    r#" transform="rotate({:.4} {x:.4} {y:.4})""#,
                    -t.angle.to_degrees()
                )
            };
            let _ = writeln!(
                s,
                r#"<text x="{x:.4}" y="{y:.4}" font-family="sans-serif" font-size="{:.2}" fill="{}" stroke="none"{turn}>{}</text>"#,
                t.height * 1.35,
                hex(style.color),
                escaped(&t.text)
            );
        }
        if *layer == Layer::Retouch {
            for (p, style) in &sheet.freehand {
                path(&mut s, p, h, &format!(" {}", look(style)));
            }
        }
        s.push_str("</g>\n");
    }
    s.push_str("</svg>\n");
    s
}
