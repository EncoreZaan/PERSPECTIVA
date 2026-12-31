//! Runs the real interface without a window, on the graphics card or its software stand-in.
//! `PERSPECTIVA_SCREENSHOTS=<folder>` keeps pictures of it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(not(target_arch = "wasm32"))]

use egui::TouchPhase;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use perspectiva_construction::{Group, Layer, RetouchKind};
use perspectiva_project::{
    Document, Maquette, Origin, SharedSession, Template, View, ViewRequest, lock, share,
};
use perspectiva_ui::App;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// One graphics device at a time: several at once crash the DirectX 12 driver of some machines
/// (seen on a Radeon 880M). The application itself only ever opens one.
fn alone() -> MutexGuard<'static, ()> {
    static DEVICE: Mutex<()> = Mutex::new(());
    DEVICE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn open(template: Template, size: [f32; 2]) -> (Harness<'static, App>, SharedSession) {
    show(Document::new(template), size)
}

fn show(document: Document, size: [f32; 2]) -> (Harness<'static, App>, SharedSession) {
    let session = share(document);
    let shared = session.clone();
    let mut h = Harness::builder()
        .with_size(size)
        .with_max_steps(20)
        .wgpu()
        .build_eframe(|cc| App::new(cc, shared).waiting());
    h.run_steps(4);
    (h, session)
}

/// Renders the interface; returns how many different colours its middle shows.
fn look(h: &mut Harness<'static, App>, name: &str) -> usize {
    let image = h.render().unwrap();
    if let Ok(folder) = std::env::var("PERSPECTIVA_SCREENSHOTS") {
        image
            .save(std::path::Path::new(&folder).join(format!("{name}.png")))
            .unwrap();
    }
    let (w, hh) = image.dimensions();
    let middle = image
        .enumerate_pixels()
        .filter(|(x, y, _)| *x > w / 4 && *x < w * 3 / 4 && *y > hh / 4 && *y < hh * 3 / 4);
    middle
        .map(|(_, _, p)| p.0)
        .collect::<std::collections::HashSet<_>>()
        .len()
}

