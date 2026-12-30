//! Draws the application's icons with its own engine: a cube on its horizon, with its vanishing
//! lines. `cargo run -p perspectiva-project --example icons -- apps/perspectiva-web/assets
//! apps/perspectiva-desktop/assets`: PNG for the web, then an `.ico` for Windows.
use perspectiva_construction::{Layer, LineStyle};
use perspectiva_export::{Fit, Format, Paper};
use perspectiva_project::{Document, Template, View, ViewRequest};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let folder = |n| std::env::args().nth(n).map(std::path::PathBuf::from);
    let (web, desktop) = (
        folder(1).ok_or("which folder?")?,
        folder(2).ok_or("and for Windows?")?,
    );
    let mut d = Document::new(Template::Cube);
    d.observer.aspect = 1.0;
    d.observer.field_of_view = 40.0;
    d.compose(ViewRequest::new(View::TwoPoint, 0));
    for l in Layer::ALL {
        d.layers.insert(l, false);
    }
    // Thick enough to be read at the size of a finger.
    for (layer, color, width) in [
        (Layer::VanishingLines, [226, 74, 60], 0.9),
        (Layer::PrimaryContours, [20, 20, 20], 2.2),
        (Layer::SecondaryContours, [20, 20, 20], 1.6),
    ] {
        d.layers.insert(layer, true);
        d.styles.0.insert(
            layer,
            LineStyle {
                color,
                width,
                opacity: 1.0,
                dash: None,
            },
        );
    }
    d.sheet.paper = Paper::Custom {
        width: 50.0,
        height: 50.0,
    };
    d.sheet.margin = 0.0;
    d.sheet.fit = Fit::Frame;
    let draw = |size: u16| d.export(Format::Png, f64::from(size) / 50.0 * 25.4);
    for size in [180, 512] {
        std::fs::write(web.join(format!("icon-{size}.png")), draw(size)?)?;
    }
    let pictures: Result<Vec<(u16, Vec<u8>)>, _> = [16u16, 24, 32, 48, 64, 256]
        .into_iter()
        .map(|size| Ok::<_, perspectiva_project::ProjectError>((size, draw(size)?)))
        .collect();
    std::fs::write(desktop.join("perspectiva.ico"), ico(&pictures?)?)?;
    std::fs::write(desktop.join("perspectiva.png"), draw(128)?)?;
    Ok(())
}

/// An `.ico` holds pictures of several sizes after a table of where each is.
fn ico(pictures: &[(u16, Vec<u8>)]) -> Result<Vec<u8>, std::num::TryFromIntError> {
    let mut out: Vec<u8> = [0u16, 1, u16::try_from(pictures.len())?]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let mut at = 6 + 16 * pictures.len();
    for (size, png) in pictures {
        // 256 is written 0.
        let side = u8::try_from(*size).unwrap_or(0);
        out.extend([side, side, 0, 0, 1, 0, 32, 0]);
        out.extend(u32::try_from(png.len())?.to_le_bytes());
        out.extend(u32::try_from(at)?.to_le_bytes());
        at += png.len();
    }
    out.extend(pictures.iter().flat_map(|p| p.1.iter().copied()));
    Ok(out)
}
