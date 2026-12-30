use crate::{hands, labels, layers};
use egui::{CollapsingHeader, ComboBox, DragValue, RichText, ScrollArea, Slider, Ui};
use perspectiva_construction::Layer;
use perspectiva_export::{Fit, Paper};
use perspectiva_project::{
    Adjustment, Document, Item, LightSetup, Opening, OpeningKind, Orientation, Shape, Step, Suggestion, View,
    ViewRequest, Volume,
};
use perspectiva_scene::{Category, Scene};

/// A number to drag or to write.
pub fn number<N: egui::emath::Numeric>(value: &mut N) -> DragValue<'_> {
    DragValue::new(value).custom_parser(written)
}

/// A number as one writes it in French, with a comma, and its unit or not.
pub fn written(text: &str) -> Option<f64> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let digits = text.trim_end_matches(|c: char| c.is_alphabetic() || "%°²".contains(c));
    digits.replace(',', ".").replace('−', "-").parse().ok()
}

pub fn metres(value: &mut f64, range: std::ops::RangeInclusive<f64>) -> DragValue<'_> {
    number(value)
        .range(range)
        .speed(0.02)
        .max_decimals(3)
        .min_decimals(2)
        .suffix(" m")
}

/// An address for a camera to read, dark on light whatever the colours of the window.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub fn squares(ui: &mut Ui, rows: &[Vec<bool>]) {
    const SIDE: f32 = 6.0;
    /// Cameras want this much of light around it, in squares.
    const MARGIN: f32 = 4.0;
    let whole = egui::Vec2::splat((rows.len() as f32 + 2.0 * MARGIN) * SIDE);
    let (place, _) = ui.allocate_exact_size(whole, egui::Sense::hover());
    let paint = ui.painter();
    paint.rect_filled(place, 0.0, egui::Color32::WHITE);
    for (y, row) in rows.iter().enumerate() {
        for (x, _) in row.iter().enumerate().filter(|(_, dark)| **dark) {
            let corner = egui::vec2(x as f32 + MARGIN, y as f32 + MARGIN) * SIDE;
            let square = egui::Rect::from_min_size(place.min + corner, egui::Vec2::splat(SIDE));
            paint.rect_filled(square, 0.0, egui::Color32::BLACK);
        }
    }
}

fn degrees(value: &mut f64, range: std::ops::RangeInclusive<f64>) -> DragValue<'_> {
    number(value).range(range).speed(0.5).max_decimals(1).suffix("°")
}

fn row(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    ui.label(name);
    ui.horizontal(add);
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

/// What the panels remember between two frames.
pub struct Chosen<'a> {
    pub view: &'a mut ViewRequest,
    /// The kind of line being set.
    pub layer: &'a mut Option<Layer>,
    /// The light put out, to light it again as it was.
    pub light: &'a mut Option<LightSetup>,
    /// Set when a line to cut along is to be drawn on the plan.
    pub cutting: &'a mut bool,
    pub suggested: &'a mut Suggested,
}

/// Views proposed.
#[derive(Default)]
pub enum Suggested {
    #[default]
    No,
    /// Asked for, and being looked for.
    Asked,
    Found(Vec<Suggestion>),
}

/// Everything about the view and its drawing. `room` tells whether a room is drawn, rather than a
/// building from outside.
pub fn settings(
    ui: &mut Ui,
    d: &mut Document,
    chosen: Chosen<'_>,
    room: bool,
    steps: impl FnOnce() -> Vec<Step>,
) {
    let Chosen {
        view,
        layer,
        light,
        cutting,
        suggested,
    } = chosen;
    ScrollArea::vertical()
        .id_salt("settings")
        .auto_shrink(false)
        .show(ui, |ui| {
            section(ui, "Vue", true, |ui| {
                compose(ui, d, view, room);
                suggestions(ui, d, suggested);
            });
            section(ui, "Traits de construction", true, |ui| {
                layers::show(ui, d, layer)
            });
            section(ui, "Coupes", false, |ui| cuts(ui, d, cutting));
            section(ui, "Lumière et ombres", false, |ui| layers::light(ui, d, light));
            section(ui, "Réglages fins", false, |ui| observer(ui, d));
            section(ui, "Feuille", false, |ui| sheet(ui, d));
            section(ui, "Tracer à la main", false, |ui| {
                for (i, s) in steps().into_iter().enumerate() {
                    ui.label(RichText::new(format!("{}. {}", i + 1, s.title)).strong());
                    ui.label(s.text);
                    ui.add_space(4.0);
                }
            });
            hands::clear_keyboard(ui);
        });
}