fn is_on(h: &Harness<'static, App>, button: &str) -> bool {
    h.get_by_label(button).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

#[test]
fn desktop_shows_the_scene_and_the_drawing() {
    let _alone = alone();
    let (mut h, session) = open(Template::FurnishedRoom, [1440.0, 900.0]);
    assert!(look(&mut h, "desktop-1pt") > 50);
    assert!(h.query_by_label("Perspective à 1 point de fuite").is_some());

    h.get_by_label("À 45°").click();
    h.run_steps(4);
    assert!(h.query_by_label("Perspective à 2 points de fuite").is_some());
    look(&mut h, "desktop-2pt");
    assert_eq!(
        lock(&session)
            .document()
            .report()
            .unwrap()
            .finite_vanishing_points,
        2
    );

    h.get_by_label("3 points").click();
    h.get_by_label("Complet").click();
    h.get_by_label("Tout").click();
    h.run_steps(4);
    assert!(h.query_by_label("Perspective à 3 points de fuite").is_some());
    look(&mut h, "desktop-3pt-complete");

    // Each click was a step.
    for _ in 0..3 {
        h.get_by_label("Annuler").click();
        h.run_steps(3);
    }
    assert!(h.query_by_label("Perspective à 1 point de fuite").is_some());
    assert_eq!(*lock(&session).document(), Document::new(Template::FurnishedRoom));
}

#[test]
fn what_an_ai_changes_shows_in_the_window() {
    let _alone = alone();
    let (mut h, session) = open(Template::SimpleRoom, [1440.0, 900.0]);
    lock(&session)
        .edit(|d| {
            d.compose(ViewRequest::new(View::ThreePoint, 0));
            Ok(())
        })
        .unwrap();
    h.run_steps(3);
    assert!(h.query_by_label("Perspective à 3 points de fuite").is_some());
    // The buttons follow the observer, and following it does not move it.
    let placed = lock(&session).document().observer;
    h.run_steps(3);
    assert_eq!(lock(&session).document().observer, placed);
    assert!(is_on(&h, "3 points") && !is_on(&h, "De face"));
}

#[test]
fn ipad_and_phone_reach_everything() {
    let _alone = alone();
    for (name, size) in [
        ("ipad-landscape", [1180.0, 820.0]),
        ("ipad-portrait", [820.0, 1180.0]),
        ("phone", [390.0, 780.0]),
    ] {
        let (mut h, _) = open(Template::FurnishedRoom, size);
        look(&mut h, &format!("{name}-drawing"));
        h.get_by_label("Plan").click();
        h.run_steps(4);
        assert!(h.query_by_label("Caméra").is_some(), "{name}");
        look(&mut h, &format!("{name}-plan"));
        h.get_by_label("3D").click();
        h.run_steps(4);
        assert!(h.query_by_label("Déplacer l'observateur").is_some(), "{name}");
        look(&mut h, &format!("{name}-3d"));
        h.get_by_label("Vues").click();
        h.run_steps(4);
        assert!(h.query_by_label("Canapé").is_some(), "{name}");
        look(&mut h, &format!("{name}-model"));
    }
}

#[test]
fn a_cube_is_seen_from_outside() {
    let _alone = alone();
    let (mut h, _) = open(Template::Cube, [1440.0, 900.0]);
    assert!(look(&mut h, "desktop-cube") > 20);
    assert!(h.query_by_label("Perspective à 2 points de fuite").is_some());
    assert!(is_on(&h, "À 45°"));
}

fn house() -> Document {
    let glb = include_bytes!("../../../fixtures/bimcraft/maison.glb");
    Document::from_maquette("Maison", Maquette::from_glb(glb).unwrap())
}

/// A click of the mouse, or a stroke when both points differ.
fn stroke(h: &mut Harness<'static, App>, from: egui::Pos2, to: egui::Pos2) {
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.event(egui::Event::PointerMoved(from));
    h.run_steps(1);
    h.event(button(from, true));
    h.run_steps(1);
    if from != to {
        for i in 1..=4 {
            h.event(egui::Event::PointerMoved(from.lerp(to, i as f32 / 4.0)));
            h.run_steps(1);
        }
    }
    h.event(button(to, false));
    h.run_steps(3);
}

#[test]
fn a_camera_is_placed_on_the_plan_of_a_building() {
    let _alone = alone();
    let (mut h, session) = show(house(), [1440.0, 900.0]);
    assert!(look(&mut h, "house-first") > 20);
    let before = lock(&session).document().clone();
    assert_eq!(before.views.len(), 1);

    // Two clicks make a camera, in a view of its own.
    h.get_by_label("Caméra").click();
    h.run_steps(2);
    let (eye, target) = (egui::pos2(420.0, 480.0), egui::pos2(500.0, 420.0));
    stroke(&mut h, eye, eye);
    assert_eq!(lock(&session).document().views.len(), 1);
    stroke(&mut h, target, target);
    look(&mut h, "house-camera");
    let placed = lock(&session).document().clone();
    assert_eq!(placed.views.len(), 2);
    assert!(!placed.observer.framed);
    let d = placed.observer.target() - placed.observer.eye();
    assert!(
        (d.y / d.x - 0.75).abs() < 0.01,
        "looks along the screen's slope: {d}"
    );

    // The eye is taken and moved; the target stays.
    let aside = egui::pos2(440.0, 520.0);
    stroke(&mut h, eye, aside);
    let moved = lock(&session).document().clone();
    assert_ne!(moved.observer.eye(), placed.observer.eye());
    assert_eq!(moved.observer.target(), placed.observer.target());
    assert_eq!(moved.views.len(), 2);

    // It turns to 45° then to face a wall without moving.
    for (button, points) in [("À 45°", 2), ("De face", 1)] {
        h.get_by_label(button).click();
        h.run_steps(3);
        let d = lock(&session).document().clone();
        assert_eq!(d.observer.eye(), moved.observer.eye());
        assert_eq!(d.report().unwrap().finite_vanishing_points, points);
        assert!(is_on(&h, button));
    }
    h.get_by_label("2,00 m").click();
    h.run_steps(3);
    assert_eq!(lock(&session).document().observer.eye_height, 2.0);
    look(&mut h, "house-face");

    // The first view is still what it was, and undoing goes back through all of this.
    h.get_by_label("Vue 1").click();
    h.run_steps(3);
    assert_eq!(lock(&session).document().observer, before.observer);
    let mut s = lock(&session);
    while s.undo() {}
    assert_eq!(*s.document(), before);
}

#[test]
fn a_building_shows_its_storeys_in_3d() {
    let _alone = alone();
    let (mut h, session) = show(house(), [1440.0, 900.0]);
    h.get_by_label("3D").click();
    h.run_steps(4);
    assert!(look(&mut h, "house-3d") > 20);
    let doors = |s: &SharedSession| lock(s).document().hidden.len();
    let walls = h.get_all_by_role(egui::accesskit::Role::CheckBox).count();
    assert!(walls > 3, "a box for each kind of object");
    h.get_by_label_contains("Murs (").click();
    h.run_steps(3);
    assert!(doors(&session) > 0);
    h.get_by_label("Tout afficher").click();
    h.run_steps(3);
    assert_eq!(doors(&session), 0);
}

/// The drawing area, in the middle of a wide window.
fn on_paper(h: &Harness<'static, App>, x: f32, y: f32) -> egui::Pos2 {
    let (r, tools) = (h.get_by_label("Cadre").rect(), h.get_by_label("Crayon").rect());
    egui::pos2(r.left() + x, tools.bottom() + 40.0 + y)
}

#[test]
fn every_kind_of_line_is_set_on_its_own() {
    let _alone = alone();
    let (mut h, session) = open(Template::FurnishedRoom, [1440.0, 1000.0]);
    h.get_by_label("À 45°").click();
    h.run_steps(3);
    h.get_by_label("Complet").click();
    h.run_steps(4);
    let d = || lock(&session).document().clone();
    // Every one but the plan, which is chosen apart, as is the sketch a new project has.
    assert!(Layer::ALL.into_iter().all(|l| d().shows(l) != l.is_of_plan()));
    look(&mut h, "layers-all");

    // A whole group goes with its box, and one kind with its own.
    h.get_by_label("Fuyantes").click();
    h.run_steps(3);
    assert!(!d().shows(Layer::VanishingLines) && !d().shows(Layer::Slopes));
    assert!(d().shows(Layer::Horizon));
    h.get_by_label("Fuyantes").click();
    h.run_steps(3);
    assert!(d().shows(Layer::VanishingLines) && d().shows(Layer::ObjectVanishing));

    // How one piece of furniture is set up, without the others.
    h.get_by_label("Table basse").click();
    h.run_steps(3);
    h.get_by_label("Construire cet objet seul").click();
    h.run_steps(3);
    assert_eq!(d().constructed, Some(["table".to_owned()].into()));
    look(&mut h, "layers-table");
    h.get_by_label("Tous les objets").click();
    h.run_steps(3);
    assert_eq!(d().constructed, None);

    h.get_by_label("Crayon noir").click();
    h.run_steps(3);
    look(&mut h, "layers-graphite");
    assert_eq!(d().style(Layer::Horizon).color, [0, 0, 0]);
    h.get_by_label("Simplifié").click();
    h.run_steps(3);
    assert!(!d().shows(Layer::GroundLine) && d().shows(Layer::PrimaryContours));
}

#[test]
fn a_line_touched_on_the_drawing_is_chosen_and_hidden() {
    let _alone = alone();
    let (mut h, session) = open(Template::FurnishedRoom, [1440.0, 1000.0]);
    // The horizon runs through the whole picture at the height of the eye, free of anything near its
    // left end.
    let d = lock(&session).document().clone();
    let drawing = d.drawing().unwrap();
    let horizon = drawing.layer(Layer::Horizon).next().unwrap();
    let y = (drawing.window.max.y - horizon.a.y) / drawing.window.size().y;
    let mut found = false;
    for step in 0..60 {
        let p = on_paper(&h, 60.0, step as f32 * 10.0);
        stroke(&mut h, p, p);
        if h.query_by_label("Masquer ces traits").is_some()
            && h.query_all_by_label("Ligne d'horizon (LH)").count() > 0
        {
            found = true;
            break;
        }
    }
    assert!(found, "the horizon is met somewhere at {y:.2} of the height");
    look(&mut h, "touched");
    h.get_by_label("Masquer ces traits").click();
    h.run_steps(3);
    assert!(!lock(&session).document().shows(Layer::Horizon));
}

#[test]
fn one_draws_writes_and_rubs_out_on_the_drawing() {
    let _alone = alone();
    let (mut h, session) = open(Template::FurnishedRoom, [1440.0, 1000.0]);
    let d = || lock(&session).document().clone();
    let before = d();

    h.get_by_label("Crayon").click();
    h.run_steps(2);
    let (a, b) = (on_paper(&h, 120.0, 250.0), on_paper(&h, 320.0, 330.0));
    stroke(&mut h, a, b);
    assert_eq!(d().retouches.len(), 1);
    let points = d().retouches[0].points.clone();
    assert!(points.len() >= 2 && points[0][0] < points[points.len() - 1][0]);

    h.get_by_label("Ligne").click();
    h.run_steps(2);
    let (a, b) = (on_paper(&h, 100.0, 420.0), on_paper(&h, 330.0, 424.0));
    stroke(&mut h, a, b);
    let line = d().retouches[1].points.clone();
    assert_eq!(line.len(), 2);

    h.get_by_label("Gomme").click();
    h.run_steps(2);
    let (a, b) = (on_paper(&h, 220.0, 380.0), on_paper(&h, 220.0, 460.0));
    stroke(&mut h, a, b);
    assert!(matches!(d().retouches[2].kind, RetouchKind::Eraser { .. }));
    assert!(
        d().drawing().unwrap().freehand.len() >= 3,
        "the line is cut in two"
    );

    h.get_by_label("Texte").click();
    h.run_steps(2);
    let p = on_paper(&h, 160.0, 160.0);
    stroke(&mut h, p, p);
    h.event(egui::Event::Text("Bois clair".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(d().notes.len(), 1);
    assert_eq!(d().notes[0].text, "Bois clair");

    // Circles lie on what is under the pointer: here the floor.
    h.get_by_label("Cercle").click();
    h.run_steps(2);
    let (a, b) = (on_paper(&h, 110.0, 485.0), on_paper(&h, 140.0, 485.0));
    stroke(&mut h, a, b);
    let c = d().circles.clone();
    assert_eq!(c.len(), 1, "a circle on a face");
    assert!(c[0].radius > 0.05);
    look(&mut h, "retouched");

    // Each was one step.
    for _ in 0..5 {
        h.get_by_label("Annuler").click();
        h.run_steps(3);
    }
    assert_eq!(d(), before);
}

#[test]
fn a_dimension_joins_two_corners() {
    let _alone = alone();
    let (mut h, session) = open(Template::SimpleRoom, [1440.0, 1000.0]);
    h.get_by_label("Cote").click();
    h.run_steps(2);
    h.get_by_label("Croquis de plan dans le coin").click();
    h.run_steps(4);
    // Corners are met by looking for them, as a person does with the ring that shows.
    let mut met = Vec::new();
    for y in (0..70).map(|i| i as f32 * 9.0) {
        for x in [-63.0, 155.0] {
            if met.len() < 2 {
                let p = on_paper(&h, x, y);
                stroke(&mut h, p, p);
                met.push(p);
                if lock(&session).document().dimensions.is_empty() {
                    met.truncate(1);
                }
            }
        }
    }
    let d = lock(&session).document().clone();
    assert_eq!(d.dimensions.len(), 1);
    look(&mut h, "dimension");
    let m = &d.dimensions[0];
    let corner = |p: [f64; 3]| {
        d.world().objects.iter().any(|o| {
            let near = |q: &perspectiva_geometry::Point3| q.distance(p.into()) < 1e-6;
            o.mesh.positions.iter().any(near)
        })
    };
    assert!(corner(m.a) && corner(m.b), "{m:?}");
    let length = perspectiva_geometry::Point3::from(m.a).distance(m.b.into());
    assert!((length - 5.0).abs() < 1e-6, "the room is 5 m wide, not {length}");
}

#[test]
fn shadows_are_lit_and_put_out() {
    let _alone = alone();
    let (mut h, session) = open(Template::FurnishedRoom, [1440.0, 1000.0]);
    h.get_by_label("Lumière et ombres").click();
    h.run_steps(8);
    h.get_by_label("Dessiner les ombres").click();
    h.run_steps(6);
    let shaded = |s: &SharedSession| {
        lock(s)
            .document()
            .drawing()
            .unwrap()
            .layer(Layer::CastShadow)
            .count()
    };
    assert!(shaded(&session) > 20);
    look(&mut h, "shadows");
    h.get_by_label("Dessiner les ombres").click();
    h.run_steps(4);
    assert_eq!(shaded(&session), 0);
}

#[test]
fn bimcraft_and_sketchcraft_are_in_one_menu() {
    let _alone = alone();
    let (mut h, session) = show(house(), [1440.0, 900.0]);
    let sheet = "Mettre ce dessin sur une feuille";
    h.get_by_label("BIMCraft et SketchCraft").click();
    h.run_steps(4);
    // No picture here: the menu lists the recent files of the person at this computer.
    assert!(h.query_by_label(sheet).is_none(), "nowhere to send it to");
    h.get_by_label("BIMCraft et SketchCraft").click();
    h.run_steps(4);
    // A project that has a file and is open nowhere.
    lock(&session).link_to(Origin::file("nulle-part/maison.bimc".into()));
    h.run_steps(4);
    h.get_by_label("BIMCraft et SketchCraft").click();
    h.run_steps(4);
    assert!(h.query_by_label("Y placer la caméra de cette vue").is_some());
    // Ticked, then no more, which is as nothing kept on this computer.
    for wanted in [true, false] {
        h.get_by_label("Garder les feuilles à jour").click();
        h.run_steps(4);
        assert_eq!(lock(&session).link().unwrap().keep_sheets, wanted);
        h.get_by_label("BIMCraft et SketchCraft").click();
        h.run_steps(4);
    }
    let before = lock(&session).document().clone();
    h.get_by_label(sheet).click();
    // Asked in the background, answered in a sentence.
    let mut told = false;
    for _ in 0..100 {
        h.run_steps(2);
        // Closed, or open with another project.
        told = ["BIMCraft ne répond pas", "n'est pas ce qui est ouvert"]
            .iter()
            .any(|m| h.query_by_label_contains(m).is_some());
        if told {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(told, "it says the project must be open");
    assert_eq!(*lock(&session).document(), before);
}

#[test]
fn a_tablet_is_invited_from_the_menu_of_the_project() {
    let _alone = alone();
    let (mut h, session) = open(Template::FurnishedRoom, [1440.0, 900.0]);
    // Without the page beside the program, it says so and shows nothing.
    h.get_by_label("Projet").click();
    h.run_steps(3);
    h.get_by_label("Montrer sur un iPad…").click();
    h.run_steps(3);
    assert!(h.query_by_label_contains("ipad.zip").is_some());

    let page = std::env::temp_dir().join(format!("perspectiva-ipad-{}.zip", std::process::id()));
    // An archive with nothing in it.
    let mut empty = b"PK\x05\x06".to_vec();
    empty.resize(22, 0);
    std::fs::write(&page, empty).unwrap();
    let share = h.state().share.clone();
    let Ok(invitation) = share.start_from(&session, &page) else {
        // A machine without a network has nobody to invite.
        return;
    };
    std::fs::remove_file(page).unwrap();
    h.run_steps(3);
    h.get_by_label("Montré sur le Wi-Fi").click();
    h.run_steps(3);
    assert!(h.query_by_label(&invitation.url).is_some());
    assert!(look(&mut h, "ipad-invitation") > 1);
    h.get_by_label("Ne plus montrer").click();
    h.run_steps(3);
    assert!(share.invitation().is_none());
    assert!(h.query_by_label("Montré sur le Wi-Fi").is_none());
}

#[test]
fn a_building_is_cut_open_along_a_line_of_the_plan() {
    let _alone = alone();
    let (mut h, session) = show(house(), [1440.0, 1000.0]);
    let d = || lock(&session).document().clone();
    let whole = d().drawing().unwrap();
    h.get_by_label("Couper").click();
    h.run_steps(2);
    // Across the view, a little askew: it is drawn straight.
    stroke(&mut h, egui::pos2(290.0, 520.0), egui::pos2(620.0, 523.0));
    assert_eq!(d().sections.len(), 1);
    assert!(!is_on(&h, "Couper"));
    let c = d().sections[0].clone();
    assert!(c.kept[0].abs() < 1e-9 && c.kept[1].abs() > 0.99, "{c:?}");
    assert_ne!(d().drawing().unwrap(), whole);
    look(&mut h, "cut");

    // It is taken by the hand and moved.
    stroke(&mut h, egui::pos2(300.0, 521.0), egui::pos2(300.0, 480.0));
    let moved = d().sections[0].through[1] - c.through[1];
    assert!(moved > 0.2, "{moved}");

    h.get_by_label("Coupes").click();
    h.run_steps(10);
    h.get_by_label("À une hauteur").click();
    h.run_steps(3);
    assert_eq!(d().sections.len(), 2);
    look(&mut h, "cuts");
    h.get_all_by_label("Retirer").next().unwrap().click();
    h.run_steps(3);
    assert!(d().sections.len() == 1 && d().sections[0].is_level());
    h.get_by_label("Annuler").click();
    h.run_steps(3);
    assert_eq!(d().sections.len(), 2);
}

#[test]
fn a_drawing_is_made_again_stage_by_stage() {
    let _alone = alone();
    let (mut h, session) = open(Template::FurnishedRoom, [1440.0, 900.0]);
    h.get_by_label("À 45°").click();
    h.run_steps(4);
    let before = lock(&session).document().clone();
    h.get_by_label("Pas à pas").click();
    h.run_steps(3);
    assert!(h.query_by_label("1. Le croquis de plan").is_some());
    // Tools that change the drawing are put away meanwhile.
    assert!(h.query_by_label("Crayon").is_none());
    let count = before.making(before.world()).unwrap().steps.len();
    for (i, step) in before
        .making(before.world())
        .unwrap()
        .steps
        .iter()
        .enumerate()
        .skip(1)
    {
        h.get_by_label("Suivante").click();
        h.run_steps(3);
        assert!(
            h.query_by_label(&format!("{}. {}", i + 1, step.title)).is_some(),
            "{i}"
        );
        if i == 1 || i == count / 2 || i == count - 1 {
            // Long enough for its lines to be there.
            for _ in 0..12 {
                h.run_steps(15);
            }
            look(&mut h, &format!("desktop-stage-{}", i + 1));
        }
    }
    h.key_press(egui::Key::ArrowLeft);
    h.run_steps(3);
    let title = &before.making(before.world()).unwrap().steps[count - 2].title;
    assert!(h.query_by_label(&format!("{}. {title}", count - 1)).is_some());
    h.get_by_label("Pas à pas").click();
    h.run_steps(3);
    assert!(h.query_by_label("Crayon").is_some());
    assert_eq!(*lock(&session).document(), before);
}

#[test]
fn the_plan_is_put_on_the_drawing_or_not() {
    let _alone = alone();
    let (mut h, session) = open(Template::FurnishedRoom, [1440.0, 900.0]);
    for view in ["À 45°", "3 points"] {
        h.get_by_label(view).click();
        h.run_steps(4);
        assert!(!is_on(&h, "Plan de construction sur le dessin"));
        h.get_by_label("Plan de construction sur le dessin").click();
        h.run_steps(4);
        assert!(lock(&session).document().shows(Layer::PlanView));
        look(
            &mut h,
            if view == "3 points" {
                "desktop-plan-3pt"
            } else {
                "desktop-plan-2pt"
            },
        );
        h.get_by_label("Plan de construction sur le dessin").click();
        h.run_steps(4);
        assert!(!lock(&session).document().shows(Layer::PlanView));
    }
}

#[test]
fn every_line_shows_at_once_and_fades_by_group() {
    let _alone = alone();
    let (mut h, session) = open(Template::FurnishedRoom, [1440.0, 1300.0]);
    let d = || lock(&session).document().clone();
    let before = d();
    look(&mut h, "all-before");
    h.get_by_label("Tous les traits").click();
    h.run_steps(4);
    assert!(d().shows_everything() && is_on(&h, "Tous les traits"));
    look(&mut h, "all-lines");

    // The drawing fades over its construction, then one group, then one kind of line.
    let slide = |h: &mut Harness<'static, App>, name: &str, to: f32| {
        let sliders = h.get_all_by_role(egui::accesskit::Role::Slider);
        let named = sliders.filter(|n| {
            let own = n.accesskit_node();
            let label = own.label().unwrap_or_default();
            let by = own.labelled_by().find_map(|l| l.value().or_else(|| l.label()));
            label == name || by.as_deref() == Some(name)
        });
        let rect = named
            .map(|n| n.rect())
            .next()
            .unwrap_or_else(|| panic!("no slider {name}"));
        let at = egui::pos2(rect.left() + 8.0 + (rect.width() - 16.0) * to, rect.center().y);
        stroke(h, at, at);
        h.run_steps(3);
    };
    slide(&mut h, "Dessin fini", 0.25);
    let faded = d().strength_of(Group::Drawing);
    assert!((faded - 0.25).abs() < 0.05, "{faded}");
    slide(&mut h, "Construction", 0.75);
    assert!((d().strength - 1.5).abs() < 0.1, "{}", d().strength);
    look(&mut h, "all-faded");
    let id = labels_of(&h, "Carrés, cercles et diagonales");
    // The arrow that unfolds the group is on the left of its box.
    let arrow = egui::pos2(id.left() - 16.0, id.center().y);
    stroke(&mut h, arrow, arrow);
    h.run_steps(20);
    // These sliders are named with the number beside them: their own part is on the left.
    slide(&mut h, "Opacité du groupe : Carrés, cercles et diagonales", 0.1);
    let own = d().strength_of(Group::Shapes);
    assert!(own > 0.05 && own < 0.6, "{own}");
    slide(&mut h, "Opacité : Diagonales des carrés", 0.1);
    let line = d().styles.of(Layer::SquareDiagonals, d().palette).opacity;
    assert!(line > 0.05 && line < 0.3, "{line}");
    let seen = d().style(Layer::SquareDiagonals).opacity;
    assert!((seen - line * own * d().strength).abs() < 1e-6);
    look(&mut h, "all-group");

    // Back to the lines of before; the opacities stay.
    h.get_by_label("Tous les traits").click();
    h.run_steps(4);
    let after = d();
    assert_eq!(after.lines_shown(), before.lines_shown());
    assert!((after.strength - 1.5).abs() < 0.1);

    h.get_by_label("Croquis de plan dans le coin").click();
    h.run_steps(4);
    assert!(!d().shows(Layer::Sketch));
    h.get_by_label("Automatique").click();
    h.run_steps(3);
    assert_eq!(d().side, Some(1.0));
}

fn labels_of(h: &Harness<'static, App>, name: &str) -> egui::Rect {
    h.get_by_label(name).rect()
}

#[test]
fn views_are_proposed_and_opened() {
    let _alone = alone();
    let (mut h, session) = open(Template::FurnishedRoom, [1440.0, 900.0]);
    h.get_by_label("Proposer des points de vue").click();
    h.run_steps(4);
    let best = lock(&session).document().suggest_views().unwrap().remove(0);
    look(&mut h, "desktop-suggested");
    h.get_by_label(&format!("{} ({} objets sur {})", best.name, best.shown, best.of))
        .click();
    h.run_steps(4);
    {
        let s = lock(&session);
        let d = s.document();
        assert_eq!((d.views.len(), &d.views[1].name), (2, &best.name));
        let mut expected = Document::new(Template::FurnishedRoom);
        expected.compose(best.request);
        assert_eq!(d.observer, expected.observer);
    }
    h.get_by_label("Exporter").click();
    h.run_steps(4);
    h.get_by_label_contains("Exercice avec corrigé (PDF)").click();
    h.run_steps(4);
    // In the panel of the model, and among what can be set up.
    assert_eq!(h.query_all_by_label("Canapé").count(), 2);
    look(&mut h, "desktop-exercises");
}

/// The clock of an iPad and the bar that leads home lie over the window: nothing of ours goes there.
#[test]
fn an_ipad_keeps_its_edges() {
    let _alone = alone();
    let size = egui::vec2(1032.0, 1376.0);
    let (mut h, _session) = open(Template::FurnishedRoom, size.into());
    let before = h.get_by_label("Ouvrir…").rect();
    h.input_mut().safe_area_insets = Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
        left: 0.0,
        right: 0.0,
        top: 32.0,
        bottom: 25.0,
    }));
    h.run_steps(4);
    look(&mut h, "ipad-edges");
    let after = h.get_by_label("Ouvrir…").rect();
    assert_eq!(after.min - before.min, egui::vec2(0.0, 32.0));
    let below = h.get_by_label_contains("Œil à").rect();
    assert!(below.bottom() <= size.y - 25.0, "{below:?}");
}

/// A screen that is touched, sixty times a second.
fn tablet(document: Document, size: [f32; 2]) -> (Harness<'static, App>, SharedSession) {
    let session = share(document);
    let shared = session.clone();
    let mut h = Harness::builder()
        .with_size(size)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(200)
        .wgpu()
        .build_eframe(|cc| App::new(cc, shared).waiting());
    h.run_steps(4);
    (h, session)
}

const FINGER: Option<f32> = None;

/// One touch, then the frame it shows in.
fn touch(h: &mut Harness<'static, App>, id: u64, phase: TouchPhase, pos: egui::Pos2, force: Option<f32>) {
    h.event(egui::Event::Touch {
        device_id: egui::TouchDeviceId(0),
        id: egui::TouchId(id),
        phase,
        pos,
        force,
    });
    h.run_steps(1);
}

fn slide(h: &mut Harness<'static, App>, id: u64, from: egui::Pos2, to: egui::Pos2, force: Option<f32>) {
    touch(h, id, TouchPhase::Start, from, force);
    for i in 1..=12 {
        touch(h, id, TouchPhase::Move, from.lerp(to, i as f32 / 12.0), force);
    }
    touch(h, id, TouchPhase::End, to, force.map(|_| 0.0));
    h.run_steps(4);
}

fn tap(h: &mut Harness<'static, App>, at: egui::Pos2) {
    touch(h, 1, TouchPhase::Start, at, FINGER);
    touch(h, 1, TouchPhase::End, at, FINGER);
    h.run_steps(4);
}

fn tap_on(h: &mut Harness<'static, App>, name: &str) {
    let at = h.get_by_label(name).rect().center();
    tap(h, at);
}

#[test]
fn fingers_choose_draw_move_and_undo() {
    let _alone = alone();
    let (mut h, session) = tablet(Document::new(Template::FurnishedRoom), [1032.0, 1376.0]);
    let d = || lock(&session).document().clone();
    let small = h.get_by_label("Crayon").rect();
    tap_on(&mut h, "Cote");
    assert!(is_on(&h, "Cote"), "the first tap counts");
    let large = h.get_by_label("Crayon").rect();
    assert!(
        small.height() < 30.0 && large.height() >= 36.0,
        "room for a finger once there is one"
    );
    tap_on(&mut h, "Crayon");
    assert!(is_on(&h, "Crayon"));
    let (a, b) = (egui::pos2(150.0, 600.0), egui::pos2(500.0, 800.0));
    slide(&mut h, 1, a, b, FINGER);
    assert_eq!(d().retouches.len(), 1);
    assert!(d().retouches[0].widths.is_empty(), "a finger tells no pressure");
    look(&mut h, "touch-portrait-drawing");

    // Two fingers move the paper and draw nothing, though one lands before the other.
    let before = h.render().unwrap();
    touch(&mut h, 1, TouchPhase::Start, a, FINGER);
    touch(&mut h, 2, TouchPhase::Start, b, FINGER);
    for i in 1..=10 {
        let out = egui::Vec2::splat(6.0 * i as f32);
        touch(&mut h, 1, TouchPhase::Move, a - out, FINGER);
        touch(&mut h, 2, TouchPhase::Move, b + out, FINGER);
    }
    touch(&mut h, 1, TouchPhase::End, a, FINGER);
    touch(&mut h, 2, TouchPhase::Move, b, FINGER);
    touch(&mut h, 2, TouchPhase::End, b, FINGER);
    h.run_steps(4);
    assert_eq!(d().retouches.len(), 1);
    assert_ne!(before, h.render().unwrap(), "the paper is larger");
    look(&mut h, "touch-pinched");

    // Tapped together they undo; three do again.
    for (many, left) in [(2, 0), (3, 1)] {
        for phase in [TouchPhase::Start, TouchPhase::End] {
            for i in 0..many {
                let at = a + egui::vec2(90.0 * i as f32, 0.0);
                touch(&mut h, i, phase, at, FINGER);
            }
        }
        h.run_steps(4);
        assert_eq!(d().retouches.len(), left, "{many} fingers");
    }
}

#[test]
fn a_pen_draws_as_it_presses_and_the_hand_is_not_heard() {
    let _alone = alone();
    let (mut h, session) = tablet(Document::new(Template::FurnishedRoom), [1376.0, 1032.0]);
    let d = || lock(&session).document().clone();
    tap_on(&mut h, "Crayon");
    let (a, b) = (on_paper(&h, 120.0, 250.0), on_paper(&h, 320.0, 330.0));
    let palm = b + egui::vec2(60.0, 80.0);
    // The palm lands before the pen, moves with it, and leaves after it.
    touch(&mut h, 7, TouchPhase::Start, palm, FINGER);
    touch(&mut h, 1, TouchPhase::Start, a, Some(0.05));
    for i in 1..=20 {
        let t = i as f32 / 20.0;
        let up = egui::vec2(0.0, -60.0 * (t * std::f32::consts::PI).sin());
        touch(
            &mut h,
            1,
            TouchPhase::Move,
            a.lerp(b, t) + up,
            Some(0.05 + 0.6 * t),
        );
        touch(
            &mut h,
            7,
            TouchPhase::Move,
            palm - egui::Vec2::splat(9.0 * t),
            FINGER,
        );
    }
    touch(&mut h, 1, TouchPhase::End, b, Some(0.0));
    touch(&mut h, 7, TouchPhase::End, palm, FINGER);
    h.run_steps(4);
    assert_eq!(d().retouches.len(), 1);
    let r = d().retouches[0].clone();
    assert_eq!(r.widths.len(), r.points.len());
    let (thin, thick) = (r.widths[0], r.widths[r.widths.len() - 1]);
    assert!(thin < 0.25 && thick > 0.6, "{thin} to {thick}");
    look(&mut h, "pen-landscape");

    // From now on a finger moves the paper, and the pen alone draws.
    let before = h.render().unwrap();
    slide(&mut h, 1, a, b, FINGER);
    assert_eq!(d().retouches.len(), 1);
    assert_ne!(before, h.render().unwrap(), "the paper has moved");
    tap_on(&mut h, "Dessiner aussi au doigt");
    slide(&mut h, 1, a, b, FINGER);
    assert_eq!(d().retouches.len(), 2);
    tap_on(&mut h, "Suivre la pression");
    slide(&mut h, 1, a, b, Some(0.4));
    assert_eq!(d().retouches.len(), 3);
    assert!(d().retouches[2].widths.is_empty());
}

/// Where a line drawn from one place of the window to the other lands on the paper.
fn drawn(
    h: &mut Harness<'static, App>,
    session: &SharedSession,
    from: egui::Pos2,
    to: egui::Pos2,
) -> [egui::Vec2; 2] {
    stroke(h, from, to);
    let points = lock(session).document().retouches.last().unwrap().points.clone();
    [points[0], points[points.len() - 1]].map(|p| egui::vec2(p[0] as f32, p[1] as f32))
}

/// The keyboard with a trackpad of an iPad, as the application of the iPad tells them.
#[test]
fn a_trackpad_slides_the_paper_pinches_it_and_the_keys_work() {
    let _alone = alone();
    let (mut h, session) = tablet(Document::new(Template::FurnishedRoom), [1376.0, 1032.0]);
    let count = || lock(&session).document().retouches.len();
    let wheel = |h: &mut Harness<'static, App>, delta, phase, source| {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta,
            phase,
            source,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(1);
    };
    h.get_by_label("Crayon").click();
    h.run_steps(4);
    let (a, b) = (on_paper(&h, 120.0, 250.0), on_paper(&h, 220.0, 290.0));
    let [p, q] = drawn(&mut h, &session, a, b);

    // Two fingers slide the paper by as much as they do.
    let by = egui::vec2(-40.0, 25.0);
    h.hover_at(a);
    let trackpad = egui::MouseWheelSource::Trackpad;
    wheel(&mut h, egui::Vec2::ZERO, TouchPhase::Start, trackpad);
    for _ in 0..10 {
        wheel(&mut h, by / 10.0, TouchPhase::Move, trackpad);
    }
    wheel(&mut h, egui::Vec2::ZERO, TouchPhase::End, trackpad);
    h.run_steps(30);
    let [p1, q1] = drawn(&mut h, &session, a + by, b + by);
    assert!(
        (p1 - p).length() < 0.05 && (q1 - q).length() < 0.05,
        "{p:?} {p1:?}"
    );

    // Pinched twice as large, what is under the pointer stays.
    h.hover_at(a + by);
    h.run_steps(2);
    h.event(egui::Event::Zoom(2.0));
    h.run_steps(30);
    let [p2, q2] = drawn(&mut h, &session, a + by, a + by + (b - a) * 2.0);
    assert!(
        (p2 - p).length() < 0.05 && (q2 - q).length() < 0.05,
        "{q:?} {q2:?}"
    );

    // The wheel of a mouse makes it larger, and slides nothing.
    h.hover_at(a + by);
    h.run_steps(2);
    wheel(
        &mut h,
        egui::vec2(0.0, 60.0),
        TouchPhase::Move,
        egui::MouseWheelSource::Wheel,
    );
    h.run_steps(60);
    let [p3, q3] = drawn(&mut h, &session, a + by, a + by + (b - a) * 2.0);
    assert!((p3 - p).length() < 0.05, "{p:?} {p3:?}");
    assert!((q3 - p).length() < 0.95 * (q - p).length(), "{q:?} {q3:?}");

    assert_eq!(count(), 4);
    let command = egui::Modifiers::COMMAND;
    h.key_press_modifiers(command, egui::Key::Z);
    h.run_steps(4);
    assert_eq!(count(), 3);
    h.key_press_modifiers(command | egui::Modifiers::SHIFT, egui::Key::Z);
    h.run_steps(4);
    assert_eq!(count(), 4);
    look(&mut h, "trackpad-landscape");
}

