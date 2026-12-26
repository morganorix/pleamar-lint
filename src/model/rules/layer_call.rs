//! `layer-call`: a call that goes up the folders. The order of the folders is not declared: it is
//! the way most calls go (`model::layers`). When a pair of stages has a clear direction, each call
//! against it is a fault; when its direction is shared, one doubt is told. A circle of three stages
//! or more, and a stage that calls over the one between, are doubts too.

use crate::core::path::extension;
use crate::model::configuration::NoOptions;
use crate::model::finding::LineFinding;
use crate::model::layers::{Folder, Pair, Site, layers};
use crate::model::maps::Maps;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::rules::common::with_file_index;
use crate::model::source::Source;
use std::collections::BTreeSet;

/// Name of the kind of rule.
pub const NAME: &str = "layer-call";

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct LayerCall;

impl Configurable for LayerCall {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

/// `number` links.
fn links(number: usize) -> String {
    if number == 1 { "1 link".to_owned() } else { format!("{number} links") }
}

/// The findings of one pair, each with its place: what says whether it is a doubt, then its message.
fn of_pair(pair: &Pair) -> Vec<(&Site, bool, String)> {
    let Pair { upper, lower, forward, backward, .. } = pair;
    if pair.is_clear() {
        let message = format!(
            "`{lower}` calls `{upper}`, against the layers: {} this way, {forward} the other way",
            links(*backward)
        );
        pair.backward_sites.iter().map(|site| (site, false, message.clone())).collect()
    } else {
        let message = format!(
            "`{lower}` and `{upper}` call each other: {} from `{lower}` to `{upper}`, {} back: which one is below?",
            links(*backward),
            links(*forward)
        );
        pair.backward_sites.first().map(|site| (site, true, message)).into_iter().collect()
    }
}

/// The findings of one folder.
fn of_folder(folder: &Folder) -> Vec<(&Site, bool, String)> {
    let mut found: Vec<_> = folder.pairs.iter().flat_map(of_pair).collect();
    for one in &folder.loops {
        let message = format!(
            "layers in a circle: {}; this is its weakest step ({}): which call is wrong?",
            one.round(|stage| format!("`{stage}`")),
            links(one.links)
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
        let folders = layers(maps.of(&scenes, &BTreeSet::new()).map());
        // Two calls of one line that say the same thing are one finding.
        let found: BTreeSet<(&Site, bool, String)> = folders.iter().flat_map(of_folder).collect();
        let findings = found.into_iter().map(|(site, is_doubt, message)| {
            let finding = if is_doubt { LineFinding::doubt } else { LineFinding::new };
            (site.path.clone(), finding(site.line, message))
        });
        with_file_index(files, findings)
    }
}
