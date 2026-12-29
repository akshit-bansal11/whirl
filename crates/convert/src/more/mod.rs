//! The rarer formats: 3D models, maps, contacts, calendars and CAD drawings.

mod contacts;
mod dxf;
mod geo;
mod gltf;
mod mesh;
mod render;
mod threemf;

use std::path::{Path, PathBuf};

use crate::{Ctx, Error, Family, Job, Kind, Offer};

pub(crate) const FAMILY: Family = Family {
    offers,
    run,
    settings: &[],
};

fn offers(inputs: &[Kind], _count: usize) -> Vec<Offer> {
    if inputs.is_empty() {
        return Vec::new();
    }
    if inputs.iter().all(|k| k.is_any(mesh::KINDS)) {
        return mesh::offers(inputs);
    }
    if inputs.iter().all(|k| k.is_any(geo::KINDS)) {
        return geo::offers(inputs);
    }
    if inputs.iter().all(|k| k.ext() == "dxf") {
        return dxf::offers(inputs);
    }
    contacts::offers(inputs)
}

fn run(job: &Job, ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    let mut outputs = Vec::new();
    for source in job.inputs {
        let kind = Kind::of(source);
        outputs.extend(match kind.ext() {
            k if mesh::KINDS.contains(&k) => mesh::convert(job, ctx, source, k)?,
            k if geo::KINDS.contains(&k) => geo::convert(job, ctx, source, k)?,
            k if contacts::KINDS.contains(&k) || k == "csv" => {
                contacts::convert(job, ctx, source, k)?
            }
            "dxf" => dxf::convert(job, ctx, source)?,
            _ => return Err(Error::new("These files cannot be converted like that")),
        });
        ctx.progress(1.0);
    }
    Ok(outputs)
}

/// Text that a spreadsheet would run as a formula when it opens a CSV gets a quote mark. A plain
/// number is left as it is.
fn inert(value: &str) -> String {
    if value.starts_with(['=', '+', '-', '@', '\t', '\r']) && value.parse::<f64>().is_err() {
        format!("'{value}")
    } else {
        value.to_string()
    }
}

/// A whole input of at most `max` bytes, refused by its size before anything is allocated.
fn read(ctx: &Ctx, path: &Path, max: u64) -> Result<Vec<u8>, Error> {
    if std::fs::metadata(path)?.len() > max {
        return Err(Error::new("The file is too large"));
    }
    ctx.read(path)
}

fn save(ctx: &Ctx, source: &Path, ext: &str, bytes: &[u8]) -> Result<PathBuf, Error> {
    if ctx.cancelled() {
        return Err(Error::new("Conversion cancelled"));
    }
    let path = ctx.output(source, ext);
    std::fs::write(&path, bytes)?;
    Ok(path)
}

/// A file named inside another file may only be a plain name of a file lying next to it:
/// no folders, no drive, no address, no device, no link.
fn beside(source: &Path, name: &str, max: u64) -> Option<Vec<u8>> {
    let plain = !name.is_empty()
        && !name.contains(['/', '\\', ':'])
        && !name.starts_with('.')
        && !name.ends_with(['.', ' ']);
    if !plain {
        return None;
    }
    let path = source.parent()?.join(name);
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > max {
        return None;
    }
    std::fs::read(path).ok()
}
