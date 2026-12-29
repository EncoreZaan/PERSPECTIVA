#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use perspectiva_camera::*;
use perspectiva_construction::*;
use perspectiva_export::*;
use perspectiva_geometry::{Point2, Point3, UprightBox, Vector3};
use perspectiva_scene::{Category, Object, Scene, shapes};

fn drawing() -> Drawing {
    let volume = UprightBox {
        origin: Point3::ZERO,
        yaw: 0.0,
        size: Vector3::ONE,
    };
    let cube = Object {
        id: "cube".into(),
        name: "cube".into(),
        category: Category::Unclassified,
        visible: true,
        mesh: shapes::block(&volume),
    };
    let scene = Scene {
        objects: vec![cube],
        volume,
        interior: false,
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
    build(&scene, &camera, ConstructionOptions { grid: 0.25 }).unwrap()
}

fn options(fit: Fit) -> SheetOptions {
    SheetOptions {
        paper: Paper::A4Landscape,
        margin: 10.0,
        fit,
        layers: Layer::ALL.into(),
        styles: Styles::default(),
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
            .map(|t| t.text)
            .filter(|t| t.starts_with("PF"))
            .collect::<Vec<_>>()
    };
    assert_eq!(labels(Fit::Construction), ["PF1", "PF2"]);
    assert!(labels(Fit::Frame).len() < 2);
    // Lines keep their name even when their end is cut off.
    let s = Sheet::lay_out(&drawing(), &options(Fit::Frame)).unwrap();
    assert!(
        ["LH", "LT"]
            .iter()
            .all(|l| s.texts.iter().any(|t| t.text == *l && s.frame.contains(t.at)))
    );
}

#[test]
fn svg_and_dxf_hold_every_line_on_its_layer() {
    let sheet = Sheet::lay_out(&drawing(), &options(Fit::Frame)).unwrap();
    let svg = text(Format::Svg);
    assert!(svg.contains(r#"width="297mm" height="210mm" viewBox="0 0 297 210""#));
    assert_eq!(svg.matches("<path ").count(), sheet.strokes.len());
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
