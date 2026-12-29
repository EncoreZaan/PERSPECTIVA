use crate::{DAffine3, DMat3, Vector3};

/// Which axis of a source file points up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpAxis {
    /// glTF, most OBJ files.
    Y,
    /// IFC, BIMCraft, SketCraft, SketchUp.
    Z,
}

/// The length unit of a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LengthUnit {
    Millimetre,
    Centimetre,
    Metre,
    Inch,
    Foot,
}

impl LengthUnit {
    pub fn in_metres(self) -> f64 {
        match self {
            Self::Millimetre => 1e-3,
            Self::Centimetre => 1e-2,
            Self::Metre => 1.0,
            Self::Inch => 0.0254,
            Self::Foot => 0.3048,
        }
    }
}

/// Takes source coordinates to world coordinates (Z up, metres). Always a rotation and a uniform
/// scale, never a mirror, so windings are kept.
pub fn source_to_world(up: UpAxis, unit: LengthUnit) -> DAffine3 {
    let axes = match up {
        UpAxis::Z => DMat3::IDENTITY,
        // (x, y, z) -> (x, -z, y)
        UpAxis::Y => DMat3::from_cols(Vector3::X, Vector3::Z, -Vector3::Y),
    };
    DAffine3::from_mat3(axes * unit.in_metres())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn y_up_millimetres_become_z_up_metres() {
        let m = source_to_world(UpAxis::Y, LengthUnit::Millimetre);
        let p = m.transform_point3(Vector3::new(1000.0, 2500.0, -4000.0));
        assert!((p - Vector3::new(1.0, 4.0, 2.5)).length() < 1e-12);
        assert!(m.matrix3.determinant() > 0.0, "must not mirror");
    }
}
