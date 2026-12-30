//! PERSPECTIVA on an iPad: the same interface and engine as on a computer, on its own processor and
//! graphics, with the files of the Files app. See `docs/IPAD.md`.

/// Reads a BIMCraft, IFC or Revit file away from the interface. The engine goes down deep models by
/// recursion, further than a thread usually has room for.
#[cfg(all(target_os = "ios", feature = "engine"))]
fn read(file: Vec<u8>) -> Result<Vec<u8>, String> {
    const ROOM: usize = 64 << 20;
    let work = std::thread::Builder::new()
        .stack_size(ROOM)
        .spawn(move || perspectiva_bimc::convert(file))
        .map_err(|e| e.to_string())?;
    work.join()
        .unwrap_or_else(|_| Err("la lecture s'est arrêtée avant la fin".into()))
}

#[cfg(target_os = "ios")]
fn main() -> eframe::Result {
    use perspectiva_project::{Document, Template, folder, share};

    #[cfg(feature = "engine")]
    perspectiva_platform::set_reader(read);
    let session = share(Document::new(Template::FurnishedRoom));
    let options = eframe::NativeOptions {
        // egui has no place of its own for this on an iPad.
        persistence_path: folder().map(|f| f.join("interface.ron")),
        ..Default::default()
    };
    eframe::run_native(
        "perspectiva",
        options,
        Box::new(|cc| Ok(Box::new(perspectiva_ui::App::new(cc, session)))),
    )
}

#[cfg(not(target_os = "ios"))]
fn main() {
    eprintln!("this program is for iPad: see docs/IPAD.md");
}
