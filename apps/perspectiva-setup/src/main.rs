//! Installs PERSPECTIVA on Windows. One file holds everything.
//!
//! - no argument: a window with one button;
//! - `/S`: installs without a word;
//! - `/uninstall`: takes it away, and with `/S` without a word;
//! - `--pack <installer> <files…>`: makes the installer, from this program and the files to install.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod install;
#[cfg(windows)]
mod shortcut;
#[cfg(windows)]
mod window;

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use install::{Places, install, pack, uninstall};
    use window::{Job, Window};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let own = || std::env::current_exe().and_then(std::fs::read);
    if args.first().is_some_and(|a| a == "--pack") {
        let [_, to, files @ ..] = &args[..] else {
            return Err("--pack <installer> <files…>".into());
        };
        let mut all = Vec::new();
        for f in files {
            let name = std::path::Path::new(f).file_name().ok_or("this is not a file")?;
            all.push((name.to_string_lossy().into_owned(), std::fs::read(f)?));
        }
        std::fs::write(to, pack(&own()?, &all)?)?;
        return Ok(());
    }
    let has = |flag: &str| args.iter().any(|a| a.eq_ignore_ascii_case(flag));
    let places = Places::of_the_person()?;
    let job = if has("/uninstall") {
        Job::Uninstall
    } else {
        Job::Install
    };
    if has("/S") {
        match job {
            Job::Install => install(&own()?, &places, true)?,
            Job::Uninstall => uninstall(&places)?,
        }
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(match job {
                Job::Install => "Installer PERSPECTIVA",
                Job::Uninstall => "Désinstaller PERSPECTIVA",
            })
            .with_inner_size([520.0, 320.0])
            .with_resizable(false)
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!(
                "../../perspectiva-desktop/assets/perspectiva.png"
            ))?),
        ..Default::default()
    };
    let window = Window::new(job, places);
    eframe::run_native(
        "perspectiva-setup",
        options,
        Box::new(move |_| Ok(Box::new(window))),
    )?;
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("this program installs PERSPECTIVA on Windows");
}
