//! `layer-call`: a call that goes up the folders (`model::layers`).
//!
//! For a folder whose order is written in `orders`, that order decides alone: each call to a stage
//! above or beside is a fault, and a stage the order does not name is one too; the `require` of the
//! Luau files count there like calls. For the other folders the order is the way most calls go: when
//! a pair of stages has a clear direction, each call against it is a fault; when its direction is
//! shared, one doubt is told. A circle of three stages or more, and a stage that calls over the one
//! between, are doubts too. Each finding on a call tells its ways out ([`ways_out`]).

mod ways_out;

use crate::core::path::extension;
use crate::model::facts::links::Links;
use crate::model::finding::LineFinding;
use crate::model::layers::{Breach, FileLink, Folder, Pair, Site, folders, links_with};
use crate::model::maps::Maps;
use crate::model::orders::{Order, OrderOption, orders_of};
use crate::model::rule::{Allowed, Configurable, ReadingRule, Rule};
use crate::model::rules::common::{limit, links_of, require_links, with_file_index};
use crate::model::source::Source;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use ways_out::{Fault, WaysOut};

/// Name of the kind of rule.
pub const NAME: &str = "layer-call";

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct LayerCall {
    orders: Vec<Order>,
    maximum_exceptions: usize,
}

/// From how many exceptions between two stages the written order is asked about, unless the option
/// `max_exceptions` says otherwise.
const DEFAULT_MAXIMUM_EXCEPTIONS: usize = 3;

/// The reason of each exception, by its file and its line.
type Places<'run> = BTreeMap<(&'run str, usize), &'run str>;

/// The options of the rule.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    #[serde(default)]
    orders: Vec<OrderOption>,
    #[serde(rename = "max_exceptions")]
    maximum_exceptions: Option<toml::Value>,
}

impl Configurable for LayerCall {
    type Options = Options;

    fn configured(options: Options) -> Result<Self, String> {
        let maximum_exceptions = limit(options.maximum_exceptions, "max_exceptions", DEFAULT_MAXIMUM_EXCEPTIONS)?;
        Ok(Self { orders: orders_of(options.orders)?, maximum_exceptions })
    }
}

/// What is found on one line.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Found<'folders> {
    site: &'folders Site,
    is_doubt: bool,
    message: String,
    /// The two stages of the call, when a call is what is wrong.
    way: Option<(&'folders str, &'folders str)>,
    /// Whether a written order forbids that call.
    is_written: bool,
    /// The stage that the written order does not name, when that is what is wrong.
    unplaced: Option<&'folders str>,
}

impl<'folders> Found<'folders> {
    /// A sure fault told on `site`.
    fn new(site: &'folders Site, message: String) -> Self {
        Self { site, is_doubt: false, message, way: None, is_written: false, unplaced: None }
    }

    /// The call that is wrong.
    fn fault(&self) -> Option<Fault> {
        let (from, to) = self.way?;
        let Site { path, line } = self.site.clone();
        Some(Fault { path, line, caller: from.to_owned(), called: to.to_owned(), is_doubt: self.is_doubt })
    }
}

/// The findings of one pair.
fn of_pair(pair: &Pair) -> Vec<Found<'_>> {
    let Pair { upper, lower, forward, backward, .. } = pair;
    let found = |is_doubt, message: &str| {
        let message = message.to_owned();
        move |site| Found { is_doubt, way: Some((lower.as_str(), upper.as_str())), ..Found::new(site, message.clone()) }
    };
    if pair.is_clear() {
        let message = format!(
            "`{lower}` calls `{upper}`, against the layers: {} this way, {forward} the other way",
            links_of(*backward)
        );
        pair.backward_sites.iter().map(found(false, &message)).collect()
    } else {
        let message = format!(
            "`{lower}` and `{upper}` call each other: {} from `{lower}` to `{upper}`, {} back: which one is below?",
            links_of(*backward),
            links_of(*forward)
        );
        pair.backward_sites.first().map(found(true, &message)).into_iter().collect()
    }
}

/// The findings of one breach of the written order of `folder`.
fn of_breach<'folder>(folder: &str, breach: &'folder Breach) -> Vec<Found<'folder>> {
    match breach {
        Breach::Forbidden { caller, called, is_same_rank, sites, .. } => {
            let place = if *is_same_rank { "both have the same rank" } else { "it is above" };
            let message = format!("`{caller}` calls `{called}`, which the written order forbids: {place}");
            let way = Some((caller.as_str(), called.as_str()));
            sites.iter().map(|site| Found { way, is_written: true, ..Found::new(site, message.clone()) }).collect()
        }
        Breach::Unplaced { stage, site } => {
            let folder = if folder.is_empty() { "." } else { folder };
            let Site { path, line } = site;
            let message = format!(
                "`{stage}` has no place in the written order of `{folder}/`, and none of its calls is judged (the \
                 first: `{path}:{line}`): give it one in `stages`"
            );
            vec![Found { unplaced: Some(stage), ..Found::new(site, message) }]
        }
    }
}

