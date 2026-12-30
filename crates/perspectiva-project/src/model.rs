use crate::{ProjectError, invalid, within};
use perspectiva_geometry::{Point3, UprightBox, Vector3};
use perspectiva_scene::shapes::{self, Hole, WallFrame};
use perspectiva_scene::{Category, Mesh, Object, Scene};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const MAX_ITEMS: usize = 500;

/// Whether the volume is a room seen from within or a body seen from outside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Volume {
    #[default]
    Room,
    Solid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OpeningKind {
    Door,
    Window,
}

/// A door or window in a wall of the room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Opening {
    pub kind: OpeningKind,
    /// Wall it is in: 0 east (+X), 1 north (+Y), 2 west (-X), 3 south (-Y).
    pub wall: u8,
    /// Distance from the wall's left end, seen from the room, metres.
    pub offset: f64,
    pub width: f64,
    pub height: f64,
    /// Height of its bottom above the floor, metres (0 for a door).
    #[serde(default)]
    pub sill: f64,
}

/// Form of an object, filling its size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    #[default]
    Block,
    Cylinder,
    Table,
    Chair,
    Sofa,
    Bed,
    Shelf,
}

impl Shape {
    pub const ALL: [Self; 7] = [
        Self::Block,
        Self::Cylinder,
        Self::Table,
        Self::Chair,
        Self::Sofa,
        Self::Bed,
        Self::Shelf,
    ];
}

/// A piece of furniture or any other body placed in the scene.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Item {
    /// Unique name used to refer to it.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub shape: Shape,
    /// Centre of its base, metres from the volume's origin corner: x east, y north, z up.
    pub position: [f64; 3],
    /// Width, depth and height, metres, before rotation.
    pub size: [f64; 3],
    /// Degrees counter-clockwise seen from above. At 0 its back is to the north.
    #[serde(default)]
    pub rotation: f64,
}

/// Parametric description of what is drawn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Model {
    pub volume: Volume,
    /// Width (x), depth (y) and height (z) of the volume, metres.
    pub size: [f64; 3],
    #[serde(default)]
    pub openings: Vec<Opening>,
    #[serde(default)]
    pub items: Vec<Item>,
}

/// Models to start from. The first two are the mathematical fixtures of the tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Template {
    /// A cube of one metre seen from outside.
    Cube,
    /// An empty room of 5 × 4 × 2.50 m with a door and a window.
    SimpleRoom,
    /// The same room, furnished.
    FurnishedRoom,
}

impl Template {
    pub const ALL: [Self; 3] = [Self::Cube, Self::SimpleRoom, Self::FurnishedRoom];
}

impl Model {
    pub fn template(template: Template) -> Self {
        let opening = |kind, wall, offset, width, height, sill| Opening {
            kind,
            wall,
            offset,
            width,
            height,
            sill,
        };
        let item = |id: &str, name: &str, shape, position, size, rotation| Item {
            id: id.into(),
            name: name.into(),
            shape,
            position,
            size,
            rotation,
        };
        if template == Template::Cube {
            return Self {
                volume: Volume::Solid,
                size: [1.0; 3],
                openings: vec![],
                items: vec![],
            };
        }
        let items = if template == Template::SimpleRoom {
            vec![]
        } else {
            vec![
                item(
                    "sofa",
                    "Canapé",
                    Shape::Sofa,
                    [1.70, 3.45, 0.0],
                    [2.00, 0.90, 0.80],
                    0.0,
                ),
                item(
                    "table",
                    "Table basse",
                    Shape::Table,
                    [1.70, 2.25, 0.0],
                    [1.10, 0.60, 0.42],
                    0.0,
                ),
                item(
                    "shelf",
                    "Bibliothèque",
                    Shape::Shelf,
                    [4.80, 1.10, 0.0],
                    [1.20, 0.35, 1.90],
                    -90.0,
                ),
                item(
                    "lamp",
                    "Lampadaire",
                    Shape::Cylinder,
                    [3.10, 3.60, 0.0],
                    [0.30, 0.30, 1.55],
                    0.0,
                ),
            ]
        };
        Self {
            volume: Volume::Room,
            size: [5.0, 4.0, 2.5],
            openings: vec![
                opening(OpeningKind::Window, 0, 0.55, 1.40, 1.25, 0.90),
                opening(OpeningKind::Door, 1, 3.75, 0.90, 2.10, 0.0),
            ],
            items,
        }
    }

    /// The volume construction lines are drawn on.
    pub fn volume_box(&self) -> UprightBox {
        UprightBox {
            origin: Point3::ZERO,
            yaw: 0.0,
            size: Vector3::from_array(self.size),
        }
    }

