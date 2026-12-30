use crate::Sheet;
use perspectiva_construction::{Color, Layer, LineStyle};
use std::fmt::Write;

/// The nearest of the basic AutoCAD colours: R12 layers know no other.
fn index([r, g, b]: Color) -> u8 {
    const BASIC: [(u8, [i32; 3]); 9] = [
        (1, [255, 0, 0]),
        (2, [255, 255, 0]),
        (3, [0, 255, 0]),
        (4, [0, 255, 255]),
        (5, [0, 0, 255]),
        (6, [255, 0, 255]),
        (7, [0, 0, 0]),
        (8, [128, 128, 128]),
        (9, [192, 192, 192]),
    ];
    let near = |c: &[i32; 3]| {
        [r, g, b]
            .iter()
            .zip(c)
            .map(|(x, y)| (i32::from(*x) - y).pow(2))
            .sum::<i32>()
    };
    BASIC.iter().min_by_key(|(_, c)| near(c)).map_or(7, |(i, _)| *i)
}

/// R12 has no transparency: a light line takes the colour it has on white paper.
fn on_white(style: &LineStyle) -> Color {
    let o = style.opacity.clamp(0.0, 1.0);
    style.color.map(|v| (255.0 - (255.0 - f32::from(v)) * o) as u8)
}

/// Letters out of ASCII, as every version of AutoCAD reads them.
fn escaped(text: &str) -> String {
    let one = |c: char| {
        if c.is_ascii() && !c.is_ascii_control() {
            c.to_string()
        } else {
            format!("\\U+{:04X}", u32::from(c))
        }
    };
    text.chars().map(one).collect()
}

/// DXF R12, which every CAD program reads: one layer for each layer of the drawing, a unit being a
/// millimetre on paper.
pub fn write(sheet: &Sheet) -> String {
    let mut s = String::new();
    let mut pair = |code: u32, value: &str| {
        // Writing to a String cannot fail.
        let _ = write!(s, "{code}\r\n{value}\r\n");
    };
    let number = |v: f64| format!("{v:.6}");

    for (c, v) in [
        (0, "SECTION"),
        (2, "HEADER"),
        (9, "$ACADVER"),
        (1, "AC1009"),
        (9, "$INSUNITS"),
        (70, "4"),
    ] {
        pair(c, v);
    }
    for (name, p) in [("$EXTMIN", [0.0, 0.0]), ("$EXTMAX", [sheet.size.x, sheet.size.y])] {
        pair(9, name);
        pair(10, &number(p[0]));
        pair(20, &number(p[1]));
    }
    for (c, v) in [
        (0, "ENDSEC"),
        (0, "SECTION"),
        (2, "TABLES"),
        (0, "TABLE"),
        (2, "LTYPE"),
        (70, "2"),
    ] {
        pair(c, v);
    }
    for (c, v) in [
        (0, "LTYPE"),
        (2, "CONTINUOUS"),
        (70, "0"),
        (3, "Solid"),
        (72, "65"),
        (73, "0"),
        (40, "0.0"),
    ] {
        pair(c, v);
    }
    let dashed = [
        (0, "LTYPE"),
        (2, "DASHED"),
        (70, "0"),
        (3, "Dashed"),
        (72, "65"),
        (73, "2"),
        (40, "3.2"),
    ];
    for (c, v) in dashed.into_iter().chain([
        (49, "2.0"),
        (49, "-1.2"),
        (0, "ENDTAB"),
        (0, "TABLE"),
        (2, "LAYER"),
    ]) {
        pair(c, v);
    }
    pair(70, &(sheet.layers.len() + 1).to_string());
    let mut layer = |name: &str, color: u8, line: &str| {
        for (c, v) in [
            (0, "LAYER"),
            (2, name),
            (70, "0"),
            (62, &color.to_string()),
            (6, line),
        ] {
            pair(c, v);
        }
    };
    layer("FRAME", 8, "CONTINUOUS");
    for (l, style) in &sheet.layers {
        let line = if style.dash.is_some() {
            "DASHED"
        } else {
            "CONTINUOUS"
        };
        layer(&l.key().to_uppercase(), index(on_white(style)), line);
    }
    for (c, v) in [(0, "ENDTAB"), (0, "ENDSEC"), (0, "SECTION"), (2, "ENTITIES")] {
        pair(c, v);
    }
    let frame = sheet.frame_sides().into_iter().map(|l| ("FRAME".to_owned(), l));
    let strokes = sheet
        .strokes
        .iter()
        .map(|l| (l.layer.key().to_uppercase(), [l.a, l.b]));
    let hand = sheet.freehand.iter().flat_map(|(line, _)| line.windows(2));
    let hand = hand.map(|w| (Layer::Retouch.key().to_uppercase(), [w[0], w[1]]));
    for (layer, [a, b]) in frame.chain(strokes).chain(hand) {
        pair(0, "LINE");
        pair(8, &layer);
        for (c, v) in [(10, a.x), (20, a.y), (11, b.x), (21, b.y)] {
            pair(c, &number(v));
        }
    }
    for t in &sheet.texts {
        pair(0, "TEXT");
        pair(8, &t.layer.key().to_uppercase());
        for (c, v) in [
            (10, t.at.x),
            (20, t.at.y),
            (40, t.height),
            (50, t.angle.to_degrees()),
        ] {
            pair(c, &number(v));
        }
        pair(1, &escaped(&t.text));
    }
    pair(0, "ENDSEC");
    pair(0, "EOF");
    s
}
