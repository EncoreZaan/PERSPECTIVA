//! Draws the application's icons with its own engine: a cube on its horizon, with its vanishing
//! lines. `cargo run -p perspectiva-project --example icons -- apps/perspectiva-web/assets`.
use perspectiva_construction::{Layer, LineStyle};
use perspectiva_export::{Fit, Format, Paper};
use perspectiva_project::{Document, Template, View, ViewRequest};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let folder = std::path::PathBuf::from(std::env::args().nth(1).ok_or("which folder?")?);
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
    for size in [180, 512] {
        let png = d.export(Format::Png, f64::from(size) / 50.0 * 25.4)?;
        std::fs::write(folder.join(format!("icon-{size}.png")), png)?;
    }
    Ok(())
}