    pub fn check(&self) -> Result<(), ProjectError> {
        for (name, v) in ["width", "depth", "height"].into_iter().zip(self.size) {
            within(&format!("the volume's {name}"), v, 0.05, 200.0)?;
        }
        if self.items.len() > MAX_ITEMS || self.openings.len() > MAX_ITEMS {
            return invalid(format!("a project holds at most {MAX_ITEMS} objects"));
        }
        if self.volume == Volume::Solid && !self.openings.is_empty() {
            return invalid("only a room has doors and windows");
        }
        for (i, o) in self.openings.iter().enumerate() {
            if o.wall > 3 {
                return invalid(format!(
                    "wall {} does not exist: walls are 0 east, 1 north, 2 west, 3 south",
                    o.wall
                ));
            }
            let (length, height) = (self.size[if o.wall % 2 == 0 { 1 } else { 0 }], self.size[2]);
            within("an opening's width", o.width, 0.1, length)?;
            within("an opening's height", o.height, 0.1, height)?;
            within("an opening's offset", o.offset, 0.0, length - o.width + 1e-9)?;
            within("an opening's sill", o.sill, 0.0, height - o.height + 1e-9)?;
            let apart = |a: f64, la: f64, b: f64, lb: f64| a + la <= b + 1e-9 || b + lb <= a + 1e-9;
            let clash = self.openings[..i].iter().find(|p| {
                p.wall == o.wall
                    && !apart(p.offset, p.width, o.offset, o.width)
                    && !apart(p.sill, p.height, o.sill, o.height)
            });
            if clash.is_some() {
                return invalid(format!("two openings overlap in wall {}", o.wall));
            }
        }
        for (i, item) in self.items.iter().enumerate() {
            if item.id.trim().is_empty() || self.items[..i].iter().any(|o| o.id == item.id) {
                return invalid(format!(
                    "the object identifier `{}` is empty or used twice",
                    item.id
                ));
            }
            for v in item.position {
                within(&format!("the position of `{}`", item.id), v, -500.0, 500.0)?;
            }
            for v in item.size {
                within(&format!("the size of `{}`", item.id), v, 0.005, 200.0)?;
            }
            within(
                &format!("the rotation of `{}`", item.id),
                item.rotation,
                -3600.0,
                3600.0,
            )?;
        }
        Ok(())
    }

    /// Builds the geometry. `hidden` tells which object identifiers not to show.
    pub fn scene(&self, hidden: impl Fn(&str) -> bool) -> Scene {
        let volume = self.volume_box();
        let mut objects = Vec::new();
        let mut add = |id: String, name: String, category, mesh| {
            let visible = !hidden(&id);
            objects.push(Object {
                visible,
                ..Object::new(id, name, category, mesh)
            });
        };
        match self.volume {
            Volume::Solid => add(
                "volume".into(),
                "Volume".into(),
                Category::Unclassified,
                shapes::block(&volume),
            ),
            Volume::Room => {
                add(
                    "floor".into(),
                    "Sol".into(),
                    Category::Floor,
                    shapes::floor(&volume),
                );
                add(
                    "ceiling".into(),
                    "Plafond".into(),
                    Category::Ceiling,
                    shapes::ceiling(&volume),
                );
                for (k, side) in ["est", "nord", "ouest", "sud"].into_iter().enumerate() {
                    let frame = WallFrame::new(&volume, k as u8);
                    let holes: Vec<Hole> = self
                        .openings
                        .iter()
                        .filter(|o| usize::from(o.wall) == k)
                        .map(Opening::hole)
                        .collect();
                    add(
                        format!("wall-{k}"),
                        format!("Mur {side}"),
                        Category::Wall,
                        shapes::wall(&frame, &holes),
                    );
                }
                for (i, o) in self.openings.iter().enumerate() {
                    let mesh = o.mesh(&WallFrame::new(&volume, o.wall));
                    let (key, name, category) = match o.kind {
                        OpeningKind::Door => ("door", "Porte", Category::Door),
                        OpeningKind::Window => ("window", "Fenêtre", Category::Window),
                    };
                    add(format!("{key}-{i}"), format!("{name} {}", i + 1), category, mesh);
                }
            }
        }
        for item in &self.items {
            add(
                item.id.clone(),
                item.name.clone(),
                Category::Furniture,
                item.mesh(),
            );
        }
        for w in objects.iter_mut().filter(|o| o.category == Category::Window) {
            // The pane, which lets light through, is the first of its bodies: a block.
            let mut frame = Mesh::clone(&w.mesh);
            frame.triangles.drain(..12.min(frame.triangles.len()));
            w.opaque = Some(frame.into());
        }
        Scene {
            objects,
            interior: self.volume == Volume::Room,
            ..Scene::empty(volume)
        }
    }
}

