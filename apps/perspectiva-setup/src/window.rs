//! The window of the installer: one button.

use crate::install::{Places, SetupError, VERSION, install, uninstall};
use egui::{RichText, Ui};
use std::sync::mpsc::{Receiver, channel};

pub enum Job {
    Install,
    Uninstall,
}

enum Stage {
    Ready,
    Working(Receiver<Result<(), SetupError>>),
    Done,
    Failed(String),
}

pub struct Window {
    job: Job,
    places: Places,
    /// The version there is already.
    before: Option<String>,
    desktop: bool,
    stage: Stage,
}

impl Window {
    pub fn new(job: Job, places: Places) -> Self {
        Self {
            before: places.installed(),
            job,
            places,
            desktop: true,
            stage: Stage::Ready,
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let (sender, receiver) = channel();
        let (ctx, desktop) = (ctx.clone(), self.desktop);
        let installs = matches!(self.job, Job::Install);
        std::thread::spawn(move || {
            let done = Places::of_the_person().and_then(|places| {
                if !installs {
                    return uninstall(&places);
                }
                let own = std::env::current_exe().and_then(std::fs::read);
                install(&own.map_err(SetupError::Own)?, &places, desktop)
            });
            let _ = sender.send(done);
            ctx.request_repaint();
        });
        self.stage = Stage::Working(receiver);
    }

    fn page(&mut self, ui: &mut Ui) {
        let installs = matches!(self.job, Job::Install);
        ui.add_space(12.0);
        ui.heading(RichText::new(format!("PERSPECTIVA {VERSION}")).size(24.0));
        ui.add_space(6.0);
        match &self.stage {
            Stage::Ready if installs => {
                ui.label("Dessins de perspective exacts à partir de vos maquettes BIMCraft, SketchUp, SketchCraft, OBJ et GLB.");
                ui.add_space(6.0);
                ui.label(
                    "Tout est dans ce fichier : rien d'autre à installer, pas de droits d'administrateur.",
                );
                if let Some(v) = &self.before {
                    ui.label(format!(
                        "La version {v} sera remplacée. Vos projets ne bougent pas."
                    ));
                }
                ui.weak(self.places.programs.display().to_string());
                ui.add_space(6.0);
                ui.checkbox(&mut self.desktop, "Raccourci sur le bureau");
            }
            Stage::Ready => {
                ui.label("Retirer PERSPECTIVA de cet ordinateur ?");
                ui.label("Vos projets et vos maquettes restent où ils sont.");
            }
            Stage::Working(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(if installs {
                        "Installation…"
                    } else {
                        "Désinstallation…"
                    });
                });
            }
            Stage::Done if installs => {
                ui.label("C'est installé. PERSPECTIVA est dans le menu Démarrer.");
            }
            Stage::Done => {
                ui.label("C'est retiré.");
            }
            Stage::Failed(why) => {
                ui.colored_label(ui.visuals().error_fg_color, why);
            }
        }
        ui.add_space(14.0);
        let big =
            |text: &str| egui::Button::new(RichText::new(text).size(16.0)).min_size([150.0, 36.0].into());
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| match &self.stage {
            Stage::Ready | Stage::Failed(_) => {
                let name = match (&self.stage, installs) {
                    (Stage::Failed(_), _) => "Réessayer",
                    (_, true) => "Installer",
                    (_, false) => "Désinstaller",
                };
                let main = ui.visuals().selection.bg_fill;
                if ui.add(big(name).fill(main)).clicked() {
                    self.start(&ctx);
                }
                if ui.add(big("Annuler")).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Stage::Working(_) => {}
            Stage::Done => {
                if installs && ui.add(big("Ouvrir PERSPECTIVA")).clicked() {
                    match std::process::Command::new(self.places.app()).spawn() {
                        Ok(_) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                        Err(e) => self.stage = Stage::Failed(format!("PERSPECTIVA ne s'ouvre pas : {e}")),
                    }
                }
                if ui.add(big("Fermer")).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        });
    }
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        if let Stage::Working(done) = &self.stage {
            match done.try_recv() {
                Ok(Ok(())) => self.stage = Stage::Done,
                Ok(Err(e)) => self.stage = Stage::Failed(e.to_string()),
                Err(_) => {}
            }
        }
        egui::CentralPanel::default().show(ui, |ui| {
            egui::Frame::new().inner_margin(16.0).show(ui, |ui| self.page(ui));
        });
    }
}
