//! What the configuration of a project does to what is judged: the ignored files a scene reaches,
//! and what its rules hide or freeze. Information, never a fault; nothing is read here.

use crate::core::path::extension;
use crate::core::pattern::Pattern;
use crate::model::baseline::Entry;
use crate::model::configuration::{Setting, Written, WrittenRule};
use crate::model::rules::{duplicate, function_length, literal_outside_let, nesting_depth, similar_code};
use crate::model::structure::Construction;
use crate::model::values::Judgement;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// How many remarks are told at most.
const SHOWN: usize = 10;

/// A limit is told when it is beyond this many times the default of its rule.
const LOOSE_FACTOR: usize = 2;

/// A file named in a message or an option. A pattern (`*.plm`) or a regular expression
/// (`\.plm`) names none.
static NAMED_FILE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9_./-]*[A-Za-z0-9_-]\.(?:plm|luau)\b").ok());

/// How grave a remark is: the first ones are told first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Gravity {
    /// It distorts the analysis.
    Distorts,
    /// It hides faults.
    Hides,
    /// It freezes a choice that may be wrong.
    Freezes,
}

/// One thing to say about a line of the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remark {
    /// How grave it is.
    pub gravity: Gravity,
    /// The line it is about.
    pub line: usize,
    /// The header of the rule of that line.
    header: Option<usize>,
    /// What is seen.
    pub seen: String,
    /// Why it counts.
    pub why: String,
    /// What is proposed.
    pub fix: String,
}

/// What is told of the configuration of a project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Review {
    /// The file, as shown.
    pub path: String,
    /// Whether that file exists.
    pub is_found: bool,
    /// How many files the configuration ignores.
    pub ignored: usize,
    /// Those of them that a scene reaches.
    pub reached: Vec<String>,
    /// The remarks, the gravest first.
    pub remarks: Vec<Remark>,
    /// How many remarks are left out.
    pub more: usize,
    /// How many are kept on purpose, with a comment.
    pub kept: usize,
    /// What is only told: nothing to fix.
    pub notes: Vec<String>,
}

/// Marks in `map`, built without the ignored files, what `full`, built with them, reaches among
/// `left_out`; gives the ignored files that a scene reaches.
pub fn leave_out(map: &mut Construction, full: &Construction, left_out: &BTreeSet<&str>) -> Vec<String> {
    let mut reached = BTreeSet::new();
    let mut kept = BTreeMap::new();
    for scene in &full.scenes {
        // A scene left out in a hidden folder belongs to a tool, not to the project.
        let root = full.units.get(scene.scene).map_or("", |unit| unit.path.as_str());
        if left_out.contains(root) && is_hidden(root) {
            continue;
        }
        let found: Vec<String> = scene.files.iter().filter(|path| left_out.contains(path.as_str())).cloned().collect();
        map.is_skewed |= !scene.aside && !found.is_empty();
        reached.extend(found.iter().cloned());
        if let Some(unit) = full.units.get(scene.scene) {
            kept.insert((unit.path.as_str(), unit.name.as_str()), (found, &scene.missing));
        }
    }
    for scene in &mut map.scenes {
        let Some(unit) = map.units.get(scene.scene) else { continue };
        if let Some((found, missing)) = kept.get(&(unit.path.as_str(), unit.name.as_str())) {
            scene.ignored.clone_from(found);
            // What only the ignored files make missing is told as ignored, not as not found.
            scene.missing.retain(|one| missing.contains(one));
        }
    }
    reached.into_iter().collect()
}

/// Whether a folder of `path` has a name that starts with a dot.
fn is_hidden(path: &str) -> bool {
    path.rsplit('/').skip(1).any(|folder| folder.starts_with('.'))
}

/// What `review` reads.
pub struct Facts<'facts> {
    /// The configuration, when the file exists.
    pub written: Option<&'facts Written>,
    /// The files the check reads.
    pub files: &'facts [String],
    /// Every file, the ignored ones too.
    pub all_files: &'facts [String],
    /// The faults noted in the baseline.
    pub baseline: &'facts [Entry],
    /// The judgement of the values.
    pub judgement: &'facts Judgement,
}

