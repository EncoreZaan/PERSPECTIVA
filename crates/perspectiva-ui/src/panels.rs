use crate::labels;
use egui::{CollapsingHeader, ComboBox, DragValue, RichText, ScrollArea, Slider, Ui};
use perspectiva_construction::{Layer, Level};
use perspectiva_export::{Fit, Paper};
use perspectiva_project::{Document, Item, Opening, OpeningKind, Shape, Step, View, ViewRequest, Volume};
use perspectiva_scene::Scene;

fn metres(value: &mut f64, range: std::ops::RangeInclusive<f64>) -> DragValue<'_> {
    DragValue::new(value)
        .range(range)
        .speed(0.02)
        .max_decimals(3)
        .min_decimals(2)
        .suffix(" m")
}

fn degrees(value: &mut f64, range: std::ops::RangeInclusive<f64>) -> DragValue<'_> {
    DragValue::new(value)
        .range(range)
        .speed(0.5)
        .max_decimals(1)
        .suffix("°")
}

fn row(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    ui.label(name);
    ui.horizontal(add);
    ui.end_row();
}

/// A slider and its value, both named for screen readers.
fn slide(
    ui: &mut Ui,
    name: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    decimals: usize,
    unit: &str,
) {
    let label = ui.label(name).id;
    ui.horizontal(|ui| {
        ui.add(Slider::new(value, range.clone()).show_value(false))
            .labelled_by(label);
        let speed = (range.end() - range.start()) / 200.0;
        ui.add(
            DragValue::new(value)
                .range(range)
                .speed(speed)
                .fixed_decimals(decimals)
                .suffix(unit),
        )
        .labelled_by(label);
    });
    ui.end_row();
}

fn table(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, add);
}

fn section(ui: &mut Ui, title: &str, open: bool, add: impl FnOnce(&mut Ui)) {
    CollapsingHeader::new(RichText::new(title).strong())
        .default_open(open)
        .show(ui, add);
}

/// Everything about the view and its drawing.
pub fn settings(ui: &mut Ui, d: &mut Document, view: &mut ViewRequest, steps: impl FnOnce() -> Vec<Step>) {
    ScrollArea::vertical()
        .id_salt("settings")
        .auto_shrink(false)
        .show(ui, |ui| {
            section(ui, "Vue", true, |ui| compose(ui, d, view));
            section(ui, "Observateur", true, |ui| observer(ui, d));
            section(ui, "Construction", true, |ui| construction(ui, d));
            section(ui, "Feuille", false, |ui| sheet(ui, d));
            section(ui, "Tracer à la main", false, |ui| {
                for (i, s) in steps().into_iter().enumerate() {
                    ui.label(RichText::new(format!("{}. {}", i + 1, s.title)).strong());
                    ui.label(s.text);
                    ui.add_space(4.0);
                }
            });
        });
}