impl Opening {
    fn hole(&self) -> Hole {
        let reveal = if self.kind == OpeningKind::Door {
            0.10
        } else {
            0.20
        };
        Hole {
            u: self.offset,
            v: self.sill,
            width: self.width,
            height: self.height,
            reveal,
        }
    }

    /// The door leaf, or the window's frame and panes, at the back of the reveal.
    fn mesh(&self, wall: &WallFrame) -> Mesh {
        const FRAME: f64 = 0.05;
        let h = self.hole();
        let mut m = Mesh::default();
        let mut slab = |u: f64, v: f64, width: f64, height: f64, front: f64| {
            if width > 0.0 && height > 0.0 {
                let depth = h.reveal - front;
                m.append(&shapes::block(
                    &wall.slab([h.u + u, h.v + v, depth], [width, height, front]),
                ));
            }
        };
        slab(0.0, 0.0, h.width, h.height, 0.01);
        match self.kind {
            OpeningKind::Door => slab(h.width - 0.12, (h.height * 0.48).min(1.0), 0.09, 0.03, 0.05),
            OpeningKind::Window => {
                slab(0.0, 0.0, h.width, FRAME, 0.05);
                slab(0.0, h.height - FRAME, h.width, FRAME, 0.05);
                let inner = h.height - 2.0 * FRAME;
                for u in [0.0, (h.width - FRAME) / 2.0, h.width - FRAME] {
                    slab(u, FRAME, FRAME, inner, 0.05);
                }
            }
        }
        m
    }
}

impl Item {
    fn mesh(&self) -> Mesh {
        let base = Point3::from_array(self.position);
        let size = Vector3::from_array(self.size);
        let place = shapes::standing(base, size, self.rotation.to_radians());
        // Fractions of the size: x, y, z of the lower corner, then width, depth, height.
        let parts: &[[f64; 6]] = match self.shape {
            Shape::Block => return shapes::block(&place),
            Shape::Cylinder => return shapes::cylinder(base, size.x.min(size.y) / 2.0, size.z, 32),
            Shape::Table => &[
                [0.0, 0.0, 0.90, 1.0, 1.0, 0.10],
                [0.03, 0.05, 0.0, 0.06, 0.10, 0.90],
                [0.91, 0.05, 0.0, 0.06, 0.10, 0.90],
                [0.03, 0.85, 0.0, 0.06, 0.10, 0.90],
                [0.91, 0.85, 0.0, 0.06, 0.10, 0.90],
            ],
            Shape::Chair => &[
                [0.0, 0.0, 0.46, 1.0, 1.0, 0.05],
                [0.0, 0.90, 0.51, 1.0, 0.10, 0.49],
                [0.03, 0.03, 0.0, 0.09, 0.09, 0.46],
                [0.88, 0.03, 0.0, 0.09, 0.09, 0.46],
                [0.03, 0.88, 0.0, 0.09, 0.09, 0.46],
                [0.88, 0.88, 0.0, 0.09, 0.09, 0.46],
            ],
            Shape::Sofa => &[
                [0.0, 0.0, 0.0, 0.10, 1.0, 0.72],
                [0.90, 0.0, 0.0, 0.10, 1.0, 0.72],
                [0.10, 0.75, 0.0, 0.80, 0.25, 1.0],
                [0.10, 0.02, 0.0, 0.80, 0.73, 0.30],
                [0.10, 0.0, 0.30, 0.40, 0.75, 0.20],
                [0.50, 0.0, 0.30, 0.40, 0.75, 0.20],
            ],
            Shape::Bed => &[
                [0.0, 0.0, 0.0, 1.0, 0.95, 0.30],
                [0.02, 0.0, 0.30, 0.96, 0.95, 0.25],
                [0.0, 0.95, 0.0, 1.0, 0.05, 1.0],
                [0.08, 0.74, 0.55, 0.38, 0.18, 0.12],
                [0.54, 0.74, 0.55, 0.38, 0.18, 0.12],
            ],
            Shape::Shelf => &[
                [0.0, 0.0, 0.0, 0.03, 1.0, 1.0],
                [0.97, 0.0, 0.0, 0.03, 1.0, 1.0],
                [0.03, 0.95, 0.0, 0.94, 0.05, 1.0],
                [0.03, 0.0, 0.0, 0.94, 0.95, 0.03],
                [0.03, 0.0, 0.24, 0.94, 0.95, 0.02],
                [0.03, 0.0, 0.48, 0.94, 0.95, 0.02],
                [0.03, 0.0, 0.72, 0.94, 0.95, 0.02],
                [0.03, 0.0, 0.97, 0.94, 0.95, 0.03],
            ],
        };
        shapes::composite(&place, parts)
    }
}
