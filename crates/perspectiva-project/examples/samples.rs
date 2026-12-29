//! Writes the templates' projects, or drawings of them, to a folder:
//! `cargo run -p perspectiva-project --example samples -- <folder> [json]`.
use perspectiva_export::Format;
use perspectiva_project::{Document, Template, View, ViewRequest};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let folder = std::path::PathBuf::from(args.next().ok_or("which folder?")?);
    std::fs::create_dir_all(&folder)?;
    let json = args.next().is_some_and(|a| a == "json");
    for (template, name) in Template::ALL
        .into_iter()
        .zip(["cube", "simple-room", "furnished-room"])
    {
        let mut d = Document::new(template);
        if json {
            std::fs::write(
                folder.join(format!("{name}.perspectiva.json")),
                d.to_json()? + "\n",
            )?;
            continue;
        }
        for (view, points) in [(View::OnePoint, 1), (View::TwoPoint, 2), (View::ThreePoint, 3)] {
            d.compose(ViewRequest::new(view, if view == View::OnePoint { 1 } else { 0 }));
            for f in Format::ALL {
                std::fs::write(
                    folder.join(format!("{name}-{points}pt.{}", f.extension())),
                    d.export(f, 110.0)?,
                )?;
            }
        }
    }
    Ok(())
}