fn compose(ui: &mut Ui, d: &mut Document, view: &mut ViewRequest) {
    let before = *view;
    let mut again = false;
    ui.horizontal_wrapped(|ui| {
        for (v, name) in [
            (View::OnePoint, "1 point"),
            (View::TwoPoint, "2 points"),
            (View::ThreePoint, "3 points"),
        ] {
            again |= ui.selectable_value(&mut view.view, v, name).clicked();
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(if d.model.volume == Volume::Room {
            "Mur"
        } else {
            "Vers"
        });
        for (i, name) in (0..).zip(labels::WALLS) {
            again |= ui.selectable_value(&mut view.wall, i, name).clicked();
        }
    });
    if view.view == View::OnePoint {
        if d.model.volume == Volume::Room {
            ui.checkbox(&mut view.inside, "Observateur dans la pièce")
                .on_hover_text("Sinon, le mur derrière l'observateur est coupé et la pièce se voit entière");
        }
    } else {
        ui.horizontal(|ui| {
            ui.label("Angle");
            ui.add(degrees(&mut view.angle, 1.0..=89.0));
            again |= ui
                .button("45°")
                .on_hover_text("Orientation de la vue, indépendante du champ de vision")
                .clicked();
            if again && view.view == before.view && view.wall == before.wall {
                view.angle = 45.0;
            }
        });
    }
    again |= ui
        .button("Recadrer")
        .on_hover_text("Replace l'observateur pour cette vue")
        .clicked();
    if again || *view != before {
        d.compose(*view);
    }
}

fn observer(ui: &mut Ui, d: &mut Document) {
    let o = &mut d.observer;
    table(ui, "observer", |ui| {
        slide(ui, "Hauteur de l'œil", &mut o.eye_height, 1.0..=1.9, 2, " m");
        slide(ui, "Champ de vision", &mut o.field_of_view, 20.0..=100.0, 0, "°");
        row(ui, "Position x, y", |ui| {
            ui.add(metres(&mut o.x, -100.0..=300.0));
            ui.add(metres(&mut o.y, -100.0..=300.0));
        });
        row(ui, "Direction", |ui| {
            ui.add(degrees(&mut o.heading, -360.0..=720.0));
        });
        row(ui, "Inclinaison", |ui| {
            ui.add(degrees(&mut o.pitch, -80.0..=80.0))
                .on_hover_text("0° garde les verticales parallèles");
            if o.pitch != 0.0 && ui.button("0°").clicked() {
                o.pitch = 0.0;
            }
        });
        row(ui, "Décentrement", |ui| {
            ui.add(
                DragValue::new(&mut o.shift_x)
                    .range(-200.0..=200.0)
                    .speed(0.1)
                    .max_decimals(1)
                    .suffix(" mm"),
            );
            ui.add(
                DragValue::new(&mut o.shift_y)
                    .range(-200.0..=200.0)
                    .speed(0.1)
                    .max_decimals(1)
                    .suffix(" mm"),
            );
        });
        row(ui, "Plan de coupe", |ui| {
            ui.add(metres(&mut o.cut, 0.01..=300.0))
                .on_hover_text("Rien n'est dessiné plus près de l'œil");
        });
        let label = ui.label("Format").id;
        ui.horizontal(|ui| {
            ui.add(
                DragValue::new(&mut o.aspect)
                    .range(0.2..=5.0)
                    .speed(0.01)
                    .max_decimals(3),
            )
            .labelled_by(label);
            for (name, v) in [("A4", 1.414), ("4:3", 4.0 / 3.0), ("16:9", 16.0 / 9.0)] {
                if ui.small_button(name).clicked() {
                    o.aspect = v;
                }
            }
        });
        ui.end_row();
    });
}

fn construction(ui: &mut Ui, d: &mut Document) {
    ui.horizontal_wrapped(|ui| {
        for l in [Level::Simplified, Level::Intermediate, Level::Complete] {
            if ui.selectable_label(d.level == l, labels::level(l)).clicked() {
                d.level = l;
                d.layers.clear();
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("Maille du quadrillage");
        ui.add(metres(&mut d.grid, 0.1..=10.0));
    });
    for l in Layer::ALL.into_iter().rev() {
        ui.horizontal(|ui| {
            let mut style = d.styles.of(l);
            ui.color_edit_button_srgb(&mut style.color);
            ui.add(
                DragValue::new(&mut style.width)
                    .range(0.05..=2.0)
                    .speed(0.01)
                    .max_decimals(2)
                    .suffix(" mm"),
            )
            .on_hover_text("Épaisseur du trait");
            if style == l.default_style() {
                d.styles.0.remove(&l);
            } else {
                d.styles.0.insert(l, style);
            }
            let mut on = d.shows(l);
            if ui.checkbox(&mut on, labels::layer(l)).changed() {
                if on == l.is_in(d.level) {
                    d.layers.remove(&l);
                } else {
                    d.layers.insert(l, on);
                }
            }
        });
    }
}

fn sheet(ui: &mut Ui, d: &mut Document) {
    let s = &mut d.sheet;
    table(ui, "sheet", |ui| {
        row(ui, "Papier", |ui| {
            ComboBox::from_id_salt("paper")
                .selected_text(labels::paper(s.paper))
                .show_ui(ui, |ui| {
                    let custom = match s.paper {
                        Paper::Custom { .. } => s.paper,
                        _ => Paper::Custom {
                            width: 300.0,
                            height: 300.0,
                        },
                    };
                    let fixed = [
                        Paper::A4Landscape,
                        Paper::A4Portrait,
                        Paper::A3Landscape,
                        Paper::A3Portrait,
                    ];
                    for p in fixed.into_iter().chain([custom]) {
                        ui.selectable_value(&mut s.paper, p, labels::paper(p));
                    }
                });
        });
        if let Paper::Custom { width, height } = &mut s.paper {
            row(ui, "Dimensions", |ui| {
                ui.add(DragValue::new(width).range(60.0..=2000.0).suffix(" mm"));
                ui.add(DragValue::new(height).range(60.0..=2000.0).suffix(" mm"));
            });
        }
        row(ui, "Marge", |ui| {
            ui.add(
                DragValue::new(&mut s.margin)
                    .range(0.0..=25.0)
                    .speed(0.2)
                    .max_decimals(1)
                    .suffix(" mm"),
            );
        });
        row(ui, "Contenu", |ui| {
            for f in [Fit::Frame, Fit::Construction] {
                ui.selectable_value(&mut s.fit, f, labels::fit(f));
            }
        });
    });
}

/// The model: its volume, its openings and its objects.
pub fn model(
    ui: &mut Ui,
    d: &mut Document,
    scene: &Scene,
    selected: &mut Option<String>,
    view: &ViewRequest,
) {
    ScrollArea::vertical()
        .id_salt("model")
        .auto_shrink(false)
        .show(ui, |ui| {
            section(ui, "Volume", true, |ui| volume(ui, d, view));
            section(ui, "Objets", true, |ui| objects(ui, d, scene, selected));
            if d.model.volume == Volume::Room {
                section(ui, "Portes et fenêtres", false, |ui| openings(ui, d));
            }
        });
}

fn volume(ui: &mut Ui, d: &mut Document, view: &ViewRequest) {
    let before = d.model.size;
    table(ui, "volume", |ui| {
        for (name, v) in ["Largeur", "Profondeur", "Hauteur"]
            .into_iter()
            .zip(&mut d.model.size)
        {
            row(ui, name, |ui| {
                ui.add(metres(v, 0.1..=100.0));
            });
        }
    });
    if d.model.size != before {
        // Openings follow the walls they are in instead of blocking the change.
        let [w, depth, h] = d.model.size;
        for o in &mut d.model.openings {
            let length = if o.wall % 2 == 0 { depth } else { w };
            o.width = o.width.min(length);
            o.height = o.height.min(h);
            o.offset = o.offset.min(length - o.width).max(0.0);
            o.sill = o.sill.min(h - o.height).max(0.0);
        }
        d.compose(*view);
    }
}

fn objects(ui: &mut Ui, d: &mut Document, scene: &Scene, selected: &mut Option<String>) {
    ui.menu_button("Ajouter un objet", |ui| {
        for s in Shape::ALL {
            if ui.button(labels::shape(s)).clicked() {
                *selected = Some(add_item(d, s));
                ui.close();
            }
        }
    });
    for o in &scene.objects {
        ui.horizontal(|ui| {
            let mut shown = !d.hidden.contains(&o.id);
            if ui.checkbox(&mut shown, "").on_hover_text("Afficher").changed() {
                if shown {
                    d.hidden.remove(&o.id);
                } else {
                    d.hidden.insert(o.id.clone());
                }
            }
            let chosen = selected.as_deref() == Some(&o.id);
            if ui.selectable_label(chosen, &o.name).clicked() {
                *selected = (!chosen).then(|| o.id.clone());
            }
        });
    }
    let Some(id) = selected.clone() else { return };
    let Some(index) = d.model.items.iter().position(|i| i.id == id) else {
        return;
    };
    ui.separator();
    if let Some(item) = d.model.items.get_mut(index) {
        table(ui, "item", |ui| {
            row(ui, "Nom", |ui| {
                ui.add(egui::TextEdit::singleline(&mut item.name).desired_width(120.0));
            });
            row(ui, "Forme", |ui| {
                ComboBox::from_id_salt("shape")
                    .selected_text(labels::shape(item.shape))
                    .show_ui(ui, |ui| {
                        for s in Shape::ALL {
                            ui.selectable_value(&mut item.shape, s, labels::shape(s));
                        }
                    });
            });
            for (name, v) in ["x", "y", "z"].into_iter().zip(&mut item.position) {
                row(ui, name, |ui| {
                    ui.add(metres(v, -100.0..=200.0));
                });
            }
            for (name, v) in ["Largeur", "Profondeur", "Hauteur"]
                .into_iter()
                .zip(&mut item.size)
            {
                row(ui, name, |ui| {
                    ui.add(metres(v, 0.01..=100.0));
                });
            }
            row(ui, "Rotation", |ui| {
                ui.add(degrees(&mut item.rotation, -360.0..=360.0));
            });
        });
    }
    if ui.button("Supprimer").clicked() {
        d.model.items.remove(index);
        d.hidden.remove(&id);
        *selected = None;
    }
}

fn add_item(d: &mut Document, shape: Shape) -> String {
    let size = match shape {
        Shape::Block => [0.5, 0.5, 0.5],
        Shape::Cylinder => [0.4, 0.4, 1.0],
        Shape::Table => [1.6, 0.9, 0.75],
        Shape::Chair => [0.45, 0.5, 0.9],
        Shape::Sofa => [2.0, 0.9, 0.8],
        Shape::Bed => [1.6, 2.05, 1.0],
        Shape::Shelf => [1.0, 0.35, 2.0],
    };
    let name = labels::shape(shape);
    let id = (1..)
        .map(|n| format!("{}-{n}", format!("{shape:?}").to_lowercase()))
        .find(|id| d.model.items.iter().all(|i| i.id != *id))
        .unwrap_or_default();
    let [w, depth, _] = d.model.size;
    let position = [w / 2.0, depth / 2.0, 0.0];
    d.model.items.push(Item {
        id: id.clone(),
        name: name.into(),
        shape,
        position,
        size,
        rotation: 0.0,
    });
    id
}

fn openings(ui: &mut Ui, d: &mut Document) {
    let mut removed = None;
    let size = d.model.size;
    for (i, o) in d.model.openings.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} {}", labels::opening(o.kind), i + 1)).strong());
                if ui.small_button("Supprimer").clicked() {
                    removed = Some(i);
                }
            });
            let wall = usize::from(o.wall % 4);
            let length = if wall % 2 == 0 { size[1] } else { size[0] };
            table(ui, "opening", |ui| {
                row(ui, "Mur", |ui| {
                    ui.label(labels::WALLS[wall]);
                });
                row(ui, "Depuis la gauche", |ui| {
                    ui.add(metres(&mut o.offset, 0.0..=(length - o.width).max(0.0)));
                });
                row(ui, "Largeur", |ui| {
                    ui.add(metres(&mut o.width, 0.1..=(length - o.offset).max(0.1)));
                });
                row(ui, "Hauteur", |ui| {
                    ui.add(metres(&mut o.height, 0.1..=(size[2] - o.sill).max(0.1)));
                });
                row(ui, "Allège", |ui| {
                    ui.add(metres(&mut o.sill, 0.0..=(size[2] - o.height).max(0.0)));
                });
            });
        });
    }
    if let Some(i) = removed {
        d.model.openings.remove(i);
    }
    for (kind, width, height, sill) in [
        (OpeningKind::Door, 0.9, 2.1, 0.0),
        (OpeningKind::Window, 1.2, 1.2, 0.9),
    ] {
        ui.menu_button(format!("Ajouter : {}", labels::opening(kind)), |ui| {
            for (wall, name) in (0..).zip(labels::WALLS) {
                if ui.button(format!("Mur {}", name.to_lowercase())).clicked() {
                    let length = if wall % 2 == 0 { size[1] } else { size[0] };
                    let width = f64::min(width, length);
                    let height = f64::min(height, size[2]);
                    let sill = f64::min(sill, size[2] - height);
                    let offset = (length - width) / 2.0;
                    d.model.openings.push(Opening {
                        kind,
                        wall,
                        offset,
                        width,
                        height,
                        sill,
                    });
                    ui.close();
                }
            }
        });
    }
}
