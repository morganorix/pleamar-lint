//! What the configuration of a project does to what is judged: the ignored files a scene reaches,
//! and what its rules hide or freeze. Information, never a fault; nothing is read here.

use crate::core::list::first_of;
use crate::core::path::extension;
use crate::core::pattern::{Pattern, is_matched};
use crate::model::baseline::{self, Entry};
use crate::model::configuration::{Setting, Written, WrittenRule};
use crate::model::exception;
use crate::model::orders::Layering;
use crate::model::rules::{duplicate, function_length, kind_names, literal_outside_let, nesting_depth, similar_code};
use crate::model::structure::Construction;
use crate::model::syntax;
use crate::model::values::Judgement;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// How many remarks are told at most.
const SHOWN: usize = 10;

/// A limit is told when it is beyond this many times the default of its rule.
const LOOSE_FACTOR: usize = 2;

/// A file name in a message or an option. It may still be the end of a pattern or a path outside the
/// project: [`names_a_file`] tells.
static NAMED_FILE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9_./-]*[A-Za-z0-9_-]\.(?:plm|luau)\b").ok());

/// A rule that targets this many files or more is told when `exclude` takes nearly all of them.
const MANY_FILES: usize = 10;

/// The share of them, in tenths, from which it is told.
const NEARLY_ALL_TENTHS: usize = 9;

/// The extensions that the configuration written by `--init` reads: a project may have none of one.
static STARTER_EXTENSIONS: LazyLock<BTreeSet<String>> = LazyLock::new(|| {
    let starter = Written::parse(include_str!("starter.toml")).unwrap_or_default();
    let patterns = starter.rules.iter().flat_map(|rule| &rule.files.1);
    patterns.filter_map(|one| extension_of(one)).map(str::to_owned).collect()
});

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
    /// The line it is about; none when the configuration has no line for it.
    pub line: Option<usize>,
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
    /// Those of `reached` that a scene not set aside reaches.
    pub analysed: Vec<String>,
    /// The remarks, the gravest first.
    pub remarks: Vec<Remark>,
    /// How many remarks are left out.
    pub more: usize,
    /// How many are kept on purpose, with a comment.
    pub kept: usize,
    /// What is only told: nothing to fix.
    pub notes: Vec<String>,
    /// The kinds of rules of the program that it does not name: they check nothing.
    pub unnamed_kinds: Vec<String>,
    /// The orders of the folders that it writes.
    pub layering: Layering,
}

/// Marks in `map`, built without the ignored files, what `full`, built with them, reaches among
/// `left_out`; fills the ignored files that `review` says reached.
pub fn leave_out(review: &mut Review, map: &mut Construction, full: &Construction, left_out: &BTreeSet<&str>) {
    let mut reached = BTreeSet::new();
    let mut analysed = BTreeSet::new();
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
        if !scene.aside {
            analysed.extend(found.iter().cloned());
        }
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
    review.reached = reached.into_iter().collect();
    review.analysed = analysed.into_iter().collect();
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
    if !review.analysed.is_empty() {
        remarks.push(ignoring(written, &review.analysed));
    }
    review.notes.extend(ignored_by_aside(written, &review));
    // An ignored file of a hidden folder belongs to a tool, unless an analysed scene reaches it.
    let judged: BTreeSet<&String> = facts.files.iter().chain(&review.analysed).collect();
    let due: Vec<&String> = facts.all_files.iter().filter(|path| !is_hidden(path) || judged.contains(path)).collect();
    for rule in &written.rules {
        remarks.extend(hidden(rule, written, facts, &due, &mut review.notes));
        remarks.extend(frozen(rule, facts));
    }
    remarks.extend(noted(written, facts.baseline));
    review.unnamed_kinds = unnamed_kinds(written);
    let before = remarks.len();
    remarks.retain(|remark| remark.gravity == Gravity::Distorts || !is_kept(&written.lines, remark));
    review.kept = before - remarks.len();
    remarks.sort_by_key(|remark| (remark.gravity, remark.line.is_none(), remark.line));
    review.more = remarks.len().saturating_sub(SHOWN);
    remarks.truncate(SHOWN);
    review.remarks = remarks;
    review
}

