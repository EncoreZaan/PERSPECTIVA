//! Draws the templates at every level, for a look: `cargo run --release -p perspectiva-project --example show -- <folder>`.
//! With `sheets` after the folder, only the whole sheets are drawn.
use perspectiva_construction::{Group, Level, Palette};
use perspectiva_export::{Fit, Format, picture_of};
use perspectiva_project::{
    Document, ExerciseKind, LightSetup, LightSource, Maquette, PlacedCircle, Template, View, ViewRequest,
};
use std::error::Error;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn Error>> {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("which folder?")?);
    let sheets = std::env::args().nth(2).as_deref() == Some("sheets");
    // A building, from outside and then in its first room.
    let glb = include_bytes!("../../../fixtures/bimcraft/maison.glb");
    let mut house = Document::from_maquette("Maison", Maquette::from_glb(glb)?);
    for (what, open) in [("room", true), ("outside", false)] {
        if !open {
            let middle = house.world().volume.center();
            let o = &mut house.observer;
            (o.open_room, o.target) = (false, Some([middle.x, middle.y]));
            house.compose(ViewRequest::new(View::TwoPoint, 0));
        }
        for (level, all) in [
            (Level::Intermediate, false),
            (Level::Complete, false),
            (Level::Complete, true),
        ] {
            let mut d = house.clone();
            d.level = level;
            if all {
                d.show_everything();
            }
            let name = format!("house-{what}-{}{level:?}.png", if all { "all-" } else { "" });
            std::fs::write(folder.join(name), d.export(Format::Png, 150.0)?)?;
        }
    }
    for (name, template, view) in [
        ("cube", Template::Cube, View::TwoPoint),
        ("room-1", Template::FurnishedRoom, View::OnePoint),
        ("room-2", Template::FurnishedRoom, View::TwoPoint),
    ] {
        let mut d = Document::new(template);
        d.compose(ViewRequest::new(view, 1));
        // The sheet as it opens, with every line within the paper, then with every line there is.
        let write = |d: &Document, what: &str| -> Result<(), Box<dyn Error>> {
            Ok(std::fs::write(
                folder.join(format!("{name}-{what}.png")),
                d.export(Format::Png, 150.0)?,
            )?)
        };
        write(&d, "sheet")?;
        let mut whole = d.clone();
        whole.level = Level::Complete;
        write(&whole, "sheet-complete")?;
        whole.show_everything();
        write(&whole, "everything")?;
        whole.compose(ViewRequest::new(View::ThreePoint, 1));
        write(&whole, "everything-3pt")?;
        if sheets {
            continue;
        }
        d.level = Level::Complete;
        d.sheet.fit = Fit::Construction;
        std::fs::write(
            folder.join(format!("{name}-all.png")),
            d.export(Format::Png, 150.0)?,
        )?;
        std::fs::write(folder.join(format!("{name}-boards.pdf")), d.export_boards(false)?)?;
        for page in 0..5 {
            let (png, _) = d.board_picture(page, 110.0)?;
            std::fs::write(folder.join(format!("{name}-board-{page}.png")), png)?;
        }
        for (i, kind) in [
            ExerciseKind::VanishingPoints,
            ExerciseKind::Measuring,
            ExerciseKind::Placing,
        ]
        .into_iter()
        .enumerate()
        {
            let Ok(e) = d.exercise(kind, None) else {
                println!("{name}: no {kind:?}");
                continue;
            };
            for (k, s) in e.sheets.iter().enumerate() {
                std::fs::write(
                    folder.join(format!("{name}-exercise-{i}-{k}.png")),
                    picture_of(s, 110.0)?,
                )?;
            }
        }
        println!("{name}: {:#?}", d.suggest_views()?);
        d.level = Level::Simplified;
        // Framed, with the plan over it; then looking down.
        let mut plan = d.clone();
        plan.sheet.fit = Fit::Frame;
        plan.show_plan(true);
        std::fs::write(
            folder.join(format!("{name}-plan.png")),
            plan.export(Format::Png, 110.0)?,
        )?;
        plan.compose(ViewRequest::new(View::ThreePoint, 1));
        std::fs::write(
            folder.join(format!("{name}-plan-3pt.png")),
            plan.export(Format::Png, 110.0)?,
        )?;
        // Each part of how objects are set up on its own, then one object with all of it.
        let mut own = d.clone();
        own.sheet.fit = Fit::Frame;
        for l in Group::Objects.layers() {
            own.layers = [(l, true)].into();
            std::fs::write(
                folder.join(format!("{name}-{}.png", l.key())),
                own.export(Format::Png, 110.0)?,
            )?;
        }
        own.layers = Group::Objects.layers().map(|l| (l, true)).collect();
        own.constructed = Some(["table".to_owned()].into());
        std::fs::write(
            folder.join(format!("{name}-table.png")),
            own.export(Format::Png, 150.0)?,
        )?;
        d.sheet.fit = Fit::Frame;
        d.light = Some(d.default_light());
        d.palette = Palette::Graphite;
        d.circles.push(PlacedCircle {
            view: String::new(),
            center: [0.5, 0.5, 0.01],
            normal: [0.0, 0.0, 1.0],
            radius: 0.45,
        });
        d.add_dimension([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], None, None)?;
        std::fs::write(
            folder.join(format!("{name}-lit.png")),
            d.export(Format::Png, 150.0)?,
        )?;
        std::fs::write(
            folder.join(format!("{name}-lit.pdf")),
            d.export(Format::Pdf, 150.0)?,
        )?;
        std::fs::write(
            folder.join(format!("{name}-lit.svg")),
            d.export(Format::Svg, 150.0)?,
        )?;
        d.light = Some(LightSetup {
            source: LightSource::Sun {
                azimuth: 200.0,
                elevation: 40.0,
            },
            ..d.default_light()
        });
        std::fs::write(
            folder.join(format!("{name}-sun.png")),
            d.export(Format::Png, 150.0)?,
        )?;
    }
    Ok(())
}
