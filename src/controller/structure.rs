//! `--structure`: reads the scene files of a project and asks the model for its map.

use crate::controller::reading::{read_each, read_into};
use crate::core::parallel::map_all;
use crate::core::path::extension;
use crate::model::ReadFile;
use crate::model::baseline::{self, Baseline};
use crate::model::configuration::Ignored;
use crate::model::error::Error;
use crate::model::instruction::{Advice, advice};
use crate::model::review::{Facts, Review, leave_out, review};
use crate::model::structure::{Construction, construction};
use crate::service::configuration::written_at;
use crate::service::cores::spare_a_core;
use crate::service::files::{listed_files, listed_readable_files, read_text_if_present};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

/// The manifest of an installed library.
const MANIFEST: &str = "pleamar-lib";

/// What `--structure` tells.
#[derive(Debug)]
pub struct Report {
    /// How the project is built.
    pub map: Construction,
    /// What is advised.
    pub advice: Advice,
    /// What is said of its configuration.
    pub review: Review,
}

/// The map of the project in `root`, with what its `configuration` does to it when the file
/// exists: `[project] ignore` is followed. Nothing is written.
///
/// # Errors
///
/// [`Error::Read`] when a folder or a file cannot be read, [`Error::Configuration`] when the
/// configuration is refused.
pub fn run(root: &Path, configuration: &Path) -> Result<Report, Error> {
    spare_a_core();
    let read = written_at(configuration)?;
    let (ignored, written) =
        read.map_or_else(|| (Ignored::default(), None), |(ignored, written)| (ignored, Some(written)));
    let files = listed_files(root, &ignored)?;
    let mut texts = BTreeMap::new();
    let scenes = files.iter().map(String::as_str).filter(|path| extension(path) == Some("plm"));
    read_into(root, scenes, &mut texts)?;
    let texts: Vec<(&str, &str)> = texts.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let reads = map_all(&texts, read_scene);

    // What was listed without the ignored folders was read: what cannot be read is in one of them.
    let (all_files, mut unread) =
        if ignored == Ignored::default() { (files.clone(), Vec::new()) } else { listed_readable_files(root, &files) };
    let kept: BTreeSet<&str> = files.iter().map(String::as_str).collect();
    let left_out: BTreeSet<&str> = all_files.iter().map(String::as_str).filter(|path| !kept.contains(path)).collect();
    let mut review_start = Review { path: shown(root, configuration), ignored: left_out.len(), ..Review::default() };
    let mut extra: Vec<(&str, String)> = Vec::new();
    let ignored_scenes: Vec<&str> = left_out.iter().copied().filter(|path| extension(path) == Some("plm")).collect();
    for (&path, text) in ignored_scenes.iter().zip(read_each(root, &ignored_scenes)) {
        match text {
            Ok(text) => extra.push((path, text)),
            Err(_) => unread.push(path.to_owned()),
        }
    }
    let notes = unread.iter().map(|path| format!("`{path}` cannot be read: the answers do not take it into account"));
    review_start.notes.extend(notes);

    // The map of what is judged, and that of everything: neither needs the other.
    let mut wanted = vec![(reads.clone(), libraries_of(&files))];
    if !extra.is_empty() {
        let extra: Vec<(&str, &str)> = extra.iter().map(|(path, text)| (*path, text.as_str())).collect();
        let mut every = reads.clone();
        every.extend(map_all(&extra, read_scene));
        every.sort_by_key(|read| read.source().path);
        wanted.push((every, libraries_of(&all_files)));
    }
    let mut built = map_all(&wanted, |(reads, libraries)| construction(reads, libraries)).into_iter();
    let mut map = built.next().unwrap_or_default();
    if let Some(full) = built.next() {
        leave_out(&mut review_start, &mut map, &full, &left_out);
    }

    let advice = advice(&reads, &map);
    let noted_faults = read_text_if_present(&root.join(baseline::FILE))?.filter(|_| written.is_some());
    let mut baseline = Vec::new();
    if let Some(text) = noted_faults {
        if let Ok(found) = Baseline::parse(&text) {
            baseline = found.entries();
        } else {
            review_start.notes.push(format!("{} cannot be read: its faults are not counted", baseline::FILE));
        }
    }
    let facts = Facts {
        written: written.as_ref(),
        files: &files,
        all_files: &all_files,
        baseline: &baseline,
        judgement: &advice.judgement,
    };
    let review = review(review_start, &facts);
    Ok(Report { map, advice, review })
}

/// The scene `path`, already read: every step takes it.
fn read_scene<'text>(&(path, text): &(&'text str, &'text str)) -> Arc<ReadFile<'text>> {
    let read = ReadFile::new(path, text);
    read.prepare();
    Arc::new(read)
}

/// The folders that hold a manifest.
fn libraries_of(files: &[String]) -> BTreeSet<String> {
    files
        .iter()
        .filter_map(|path| path.strip_suffix(MANIFEST))
        .filter(|folder| folder.is_empty() || folder.ends_with('/'))
        .map(|folder| folder.trim_end_matches('/').to_owned())
        .collect()
}

/// The configuration file as told: from the root of the project when it is in it.
fn shown(root: &Path, configuration: &Path) -> String {
    configuration.strip_prefix(root).unwrap_or(configuration).display().to_string()
}
