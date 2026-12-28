//! The picture family. Nothing offered yet.

use std::path::PathBuf;

use crate::{Ctx, Error, Family, Job, Kind, Offer};

pub(crate) const FAMILY: Family = Family {
    offers,
    run,
    settings: &[],
};

pub fn offers(_inputs: &[Kind], _count: usize) -> Vec<Offer> {
    Vec::new()
}

pub fn run(_job: &Job, _ctx: &Ctx) -> Result<Vec<PathBuf>, Error> {
    Err(Error::new("These files cannot be converted like that"))
}