/// A view framed automatically is framed again when something is chosen here; one whose camera was
/// placed by hand keeps its place and only turns.
fn compose(ui: &mut Ui, d: &mut Document, view: &mut ViewRequest, room: bool) {
    let before = *view;
    let framed = d.observer.framed;
    ui.horizontal_wrapped(|ui| {
        for (v, name, about) in [
            (View::OnePoint, "De face", "Face à un mur : 1 point de fuite"),
            (View::TwoPoint, "À 45°", "En biais : 2 points de fuite"),
            (View::ThreePoint, "3 points", "Regard incliné : 3 points de fuite"),
        ] {
            let chosen = ui
                .selectable_label(view.view == v, RichText::new(name).size(15.0))
                .on_hover_text(about)
                .clicked();
            if !chosen {
                continue;
            }
            (view.view, view.angle) = (v, 45.0);
            match v {
                View::OnePoint if !framed => d.orient(Orientation::Frontal),
                View::TwoPoint if !framed => d.orient(Orientation::Diagonal),
                View::ThreePoint if !framed => d.turn(*view),
                _ => d.compose(*view),
            }
            *view = d.view_request(*view);
        }
    });
    let mut again = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(if room { "Mur" } else { "Vers" });
        for (i, name) in (0..).zip(labels::WALLS) {
            again |= ui.selectable_value(&mut view.wall, i, name).clicked();
        }
    });
    if view.view != View::OnePoint {
        ui.horizontal(|ui| {
            ui.label("Angle avec le mur");
            again |= ui.add(degrees(&mut view.angle, 1.0..=89.0)).changed();
        });
    }
    if again && *view != before {
        if framed {
            d.compose(*view);
        } else {
            d.turn(*view);
        }
    }

    ui.add_space(6.0);
    let o = &mut d.observer;
    let label = ui.label("Hauteur de l'œil").id;
    ui.horizontal(|ui| {
        ui.add(Slider::new(&mut o.eye_height, 0.3..=6.0).show_value(false))
            .labelled_by(label);
        ui.add(metres(&mut o.eye_height, 0.05..=100.0)).labelled_by(label);
    });
    ui.horizontal_wrapped(|ui| {
        for (height, name, about) in [
            (1.2, "1,20", "Assis"),
            (1.6, "1,60", "Debout"),
            (2.0, "2,00", "Un peu au-dessus"),
            (3.0, "3,00", "En hauteur"),
        ] {
            let on = (o.eye_height - height).abs() < 1e-9;
            if ui
                .selectable_label(on, format!("{name} m"))
                .on_hover_text(about)
                .clicked()
            {
                o.eye_height = height;
            }
        }
    });
    let label = ui.label("Champ de vision").id;
    ui.horizontal(|ui| {
        ui.add(Slider::new(&mut o.field_of_view, 20.0..=100.0).show_value(false))
            .labelled_by(label);
        ui.add(degrees(&mut o.field_of_view, 10.0..=120.0))
            .labelled_by(label);
    });

    ui.add_space(6.0);
    if room && framed && view.view != View::ThreePoint {
        let hint =
            "Sinon, l'observateur recule derrière les murs, qui sont coupés, et la pièce se voit entière";
        if ui
            .checkbox(&mut view.inside, "Observateur dans la pièce")
            .on_hover_text(hint)
            .changed()
        {
            d.compose(*view);
        }
    }
    if !framed {
        ui.checkbox(&mut d.observer.open_room, "Couper les murs devant la pièce")
            .on_hover_text(
                "Quand l'observateur est hors de la pièce qu'il regarde, retire les murs entre les deux",
            );
        if ui
            .button("Cadrer toute la pièce")
            .on_hover_text("Replace l'observateur pour que tout se voie, dans la même direction")
            .clicked()
        {
            d.observer.open_room |= room;
            view.inside = false;
            d.compose(*view);
        }
    }
}

/// Points of view worth trying, each opened as a view of its own.
fn suggestions(ui: &mut Ui, d: &mut Document, suggested: &mut Suggested) {
    let Suggested::Found(all) = suggested else {
        if matches!(suggested, Suggested::Asked) {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Recherche des points de vue…");
            });
        } else if ui
            .button("Proposer des points de vue")
            .on_hover_text(
                "Essaie chaque côté et chaque angle, et garde ceux qui montrent le mieux les objets",
            )
            .clicked()
        {
            *suggested = Suggested::Asked;
        }
        return;
    };
    ui.label("Points de vue proposés");
    for s in all.iter() {
        let open = ui
            .button(format!("{} ({} objets sur {})", s.name, s.shown, s.of))
            .on_hover_text(format!(
                "{:.0} % des traits de ces objets se voient. Ouvre une nouvelle vue",
                s.clear * 100.0
            ));
        if open.clicked() {
            d.add_view(Some(s.name.clone()));
            d.compose(s.request);
        }
    }
    if ui.button("Fermer la liste").clicked() {
        *suggested = Suggested::No;
    }
}

