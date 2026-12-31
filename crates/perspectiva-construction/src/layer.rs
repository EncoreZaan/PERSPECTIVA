use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Layers of a drawing, from the bottom one up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// Hatching of the faces turned away from the light.
    Shade,
    /// Hatching of the shadows cast on lit faces.
    CastShadow,
    /// Grid on the floor of the volume.
    FloorGrid,
    /// Grid on the ceiling of the volume.
    CeilingGrid,
    /// Grid on the walls facing the observer.
    WallGrid,
    /// The floor, the ceiling and the walls cut in nearly square cells, their lines carried to the
    /// vanishing points.
    Squares,
    /// The diagonals of these cells, carried to points of their own on the horizon.
    SquareDiagonals,
    /// Cells and diagonals of the sketch in the corner of the sheet.
    SketchGuides,
    /// The sketch in the corner of the sheet: a small plan with the observer, and the heights beside.
    Sketch,
    /// The plan laid above the picture, with the trace of the picture plane and the eye.
    PlanView,
    /// Sight lines in that plan, and what they bring down into the picture.
    SightLines,
    /// The eye folded into the picture about the horizon, its right angle and its circle.
    Station,
    /// Measuring points M1 and M2, and the depths they carry from the ground line.
    Measuring,
    /// Floor diagonals running to the distance points, which carry measurements into depth.
    ProjectionGuides,
    /// Diagonals and middles of the volume's faces.
    FaceDiagonals,
    /// Diagonals and middles of the boxes around the objects.
    ObjectDiagonals,
    /// Every edge of every object, carried on to its vanishing point.
    ObjectVanishing,
    /// Where each object stands, from lengths marked on the ground line.
    ObjectMeasures,
    /// Heights of each object, brought along the walls from the upright where they read true.
    ObjectHeights,
    /// The plan of each object on the floor, and the uprights that raise it.
    ObjectFootprints,
    /// The box each object is drawn in.
    ObjectBoxes,
    /// Slopes (roofs, stairs, ramps) carried on to their vanishing points, and their vanishing lines.
    Slopes,
    /// Edges of the volume carried on to their vanishing points.
    VanishingLines,
    /// Uprights of the volume carried on across the picture.
    VerticalGuides,
    /// Square, diagonals, middles and eight points each circle is drawn from, and its exact curve.
    CircleGuides,
    /// Circle of 60° of sight: what is within is not distorted.
    VisionCone,
    /// Principal point and the vertical through it.
    PrincipalLines,
    /// Heights at true scale on the picture plane.
    HeightScale,
    /// Where the picture plane cuts the floor (LT), ticked every metre at true scale.
    GroundLine,
    /// Rays that carry each point to its shadow, with the points they run to.
    LightRays,
    /// Horizon line (LH), at eye height.
    Horizon,
    /// Edges behind something, dashed.
    Hidden,
    /// Folds within an object.
    SecondaryContours,
    /// Edges of the shadows cast.
    ShadowOutlines,
    /// Circles drawn by hand on the model, as the exact curves they are in the picture.
    Circles,
    /// Where the cutting plane goes through the model.
    Section,
    /// Outlines, and meetings of walls, floor and ceiling.
    PrimaryContours,
    /// Width, depth and height directions at a corner of the volume.
    Axes,
    /// PF1, PF2, PF3.
    VanishingPoints,
    /// Lengths measured in space.
    Dimensions,
    /// Texts written on the drawing.
    Notes,
    /// Strokes made by hand.
    Retouch,
}

/// Layers that go together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    /// The model itself.
    Drawing,
    Shadows,
    /// Horizon, ground line, principal point, axes.
    References,
    /// Lines running to vanishing points.
    Vanishing,
    /// How each object is set up: its place, its box, its heights, its edges.
    Objects,
    /// Grids, scales, distance and measuring points.
    Measures,
    /// Construction from the plan: sketch, eye folded, sight lines.
    Plan,
    /// Squares, circles, diagonals.
    Shapes,
    Annotations,
}

impl Group {
    pub const ALL: [Self; 9] = [
        Self::Drawing,
        Self::Shadows,
        Self::References,
        Self::Vanishing,
        Self::Objects,
        Self::Measures,
        Self::Plan,
        Self::Shapes,
        Self::Annotations,
    ];

    pub fn layers(self) -> impl Iterator<Item = Layer> {
        Layer::ALL.into_iter().filter(move |l| l.group() == self)
    }

    /// Whether its layers build the drawing rather than being it.
    pub fn is_construction(self) -> bool {
        !matches!(self, Self::Drawing | Self::Shadows | Self::Annotations)
    }
}

/// How much of the construction shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Contours, horizon and vanishing points.
    Simplified,
    /// Adds vanishing lines, ground line and floor grid.
    #[default]
    Intermediate,
    /// Everything.
    Complete,
}

/// The colours lines have when none was chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Palette {
    /// A colour for each kind of line.
    #[default]
    Colour,
    /// Black alone: only opacity and width tell lines apart, as with a pencil.
    Graphite,
}

