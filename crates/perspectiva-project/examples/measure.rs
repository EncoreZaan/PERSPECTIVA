//! Opens models as the application does and tells what was found and how long each part took:
//! `cargo run --release -p perspectiva-project --example measure -- <folder for pictures> <model.glb>…`.
use perspectiva_construction::Layer;
use perspectiva_export::Format;
use perspectiva_project::{Document, Maquette, View, ViewRequest};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().ok_or("which folder?")?);
    for path in args {
        let name = Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bytes = std::fs::read(&path)?;
        let start = Instant::now();
        let maquette = Maquette::from_glb(&bytes)?;
        let read = start.elapsed();
        println!(
            "{name}: {} objects, {} triangles, read in {read:.2?}; walls at {:.2}°, floors {:.2?}",
            maquette.objects().len(),
            maquette.triangles(),
            maquette.survey().yaw.to_degrees(),
            maquette.survey().floors,
        );
        let start = Instant::now();
        let mut d = Document::from_maquette(&name, maquette);
        println!("  first view placed in {:.2?}", start.elapsed());
        for (view, suffix) in [
            (None, "first"),
            (Some(View::TwoPoint), "45"),
            (Some(View::ThreePoint), "3pt"),
        ] {
            if let Some(v) = view {
                d.compose(ViewRequest::new(v, 0));
            }
            let start = Instant::now();
            let scene = d.scene();
            let cut = start.elapsed();
            let drawing = d.drawing_of(&scene)?;
            let total = start.elapsed();
            let r = d.report()?;
            println!(
                "  {suffix}: room {:.2?} floor {:.2}, eye {:.2?}, scene {cut:.2?}, drawing {:.2?}, {} contours, {} hidden",
                scene.volume.size.to_array(),
                scene.volume.floor_z(),
                d.camera().eye.to_array(),
                total - cut,
                r.lines.get(&Layer::PrimaryContours).copied().unwrap_or(0)
                    + r.lines.get(&Layer::SecondaryContours).copied().unwrap_or(0),
                r.lines.get(&Layer::Hidden).copied().unwrap_or(0),
            );
            drop(drawing);
            std::fs::write(
                folder.join(format!("{name}-{suffix}.png")),
                d.export(Format::Png, 110.0)?,
            )?;
        }
    }
    Ok(())
}