/// The planes the view is cut open by.
fn cuts(ui: &mut Ui, d: &mut Document, cutting: &mut bool) {
    ui.horizontal_wrapped(|ui| {
        *cutting = ui
            .button("Le long d'une ligne")
            .on_hover_text("Touchez deux points sur le plan : ce qui est devant la ligne disparaît")
            .clicked();
        if ui
            .button("À une hauteur")
            .on_hover_text("Enlève ce qui est au-dessus, comme sur un plan")
            .clicked()
        {
            d.cut_at_height(d.observer.floor + 1.2);
        }
    });
    let eye = d.observer.eye().extend(d.observer.floor + d.observer.eye_height);
    let shown: Vec<usize> = d.cuts().map(|(i, _)| i).collect();
    let mut gone = None;
    for (rank, i) in shown.into_iter().enumerate() {
        let Some(c) = d.sections.get_mut(i) else {
            continue;
        };
        ui.push_id(i, |ui| {
            ui.horizontal_wrapped(|ui| {
                if c.is_level() {
                    let label = ui.label(format!("{}. À la hauteur", rank + 1)).id;
                    ui.add(metres(&mut c.through[2], -60_000.0..=60_000.0))
                        .labelled_by(label);
                } else if let Some(plane) = c.plane() {
                    let label = ui.label(format!("{}. À", rank + 1)).id;
                    let before = -plane.signed_distance(eye);
                    let mut far = before;
                    ui.add(metres(&mut far, -60_000.0..=60_000.0)).labelled_by(label);
                    ui.label("de l'œil");
                    if far != before {
                        c.slide(far - before);
                    }
                }
                if ui
                    .button("Inverser")
                    .on_hover_text("Garde l'autre côté")
                    .clicked()
                {
                    c.turn();
                }
                if ui.button("Retirer").clicked() {
                    gone = Some(i);
                }
            });
        });
    }
    if let Some(i) = gone {
        d.sections.remove(i);
    }
}

