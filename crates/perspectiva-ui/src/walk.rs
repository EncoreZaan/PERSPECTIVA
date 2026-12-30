//! The drawing made again under one's eyes, stage after stage.

use crate::aside::{Aside, State};
use crate::paper::{PaperView, Shown};
use crate::strokes::Which;
use eframe::egui_wgpu::RenderState;
use egui::{ComboBox, Key, RichText, Ui};
use perspectiva_construction::Drawing;
use perspectiva_construction::Layer;
use perspectiva_geometry::Rect2;
use perspectiva_project::{Document, Making, ProjectError};
use perspectiva_scene::Scene;
use std::time::Duration;

/// Seconds a stage takes to be drawn, and seconds it stays while the stages follow by themselves.
const DRAWN_IN: f32 = 2.5;
const READ_IN: f32 = 3.5;

/// A view told stage by stage. Changes nothing in the project.
#[derive(Default)]
pub struct Walk {
    pub on: bool,
    stage: usize,
    /// Seconds since the stage was reached.
    since: f32,
    playing: bool,
    /// Leaves the construction of the stages before.
    keep: bool,
    /// The revision it was made from.
    making: Option<(u64, Result<Making, String>)>,
    /// What replaces it, being made.
    coming: Option<(u64, Aside<Result<Making, ProjectError>>)>,
    /// The same document with every kind of line shown.
    document: Option<Document>,
    /// Whether the paper was last shown wide.
    wide: Option<bool>,
}

impl Walk {
    pub fn start(&mut self) {
        *self = Self {
            on: true,
            ..Self::default()
        };
    }

    /// Follows the drawing: has it told again when it is another one than what is told.
    pub fn follow(
        &mut self,
        ctx: &egui::Context,
        revision: u64,
        d: &Document,
        (drawing, world): (&Drawing, &Scene),
        wait: Duration,
    ) {
        let begun = self.coming.as_ref().map(|c| c.0);
        if begun.or(self.making.as_ref().map(|m| m.0)) != Some(revision) {
            let (own, drawing, world) = (d.clone(), drawing.clone(), world.clone());
            let making = Aside::begin(ctx, move || own.making_of(drawing, world));
            self.coming = Some((revision, making));
        }
        let Some((revision, making)) = &mut self.coming else {
            return;
        };
        let (revision, made) = (*revision, making.take(wait));
        match made {
            State::Working => return,
            State::Done(making) => self.renew(revision, d, making),
            State::Lost => {}
        }
        self.coming = None;
    }

    fn renew(&mut self, revision: u64, d: &Document, making: Result<Making, ProjectError>) {
        let count = making.as_ref().map_or(0, |m| m.steps.len());
        // Another view starts from the beginning.
        if self.document.as_ref().is_some_and(|old| old.view != d.view) {
            self.go(0);
        }
        self.stage = self.stage.min(count.saturating_sub(1));
        self.making = Some((revision, making.map_err(|e| e.to_string())));
        let mut d = d.clone();
        d.layers = Layer::ALL.into_iter().map(|l| (l, true)).collect();
        d.plan = true;
        self.document = Some(d);
    }

    fn go(&mut self, stage: usize) {
        (self.stage, self.since) = (stage, 0.0);
    }

    pub fn show(&mut self, ui: &mut Ui, render: Option<&RenderState>, paper: &mut PaperView) {
        let making = self.making.take();
        match &making {
            Some((revision, Ok(m))) => self.tell(ui, render, paper, (*revision, m)),
            Some((_, Err(e))) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            None => {
                ui.spinner();
            }
        }
        self.making = making;
    }

    fn tell(
        &mut self,
        ui: &mut Ui,
        render: Option<&RenderState>,
        paper: &mut PaperView,
        (revision, making): (u64, &Making),
    ) {
        let last = making.steps.len().saturating_sub(1);
        self.bar(ui, making, last);
        let Some(step) = making.steps.get(self.stage) else {
            return;
        };
        ui.label(RichText::new(format!("{}. {}", self.stage + 1, step.title)).strong());
        ui.label(&step.text);

        let done = f64::from(self.since / DRAWN_IN).min(1.0);
        if done < 1.0 || self.playing {
            self.since += ui.input(|i| i.stable_dt).min(0.1);
            ui.ctx().request_repaint();
        }
        let Some(document) = &self.document else { return };
        let wide = making
            .stages
            .list
            .get(self.stage)
            .is_some_and(|s| making.is_wide(s));
        if self.wide != Some(wide) {
            paper.fit(wide);
            self.wide = Some(wide);
        }
        let drawing = making.stages.at(self.stage, done, self.keep);
        // The paper stays still while lines grow.
        let whole: Rect2 = if done < 1.0 {
            making.stages.at(self.stage, 1.0, self.keep).extent(|_| true)
        } else {
            drawing.extent(|_| true)
        };
        let shown = Shown {
            drawing: &drawing,
            which: Which::Stage {
                revision,
                stage: self.stage,
                done,
                keep: self.keep,
            },
            document,
            layer: None,
            touched: None,
            whole: Some(whole),
        };
        paper.show(ui, render, &shown, true);

        if self.playing && self.since > DRAWN_IN + READ_IN {
            if self.stage < last {
                self.go(self.stage + 1);
            } else {
                self.playing = false;
            }
        }
    }

    fn bar(&mut self, ui: &mut Ui, making: &Making, last: usize) {
        let typing = ui.memory(|m| m.focused().is_some());
        let pressed = |key: Key| !typing && ui.input(|i| i.key_pressed(key));
        let (back, forth) = (pressed(Key::ArrowLeft), pressed(Key::ArrowRight));
        ui.horizontal_wrapped(|ui| {
            let before = ui.add_enabled(self.stage > 0, egui::Button::new("Précédente"));
            if before.on_hover_text("Ou la flèche gauche").clicked() || back && self.stage > 0 {
                self.go(self.stage - 1);
                self.since = DRAWN_IN;
                self.playing = false;
            }
            let after = ui.add_enabled(self.stage < last, egui::Button::new("Suivante"));
            if after.on_hover_text("Ou la flèche droite").clicked() || forth && self.stage < last {
                self.go(self.stage + 1);
                self.playing = false;
            }
            let play = if self.playing { "Pause" } else { "Lecture" };
            if ui
                .button(play)
                .on_hover_text("Les étapes se tracent l'une après l'autre")
                .clicked()
            {
                self.playing = !self.playing;
                if self.playing && self.stage == last {
                    self.go(0);
                }
            }
            let title = |i: usize| {
                let step = making.steps.get(i);
                format!(
                    "{}. {}",
                    i + 1,
                    step.map(|s| s.title.as_str()).unwrap_or_default()
                )
            };
            let label = ui.label("Étape").id;
            let mut stage = self.stage;
            ComboBox::from_id_salt("stage")
                .selected_text(format!("{} sur {}", stage + 1, last + 1))
                .height(400.0)
                .show_ui(ui, |ui| {
                    for i in 0..=last {
                        ui.selectable_value(&mut stage, i, title(i));
                    }
                })
                .response
                .labelled_by(label);
            if stage != self.stage {
                self.go(stage);
            }
            ui.checkbox(&mut self.keep, "Garder les traits précédents")
                .on_hover_text("Sinon, chaque étape ne montre que ses traits et ce qui est déjà dessiné");
        });
    }
}