/// The findings of one folder.
fn of_folder(folder: &Folder) -> Vec<Found<'_>> {
    if let Some(breaches) = &folder.written {
        return breaches.iter().flat_map(|breach| of_breach(&folder.folder, breach)).collect();
    }
    let mut found: Vec<_> = folder.pairs.iter().flat_map(of_pair).collect();
    for one in &folder.loops {
        let message = format!(
            "layers in a circle: {}; this is its weakest step ({}): which call is wrong?",
            one.round(|stage| format!("`{stage}`")),
            links_of(one.links)
        );
        let way = one.stages.first().zip(one.stages.get(1)).map(|(caller, called)| (caller.as_str(), called.as_str()));
        found.push(Found { is_doubt: true, way, ..Found::new(&one.site, message) });
    }
    for one in &folder.skips {
        let message = format!(
            "`{}` calls `{}` over `{}`, which calls it: should this go through `{}`?",
            one.upper, one.lower, one.over, one.over
        );
        let way = Some((one.upper.as_str(), one.lower.as_str()));
        found.push(Found { is_doubt: true, way, ..Found::new(&one.site, message) });
    }
    found
}

/// The calls of `links` that are wrong under `orders`.
fn faults(links: &[FileLink<'_>], orders: &[Order]) -> BTreeSet<Fault> {
    let folders = folders(links.iter().copied(), orders);
    folders.iter().flat_map(of_folder).filter_map(|found| found.fault()).collect()
}

impl Rule for LayerCall {
    fn several_files(&self) -> bool {
        true
    }

    fn cache_inputs(&self) -> Option<Vec<String>> {
        Some(Vec::new())
    }

    fn check(&self, _: &str) -> Vec<LineFinding> {
        Vec::new()
    }

    fn check_files(&self, files: &[Source<'_>]) -> Vec<(usize, LineFinding)> {
        self.check_read_files(files, &Maps::default())
    }
}

impl ReadingRule for LayerCall {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let scenes: Vec<Source<'files>> =
            files.iter().copied().filter(|source| extension(source.path) == Some("plm")).collect();
        let mapped = maps.of(&scenes, &BTreeSet::new());
        let (links, reads) = (Links::new(files, maps.installed()), maps.cut(files));
        // Without a written order the Luau files say nothing here: they are not looked at.
        let requires = (!self.orders.is_empty()).then(|| require_links(&links, &reads, mapped.map()).1);
        let calls = links_with(mapped.map(), requires.into_iter().flatten(), &self.orders);
        let folders = folders(calls.iter().copied(), &self.orders);
        // Two calls of one line that say the same thing are one finding.
        let found: BTreeSet<Found<'_>> = folders.iter().flat_map(of_folder).collect();
        let is_fault = |one: &Found<'_>| !one.is_doubt && one.way.is_some();
        let ways = found.iter().any(is_fault).then(|| {
            let project = (mapped.map(), mapped.files());
            WaysOut::new(project, &maps.read(&scenes), (&calls, &folders), (faults, &self.orders))
        });
        let findings = found.into_iter().map(|one| {
            if let Some(stage) = one.unplaced {
                return (one.site.path.clone(), LineFinding::of_setting(stage.to_owned(), one.message));
            }
            let fault = one.fault();
            let options = ways.as_ref().zip(fault.as_ref()).map(|(ways, fault)| ways.of(fault));
            let finding = if one.is_doubt { LineFinding::doubt } else { LineFinding::new };
            let stages = one.way.filter(|_| one.is_written).map(|(from, to)| (from.to_owned(), to.to_owned()));
            let finding = finding(one.site.line, one.message).with_options(options.unwrap_or_default()).between(stages);
            (one.site.path.clone(), if fault.is_some() { finding.or_allowed() } else { finding })
        });
        with_file_index(files, findings)
    }

    /// Whether a written order is still the right one, once per two stages with too many exceptions,
    /// whichever way the calls go. The order itself is never changed.
    fn asked(&self, allowed: &[Allowed<'_>]) -> Vec<(String, String)> {
        let mut between: BTreeMap<(&str, &str), Places<'_>> = BTreeMap::new();
        for one in allowed {
            let (from, to) = (one.stages.0.as_str(), one.stages.1.as_str());
            let places = between.entry((from.min(to), from.max(to))).or_default();
            places.insert((one.path, one.line), &one.reason);
        }
        between.retain(|_, places| places.len() >= self.maximum_exceptions);
        let asked = between.into_iter().map(|((first, second), places)| {
            let told: Vec<String> =
                places.iter().map(|((path, line), reason)| format!("{path}:{line} ({reason})")).collect();
            let question = format!(
                "exceptions between `{first}` and `{second}` ({}): {}; is the written order still the right one?",
                places.len(),
                told.join(", ")
            );
            (first.to_owned(), question)
        });
        asked.collect()
    }
}
