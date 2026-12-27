//! `refused-argument`: what the logic gives to a function of the engine and that it refuses while the
//! scene runs: a file outside its folder, a loudspeaker opened as a microphone, two commands in one
//! `say`, an address instead of a file, a function sent with an event. An event that declares what it
//! carries and that is sent without all of it is asked about.

use crate::core::path::extension;
use crate::model::ReadFile;
use crate::model::configuration::NoOptions;
use crate::model::facts::luau_project::Project;
use crate::model::facts::refused::{Given, Refused, Sent, is_address, refused, sent};
use crate::model::finding::LineFinding;
use crate::model::maps::{Maps, logic};
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::source::Source;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Name of the kind of rule.
pub const NAME: &str = "refused-argument";

/// What the scenes declare that each event carries, by its name.
type Carried<'run> = BTreeMap<&'run str, Vec<&'run [String]>>;

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct RefusedArgument;

impl Configurable for RefusedArgument {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

/// What is said of an argument that the engine refuses.
fn argument_finding(one: &Refused) -> LineFinding {
    let what = format!("`{}` is given `{}`, which {}", one.call, one.text, one.reason);
    if one.is_sure {
        return LineFinding::new(one.line, what);
    }
    LineFinding::doubt(one.line, format!("{what}; is it what the engine gets here?"))
}

/// What is said of an event sent with `given`, when `carried` tells what the scenes declare.
fn event_finding(one: &Sent, carried: &Carried<'_>) -> Option<LineFinding> {
    let event = &one.event;
    let (names, ranks) = match &one.given {
        Given::Lost(what) => {
            let message = format!(
                "event `{event}` is sent with {what}, which reaches nobody: an event carries numbers, texts, booleans and \
                 tables, send one of these"
            );
            return Some(LineFinding::new(one.line, message));
        }
        Given::Values(values) => values.as_ref()?,
    };
    // `Weather.ask` is the event `ask` of what is called `Weather`.
    let declared = carried.get(event.rsplit('.').next().unwrap_or(event))?;
    let lacking = |wanted: &[String]| -> Vec<String> {
        let by_place = if names.is_empty() { *ranks } else { 0 };
        wanted.iter().skip(by_place).filter(|name| !names.contains(name)).map(|name| format!("`{name}`")).collect()
    };
    // Several events of this name: the one that lacks the least is the one meant.
    let all = declared.iter().map(|wanted| lacking(wanted));
    let missing = all.reduce(|least, other| if other.len() < least.len() { other } else { least })?;
    if missing.is_empty() {
        return None;
    }
    let message = format!(
        "event `{event}` is sent without {}, which its declaration says that it carries: is it left out on purpose?",
        missing.join(", ")
    );
    Some(LineFinding::doubt(one.line, message))
}

/// The images that a scene asks to a machine of the network.
fn pictures(read: &ReadFile<'_>) -> Vec<LineFinding> {
    let far = read.said().pictures.iter().filter(|(path, _)| is_address(path));
    let told = far.map(|(path, line)| {
        let message =
            format!("`{path}` is an address: the engine only reads the images of this machine, so nothing is drawn; download it first");
        LineFinding::new(*line, message)
    });
    told.collect()
}

impl Rule for RefusedArgument {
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

impl ReadingRule for RefusedArgument {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let reads = maps.cut(files);
        let is_scene = |read: &&Arc<ReadFile<'files>>| extension(read.source().path) == Some("plm");
        let mut carried = Carried::new();
        for (name, values) in reads.iter().filter(is_scene).flat_map(|read| &read.said().carried) {
            carried.entry(name.as_str()).or_default().push(values);
        }
        let logic = logic(&reads);
        let project = Project::new(logic.iter().map(|(_, file)| (file.code(), file.script())).collect());
        let number = |rank: usize| logic.get(rank).map(|(file, _)| *file);
        let mut findings: Vec<(usize, LineFinding)> = Vec::new();
        findings.extend(refused(&project).iter().filter_map(|one| Some((number(one.file)?, argument_finding(one)))));
        let events = sent(&project);
        findings.extend(events.iter().filter_map(|one| Some((number(one.file)?, event_finding(one, &carried)?))));
        for (file, read) in reads.iter().enumerate().filter(|(_, read)| is_scene(read)) {
            findings.extend(pictures(read).into_iter().map(|finding| (file, finding)));
        }
        // A call may be reached with the same text by several ways: told once.
        findings.sort_by(|(left, one), (right, other)| {
            (left, one.line, &one.message).cmp(&(right, other.line, &other.message))
        });
        findings.dedup();
        findings
    }
}
