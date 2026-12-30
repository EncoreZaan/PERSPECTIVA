//! Which lines are drawn, and how: every kind of line has its box, its strength and its colour.

use crate::labels;
use crate::panels::{metres, number, written};
use egui::{Checkbox, CollapsingHeader, Color32, RichText, Sense, Slider, Ui, Vec2};
use perspectiva_construction::{Group, Layer, Level, LineStyle, Palette};
use perspectiva_project::Document;

/// Everything about the lines. `selected` is the kind being set, here or on the drawing.
pub fn show(ui: &mut Ui, d: &mut Document, selected: &mut Option<Layer>) {
    ui.horizontal_wrapped(|ui| {
        for l in [Level::Simplified, Level::Intermediate, Level::Complete] {
            let on = d.level == l && d.layers.is_empty();
            let about = match l {
                Level::Simplified => "Le dessin, l'horizon et les points de fuite",
                Level::Intermediate => "Avec les fuyantes, la ligne de terre et le quadrillage du sol",
                Level::Complete => "Absolument tous les traits ; le plan se choisit à part",
            };
            if ui
                .selectable_label(on, labels::level(l))
                .on_hover_text(about)
                .clicked()
            {
                d.level = l;
                d.layers.clear();
            }
        }
    });
    let mut plan = d.plan;
    if ui
        .checkbox(&mut plan, RichText::new("Plan de construction sur le dessin").strong())
        .on_hover_text("Le plan posé au-dessus, avec l'observateur et les rayons qui descendent dans le dessin. Il se voit ici et part avec chaque vue exportée")
        .changed()
    {
        d.show_plan(plan);
    }
    ui.horizontal_wrapped(|ui| {
        for p in [Palette::Colour, Palette::Graphite] {
            ui.selectable_value(&mut d.palette, p, labels::palette(p))
                .on_hover_text("Les traits que vous avez réglés vous-même gardent leur couleur");
        }
    });
    let label = ui
        .label("Force de la construction")
        .on_hover_text("L'opacité de tous les traits de construction à la fois")
        .id;
    ui.add(percent(&mut d.strength)).labelled_by(label);
    ui.horizontal(|ui| {
        let label = ui.label("Maille du quadrillage").id;
        ui.add(metres(&mut d.grid, 0.1..=10.0)).labelled_by(label);
    });
    if let Some(count) = d.constructed.as_ref().map(|c| c.len()) {
        ui.horizontal_wrapped(|ui| {
            ui.label(match count {
                1 => "Un seul objet est construit.".to_owned(),
                _ => format!("{count} objets sont construits."),
            });
            if ui.button("Tous les objets").clicked() {
                d.construct_only(None);
            }
        });
    }
    ui.add_space(4.0);
    // What was just touched on the drawing shows where it is set.
    let id = ui.make_persistent_id("layer-shown");
    let last = ui.data(|m| m.get_temp::<Option<Layer>>(id)).flatten();
    let news = selected.filter(|_| last != *selected).map(Layer::group);
    ui.data_mut(|m| m.insert_temp(id, *selected));
    for g in Group::ALL {
        group(ui, d, g, selected, news == Some(g));
    }
    if !d.styles.0.is_empty() && ui.button("Rétablir tous les styles").clicked() {
        d.styles.0.clear();
    }
}

/// Asks for the construction of one object without that of the others.
pub fn alone(ui: &mut Ui, d: &mut Document, id: &str) {
    let only = d
        .constructed
        .as_ref()
        .is_some_and(|c| c.len() == 1 && c.contains(id));
    if only {
        if ui.button("Construire tous les objets").clicked() {
            d.construct_only(None);
        }
    } else if ui
        .button("Construire cet objet seul")
        .on_hover_text("Montre comment il a été dessiné, sans les traits de construction des autres objets")
        .clicked()
    {
        d.construct_only(Some([id.to_owned()].into()));
    }
}

fn percent(value: &mut f32) -> Slider<'_> {
    Slider::new(value, 0.0..=1.0)
        .step_by(0.01)
        .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
        .custom_parser(|t| written(t).map(|v| v / 100.0))
}