#[test]
fn a_finger_scrolls_the_settings_and_changes_none() {
    let _alone = alone();
    let (mut h, session) = tablet(Document::new(Template::FurnishedRoom), [1032.0, 744.0]);
    tap_on(&mut h, "Choisir");
    let before = lock(&session).document().clone();
    let slider = |h: &Harness<'static, App>| h.get_all_by_label("Hauteur de l'œil").nth(1).unwrap().rect();
    let at = slider(&h);
    // Up and down over a slider: the panel goes with the finger, then on a little by itself.
    let from = at.center();
    slide(&mut h, 1, from, from - egui::vec2(3.0, 120.0), FINGER);
    h.run_steps(240);
    let went = at.top() - slider(&h).top();
    assert!(went > 100.0, "{went}");
    assert!(*lock(&session).document() == before);
    let stays = slider(&h);
    h.run_steps(10);
    assert_eq!(slider(&h), stays);
    // Sideways it is the slider that moves.
    let low = egui::pos2(from.x, 400.0);
    slide(&mut h, 1, low, low + egui::vec2(0.0, 300.0), FINGER);
    h.run_steps(240);
    let back = slider(&h).center();
    slide(&mut h, 1, back, back + egui::vec2(40.0, 0.0), FINGER);
    assert!(*lock(&session).document() != before);
}

