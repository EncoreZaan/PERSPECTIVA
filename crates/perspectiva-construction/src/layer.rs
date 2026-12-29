use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Layers of a drawing, from the bottom one up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// Grid on the floor of the volume.
    FloorGrid,
    /// Grid on the walls facing the observer.
    WallGrid,
    /// Floor diagonals running to the distance points, which carry measurements into depth.
    ProjectionGuides,
    /// Edges of the volume carried on to their vanishing points.
    VanishingLines,
    /// Uprights of the volume carried on across the picture.
    VerticalGuides,
    /// Where the picture plane cuts the floor (LT), ticked every metre at true scale.
    GroundLine,
    /// Horizon line (LH), at eye height.
    Horizon,
    /// Edges behind something, dashed.
    Hidden,
    /// Folds within an object.
    SecondaryContours,
    /// Where the cutting plane goes through the model.
    Section,
    /// Outlines, and meetings of walls, floor and ceiling.
    PrimaryContours,
    /// Width, depth and height directions at a corner of the volume.
    Axes,
    /// PF1, PF2, PF3.
    VanishingPoints,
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

impl Layer {
    pub const ALL: [Self; 13] = [
        Self::FloorGrid,
        Self::WallGrid,
        Self::ProjectionGuides,
        Self::VanishingLines,
        Self::VerticalGuides,
        Self::GroundLine,
        Self::Horizon,
        Self::Hidden,
        Self::SecondaryContours,
        Self::Section,
        Self::PrimaryContours,
        Self::Axes,
        Self::VanishingPoints,
    ];

    /// Name used in files (SVG groups, DXF layers).
    pub fn key(self) -> &'static str {
        match self {
            Self::FloorGrid => "floor_grid",
            Self::WallGrid => "wall_grid",
            Self::ProjectionGuides => "projection_guides",
            Self::VanishingLines => "vanishing_lines",
            Self::VerticalGuides => "vertical_guides",
            Self::GroundLine => "ground_line",
            Self::Horizon => "horizon",
            Self::Hidden => "hidden",
            Self::SecondaryContours => "secondary_contours",
            Self::Section => "section",
            Self::PrimaryContours => "primary_contours",
            Self::Axes => "axes",
            Self::VanishingPoints => "vanishing_points",
        }
    }

    pub fn is_in(self, level: Level) -> bool {
        match self {
            Self::PrimaryContours
            | Self::SecondaryContours
            | Self::Section
            | Self::Horizon
            | Self::VanishingPoints => true,
            Self::VanishingLines | Self::GroundLine | Self::FloorGrid => level != Level::Simplified,
            Self::WallGrid | Self::ProjectionGuides | Self::VerticalGuides | Self::Hidden | Self::Axes => {
                level == Level::Complete
            }
        }
    }
}

/// Red, green, blue.
pub type Color = [u8; 3];

/// How a layer is drawn on paper.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LineStyle {
    pub color: Color,
    /// Millimetres on paper.
    pub width: f32,
    /// Lengths of a dash and of the gap after it, millimetres on paper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<[f32; 2]>,
}

impl Layer {
    pub fn default_style(self) -> LineStyle {
        let solid = |color, width| LineStyle {
            color,
            width,
            dash: None,
        };
        let dashed = |color, width, dash| LineStyle {
            color,
            width,
            dash: Some(dash),
        };
        match self {
            Self::PrimaryContours => solid([0, 0, 0], 0.50),
            Self::Section => solid([0, 0, 0], 0.70),
            Self::SecondaryContours => solid([0, 0, 0], 0.20),
            Self::Hidden => dashed([90, 90, 90], 0.18, [2.0, 1.2]),
            Self::Horizon => solid([20, 80, 210], 0.35),
            Self::VanishingPoints => solid([200, 20, 20], 0.35),
            Self::VanishingLines => solid([215, 50, 45], 0.15),
            Self::GroundLine => solid([30, 120, 70], 0.30),
            Self::VerticalGuides => dashed([110, 170, 220], 0.15, [4.0, 1.5]),
            Self::ProjectionGuides => solid([110, 175, 230], 0.18),
            Self::FloorGrid | Self::WallGrid => solid([185, 185, 185], 0.13),
            Self::Axes => solid([230, 130, 0], 0.45),
        }
    }
}

/// Styles changed from the default ones.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Styles(pub BTreeMap<Layer, LineStyle>);

impl Styles {
    pub fn of(&self, layer: Layer) -> LineStyle {
        self.0
            .get(&layer)
            .copied()
            .unwrap_or_else(|| layer.default_style())
    }
}
