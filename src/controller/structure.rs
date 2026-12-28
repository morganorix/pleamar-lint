//! `--structure`: reads the scene files of a project and asks the model for its map, or gives back
//! what was answered for the same project.

use crate::controller::reading::{read_each, read_into};
use crate::core::fingerprint::{fingerprint, joined};
use crate::core::parallel::map_all;
use crate::core::path::extension;
use crate::model::baseline::{self, Baseline};
use crate::model::configuration::{Ignored, ProjectTable, Written};
use crate::model::error::Error;
use crate::model::exception;
use crate::model::finding::Finding;
use crate::model::folders::folder_review;
use crate::model::format::Format;
use crate::model::installed::Installed;
use crate::model::instruction::{Advice, Given, advice};
use crate::model::maps::Maps;
use crate::model::orders::{Layering, Order, placed, written_orders};
use crate::model::review::{Facts, Review, leave_out, review};
use crate::model::rules::{ActiveRule, check_read_together, layer_call, rules_of_kind};
use crate::model::source::Source;
use crate::model::structure::{Construction, construction};
use crate::model::{ReadFile, hidden_in};
use crate::service::cache::Cache;
use crate::service::configuration::written_in;
use crate::service::cores::spare_a_core;
use crate::service::files::{listed_files, listed_readable_files, read_text_if_present};
use crate::service::git::Repository;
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

/// What `--structure` prints for the project in `root`, with what its `configuration` does to it
/// when the file exists: `[project] ignore` is followed. `render` makes the lines of a report in
/// `format`. With `cache`, the lines kept under git's folder for the same [`key`] are given back
/// without reading the scenes again. Nothing is written in the project.
///
/// # Errors
///
/// [`Error::Read`] when a folder or a file cannot be read, [`Error::Configuration`] when the
/// configuration is refused.
pub fn run(
    root: &Path,
    configuration: &Path,
    format: Format,
    cache: bool,
    render: impl FnOnce(&Report) -> Vec<String>,
) -> Result<Vec<String>, Error> {
    spare_a_core();
    let inputs = gather(root, configuration)?;
    // Without the content of the program, a changed program could not be told: no cache then.
    let repository = cache.then(|| Repository::open(root).ok()).flatten();
    let kept = repository.and_then(|repository| {
        let cache = Cache::new(&repository.data_folder);
        let key = key(cache.running_program()?, format, &inputs);
        Some((cache, key))
    });
    if let Some(lines) = kept.as_ref().and_then(|(cache, key)| cache.structure(key)) {
        return Ok(lines);
    }
    let lines = answer(inputs, render);
    if let Some((cache, key)) = kept {
        cache.remember_structure(&key, &lines);
    }
    Ok(lines)
}

/// Everything read from the disk for one answer: [`answer`] takes nothing else.
struct Inputs {
    /// The configuration file as told.
    shown: String,
    /// The text of the configuration, when the file exists.
    configuration: Option<String>,
    written: Option<Written>,
    /// The folders that take another place once installed.
    installed: Installed,
    /// The files of the project, without the ignored ones.
    files: Vec<String>,
    /// The text of each scene among `files`.
    texts: BTreeMap<String, String>,
    /// The rules that hold the written orders of the folders.
    ordering: Vec<ActiveRule>,
    /// The text of each Luau file among `files` that one of them reads.
    luau_texts: BTreeMap<String, String>,
    /// The ignored files too.
    all_files: Vec<String>,
    /// The files of `all_files` that are not in `files`.
    left_out: BTreeSet<String>,
    /// The text of each ignored scene that can be read.
    ignored_texts: BTreeMap<String, String>,
    /// What cannot be read among the ignored folders and scenes.
    unread: Vec<String>,
    /// The text of the baseline, when it counts.
    baseline: Option<String>,
}

