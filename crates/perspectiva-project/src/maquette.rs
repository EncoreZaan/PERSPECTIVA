use crate::{ProjectError, invalid, within};
use perspectiva_geometry::Point3;
use perspectiva_import::{Adjustment, read_glb};
use perspectiva_scene::{Object, Survey};
use std::io::{Cursor, Read, Write};
use std::sync::Arc;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

/// Entries of a `.perspectiva` archive.
const PROJECT: &str = "project.json";
const MODEL: &str = "maquette.glb";
/// Most a project, and a model, may inflate to, bytes.
const MOST_PROJECT: u64 = 32 << 20;
const MOST_MODEL: u64 = 1 << 30;

struct Inner {
    objects: Vec<Object>,
    survey: Survey,
    triangles: usize,
    /// The model as it came, already in an archive: saving copies it without compressing it again.
    archive: Vec<u8>,
    print: u64,
}

/// A model made in another program. Copies share the same geometry: a document and its history hold
/// it once.
#[derive(Clone)]
pub struct Maquette(Arc<Inner>);

impl PartialEq for Maquette {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0.print == other.0.print
    }
}

impl std::fmt::Debug for Maquette {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Maquette({} objects)", self.0.objects.len())
    }
}

/// FNV-1a: tells two models apart, nothing more.
fn print(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn options() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
}

fn entry(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
    most: u64,
) -> Result<Option<Vec<u8>>, ProjectError> {
    let Some(i) = archive.index_for_name(name) else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    // The size an archive announces is not to be believed: reading stops by itself.
    archive.by_index(i)?.take(most + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > most {
        return invalid(format!("`{name}` is too large to be opened"));
    }
    Ok(Some(bytes))
}

impl Maquette {
    /// Reads a model from the bytes of a `.glb` file.
    pub fn from_glb(bytes: &[u8]) -> Result<Self, ProjectError> {
        Self::adjusted(bytes, Adjustment::default())
    }

    /// The same, for a file whose unit or upright axis was wrong. The file is kept as it came.
    pub fn adjusted(bytes: &[u8], adjustment: Adjustment) -> Result<Self, ProjectError> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(MODEL, options())?;
        zip.write_all(bytes)?;
        Self::made(bytes, zip.finish()?.into_inner(), adjustment)
    }

    /// Reads what [`Maquette::archive`] gave.
    pub(crate) fn from_archive(archive: &[u8], adjustment: Adjustment) -> Result<Self, ProjectError> {
        let mut entries = ZipArchive::new(Cursor::new(archive))?;
        match entry(&mut entries, MODEL, MOST_MODEL)? {
            Some(bytes) => Self::made(&bytes, archive.to_vec(), adjustment),
            None => invalid("the model is not in its archive"),
        }
    }

    /// The file it was read from, compressed.
    pub(crate) fn archive(&self) -> &[u8] {
        &self.0.archive
    }

    fn made(bytes: &[u8], archive: Vec<u8>, adjustment: Adjustment) -> Result<Self, ProjectError> {
        within("the scale of the model", adjustment.scale, 1e-6, 1e6)?;
        let read = read_glb(bytes, adjustment)?;
        let far = read
            .objects
            .iter()
            .flat_map(|o| o.bounds)
            .map(|p: Point3| p.abs().max_element());
        if far.fold(0.0, f64::max) > 50_000.0 {
            return invalid(
                "the model lies more than 50 km from its origin, where files lose precision; move it closer before exporting it",
            );
        }
        Ok(Self(Arc::new(Inner {
            objects: read.objects,
            survey: read.survey,
            triangles: read.triangles,
            archive,
            print: print(bytes) ^ adjustment.scale.to_bits() ^ u64::from(adjustment.quarters % 4),
        })))
    }

    /// The file it was read from.
    pub fn glb(&self) -> Result<Vec<u8>, ProjectError> {
        let mut archive = ZipArchive::new(Cursor::new(self.0.archive.as_slice()))?;
        match entry(&mut archive, MODEL, MOST_MODEL)? {
            Some(bytes) => Ok(bytes),
            None => invalid("the model is not in its archive"),
        }
    }

    /// Tells one model from another.
    pub(crate) fn print(&self) -> u64 {
        self.0.print
    }

    pub fn objects(&self) -> &[Object] {
        &self.0.objects
    }

    pub fn survey(&self) -> &Survey {
        &self.0.survey
    }

    pub fn triangles(&self) -> usize {
        self.0.triangles
    }
}

/// Files in one archive.
pub(crate) fn bundle(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, ProjectError> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        zip.start_file(name.as_str(), options())?;
        zip.write_all(bytes)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// Writes a `.perspectiva` archive.
pub(crate) fn pack(json: &str, maquette: Option<&Maquette>) -> Result<Vec<u8>, ProjectError> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(PROJECT, options())?;
    zip.write_all(json.as_bytes())?;
    if let Some(m) = maquette {
        let mut from = ZipArchive::new(Cursor::new(m.0.archive.as_slice()))?;
        zip.raw_copy_file(from.by_index_raw(0)?)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// The project and the file of the model of a `.perspectiva` archive.
pub(crate) fn unpack(bytes: &[u8]) -> Result<(String, Option<Vec<u8>>), ProjectError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let Some(json) = entry(&mut archive, PROJECT, MOST_PROJECT)? else {
        return invalid("this archive is not a PERSPECTIVA project");
    };
    let json =
        String::from_utf8(json).map_err(|_| ProjectError::Invalid("the project is not text".into()))?;
    Ok((json, entry(&mut archive, MODEL, MOST_MODEL)?))
}
