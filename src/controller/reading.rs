//! The files a run judges, read from the disk on several cores: the only place that reads them.

use crate::core::parallel::map_all;
use crate::model::error::Error;
use crate::service::files::read_text;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The text of each of `paths`, from `root`, or why it cannot be read, in their order.
pub(super) fn read_each(root: &Path, paths: &[&str]) -> Vec<Result<String, Error>> {
    map_all(paths, |path| read_text(&root.join(path)))
}

/// Adds to `texts` those of `paths` that it does not have yet.
///
/// # Errors
///
/// [`Error::Read`] of the first of `paths`, in their order, that cannot be read.
pub(super) fn read_into<'path>(
    root: &Path,
    paths: impl IntoIterator<Item = &'path str>,
    texts: &mut BTreeMap<String, String>,
) -> Result<(), Error> {
    let wanted: BTreeSet<&str> = paths.into_iter().filter(|path| !texts.contains_key(*path)).collect();
    let wanted: Vec<&str> = wanted.into_iter().collect();
    for (path, text) in wanted.iter().zip(read_each(root, &wanted)) {
        texts.insert((*path).to_owned(), text?);
    }
    Ok(())
}
