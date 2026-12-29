//! Runs the real interface without a window, on the graphics card or its software stand-in.
//! `PERSPECTIVA_SCREENSHOTS=<folder>` keeps pictures of it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(not(target_arch = "wasm32"))]

use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use perspectiva_project::{Document, SharedSession, Template, View, ViewRequest, lock, share};
use perspectiva_ui::App;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// One graphics device at a time: several at once crash the DirectX 12 driver of some machines
/// (seen on a Radeon 880M). The application itself only ever opens one.
fn alone() -> MutexGuard<'static, ()> {
    static DEVICE: Mutex<()> = Mutex::new(());
    DEVICE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn open(template: Template, size: [f32; 2]) -> (Harness<'static, App>, SharedSession) {
    let session = share(Document::new(template));
    let shared = session.clone();
    let mut h = Harness::builder()
        .with_size(size)
        .with_max_steps(20)
        .wgpu()
        .build_eframe(|cc| App::new(cc, shared));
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

    h.get_by_label("2 points").click();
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
    assert!(is_on(&h, "3 points") && !is_on(&h, "1 point"));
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
        h.get_by_label("3D").click();
        h.run_steps(4);
        assert!(h.query_by_label("Placer l'observateur").is_some(), "{name}");
        look(&mut h, &format!("{name}-3d"));
        h.get_by_label("Pièce").click();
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
    assert!(is_on(&h, "2 points"));
}
