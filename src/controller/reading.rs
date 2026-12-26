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

/// Adds to `texts` those of `paths` that it does not have yet and that can be read.
pub(super) fn read_present<'path>(
    root: &Path,
    paths: impl IntoIterator<Item = &'path str>,
    texts: &mut BTreeMap<String, String>,
) {
    let wanted = missing(paths, texts);
    let read = wanted.iter().zip(read_each(root, &wanted));
    texts.extend(read.filter_map(|(path, text)| Some(((*path).to_owned(), text.ok()?))));
}

/// The `paths` that `texts` does not have, each once, in their order.
fn missing<'path>(paths: impl IntoIterator<Item = &'path str>, texts: &BTreeMap<String, String>) -> Vec<&'path str> {
    let wanted: BTreeSet<&str> = paths.into_iter().filter(|path| !texts.contains_key(*path)).collect();
    wanted.into_iter().collect()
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
    let wanted = missing(paths, texts);
    for (path, text) in wanted.iter().zip(read_each(root, &wanted)) {
        texts.insert((*path).to_owned(), text?);
    }
    Ok(())
}
