use perspectiva_scene::Category;

/// Words that tell what an object is, in the categories BIMCraft and Revit export and in names given
/// by hand in French or English. The first that fits wins: "mur-rideau" before "mur", "door handle"
/// is a door.
const WORDS: &[(&str, Category)] = &[
    ("curtain", Category::Window),
    ("mur-rideau", Category::Window),
    ("mur rideau", Category::Window),
    ("mullion", Category::Window),
    ("window", Category::Window),
    ("fenetre", Category::Window),
    ("fenêtre", Category::Window),
    ("skylight", Category::Window),
    ("door", Category::Door),
    ("porte", Category::Door),
    ("wall", Category::Wall),
    ("mur", Category::Wall),
    ("cloison", Category::Wall),
    ("partition", Category::Wall),
    ("ceiling", Category::Ceiling),
    ("plafond", Category::Ceiling),
    ("roof", Category::Roof),
    ("toit", Category::Roof),
    ("fascia", Category::Roof),
    ("gutter", Category::Roof),
    ("floor", Category::Floor),
    ("slab", Category::Floor),
    ("dalle", Category::Floor),
    ("plancher", Category::Floor),
    ("sol", Category::Floor),
    ("stair", Category::Stairs),
    ("escalier", Category::Stairs),
    ("ramp", Category::Stairs),
    ("rampe", Category::Stairs),
    ("railing", Category::Stairs),
    ("garde-corps", Category::Stairs),
    ("column", Category::Column),
    ("poteau", Category::Column),
    ("beam", Category::Column),
    ("poutre", Category::Column),
    ("framing", Category::Column),
    ("topo", Category::Site),
    ("site", Category::Site),
    ("terrain", Category::Site),
    ("planting", Category::Site),
    ("tree", Category::Site),
    ("arbre", Category::Site),
    ("parking", Category::Site),
    ("entourage", Category::Site),
    ("plumbing", Category::Fixture),
    ("lighting", Category::Fixture),
    ("luminaire", Category::Fixture),
    ("light", Category::Fixture),
    ("electrical", Category::Fixture),
    ("outlet", Category::Fixture),
    ("duct", Category::Fixture),
    ("pipe", Category::Fixture),
    ("sprinkler", Category::Fixture),
    ("mechanical", Category::Fixture),
    ("sanitaire", Category::Fixture),
    ("furniture", Category::Furniture),
    ("casework", Category::Furniture),
    ("mobilier", Category::Furniture),
    ("meuble", Category::Furniture),
    ("equipment", Category::Furniture),
    ("chair", Category::Furniture),
    ("chaise", Category::Furniture),
    ("table", Category::Furniture),
    ("sofa", Category::Furniture),
    ("canapé", Category::Furniture),
    ("lit", Category::Furniture),
    ("bed", Category::Furniture),
];

/// What a category or a name says an object is. Words count from their start: "sol" is a floor and
/// "console" is not.
pub fn category_of(name: &str) -> Category {
    let name = name.to_lowercase();
    let starts = |word: &str| {
        name.match_indices(word).any(|(i, _)| {
            name.get(..i)
                .and_then(|before| before.chars().next_back())
                .is_none_or(|c| !c.is_alphanumeric())
        })
    };
    // Short words must stand alone.
    let alone = |word: &str| name.split(|c: char| !c.is_alphanumeric()).any(|w| w == word);
    WORDS
        .iter()
        .find(|(word, _)| {
            if word.len() <= 4 && *word != "wall" && *word != "roof" && *word != "topo" {
                alone(word) || alone(&format!("{word}s"))
            } else {
                starts(word)
            }
        })
        .map_or(Category::Unclassified, |(_, c)| *c)
}

/// A word [`category_of`] reads back as this category.
pub fn word_for(category: Category) -> Option<&'static str> {
    WORDS.iter().find(|(_, c)| *c == category).map(|(w, _)| *w)
}

/// A material less opaque than this lets light through.
pub const CLEAR: f64 = 0.75;

/// Whether a material or an object of this name is seen through.
pub fn is_glass(name: &str) -> bool {
    let name = name.to_lowercase();
    ["glass", "glazing", "verre", "vitre", "vitrage"]
        .iter()
        .any(|word| {
            name.match_indices(word).any(|(i, _)| {
                let before = name.get(..i).and_then(|b| b.chars().next_back());
                before.is_none_or(|c| !c.is_alphanumeric())
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_categories_are_understood() {
        for (name, category) in [
            ("Walls", Category::Wall),
            ("Curtain Wall Mullions", Category::Window),
            ("Mur extérieur 20 cm", Category::Wall),
            ("Porte simple", Category::Door),
            ("Sol carrelage", Category::Floor),
            ("console", Category::Unclassified),
            ("Lit double", Category::Furniture),
            ("limite", Category::Unclassified),
            ("Structural Columns", Category::Column),
            ("Cube.001", Category::Unclassified),
        ] {
            assert_eq!(category_of(name), category, "{name}");
        }
        for c in Category::ALL {
            assert_eq!(word_for(c).map_or(Category::Unclassified, category_of), c);
        }
    }

    #[test]
    fn glass_is_told_by_its_name() {
        assert!(is_glass("Clear_Glass") && is_glass("Vitrage double") && is_glass("Verre 4 mm"));
        assert!(!is_glass("Fiberglass") && !is_glass("Mur vert"));
    }
}