/// The word that follows a `number` of files.
fn files_noun(number: usize) -> &'static str {
    if number == 1 { "file" } else { "files" }
}

fn ignoring(written: &Written, reached: &[String]) -> Remark {
    let (number, noun, shown) = (reached.len(), files_noun(reached.len()), first_of(reached, 3));
    Remark {
        gravity: Gravity::Distorts,
        line: Some(written.ignore_line.unwrap_or(1)),
        header: None,
        seen: format!("`ignore` leaves out {number} {noun} that a scene reaches: {shown}"),
        why: "what they write and declare is not judged, so the answers that depend on them are `to check`".to_owned(),
        fix: "ignore only what no scene reaches".to_owned(),
    }
}

/// The note about the ignored files that only a scene set aside reaches.
fn ignored_by_aside(written: &Written, review: &Review) -> Option<String> {
    let aside: Vec<String> = review.reached.iter().filter(|one| !review.analysed.contains(one)).cloned().collect();
    (!aside.is_empty()).then(|| {
        format!(
            "{}:{}: `ignore` leaves out {} {} that only a scene set aside (test, example, prototype) reaches: {}; the answers of the project do not change",
            review.path,
            written.ignore_line.unwrap_or(1),
            aside.len(),
            files_noun(aside.len()),
            first_of(&aside, 3),
        )
    })
}

/// The kinds of the program that no rule of the configuration has, turned off or not.
fn unnamed_kinds(written: &Written) -> Vec<String> {
    let mut kinds = kind_names();
    for rule in &written.rules {
        kinds.remove(rule.kind.as_str());
    }
    kinds.into_iter().map(str::to_owned).collect()
}

fn remark(rule: &WrittenRule, gravity: Gravity, line: usize, told: [String; 3]) -> Remark {
    let [seen, why, fix] = told;
    Remark { gravity, line: Some(line), header: Some(rule.header), seen, why, fix }
}

/// The extension of a pattern that ends with `*.<extension>`.
fn ending_of(pattern: &str) -> Option<&str> {
    pattern.rsplit_once("*.").map(|(_, end)| end).filter(|end| !end.contains(['*', '/', '.']))
}

/// The extension of a pattern written `**/*.<extension>`.
fn extension_of(pattern: &str) -> Option<&str> {
    ending_of(pattern).filter(|end| pattern.strip_prefix("**/*.") == Some(*end))
}

/// The extensions that patterns name, that no file of the project has and that `--init` does not write.
fn unknown_extensions(patterns: &[String], all_files: &[&String]) -> Vec<String> {
    let has = |end: &str| all_files.iter().any(|path| extension(path) == Some(end));
    let ends: BTreeSet<&str> = patterns.iter().filter_map(|one| ending_of(one)).collect();
    ends.into_iter()
        .filter(|end| !STARTER_EXTENSIONS.contains(*end) && !has(end))
        .map(|end| format!("`.{end}`"))
        .collect()
}

/// The files of `paths` that one of `patterns` matches.
fn matched<'path>(paths: &[&'path String], patterns: &[Pattern]) -> Vec<&'path String> {
    paths.iter().copied().filter(|path| is_matched(path, patterns)).collect()
}

