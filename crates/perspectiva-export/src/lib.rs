//! Writes a [`Drawing`] to files. All formats are written from one [`Sheet`], so they hold the same
//! lines at the same places.

mod board;
mod dxf;
mod font;
mod pdf;
mod png;
mod sheet;
mod svg;

pub use board::{Panel, boards};
pub use sheet::{Fit, Paper, Sheet, SheetOptions, Stroke, Text};

use perspectiva_construction::Drawing;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Svg,
    Pdf,
    Dxf,
    Png,
}

impl Format {
    pub const ALL: [Self; 4] = [Self::Svg, Self::Pdf, Self::Dxf, Self::Png];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Pdf => "pdf",
            Self::Dxf => "dxf",
            Self::Png => "png",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Svg => "image/svg+xml",
            Self::Pdf => "application/pdf",
            Self::Dxf => "image/vnd.dxf",
            Self::Png => "image/png",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("the sheet has no usable size: check the paper and its margin")]
    Paper,
    #[error("the picture would be too large: lower the resolution")]
    TooLarge,
    #[error("the picture could not be encoded: {0}")]
    Encoding(String),
}

/// Lays the drawing out and writes it.
pub fn export(drawing: &Drawing, options: &SheetOptions, format: Format) -> Result<Vec<u8>, ExportError> {
    let sheet = Sheet::lay_out(drawing, options)?;
    match format {
        Format::Svg => Ok(svg::write(&sheet).into_bytes()),
        Format::Pdf => Ok(pdf::write(&[sheet])),
        Format::Dxf => Ok(dxf::write(&sheet).into_bytes()),
        Format::Png => png::write(&sheet, options.dpi),
    }
}

/// Sheets laid out as boards, as the pages of one PDF.
pub fn export_sheets(sheets: &[Sheet]) -> Vec<u8> {
    pdf::write(sheets)
}

/// One of them as a picture.
pub fn picture_of(sheet: &Sheet, dpi: f64) -> Result<Vec<u8>, ExportError> {
    png::write(sheet, dpi)
}

/// Several drawings as the pages of one PDF.
pub fn export_pages(drawings: &[(Drawing, SheetOptions)]) -> Result<Vec<u8>, ExportError> {
    let sheets: Result<Vec<Sheet>, ExportError> =
        drawings.iter().map(|(d, o)| Sheet::lay_out(d, o)).collect();
    Ok(pdf::write(&sheets?))
}
