//! `--structure`: reads the scene files of a project and asks the model for its map.

use crate::core::path::extension;
use crate::model::error::Error;
use crate::model::instruction::{Advice, advice};
use crate::model::rule::Source;
use crate::model::structure::{Construction, construction};
use crate::service::configuration::ignored_by;
use crate::service::files::{listed_files, read_text};
use std::collections::BTreeSet;
use std::path::Path;

/// The manifest of an installed library.
const MANIFEST: &str = "pleamar-lib";

/// What `--structure` tells.
#[derive(Debug)]
pub struct Report {
    /// How the project is built.
    pub map: Construction,
    /// What is advised.
    pub advice: Advice,
}

/// The map of the project in `root`; `[project] ignore` of `configuration` is followed when the
/// file exists. Nothing is written.
///
/// # Errors
///
/// [`Error::Read`] when a folder or a file cannot be read, [`Error::Configuration`] when the
/// configuration is refused.
pub fn run(root: &Path, configuration: &Path) -> Result<Report, Error> {
    let ignored = ignored_by(configuration)?;
    let files = listed_files(root, &ignored)?;
    let libraries: BTreeSet<String> = files
        .iter()
        .filter_map(|path| path.strip_suffix(MANIFEST))
        .filter(|folder| folder.is_empty() || folder.ends_with('/'))
        .map(|folder| folder.trim_end_matches('/').to_owned())
        .collect();
    let mut texts = Vec::new();
    for path in files.iter().filter(|path| extension(path) == Some("plm")) {
        texts.push((path.as_str(), read_text(&root.join(path))?));
    }
    let sources: Vec<Source<'_>> = texts.iter().map(|(path, text)| Source { path, text }).collect();
    let map = construction(&sources, &libraries);
    let advice = advice(&sources, &map);
    Ok(Report { map, advice })
}