/// Judges the configuration; `review` holds its path, the ignored files and the first notes.
#[must_use]
pub fn review(mut review: Review, facts: &Facts<'_>) -> Review {
    let Some(written) = facts.written else { return review };
    review.is_found = true;
    let mut remarks = Vec::new();
    if !review.reached.is_empty() {
        remarks.push(ignoring(written, &review.reached));
    }
    for rule in &written.rules {
        remarks.extend(hidden(rule, facts.files, &mut review.notes));
        remarks.extend(frozen(rule, facts));
    }
    remarks.extend(noted(written, facts.baseline));
    let before = remarks.len();
    remarks.retain(|remark| remark.gravity == Gravity::Distorts || !is_kept(&written.lines, remark));
    review.kept = before - remarks.len();
    remarks.sort_by_key(|remark| (remark.gravity, remark.line));
    review.more = remarks.len().saturating_sub(SHOWN);
    remarks.truncate(SHOWN);
    review.remarks = remarks;
    review
}

fn ignoring(written: &Written, reached: &[String]) -> Remark {
    let mut shown = reached.iter().take(3).map(String::as_str).collect::<Vec<_>>().join(", ");
    if reached.len() > 3 {
        shown = format!("{shown} and {} more", reached.len() - 3);
    }
    let noun = if reached.len() == 1 { "file" } else { "files" };
    Remark {
        gravity: Gravity::Distorts,
        line: written.ignore_line.unwrap_or(1),
        header: None,
        seen: format!("`ignore` leaves out {} {noun} that a scene reaches: {shown}", reached.len()),
        why: "what they write and declare is not judged, so the answers that depend on them are `to check`".to_owned(),
        fix: "ignore only what no scene reaches".to_owned(),
    }
}

fn remark(rule: &WrittenRule, gravity: Gravity, line: usize, told: [String; 3]) -> Remark {
    let [seen, why, fix] = told;
    Remark { gravity, line, header: Some(rule.header), seen, why, fix }
}

/// The extensions of the patterns, when each is `**/*.<extension>`.
fn extensions_of(patterns: &[String]) -> Option<Vec<&str>> {
    patterns.iter().map(|one| one.strip_prefix("**/*.").filter(|end| !end.contains(['*', '/', '.']))).collect()
}

/// What keeps a rule from judging.
fn hidden(rule: &WrittenRule, files: &[String], notes: &mut Vec<String>) -> Option<Remark> {
    let name = &rule.name;
    let told = |line, seen: String, why: &str, fix: &str| {
        Some(remark(rule, Gravity::Hides, line, [seen, why.to_owned(), fix.to_owned()]))
    };
    if let Some(line) = rule.disabled {
        let seen = format!("rule `{name}` is turned off");
        return told(line, seen, "its faults are never told", "turn it on, or write why in a comment");
    }
    let (line, patterns) = &rule.files;
    if patterns.is_empty() {
        return None;
    }
    let matching = |patterns: &[String]| patterns.iter().map(|one| Pattern::new(one)).collect::<Vec<_>>();
    let wanted = matching(patterns);
    let read: Vec<&String> = files.iter().filter(|path| wanted.iter().any(|one| one.matches(path))).collect();
    if read.is_empty() {
        // A pattern for a kind of file the project does not have at all is no mistake.
        let absent = extensions_of(patterns)
            .filter(|ends| !files.iter().any(|path| extension(path).is_some_and(|end| ends.contains(&end))));
        if let Some(ends) = absent {
            let ends = ends.iter().map(|end| format!(".{end}")).collect::<Vec<_>>().join(" or ");
            notes.push(format!("rule `{name}` has nothing to read: the project has no {ends} file"));
            return None;
        }
        let seen = format!("`files` of rule `{name}` matches no file of the project");
        return told(*line, seen, "the rule judges nothing and the run says `ok`", "correct the patterns of `files`");
    }
    let (line, patterns) = &rule.exclude;
    let left = matching(patterns);
    if read.iter().all(|path| left.iter().any(|one| one.matches(path))) {
        let seen = format!("`exclude` of rule `{name}` takes away all its {} files", read.len());
        return told(*line, seen, "the rule judges nothing and the run says `ok`", "narrow `exclude`");
    }
    None
}

/// The limits of a kind of rule, with their defaults: what is beyond lets more through.
fn limits_of(kind: &str) -> &'static [(&'static str, usize)] {
    match kind {
        function_length::NAME => &[("max_lines", function_length::DEFAULT_MAXIMUM_LINES)],
        nesting_depth::NAME => &[("max_depth", nesting_depth::DEFAULT_MAXIMUM_DEPTH)],
        duplicate::NAME => &[("minimum_files", duplicate::DEFAULT_MINIMUM_FILES)],
        similar_code::NAME => &[
            ("minimum_lines", similar_code::DEFAULT_MINIMUM_LINES),
            ("minimum_tokens", similar_code::DEFAULT_MINIMUM_TOKENS),
        ],
        _ => &[],
    }
}

