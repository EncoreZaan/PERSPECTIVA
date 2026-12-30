//! Opens models as the application does and tells what was found and how long each part took:
//! `cargo run --release -p perspectiva-project --example measure -- <folder for pictures> <model>…`.
use perspectiva_construction::{Layer, Level};
use perspectiva_export::Format;
use perspectiva_project::{Document, Maquette, View, ViewRequest, to_glb};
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
        let kind = Path::new(&path)
            .extension()
            .map(|e| e.to_string_lossy().into_owned());
        let beside = |name: &str| std::fs::read(Path::new(&path).with_file_name(name)).ok();
        let start = Instant::now();
        let bytes = to_glb(&std::fs::read(&path)?, &kind.unwrap_or_default(), &beside)?;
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
        d.level = Level::Complete;
        for (view, suffix) in [
            (None, "first"),
            (Some(View::TwoPoint), "45"),
            (Some(View::ThreePoint), "3pt"),
            (None, "outside"),
        ] {
            if suffix == "outside" {
                let world = d.world();
                let middle = world.volume.center().truncate();
                let size = world.volume.size.length();
                let away = middle - perspectiva_geometry::Point2::new(0.8, 0.6) * size * 1.4;
                d.place_camera(away, middle, 0.0);
                d.observer.open_room = false;
            }
            if let Some(v) = view {
                d.compose(ViewRequest::new(v, 0));
            }
            let start = Instant::now();
            let scene = d.scene();
            let cut = start.elapsed();
            let drawing = d.drawing()?;
            let total = start.elapsed();
            let start_boards = Instant::now();
            let boards = d.export_boards(false)?;
            println!(
                "  {suffix}: boards of {} kB in {:.2?}",
                boards.len() / 1000,
                start_boards.elapsed()
            );
            std::fs::write(folder.join(format!("{name}-{suffix}-boards.pdf")), boards)?;
            for page in 0..4 {
                let (png, _) = d.board_picture(page, 110.0)?;
                std::fs::write(folder.join(format!("{name}-{suffix}-board-{page}.png")), png)?;
            }
            let mut lit = d.clone();
            lit.light = Some(lit.default_light());
            let start = Instant::now();
            let shadows = lit.drawing()?;
            println!(
                "  {suffix}: {} lines; with shadows {} lines in {:.2?}",
                drawing.lines.len(),
                shadows.lines.len(),
                start.elapsed()
            );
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
            std::fs::write(
                folder.join(format!("{name}-{suffix}-lit.png")),
                lit.export(Format::Png, 110.0)?,
            )?;
            std::fs::write(
                folder.join(format!("{name}-{suffix}.png")),
                d.export(Format::Png, 110.0)?,
            )?;
        }
    }
    Ok(())
}
