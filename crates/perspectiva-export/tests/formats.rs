#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_camera::*;
use perspectiva_construction::*;
use perspectiva_export::*;
use perspectiva_geometry::{Point2, Point3, UprightBox, Vector3};
use perspectiva_scene::{Category, Object, Scene, shapes};
use std::collections::BTreeMap;

fn drawing() -> Drawing {
    drawn(ConstructionOptions::default())
}

fn drawn(options: ConstructionOptions) -> Drawing {
    let volume = UprightBox {
        origin: Point3::ZERO,
        yaw: 0.0,
        size: Vector3::ONE,
    };
    let cube = Object::new("cube", "cube", Category::Unclassified, shapes::block(&volume));
    let scene = Scene {
        objects: vec![cube],
        ..Scene::empty(volume)
    };
    let preset = ViewPreset::Oblique {
        quarter: 0,
        angle: 0.6,
    };
    let camera = compose(
        &volume,
        Side::Exterior,
        preset,
        1.6,
        Lens::with_field_of_view(50.0, 1.414),
    );
    build(
        &scene,
        &camera,
        ConstructionOptions {
            grid: 0.25,
            ..options
        },
    )
    .unwrap()
}

fn styled(palette: Palette) -> BTreeMap<Layer, LineStyle> {
    Layer::ALL
        .into_iter()
        .map(|l| (l, l.default_style(palette)))
        .collect()
}

fn options(fit: Fit) -> SheetOptions {
    SheetOptions {
        paper: Paper::A4Landscape,
        margin: 10.0,
        fit,
        area: None,
        layers: styled(Palette::Colour),
        dpi: 100.0,
    }
}

fn text(format: Format) -> String {
    String::from_utf8(export(&drawing(), &options(Fit::Frame), format).unwrap()).unwrap()
}

#[test]
fn the_sheet_is_a_similarity_of_the_drawing() {
    let d = drawing();
    for fit in [Fit::Frame, Fit::Construction] {
        let s = Sheet::lay_out(&d, &options(fit)).unwrap();
        let contours: Vec<_> = s
            .strokes
            .iter()
            .filter(|l| l.layer == Layer::PrimaryContours)
            .collect();
        assert_eq!(contours.len(), d.layer(Layer::PrimaryContours).count());
        for (placed, source) in contours.iter().zip(d.layer(Layer::PrimaryContours)) {
            assert!(((placed.b - placed.a) - (source.b - source.a) * s.scale).length() < 1e-9);
        }
        assert!(
            s.strokes
                .iter()
                .all(|l| l.a.cmpge(Point2::ZERO).all() && l.a.cmple(s.size).all())
        );
    }
}

#[test]
fn fitting_the_construction_brings_vanishing_points_on_the_sheet() {
    let labels = |fit| {
        let s = Sheet::lay_out(&drawing(), &options(fit)).unwrap();
        s.texts
            .iter()
            .map(|t| t.text.clone())
            .filter(|t| t.starts_with("PF1") || t.starts_with("PF2"))
            .collect::<Vec<_>>()
    };
    assert_eq!(labels(Fit::Construction), ["PF1", "PF2"]);
    assert!(labels(Fit::Frame).len() < 2);
    // Lines keep their name even when their end is cut off.
    let s = Sheet::lay_out(&drawing(), &options(Fit::Frame)).unwrap();
    assert!(
        ["LH", "LT"]
            .iter()
            .all(|l| s.texts.iter().any(|t| t.text == **l && s.frame.contains(t.at)))
    );
}