/// Reads all that an answer is made of, the scenes of the ignored folders included.
fn gather(root: &Path, configuration: &Path) -> Result<Inputs, Error> {
    let text = read_text_if_present(configuration)?;
    let read = text.as_deref().map(|text| written_in(configuration, text)).transpose()?;
    let (ProjectTable { ignored, installed }, written) =
        read.map_or_else(|| (ProjectTable::default(), None), |(project, written)| (project, Some(written)));
    let files = listed_files(root, &ignored)?;
    let mut texts = BTreeMap::new();
    let scenes = files.iter().map(String::as_str).filter(|path| extension(path) == Some("plm"));
    read_into(root, scenes, &mut texts)?;

    // What was listed without the ignored folders was read: what cannot be read is in one of them.
    let (all_files, mut unread) =
        if ignored == Ignored::default() { (files.clone(), Vec::new()) } else { listed_readable_files(root, &files) };
    let kept: BTreeSet<&str> = files.iter().map(String::as_str).collect();
    let left_out: BTreeSet<String> = all_files.iter().filter(|path| !kept.contains(path.as_str())).cloned().collect();
    let ignored_scenes: Vec<&str> =
        left_out.iter().map(String::as_str).filter(|path| extension(path) == Some("plm")).collect();
    let mut ignored_texts = BTreeMap::new();
    for (&path, text) in ignored_scenes.iter().zip(read_each(root, &ignored_scenes)) {
        match text {
            Ok(text) => {
                ignored_texts.insert(path.to_owned(), text);
            }
            Err(_) => unread.push(path.to_owned()),
        }
    }
    // Read for the exceptions to a written order only.
    let ordering = text.as_deref().map(ordering_rules).unwrap_or_default();
    let is_ordered = |path: &&str| extension(path) == Some("luau") && ordering.iter().any(|rule| rule.reads(path));
    let ordered: Vec<&str> = files.iter().map(String::as_str).filter(is_ordered).collect();
    let mut luau_texts = BTreeMap::new();
    for (&path, text) in ordered.iter().zip(read_each(root, &ordered)) {
        match text {
            Ok(text) => _ = luau_texts.insert(path.to_owned(), text),
            Err(_) => unread.push(path.to_owned()),
        }
    }
    let noted_faults = read_text_if_present(&root.join(baseline::FILE))?.filter(|_| written.is_some());
    Ok(Inputs {
        shown: shown(root, configuration),
        configuration: text,
        written,
        installed,
        files,
        texts,
        ordering,
        luau_texts,
        all_files,
        left_out,
        ignored_texts,
        unread,
        baseline: noted_faults,
    })
}

/// The key of an answer. It covers all that can change it:
///
/// - the program (the fingerprint of the binary);
/// - the form of the output, text or JSON;
/// - the path of the configuration as told;
/// - the text of the configuration, or that there is none: it holds the `[project]` table;
/// - each listed path, without the ignored ones and with them: what git ignores, a file added, removed
///   or renamed, and the manifests that make a folder a library all change these lists;
/// - the content of each scene read, the ignored ones included;
/// - the content of each Luau file read for the exceptions to a written order;
/// - what could not be read;
/// - the text of the baseline, or that it does not count.
///
/// The dates of the files are not part of it: only what is read is.
fn key(program: String, format: Format, inputs: &Inputs) -> String {
    // `written`, `installed`, `ordering` and `left_out` follow from the others.
    let Inputs {
        shown,
        configuration,
        written: _,
        installed: _,
        files,
        texts,
        ordering: _,
        luau_texts,
        all_files,
        left_out: _,
        ignored_texts,
        unread,
        baseline,
    } = inputs;
    let form = if format == Format::Json { "json" } else { "text" };
    let mut parts = vec![program, form.to_owned(), shown.clone()];
    // Each list starts with its length, so that none can be taken for the next one.
    for optional in [configuration, baseline] {
        parts.push(usize::from(optional.is_some()).to_string());
        parts.extend(optional.clone());
    }
    for list in [files, all_files, unread] {
        parts.push(list.len().to_string());
        parts.extend(list.iter().cloned());
    }
    for read in [texts, ignored_texts, luau_texts] {
        parts.push(read.len().to_string());
        let read: Vec<(&String, &String)> = read.iter().collect();
        let contents = map_all(&read, |(_, text)| fingerprint(text.as_bytes()));
        parts.extend(read.iter().zip(contents).flat_map(|((path, _), content)| [(*path).clone(), content]));
    }
    fingerprint(joined(&parts).as_bytes())
}

/// The orders of the folders that `configuration` writes, and what is not told of them. A rule turned off
/// still has a name.
fn layering_of(configuration: &str) -> (Layering, Vec<String>) {
    let rules = written_orders(configuration, layer_call::NAME);
    let first = rules.iter().find(|rule| rule.is_enabled).or_else(|| rules.first());
    let (rule, is_disabled) = (first.map(|rule| rule.name.clone()), first.is_some_and(|rule| !rule.is_enabled));
    let mut orders: Vec<(String, Order)> = Vec::new();
    let mut notes = Vec::new();
    for rule in rules.into_iter().filter(|rule| rule.is_enabled) {
        for one in rule.orders {
            let folder = &one.order.folder;
            if let Some((other, _)) = orders.iter().find(|(_, order)| order.folder == *folder) {
                let name = &rule.name;
                notes.push(format!(
                    "`{other}` and `{name}` both write an order for the folder `{folder}`: only that of `{other}` is \
                     told here, each checks its own"
                ));
            } else {
                orders.push((rule.name.clone(), one.order));
            }
        }
    }
    (Layering { orders: orders.into_iter().map(|(_, order)| order).collect(), rule, is_disabled }, notes)
}

