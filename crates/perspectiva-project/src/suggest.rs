//! Points of view worth trying: what each would show is drawn and measured.

use crate::{Document, ProjectError, View, ViewRequest};
use perspectiva_construction::{Drawing, Layer};
use perspectiva_geometry::spread;
use perspectiva_scene::{Category, Object, Scene};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::BTreeMap;

/// Given at once; more would be a list to read, not a choice.
const MOST: usize = 3;
/// Share of the lines of an object to be seen for it to count as shown.
const SEEN: f64 = 0.25;

/// A view that shows much of the room or the building.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Suggestion {
    /// In French: `Vers l'angle nord-est`.
    pub name: String,
    pub request: ViewRequest,
    /// Objects well seen: furniture, doors, windows, stairs, columns.
    pub shown: usize,
    /// Out of how many.
    pub of: usize,
    /// Share of the lines of those objects that nothing hides.
    pub clear: f64,
}

fn told(o: &Object) -> bool {
    let shell = matches!(
        o.category,
        Category::Wall | Category::Floor | Category::Ceiling | Category::Roof | Category::Site
    );
    o.visible && !shell
}

/// Lengths of the lines of each object in the frame: seen, and hidden.
fn lengths(drawing: &Drawing, scene: &Scene) -> BTreeMap<usize, [f64; 2]> {
    let mut out: BTreeMap<usize, [f64; 2]> = BTreeMap::new();
    for l in &drawing.lines {
        let hidden = match l.layer {
            Layer::PrimaryContours | Layer::SecondaryContours => 0,
            Layer::Hidden => 1,
            _ => continue,
        };
        let Some(rank) = l.object.filter(|i| scene.objects.get(*i).is_some_and(told)) else {
            continue;
        };
        if let Some([a, b]) = drawing.window.clip_segment([l.a, l.b]) {
            out.entry(rank).or_default()[hidden] += a.distance(b);
        }
    }
    out
}

fn name_of(r: &ViewRequest) -> String {
    let wall = usize::from(r.wall % 4);
    match r.view {
        View::OnePoint => {
            let walls = ["est", "nord", "ouest", "sud"];
            format!("De face, vers le côté {}", walls[wall])
        }
        _ => {
            let corners = ["nord-est", "nord-ouest", "sud-ouest", "sud-est"];
            format!("À 45°, vers l'angle {}", corners[wall])
        }
    }
}

impl Document {
    /// The best of the views facing each side and each corner, with the eye height and the lens of the
    /// view drawn: those that show the most objects, then those that show them the most clearly.
    pub fn suggest_views(&self) -> Result<Vec<Suggestion>, ProjectError> {
        let world = self.world();
        let mut plain = self.clone();
        (plain.light, plain.constructed) = (None, Some(Default::default()));
        plain.sketch = false;
        let tried: Vec<ViewRequest> = [View::TwoPoint, View::OnePoint]
            .into_iter()
            .flat_map(|view| (0..4).map(move |wall| ViewRequest::new(view, wall)))
            .collect();
        let found = spread(&tried, |request| {
            let request = *request;
            let mut d = plain.clone();
            d.compose(request);
            let scene = d.scene_of(world.clone());
            // A camera that cannot stand there is not a suggestion.
            let drawing = d.plain_drawing_of(world.clone()).ok()?;
            let all = lengths(&drawing, &scene);
            let sum = all.values().fold([0.0, 0.0], |s, l| [s[0] + l[0], s[1] + l[1]]);
            let seen = |l: &&[f64; 2]| l[0] > 0.0 && l[0] >= SEEN * (l[0] + l[1]);
            Some(Suggestion {
                name: name_of(&request),
                request,
                shown: all.values().filter(seen).count(),
                of: all.len(),
                clear: if sum[0] > 0.0 {
                    sum[0] / (sum[0] + sum[1])
                } else {
                    0.0
                },
            })
        });
        let mut found: Vec<Suggestion> = found.into_iter().flatten().collect();
        let of = found.iter().map(|s| s.of).max().unwrap_or(0);
        found.iter_mut().for_each(|s| s.of = of);
        // Sorted stably: among equals, an angle comes before a face.
        found.sort_by(|a, b| b.shown.cmp(&a.shown).then(b.clear.total_cmp(&a.clear)));
        found.truncate(MOST);
        Ok(found)
    }
}