fn group(ui: &mut Ui, d: &mut Document, g: Group, selected: &mut Option<Layer>, open: bool) {
    let id = ui.make_persistent_id(("group", g as u8));
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
    if open {
        state.set_open(true);
    }
    let count = g.layers().count();
    let shown = g.layers().filter(|l| d.shows(*l)).count();
    state
        .show_header(ui, |ui| {
            let mut on = shown > 0;
            let name = RichText::new(labels::group(g)).strong();
            let partly = shown > 0 && shown < count;
            if ui
                .add(Checkbox::new(&mut on, name).indeterminate(partly))
                .clicked()
            {
                // A group partly shown is shown whole first.
                for l in g.layers() {
                    d.show_layer(l, shown < count);
                }
            }
            ui.weak(format!("{shown}/{count}"));
        })
        .body(|ui| {
            // From the top one down, as they lie: the strongest lines first.
            for l in Layer::ALL.into_iter().rev().filter(|l| l.group() == g) {
                layer(ui, d, l, selected);
            }
        });
}

fn layer(ui: &mut Ui, d: &mut Document, l: Layer, selected: &mut Option<Layer>) {
    let mut style = d.styles.of(l, d.palette);
    let before = style;
    ui.push_id(l.key(), |ui| {
        ui.horizontal(|ui| {
            let mut on = d.shows(l);
            if ui.checkbox(&mut on, "").on_hover_text("Afficher").changed() {
                d.show_layer(l, on);
            }
            sample(ui, &style);
            let chosen = *selected == Some(l);
            let name = ui
                .selectable_label(chosen, labels::layer(l))
                .on_hover_text(labels::about(l));
            if name.clicked() {
                *selected = (!chosen).then_some(l);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut percents = style.opacity * 100.0;
                let drag = number(&mut percents)
                    .range(0.0..=100.0)
                    .speed(0.5)
                    .max_decimals(0)
                    .suffix(" %");
                if ui.add(drag).on_hover_text("Opacité").changed() {
                    style.opacity = percents / 100.0;
                }
            });
        });
        if *selected == Some(l) {
            ui.indent("detail", |ui| detail(ui, d, l, &mut style));
        }
    });
    if style != before {
        if style == l.default_style(d.palette) {
            d.styles.0.remove(&l);
        } else {
            d.styles.0.insert(l, style);
        }
    }
}

/// A piece of the line as it is drawn.
fn sample(ui: &mut Ui, s: &LineStyle) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(26.0, 14.0), Sense::hover());
    let ends = [rect.left_center(), rect.right_center()];
    let stroke = egui::Stroke::new((s.width * crate::paper::LINE).max(0.8), ink(s));
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, Color32::WHITE);
    match s.dash {
        Some([on, off]) => {
            let k = crate::paper::LINE;
            painter.extend(egui::Shape::dashed_line(&ends, stroke, on * k, off * k));
        }
        None => {
            painter.line_segment(ends, stroke);
        }
    }
}

/// The colour of a line on the screen, seen through as much as it is on paper.
pub fn ink(s: &LineStyle) -> Color32 {
    let [r, g, b] = s.color;
    Color32::from_rgba_unmultiplied(r, g, b, (s.opacity.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn detail(ui: &mut Ui, d: &mut Document, l: Layer, style: &mut LineStyle) {
    ui.weak(labels::about(l));
    if l == Layer::Retouch {
        ui.weak("Chaque trait garde la couleur et l'épaisseur du crayon ; seule l'opacité se règle ici.");
    } else {
        strokes(ui, style);
    }
    let label = ui.label("Opacité").id;
    ui.add(percent(&mut style.opacity)).labelled_by(label);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Style d'origine").clicked() {
            *style = l.default_style(d.palette);
        }
        if ui
            .button("Lui seul")
            .on_hover_text("N'affiche que ce trait avec le dessin")
            .clicked()
        {
            d.show_only(l);
        }
    });
}