/// The rules that hold the written orders of `configuration` and that are turned on.
fn ordering_rules(configuration: &str) -> Vec<ActiveRule> {
    let written = written_orders(configuration, layer_call::NAME);
    let mut rules = rules_of_kind(configuration, layer_call::NAME);
    rules.retain(|rule| written.iter().any(|one| one.name == rule.name() && !one.orders.is_empty()));
    rules
}

/// What `rules` ask about the written orders of the `configuration` told as `path`, after the exceptions
/// that `texts` hold: the questions of a run that checks everything. Some folders take another place once `installed`.
fn questions(
    rules: &[ActiveRule],
    texts: &BTreeMap<&str, &str>,
    installed: &Installed,
    path: &str,
    configuration: &str,
) -> Vec<Finding> {
    let written = written_orders(configuration, layer_call::NAME);
    let asked = rules.iter().flat_map(|rule| {
        let files = texts.iter().filter(|(path, _)| rule.reads(path));
        let files: Vec<Source<'_>> = files.map(|(&path, &text)| Source { path, text }).collect();
        // The calls are looked at only where an exception may allow one.
        if files.iter().any(|source| source.text.contains(exception::MARKER)) {
            check_read_together(rule, &files, &[rule.name()], &Maps::default().with_installed(installed.clone()))
        } else {
            Vec::new()
        }
    });
    let mut asked: Vec<Finding> = asked
        .filter(|one| one.is_unplaced() && one.doubt)
        .map(|finding| placed(finding, &written, path, configuration))
        .collect();
    asked.sort();
    asked
}

/// The report on what was read, in the lines that `render` makes, where no secret of the scenes is told.
fn answer(inputs: Inputs, render: impl FnOnce(&Report) -> Vec<String>) -> Vec<String> {
    let Inputs {
        shown,
        configuration,
        written,
        installed,
        files,
        texts,
        ordering,
        luau_texts,
        all_files,
        left_out,
        ignored_texts,
        unread,
        baseline: baseline_text,
    } = inputs;
    let texts: Vec<(&str, &str)> = texts.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let reads = map_all(&texts, read_scene);

    let left_out: BTreeSet<&str> = left_out.iter().map(String::as_str).collect();
    let (layering, unsaid) = configuration.as_deref().map(layering_of).unwrap_or_default();
    let orders = layering.orders.clone();
    let every: BTreeMap<&str, &str> =
        texts.iter().copied().chain(luau_texts.iter().map(|(path, text)| (path.as_str(), text.as_str()))).collect();
    let asked = questions(&ordering, &every, &installed, &shown, configuration.as_deref().unwrap_or_default());
    let mut review_start = Review { path: shown, ignored: left_out.len(), layering, ..Review::default() };
    let notes = unread.iter().map(|path| format!("`{path}` cannot be read: the answers do not take it into account"));
    review_start.notes.extend(notes);
    review_start.notes.extend(unsaid);
    review_start.notes.extend(asked.into_iter().map(|one| format!("{}:{}: {}", one.path, one.line, one.message)));

    // The map of what is judged, and that of everything: neither needs the other.
    let mut wanted = vec![(reads.clone(), libraries_of(&files))];
    if !ignored_texts.is_empty() {
        let extra: Vec<(&str, &str)> =
            ignored_texts.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
        let mut every = reads.clone();
        every.extend(map_all(&extra, read_scene));
        every.sort_by_key(|read| read.source().path);
        wanted.push((every, libraries_of(&all_files)));
    }
    let mut built = map_all(&wanted, |(reads, libraries)| construction(reads, libraries, &installed)).into_iter();
    let mut map = built.next().unwrap_or_default();
    if let Some(full) = built.next() {
        leave_out(&mut review_start, &mut map, &full, &left_out);
    }

    let advice = advice(&reads, &map, Given { folders: folder_review(&files, &map), orders: &orders, files: &files });
    let mut baseline = Vec::new();
    if let Some(text) = baseline_text {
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
    let lines = render(&Report { map, advice, review });
    lines.into_iter().map(|line| hidden_in(&reads, line)).collect()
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
pub(super) fn shown(root: &Path, configuration: &Path) -> String {
    configuration.strip_prefix(root).unwrap_or(configuration).display().to_string()
}