fn observer(ui: &mut Ui, d: &mut Document) {
    let o = &mut d.observer;
    table(ui, "observer", |ui| {
        row(ui, "Position x, y", |ui| {
            ui.add(metres(&mut o.x, -60_000.0..=60_000.0));
            ui.add(metres(&mut o.y, -60_000.0..=60_000.0));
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
            for v in [&mut o.shift_x, &mut o.shift_y] {
                ui.add(
                    number(v)
                        .range(-200.0..=200.0)
                        .speed(0.1)
                        .max_decimals(1)
                        .suffix(" mm"),
                );
            }
        });
        row(ui, "Plan de coupe", |ui| {
            ui.add(metres(&mut o.cut, 0.01..=300.0))
                .on_hover_text("Rien n'est dessiné plus près de l'œil");
        });
        let label = ui.label("Format").id;
        ui.horizontal(|ui| {
            ui.add(number(&mut o.aspect).range(0.2..=5.0).speed(0.01).max_decimals(3))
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
                ui.add(number(width).range(60.0..=2000.0).suffix(" mm"));
                ui.add(number(height).range(60.0..=2000.0).suffix(" mm"));
            });
        }
        row(ui, "Marge", |ui| {
            ui.add(
                number(&mut s.margin)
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

/// The views, and the model: its volume, its openings and its objects.
pub fn model(
    ui: &mut Ui,
    d: &mut Document,
    world: &Scene,
    selected: &mut Option<String>,
    view: &ViewRequest,
) -> Option<Adjustment> {
    let mut adjustment = None;
    ScrollArea::vertical()
        .id_salt("model")
        .auto_shrink(false)
        .show(ui, |ui| {
            section(ui, "Vues", true, |ui| views(ui, d));
            if d.maquette.is_some() {
                section(ui, "Afficher", true, |ui| parts(ui, d, world, selected));
                section(ui, "Taille de la maquette", false, |ui| {
                    adjustment = size(ui, d, world)
                });
            } else {
                section(ui, "Volume", true, |ui| volume(ui, d, view));
                section(ui, "Objets", true, |ui| objects(ui, d, world, selected));
                if d.model.volume == Volume::Room {
                    section(ui, "Portes et fenêtres", false, |ui| openings(ui, d));
                }
            }
            hands::clear_keyboard(ui);
        });
    adjustment
}

/// Puts right a model whose file had the wrong unit or lay on its side. What to change, if asked.
fn size(ui: &mut Ui, d: &Document, world: &Scene) -> Option<Adjustment> {
    let now = d.adjustment;
    let mut next = now;
    if let Some([low, high]) = world.bounds() {
        let [x, y, z] = (high - low).to_array().map(perspectiva_construction::metres);
        ui.label(format!("{x} × {y}, haute de {z}"));
    }
    ui.label("Une unité du fichier vaut");
    ui.horizontal_wrapped(|ui| {
        for (name, scale) in [
            ("1 m", 1.0),
            ("1 cm", 0.01),
            ("1 mm", 0.001),
            ("1 pouce", 0.0254),
            ("1 pied", 0.3048),
        ] {
            if ui.selectable_label(now.scale == scale, name).clicked() {
                next.scale = scale;
            }
        }
    });
    if ui
        .button("Redresser d'un quart de tour")
        .on_hover_text("Pour une maquette couchée sur le côté")
        .clicked()
    {
        next.quarters = (next.quarters + 1) % 4;
    }
    ui.weak("Les vues sont alors refaites.");
    (next != now).then_some(next)
}

fn views(ui: &mut Ui, d: &mut Document) {
    let mut open = None;
    for v in &mut d.views {
        if v.id == d.view {
            ui.add(
                egui::TextEdit::singleline(&mut v.name)
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(f32::INFINITY),
            )
            .on_hover_text("La vue dessinée ; son nom se change ici");
        } else if ui.selectable_label(false, &v.name).clicked() {
            open = Some(v.id.clone());
        }
    }
    let mut remove = false;
    ui.horizontal_wrapped(|ui| {
        if ui.button("Dupliquer").clicked() {
            let name = d
                .views
                .iter()
                .find(|v| v.id == d.view)
                .map(|v| format!("{} (copie)", v.name));
            d.duplicate_view(name);
        }
        remove = ui
            .add_enabled(d.views.len() > 1, egui::Button::new("Supprimer la vue"))
            .clicked();
    });
    // Both names come from the list above: neither can be missing.
    if let Some(id) = open {
        let _ = d.open_view(&id);
    }
    if remove {
        let _ = d.remove_view(&d.view.clone());
    }
}

/// What is shown of an imported building, by kind and for the object chosen in 3D.
fn parts(ui: &mut Ui, d: &mut Document, world: &Scene, selected: &mut Option<String>) {
    if let Some(o) = selected
        .as_ref()
        .and_then(|id| world.objects.iter().find(|o| o.id == *id))
    {
        ui.label(RichText::new(labels::object(o)).strong());
        if d.hidden.contains(&o.id) {
            if ui.button("Afficher cet objet").clicked() {
                d.hidden.remove(&o.id);
            }
        } else if ui.button("Masquer cet objet").clicked() {
            d.hidden.insert(o.id.clone());
        }
        layers::alone(ui, d, &o.id);
    } else {
        ui.label("Touchez un objet dans la vue 3D pour le masquer.");
    }
    ui.separator();
    for c in Category::ALL {
        let ids = || world.objects.iter().filter(|o| o.category == c).map(|o| &o.id);
        let count = ids().count();
        if count == 0 {
            continue;
        }
        let hidden = ids().filter(|id| d.hidden.contains(*id)).count();
        let mut shown = hidden < count;
        let name = format!("{} ({count})", labels::category(c));
        let some = hidden > 0 && shown;
        if ui
            .add(egui::Checkbox::new(&mut shown, name).indeterminate(some))
            .clicked()
        {
            for id in ids() {
                // A kind partly hidden is shown whole first.
                if hidden > 0 {
                    d.hidden.remove(id);
                } else {
                    d.hidden.insert(id.clone());
                }
            }
        }
    }
    if !d.hidden.is_empty() && ui.button("Tout afficher").clicked() {
        d.hidden.clear();
    }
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
    layers::alone(ui, d, &id);
    let Some(index) = d.model.items.iter().position(|i| i.id == id) else {
        return;
    };
    ui.separator();
    if let Some(item) = d.model.items.get_mut(index) {
        table(ui, "item", |ui| {
            row(ui, "Nom", |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut item.name)
                        .align(egui::Align2::LEFT_CENTER)
                        .desired_width(120.0),
                );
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
