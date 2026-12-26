//! `layer-call`: a call that goes up the folders (`model::layers`).
//!
//! For a folder whose order is written in `orders`, that order decides alone: each call to a stage
//! above or beside is a fault, and a stage the order does not name is one too; the `require` of the
//! Luau files count there like calls. For the other folders the order is the way most calls go: when
//! a pair of stages has a clear direction, each call against it is a fault; when its direction is
//! shared, one doubt is told. A circle of three stages or more, and a stage that calls over the one
//! between, are doubts too.

use crate::core::path::extension;
use crate::model::facts::links::Links;
use crate::model::finding::LineFinding;
use crate::model::layers::{Breach, Folder, Pair, Site, layers_with};
use crate::model::maps::Maps;
use crate::model::orders::{Order, OrderOption, orders_of};
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::rules::common::{links_of, require_links, with_file_index};
use crate::model::source::Source;
use serde::Deserialize;
use std::collections::BTreeSet;

/// Name of the kind of rule.
pub const NAME: &str = "layer-call";

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct LayerCall {
    orders: Vec<Order>,
}

/// The options of the rule.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    #[serde(default)]
    orders: Vec<OrderOption>,
}

impl Configurable for LayerCall {
    type Options = Options;

    fn configured(options: Options) -> Result<Self, String> {
        Ok(Self { orders: orders_of(options.orders)? })
    }
}

/// The findings of one pair, each with its place: what says whether it is a doubt, then its message.
fn of_pair(pair: &Pair) -> Vec<(&Site, bool, String)> {
    let Pair { upper, lower, forward, backward, .. } = pair;
    if pair.is_clear() {
        let message = format!(
            "`{lower}` calls `{upper}`, against the layers: {} this way, {forward} the other way",
            links_of(*backward)
        );
        pair.backward_sites.iter().map(|site| (site, false, message.clone())).collect()
    } else {
        let message = format!(
            "`{lower}` and `{upper}` call each other: {} from `{lower}` to `{upper}`, {} back: which one is below?",
            links_of(*backward),
            links_of(*forward)
        );
        pair.backward_sites.first().map(|site| (site, true, message)).into_iter().collect()
    }
}

/// The findings of one breach of the written order of `folder`.
fn of_breach<'folder>(folder: &str, breach: &'folder Breach) -> Vec<(&'folder Site, bool, String)> {
    match breach {
        Breach::Forbidden { caller, called, is_same_rank, sites, .. } => {
            let place = if *is_same_rank { "both have the same rank" } else { "it is above" };
            let message = format!("`{caller}` calls `{called}`, which the written order forbids: {place}");
            sites.iter().map(|site| (site, false, message.clone())).collect()
        }
        Breach::Unplaced { stage, site } => {
            let folder = if folder.is_empty() { "." } else { folder };
            let message =
                format!("`{stage}` has no place in the written order of `{folder}/`: give it one in `stages`");
            vec![(site, false, message)]
        }
    }
}

/// The findings of one folder.
fn of_folder(folder: &Folder) -> Vec<(&Site, bool, String)> {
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
        found.push((&one.site, true, message));
    }
    for one in &folder.skips {
        let message = format!(
            "`{}` calls `{}` over `{}`, which calls it: should this go through `{}`?",
            one.upper, one.lower, one.over, one.over
        );
        found.push((&one.site, true, message));
    }
    found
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
        let (links, reads) = (Links::new(files), maps.cut(files));
        // Without a written order the Luau files say nothing here: they are not looked at.
        let requires = (!self.orders.is_empty()).then(|| require_links(&links, &reads, mapped.map()).1);
        let folders = layers_with(mapped.map(), requires.into_iter().flatten(), &self.orders);
        // Two calls of one line that say the same thing are one finding.
        let found: BTreeSet<(&Site, bool, String)> = folders.iter().flat_map(of_folder).collect();
        let findings = found.into_iter().map(|(site, is_doubt, message)| {
            let finding = if is_doubt { LineFinding::doubt } else { LineFinding::new };
            (site.path.clone(), finding(site.line, message))
        });
        with_file_index(files, findings)
    }
}