/// The colour, the width and the dashes of a line.
pub fn strokes(ui: &mut Ui, style: &mut LineStyle) {
    ui.horizontal_wrapped(|ui| {
        ui.color_edit_button_srgb(&mut style.color)
            .on_hover_text("Couleur");
        let width = number(&mut style.width)
            .range(0.05..=2.0)
            .speed(0.01)
            .max_decimals(2)
            .suffix(" mm");
        ui.add(width).on_hover_text("Épaisseur du trait sur le papier");
        for (name, dash) in [
            ("Continu", None),
            ("Tirets", Some([2.0, 1.2])),
            ("Mixte fin", Some([4.0, 1.5])),
            ("Points", Some([0.3, 0.9])),
        ] {
            if ui.selectable_label(style.dash == dash, name).clicked() {
                style.dash = dash;
            }
        }
    });
}

/// The light, and the shadows it gives.
pub fn light(ui: &mut Ui, d: &mut Document, kept: &mut Option<perspectiva_project::LightSetup>) {
    use perspectiva_project::LightSource;
    let mut on = d.light.is_some();
    if ui.checkbox(&mut on, "Dessiner les ombres").changed() {
        if on {
            d.light = kept.take().or_else(|| Some(d.default_light()));
        } else {
            *kept = d.light.take();
        }
    }
    let center = {
        let o = &d.observer;
        [o.target().x, o.target().y, o.floor + 2.2]
    };
    let Some(light) = &mut d.light else {
        ui.weak("Ombres propres et portées, calculées pour le soleil ou une lampe.");
        return;
    };
    let sun = matches!(light.source, LightSource::Sun { .. });
    ui.horizontal(|ui| {
        if ui.selectable_label(sun, "Soleil").clicked() && !sun {
            light.source = LightSource::Sun {
                azimuth: 225.0,
                elevation: 40.0,
            };
        }
        if ui.selectable_label(!sun, "Lampe").clicked() && sun {
            light.source = LightSource::Lamp { position: center };
        }
    });
    match &mut light.source {
        LightSource::Sun { azimuth, elevation } => {
            // Shown as on a compass: from the north, clockwise.
            let mut bearing = (90.0 - *azimuth).rem_euclid(360.0);
            let label = ui.label("Le soleil vient de").id;
            ui.horizontal_wrapped(|ui| {
                for (name, at) in [("Nord", 0.0), ("Est", 90.0), ("Sud", 180.0), ("Ouest", 270.0)] {
                    if ui.selectable_label((bearing - at).abs() < 0.5, name).clicked() {
                        bearing = at;
                        *azimuth = 90.0 - at;
                    }
                }
            });
            let slider = Slider::new(&mut bearing, 0.0..=360.0)
                .suffix("°")
                .custom_parser(written)
                .max_decimals(0);
            if ui.add(slider).labelled_by(label).changed() {
                *azimuth = 90.0 - bearing;
            }
            let label = ui.label("Hauteur du soleil").id;
            ui.add(
                Slider::new(elevation, 5.0..=90.0)
                    .suffix("°")
                    .custom_parser(written)
                    .max_decimals(0),
            )
            .labelled_by(label);
        }
        LightSource::Lamp { position } => {
            ui.label("Place de la lampe (x, y, hauteur)");
            ui.horizontal_wrapped(|ui| {
                for v in position {
                    ui.add(metres(v, -60_000.0..=60_000.0));
                }
            });
        }
    }
    if matches!(light.source, LightSource::Sun { .. }) {
        ui.checkbox(&mut light.open, "Le soleil entre par ce qui est coupé")
            .on_hover_text("Sinon, il n'entre dans la pièce que par ses fenêtres");
    }
    let label = ui.label("Écart des hachures").id;
    ui.add(
        Slider::new(&mut light.hatch, 0.1..=2.0)
            .suffix(" mm")
            .custom_parser(written)
            .max_decimals(2),
    )
    .labelled_by(label);
    CollapsingHeader::new("Traits des ombres").show(ui, |ui| {
        for l in Group::Shadows.layers() {
            let mut shown = d.shows(l);
            if ui
                .checkbox(&mut shown, labels::layer(l))
                .on_hover_text(labels::about(l))
                .changed()
            {
                d.show_layer(l, shown);
            }
        }
    });
}