/// What a rule fixes that may be wrong.
fn frozen(rule: &WrittenRule, facts: &Facts<'_>) -> Vec<Remark> {
    let mut found = Vec::new();
    for option in &rule.options {
        found.extend(loose(rule, option));
        if rule.kind == literal_outside_let::NAME && option.key == "allowed" {
            found.extend(copied(rule, option, facts.judgement));
        }
        found.extend(gone(rule, option, facts.all_files));
    }
    found
}

fn loose(rule: &WrittenRule, option: &Setting) -> Option<Remark> {
    let &(_, default) = limits_of(&rule.kind).iter().find(|(key, _)| *key == option.key)?;
    let value = usize::try_from(option.number?).ok()?;
    (value > default.saturating_mul(LOOSE_FACTOR)).then(|| {
        let told = [
            format!("rule `{}`: `{} = {value}`, the default is {default}", rule.name, option.key),
            format!("beyond {LOOSE_FACTOR} times the default, the rule lets almost everything through"),
            format!("go back towards {default}, and note the faults that exist with `--write-baseline`"),
        ];
        remark(rule, Gravity::Freezes, option.line, told)
    })
}

/// The allowed values that the judgement finds copied.
fn copied(rule: &WrittenRule, option: &Setting, judgement: &Judgement) -> Vec<Remark> {
    let common = || judgement.sorts.iter().flat_map(|report| &report.common);
    let found = option.texts.iter().filter_map(|(line, allowed)| {
        let value = common().find(|value| value.text == *allowed)?;
        let told = [
            format!(
                "rule `{}` allows `{allowed}`, which is also repeated as a {} ({} places)",
                rule.name,
                value.sort.name(),
                value.places.len()
            ),
            "it may be a common value that the rule lets through (not certain: the same number may mean other things)"
                .to_owned(),
            "read the places; if they mean the same, give the value a name and stop allowing it".to_owned(),
        ];
        Some(remark(rule, Gravity::Freezes, *line, told))
    });
    found.collect()
}

/// The files that a message or an option names and that are not there.
fn gone(rule: &WrittenRule, option: &Setting, files: &[String]) -> Vec<Remark> {
    let Some(named) = NAMED_FILE.as_ref() else { return Vec::new() };
    let mut found = Vec::new();
    for (line, text) in &option.texts {
        for one in named.find_iter(text).map(|one| one.as_str().trim_start_matches("./")) {
            let is_there = files
                .iter()
                .any(|path| path.strip_suffix(one).is_some_and(|start| start.is_empty() || start.ends_with('/')));
            if !is_there {
                let told = [
                    format!("rule `{}`: `{}` names `{one}`, and the project has no such file", rule.name, option.key),
                    "the rule may send its reader to a place that does not exist".to_owned(),
                    "name the file that exists, or create it".to_owned(),
                ];
                found.push(remark(rule, Gravity::Freezes, *line, told));
            }
        }
    }
    found
}

/// The faults the baseline keeps quiet, by rule.
fn noted(written: &Written, baseline: &[Entry]) -> Vec<Remark> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for entry in baseline {
        *counts.entry(&entry.rule).or_default() += entry.count;
    }
    counts
        .into_iter()
        .map(|(name, count)| {
            let header = written.rules.iter().find(|rule| rule.name == name).map(|rule| rule.header);
            Remark {
                gravity: Gravity::Hides,
                line: header.unwrap_or(1),
                header,
                seen: format!("rule `{name}`: {count} faults noted in the baseline"),
                why: "they stay quiet at each run".to_owned(),
                fix: "correct them, then run `--write-baseline`".to_owned(),
            }
        })
        .collect()
}

/// Whether `line` of TOML holds a comment, outside quotes.
fn has_comment(line: &str) -> bool {
    let mut quote = None;
    let mut is_escaped = false;
    for letter in line.chars() {
        match quote {
            Some(open) if letter == open && !is_escaped => quote = None,
            Some(open) => is_escaped = open == '"' && letter == '\\' && !is_escaped,
            None if letter == '#' => return true,
            None if letter == '"' || letter == '\'' => quote = Some(letter),
            None => {}
        }
    }
    false
}

/// Whether a comment is on the line of the remark, or just above it or the header of its rule.
fn is_kept(lines: &[String], remark: &Remark) -> bool {
    let text = |number: usize| number.checked_sub(1).and_then(|index| lines.get(index));
    let is_above = |number: usize| text(number.saturating_sub(1)).is_some_and(|one| one.trim().starts_with('#'));
    text(remark.line).is_some_and(|one| has_comment(one))
        || is_above(remark.line)
        || remark.header.is_some_and(is_above)
}