/// What keeps a rule from judging; `due` is every file but those of a tool.
fn hidden(
    rule: &WrittenRule,
    written: &Written,
    facts: &Facts<'_>,
    due: &[&String],
    notes: &mut Vec<String>,
) -> Option<Remark> {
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
    let (wanted, left) = (matching(patterns), matching(&rule.exclude.1));
    let is_wanted = |path: &String| is_matched(path, &wanted);
    let is_left = |path: &String| is_matched(path, &left);
    let mut listed = due;
    let mut targeted = matched(listed, &wanted);
    let every: Vec<&String>;
    if targeted.is_empty() {
        // A pattern for a kind of file that a starting project names and this one has not is no mistake.
        let starting: Option<Vec<&str>> =
            patterns.iter().map(|one| extension_of(one).filter(|end| STARTER_EXTENSIONS.contains(*end))).collect();
        if let Some(ends) = starting {
            let ends = ends.iter().map(|end| format!(".{end}")).collect::<Vec<_>>().join(" or ");
            notes.push(format!("rule `{name}` has nothing to read: the project has no {ends} file"));
            return None;
        }
        // Any other pattern may be answered by the ignored files of a tool: they are then what it names.
        every = facts.all_files.iter().collect();
        listed = &every;
        targeted = matched(listed, &wanted);
        if targeted.is_empty() {
            let seen = format!("`files` of rule `{name}` matches no file of the project");
            let fix = "correct the patterns of `files`";
            return told(*line, seen, "the rule judges nothing and the run says `ok`", fix);
        }
    }
    let read: Vec<&String> = facts.files.iter().filter(|path| is_wanted(path)).collect();
    let excluded = read.iter().filter(|path| is_left(path)).count();
    let kept = targeted.iter().filter(|path| !is_left(path)).count();
    if kept > 0 && excluded == read.len() {
        let told = [
            format!("`ignore` leaves out all {kept} {} that rule `{name}` reads", files_noun(kept)),
            "the rule judges nothing and the run says `ok`".to_owned(),
            "ignore less, or remove the rule".to_owned(),
        ];
        let line = written.ignore_line.unwrap_or(1);
        // No answer of the map depends on it: a comment may keep it.
        return Some(remark(rule, Gravity::Hides, line, told));
    }
    let unknown = unknown_extensions(patterns, listed);
    if !unknown.is_empty() {
        let seen = format!("`files` of rule `{name}` names {}, and the project has no such file", unknown.join(", "));
        return told(*line, seen, "what was meant to be read is not", "correct the patterns of `files`");
    }
    let (line, _) = &rule.exclude;
    if kept == 0 {
        let seen = format!("`exclude` of rule `{name}` takes away all its {} files", targeted.len());
        return told(*line, seen, "the rule judges nothing and the run says `ok`", "narrow `exclude`");
    }
    let is_nearly_all = excluded.saturating_mul(10) >= read.len().saturating_mul(NEARLY_ALL_TENTHS);
    if read.len() >= MANY_FILES && is_nearly_all {
        let seen = format!("`exclude` of rule `{name}` takes away {excluded} of its {} files", read.len());
        return told(*line, seen, "the rule judges almost nothing and the run says `ok`", "narrow `exclude`");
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

/// Whether `found`, at `start` of `text`, names a file of the project: it follows no sign of a
/// pattern (`*Test.luau`, `[a-z]x.plm`) or a variable (`$HOME/a.plm`) and is no absolute path,
/// `~/` included.
fn names_a_file(text: &str, start: usize, found: &str) -> bool {
    let before = text.get(..start).and_then(|head| head.chars().next_back());
    !found.starts_with('/') && !before.is_some_and(|sign| matches!(sign, '*' | '?' | ']' | '}' | '\\' | '$'))
}

/// The files that a message or an option names and that are not there.
fn gone(rule: &WrittenRule, option: &Setting, files: &[String]) -> Vec<Remark> {
    let Some(named) = NAMED_FILE.as_ref() else { return Vec::new() };
    let mut found = Vec::new();
    for (line, text) in &option.texts {
        for one in named.find_iter(text).filter(|one| names_a_file(text, one.start(), one.as_str())) {
            let one = one.as_str().trim_start_matches("./");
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
            // The program's own faults have no table in the configuration.
            let is_gone = header.is_none() && ![exception::RULE, baseline::RULE, syntax::RULE].contains(&name);
            let (seen, why, fix) = if is_gone {
                (
                    format!("rule `{name}` is no longer in the configuration: {count} faults noted in the baseline"),
                    "these entries are about a rule that does not run",
                    "remove them from the baseline, or put the rule back",
                )
            } else {
                (
                    format!("rule `{name}`: {count} faults noted in the baseline"),
                    "they stay quiet at each run",
                    "correct them, then run `--write-baseline`",
                )
            };
            Remark { gravity: Gravity::Hides, line: header, header, seen, why: why.to_owned(), fix: fix.to_owned() }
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
    remark.line.is_some_and(|line| text(line).is_some_and(|one| has_comment(one)) || is_above(line))
        || remark.header.is_some_and(is_above)
}