#[test]
fn svg_and_dxf_hold_every_line_on_its_layer() {
    let sheet = Sheet::lay_out(&drawing(), &options(Fit::Frame)).unwrap();
    let svg = text(Format::Svg);
    assert!(svg.contains(r#"width="297mm" height="210mm" viewBox="0 0 297 210""#));
    let paths: usize = Layer::ALL.into_iter().map(|l| sheet.paths(l).len()).sum();
    assert_eq!(svg.matches("<path ").count(), paths);
    assert_eq!(svg.matches("<g ").count(), svg.matches("</g>").count());
    let dxf = text(Format::Dxf);
    // The four sides of the frame come on top.
    assert_eq!(dxf.matches("\r\nLINE\r\n").count(), sheet.strokes.len() + 4);
    for l in Layer::ALL {
        assert!(svg.contains(&format!(r#"<g id="{}""#, l.key())));
        assert!(dxf.contains(&format!("\r\n2\r\n{}\r\n", l.key().to_uppercase())));
    }
    assert!(dxf.ends_with("0\r\nEOF\r\n"));
}

#[test]
fn pictures_have_the_size_of_the_paper() {
    let png = export(&drawing(), &options(Fit::Frame), Format::Png).unwrap();
    let p = tiny_skia::Pixmap::decode_png(&png).unwrap();
    assert_eq!((p.width(), p.height()), (1169, 827));
    assert!(
        p.pixels().iter().filter(|c| c.red() < 60).count() > 500,
        "contours must show"
    );
    let pdf = export(&drawing(), &options(Fit::Frame), Format::Pdf).unwrap();
    assert!(pdf.starts_with(b"%PDF-") && pdf.trim_ascii_end().ends_with(b"%%EOF"));
}

#[test]
fn impossible_sheets_are_refused() {
    let with = |paper, margin, dpi| {
        export(
            &drawing(),
            &SheetOptions {
                paper,
                margin,
                dpi,
                ..options(Fit::Frame)
            },
            Format::Png,
        )
    };
    assert!(matches!(
        with(Paper::A4Portrait, 150.0, 100.0),
        Err(ExportError::Paper)
    ));
    assert!(matches!(
        with(
            Paper::Custom {
                width: f64::NAN,
                height: 5.0
            },
            1.0,
            100.0
        ),
        Err(ExportError::Paper)
    ));
    assert!(matches!(
        with(Paper::A3Landscape, 10.0, 5000.0),
        Err(ExportError::TooLarge)
    ));
}

/// Marks, texts and strokes with all that can go wrong in a file.
fn written() -> Drawing {
    let style = LineStyle {
        color: [200, 10, 20],
        width: 0.6,
        opacity: 0.5,
        dash: None,
    };
    drawn(ConstructionOptions {
        dimensions: &[Dimension {
            view: String::new(),
            a: [0.0, 0.0, 0.0],
            b: [0.0, 0.0, 1.0],
            offset: [-0.2, 0.0, 0.0],
            text: None,
        }],
        notes: &[Note {
            view: String::new(),
            at: [-3.0, -6.0],
            text: "Pièce <n°1> & \"entrée\" — Ω".into(),
            height: 4.0,
            leader: Some([0.0, 0.0]),
        }],
        retouches: &[Retouch {
            view: String::new(),
            points: vec![[-5.0, -5.0], [0.0, -4.0], [5.0, -5.0]],
            widths: Vec::new(),
            kind: RetouchKind::Stroke(style),
        }],
        ..Default::default()
    })
}

#[test]
fn texts_and_hand_strokes_are_in_every_format() {
    let d = written();
    let file = |f| export(&d, &options(Fit::Frame), f).unwrap();
    let svg = String::from_utf8(file(Format::Svg)).unwrap();
    assert!(svg.contains("Pièce &lt;n°1&gt; &amp; "), "{svg}");
    assert!(svg.contains("1,00 m") && svg.contains("rotate("));
    assert!(svg.contains("#c80a14") && svg.contains("0.5"));
    let dxf = String::from_utf8(file(Format::Dxf)).unwrap();
    assert!(dxf.is_ascii(), "older programs read nothing else");
    assert!(dxf.contains("Pi\\U+00E8ce") && dxf.contains("\\U+2014") && dxf.contains("1,00 m"));
    let sheet = Sheet::lay_out(&d, &options(Fit::Frame)).unwrap();
    assert_eq!(sheet.freehand.len(), 1);
    assert_eq!(sheet.freehand[0].0.len(), 3);
    // Turned off, the layer takes the strokes with it.
    let mut o = options(Fit::Frame);
    o.layers.remove(&Layer::Retouch);
    assert!(Sheet::lay_out(&d, &o).unwrap().freehand.is_empty());
    let pdf = file(Format::Pdf);
    let count = |b: &[u8], w: &[u8]| b.windows(w.len()).filter(|x| *x == w).count();
    // One state for each opacity, and the letters of the names.
    assert!(count(&pdf, b"/CA ") >= 3 && count(&pdf, b"/Font") >= 1);
}

#[test]
fn opacity_lightens_the_picture() {
    let darkness = |opacity: f32| {
        let mut o = options(Fit::Frame);
        for s in o.layers.values_mut() {
            (s.opacity, s.color) = (opacity, [0, 0, 0]);
        }
        let png = export(&drawing(), &o, Format::Png).unwrap();
        let p = tiny_skia::Pixmap::decode_png(&png).unwrap();
        // The darkest point.
        p.pixels().iter().map(|c| u32::from(255 - c.red())).max().unwrap()
    };
    assert_eq!(darkness(1.0), 255);
    // Only the grey of the frame is left.
    assert!(darkness(0.0) <= 255 - 0x99 && darkness(0.5) < 255);
    let svg = |opacity| {
        let mut o = options(Fit::Frame);
        o.layers.values_mut().for_each(|s| s.opacity = opacity);
        String::from_utf8(export(&drawing(), &o, Format::Svg).unwrap()).unwrap()
    };
    assert!(svg(0.25).contains("opacity=\"0.250\""));
}