/// Red, green, blue.
pub type Color = [u8; 3];

fn opaque() -> f32 {
    1.0
}

/// How a layer is drawn on paper.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LineStyle {
    pub color: Color,
    /// Millimetres on paper.
    pub width: f32,
    /// From 0, which cannot be seen, to 1.
    #[serde(default = "opaque")]
    pub opacity: f32,
    /// Lengths of a dash and of the gap after it, millimetres on paper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<[f32; 2]>,
}

/// What a layer is, on one line of [`Layer::facts`].
struct Facts {
    key: &'static str,
    group: Group,
    level: Level,
    /// Colour, width, opacity in colour and in black alone, dash.
    style: (Color, f32, f32, f32, Option<[f32; 2]>),
}

impl Layer {
    pub const ALL: [Self; 42] = [
        Self::Shade,
        Self::CastShadow,
        Self::FloorGrid,
        Self::CeilingGrid,
        Self::WallGrid,
        Self::Squares,
        Self::SquareDiagonals,
        Self::SketchGuides,
        Self::Sketch,
        Self::PlanView,
        Self::SightLines,
        Self::Station,
        Self::Measuring,
        Self::ProjectionGuides,
        Self::FaceDiagonals,
        Self::ObjectDiagonals,
        Self::ObjectVanishing,
        Self::ObjectMeasures,
        Self::ObjectHeights,
        Self::ObjectFootprints,
        Self::ObjectBoxes,
        Self::Slopes,
        Self::VanishingLines,
        Self::VerticalGuides,
        Self::CircleGuides,
        Self::VisionCone,
        Self::PrincipalLines,
        Self::HeightScale,
        Self::GroundLine,
        Self::LightRays,
        Self::Horizon,
        Self::Hidden,
        Self::SecondaryContours,
        Self::ShadowOutlines,
        Self::Circles,
        Self::Section,
        Self::PrimaryContours,
        Self::Axes,
        Self::VanishingPoints,
        Self::Dimensions,
        Self::Notes,
        Self::Retouch,
    ];