/// A number written low in a panel is brought up, above the keyboard.
#[test]
fn what_is_written_stays_above_the_keyboard() {
    let _alone = alone();
    let (mut h, session) = tablet(Document::new(Template::FurnishedRoom), [1032.0, 1376.0]);
    tap_on(&mut h, "Choisir");
    let number = |h: &Harness<'static, App>| {
        let all = h.get_all_by_label("Maille du quadrillage");
        all.last().unwrap().rect()
    };
    let at = number(&h);
    assert!(at.center().y > 688.0, "{at:?}");
    tap(&mut h, at.center());
    h.run_steps(60);
    let at = number(&h);
    assert!(at.bottom() < 688.0, "{at:?}");
    look(&mut h, "touch-keyboard");
    h.event(egui::Event::Text("0,25".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(lock(&session).document().grid, 0.25);
}

/// Held upright, then lying, then sharing the screen: every place stays within reach.
#[test]
fn an_ipad_is_turned() {
    let _alone = alone();
    let (mut h, _session) = tablet(house(), [1032.0, 1376.0]);
    tap_on(&mut h, "Dessin");
    for (name, size) in [
        ("13-portrait", [1032.0, 1376.0]),
        ("13-landscape", [1376.0, 1032.0]),
        ("mini-portrait", [744.0, 1133.0]),
        ("mini-landscape", [1133.0, 744.0]),
        ("half", [507.0, 1032.0]),
        ("third", [375.0, 1032.0]),
    ] {
        h.set_size(size.into());
        h.run_steps(6);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
        for button in [
            "Ouvrir…",
            "Projet",
            "Exporter",
            "Annuler",
            "Rétablir",
            "Crayon",
            "Gomme",
            "Pas à pas",
        ] {
            let r = h.get_by_label(button).rect();
            assert!(screen.contains_rect(r), "{button} in {name}: {r:?}");
            assert!(r.height() >= 36.0, "{button} in {name}: {r:?}");
        }
        assert!(look(&mut h, &format!("ipad-{name}")) > 4, "{name}");
        if size[0] < 1250.0 {
            tap_on(&mut h, "Plan");
            look(&mut h, &format!("ipad-{name}-plan"));
            tap_on(&mut h, "Dessin");
        }
    }
}