    #[rustfmt::skip]
    fn facts(self) -> Facts {
        use Group as G;
        use Level::{Complete, Intermediate, Simplified};
        let facts = |key, group, level, style| Facts { key, group, level, style };
        const FINE: Option<[f32; 2]> = Some([4.0, 1.5]);
        match self {
            Self::PrimaryContours => facts("primary_contours", G::Drawing, Simplified, ([0, 0, 0], 0.50, 1.0, 1.0, None)),
            Self::SecondaryContours => facts("secondary_contours", G::Drawing, Simplified, ([0, 0, 0], 0.20, 1.0, 0.85, None)),
            Self::Section => facts("section", G::Drawing, Simplified, ([0, 0, 0], 0.70, 1.0, 1.0, None)),
            Self::Hidden => facts("hidden", G::Drawing, Complete, ([90, 90, 90], 0.18, 0.80, 0.40, Some([2.0, 1.2]))),
            Self::Circles => facts("circles", G::Drawing, Simplified, ([0, 0, 0], 0.35, 1.0, 1.0, None)),

            Self::Shade => facts("shade", G::Shadows, Simplified, ([70, 80, 110], 0.13, 0.55, 0.45, None)),
            Self::CastShadow => facts("cast_shadow", G::Shadows, Simplified, ([40, 45, 70], 0.18, 0.75, 0.65, None)),
            Self::ShadowOutlines => facts("shadow_outlines", G::Shadows, Simplified, ([40, 45, 70], 0.20, 0.90, 0.80, None)),
            Self::LightRays => facts("light_rays", G::Shadows, Complete, ([235, 160, 0], 0.13, 0.70, 0.30, FINE)),

            Self::Horizon => facts("horizon", G::References, Simplified, ([20, 80, 210], 0.35, 1.0, 0.90, None)),
            Self::VanishingPoints => facts("vanishing_points", G::References, Simplified, ([200, 20, 20], 0.35, 1.0, 1.0, None)),
            Self::GroundLine => facts("ground_line", G::References, Intermediate, ([30, 120, 70], 0.30, 1.0, 0.80, None)),
            Self::PrincipalLines => facts("principal_lines", G::References, Complete, ([20, 80, 210], 0.18, 0.80, 0.50, Some([5.0, 1.5]))),
            Self::VerticalGuides => facts("vertical_guides", G::References, Complete, ([110, 170, 220], 0.15, 0.80, 0.30, FINE)),
            Self::Axes => facts("axes", G::References, Complete, ([230, 130, 0], 0.45, 1.0, 0.90, None)),
            Self::VisionCone => facts("vision_cone", G::References, Complete, ([140, 90, 190], 0.18, 0.60, 0.35, FINE)),

            Self::VanishingLines => facts("vanishing_lines", G::Vanishing, Intermediate, ([215, 50, 45], 0.15, 0.90, 0.45, None)),
            Self::ObjectVanishing => facts("object_vanishing", G::Objects, Complete, ([215, 90, 80], 0.11, 0.50, 0.22, None)),
            Self::ObjectBoxes => facts("object_boxes", G::Objects, Complete, ([225, 110, 20], 0.22, 0.95, 0.60, None)),
            Self::ObjectFootprints => facts("object_footprints", G::Objects, Complete, ([120, 85, 45], 0.18, 0.90, 0.50, FINE)),
            Self::ObjectHeights => facts("object_heights", G::Objects, Complete, ([30, 130, 70], 0.15, 0.80, 0.40, None)),
            Self::ObjectMeasures => facts("object_measures", G::Objects, Complete, ([40, 150, 140], 0.15, 0.75, 0.35, None)),
            Self::ObjectDiagonals => facts("object_diagonals", G::Objects, Complete, ([150, 120, 200], 0.13, 0.65, 0.28, FINE)),

            Self::Slopes => facts("slopes", G::Vanishing, Complete, ([190, 40, 140], 0.15, 0.75, 0.40, None)),

            Self::FloorGrid => facts("floor_grid", G::Measures, Intermediate, ([185, 185, 185], 0.13, 1.0, 0.30, None)),
            Self::WallGrid => facts("wall_grid", G::Measures, Complete, ([185, 185, 185], 0.13, 0.80, 0.22, None)),
            Self::CeilingGrid => facts("ceiling_grid", G::Measures, Complete, ([185, 185, 185], 0.13, 0.60, 0.18, None)),
            Self::ProjectionGuides => facts("projection_guides", G::Measures, Complete, ([110, 175, 230], 0.18, 0.80, 0.35, None)),
            Self::Measuring => facts("measuring", G::Measures, Complete, ([40, 150, 140], 0.13, 0.60, 0.30, None)),
            Self::HeightScale => facts("height_scale", G::Measures, Complete, ([30, 120, 70], 0.25, 0.90, 0.70, None)),

            Self::Sketch => facts("sketch", G::Plan, Complete, ([45, 45, 50], 0.28, 0.95, 0.85, None)),
            Self::SketchGuides => facts("sketch_guides", G::Plan, Complete, ([70, 105, 150], 0.13, 0.75, 0.40, None)),
            Self::Station => facts("station", G::Plan, Complete, ([140, 90, 190], 0.15, 0.60, 0.30, None)),
            Self::PlanView => facts("plan_view", G::Plan, Complete, ([90, 90, 90], 0.25, 0.80, 0.60, None)),
            Self::SightLines => facts("sight_lines", G::Plan, Complete, ([150, 120, 60], 0.10, 0.45, 0.20, None)),

            Self::Squares => facts("squares", G::Shapes, Complete, ([70, 105, 150], 0.15, 0.80, 0.42, None)),
            Self::SquareDiagonals => facts("square_diagonals", G::Shapes, Complete, ([70, 105, 150], 0.12, 0.65, 0.32, None)),
            Self::FaceDiagonals => facts("face_diagonals", G::Shapes, Complete, ([150, 150, 200], 0.13, 0.60, 0.25, FINE)),
            Self::CircleGuides => facts("circle_guides", G::Shapes, Complete, ([190, 110, 40], 0.13, 0.70, 0.35, None)),

            Self::Dimensions => facts("dimensions", G::Annotations, Simplified, ([0, 0, 0], 0.18, 1.0, 1.0, None)),
            Self::Notes => facts("notes", G::Annotations, Simplified, ([0, 0, 0], 0.18, 1.0, 1.0, None)),
            Self::Retouch => facts("retouch", G::Annotations, Simplified, ([0, 0, 0], 0.35, 1.0, 1.0, None)),
        }
    }

    /// Name used in files (SVG groups, DXF layers).
    pub fn key(self) -> &'static str {
        self.facts().key
    }

    pub fn group(self) -> Group {
        self.facts().group
    }

    /// Whether it is of the plan laid over the drawing, which is asked for apart from the levels.
    pub fn is_of_plan(self) -> bool {
        matches!(self, Self::PlanView | Self::SightLines)
    }

    /// Whether it is of the sketch in the corner of the sheet, asked for apart from the levels too.
    pub fn is_of_sketch(self) -> bool {
        matches!(self, Self::Sketch | Self::SketchGuides)
    }

    pub fn is_in(self, level: Level) -> bool {
        match self.facts().level {
            Level::Simplified => true,
            Level::Intermediate => level != Level::Simplified,
            Level::Complete => level == Level::Complete,
        }
    }

    pub fn default_style(self, palette: Palette) -> LineStyle {
        let (color, width, in_colour, in_black, dash) = self.facts().style;
        let (color, opacity) = match palette {
            Palette::Colour => (color, in_colour),
            Palette::Graphite => ([0, 0, 0], in_black),
        };
        LineStyle {
            color,
            width,
            opacity,
            dash,
        }
    }
}

/// Styles changed from the default ones.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Styles(pub BTreeMap<Layer, LineStyle>);

impl Styles {
    pub fn of(&self, layer: Layer, palette: Palette) -> LineStyle {
        let changed = self.0.get(&layer).copied();
        changed.unwrap_or_else(|| layer.default_style(palette))
    }
}
