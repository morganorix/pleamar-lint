//! The lines of `--structure` about the values: the answers, then the first step to take, written
//! so that a person or a program without any other context can follow it.

use crate::model::instruction::{Entry, Instruction, Target};
use crate::model::values::{Judgement, Place, Sort, SortReport};
use std::collections::BTreeMap;

/// The words for a test, an example or a prototype.
pub const ASIDE: &str = "test, example or prototype";

/// The last line about the values.
const LATER: &str = "components, assembled pieces and pages will be judged later";

/// `1 name`, `2 names`.
fn counted(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

/// The answer of each sort, on one line.
fn answers(sorts: &[SortReport]) -> String {
    let each: Vec<String> =
        sorts.iter().map(|report| format!("{} {}", report.sort.name(), report.answer.name())).collect();
    each.join(", ")
}

/// The line of the summary about the values.
#[must_use]
pub fn summary(judgement: &Judgement) -> String {
    format!("summary: values: {} ({})", judgement.answer.name(), answers(&judgement.sorts))
}

fn answer_lines(judgement: &Judgement, lines: &mut Vec<String>) {
    lines.push(format!("values of the project: {}", judgement.answer.name()));
    for report in &judgement.sorts {
        lines.push(format!(
            "  {}: {} ({} in {}, {})",
            report.sort.name(),
            report.answer.name(),
            counted(report.common.len(), "common value"),
            counted(report.places(), "place"),
            counted(report.names.len(), "name"),
        ));
    }
    lines.push("values by scene".to_owned());
    for scene in &judgement.scenes {
        let aside = if scene.aside { format!(", {ASIDE}") } else { String::new() };
        lines.push(format!("  scene {} ({}){aside}: {}", scene.name, scene.path, answers(&scene.sorts)));
        lines.extend(scene.missing.iter().map(|missing| format!("    not found: {missing}")));
        lines.extend(scene.generated.iter().map(|path| format!("    generated, its values are not proposed: {path}")));
    }
    if !judgement.unnameable.is_empty() {
        let each: Vec<String> = judgement.unnameable.iter().map(|one| format!("{} ×{}", one.text, one.count)).collect();
        lines.push(format!("repeated, but the language takes no name here: {}", each.join(", ")));
        lines.push("  an animation copied whole can be shared by a component: judged later".to_owned());
    }
}

/// `path:line`, with how the value is written there when it differs, and how many times.
fn places(entry: &Entry) -> String {
    let mut found: BTreeMap<(&str, usize), Vec<&Place>> = BTreeMap::new();
    for place in &entry.value.places {
        found.entry((&place.path, place.line)).or_default().push(place);
    }
    let each: Vec<String> = found
        .into_iter()
        .map(|((path, line), on_line)| {
            let mut told = format!("{path}:{line}");
            if on_line.len() > 1 {
                told = format!("{told} ×{}", on_line.len());
            }
            let mut written: Vec<&str> =
                on_line.iter().map(|place| place.written.as_str()).filter(|one| *one != entry.value.text).collect();
            written.dedup();
            if !written.is_empty() {
                told = format!("{told} (written {})", written.join(" and "));
            }
            told
        })
        .collect();
    each.join(", ")
}

/// The line of one value: what it is, its name, then every place that writes it.
fn value_line(entry: &Entry) -> String {
    let name = &entry.name;
    let file = &entry.destination;
    let wanted = match (&entry.moved_from, &entry.value.named) {
        (Some(origin), _) => format!("move `{name}` from {origin} to {file}"),
        (None, Some(named)) => format!("use `{name}`, declared in {}:{}", named.path, named.line),
        (None, None) => format!("new name `{name}` in {file}"),
    };
    format!(
        "- {} ({}, {}; {wanted}) at {}",
        entry.value.text,
        entry.value.sort.name(),
        counted(entry.value.places.len(), "place"),
        places(entry)
    )
}

/// The line of one file of the step.
fn target_line(target: &Target) -> String {
    let verb = if target.is_new { "create" } else { "complete" };
    let role = if target.is_library { "a library of named values" } else { "the scene that alone reads these values" };
    let importers: Vec<String> =
        target.importers.iter().map(|(file, path)| format!("{file} adds `import \"{path}\"`")).collect();
    let imported = if importers.is_empty() { String::new() } else { format!("; {}", importers.join(", ")) };
    format!("- {verb} {}: {role}{imported}", target.path)
}

/// The name of a new library, from its file name.
fn library_name(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = file.strip_suffix(".plm").unwrap_or(file);
    let mut letters = stem.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

fn gesture_lines(step: &Instruction, lines: &mut Vec<String>) {
    let mut gestures = vec!["take an image of each scene to check, before any change".to_owned()];
    for target in &step.targets {
        let new: Vec<String> = step
            .entries
            .iter()
            .filter(|entry| entry.destination == target.path && !entry.is_declared)
            .map(|entry| format!("`let {} = {}`", entry.name, entry.value.text))
            .collect();
        if target.is_new {
            gestures.push(format!(
                "create {} as `library {} {{ … }}` holding {}",
                target.path,
                library_name(&target.path),
                new.join(", ")
            ));
        } else if !new.is_empty() {
            let place = if target.is_library { "in its library" } else { "in the scene, before the first use" };
            gestures.push(format!("add to {}, {place}: {}", target.path, new.join(", ")));
        }
    }
    if step.targets.iter().any(|target| !target.importers.is_empty()) {
        gestures.push("add the `import` lines told under files".to_owned());
    }
    gestures.push("at each place of the values above, replace the written value with its name".to_owned());
    for entry in &step.entries {
        if let Some(origin) = &entry.moved_from {
            gestures.push(format!(
                "delete the original `let {}` at {origin}: a `let` of the scene wins over an imported one",
                entry.name
            ));
        }
    }
    gestures.push("run the checks below".to_owned());
    lines.push("steps, in this order".to_owned());
    lines.extend(gestures.iter().enumerate().map(|(number, gesture)| format!("{}. {gesture}", number + 1)));
}

/// The rules of the language that this step meets (`docs/11-language-reference.md` of pleamar).
fn rule_lines(step: &Instruction, lines: &mut Vec<String>) {
    lines.push("rules of the language to keep".to_owned());
    lines.push("- a `let` is declared before the line that reads it".to_owned());
    if step.targets.iter().any(|target| target.is_library) {
        lines.push(
            "- `import \"file.plm\"` comes before `scene` or `library`; the path starts from the importing file"
                .to_owned(),
        );
        lines.push("- a library holds only `let`, `spring` and components".to_owned());
        lines.push("- a `let` of the scene wins over an imported `let` of the same name".to_owned());
    }
    if step.has_strict {
        lines.push(
            "- a component of a `strict` library reads no name of the scene: its file imports the values".to_owned(),
        );
    }
    if step.has_mounted {
        lines.push(
            "- a mounted file sees only its own names, its imports and its parameters: it imports the values"
                .to_owned(),
        );
    }
    if step.sorts.contains(&Sort::Duration) {
        lines.push("- a name stands for a duration only in a calculation: `after`, `for`, `every`, `hold`, `wait` and `~` take a written one".to_owned());
    }
}

fn question_lines(step: &Instruction, lines: &mut Vec<String>) {
    lines
        .push("questions of meaning: take the default unless you know better, and note the choice you made".to_owned());
    lines.push("- does each proposed name say what its value is for? Default: keep the proposed name".to_owned());
    for entry in &step.entries {
        if !entry.roles.is_empty() {
            lines.push(format!(
                "- {} is written for {}: one role or several? Default: one name, `{}`",
                entry.value.text,
                entry.roles.join(" and "),
                entry.name
            ));
        }
        if entry.value.named.is_some() {
            lines.push(format!(
                "- `{}` exists: does it mean what each place of {} means? Default: yes, use it",
                entry.name, entry.value.text
            ));
        }
    }
}

/// The lines of the first step.
#[must_use]
pub fn step_lines(step: &Instruction) -> Vec<String> {
    let sorts: Vec<&str> = step.sorts.iter().map(|sort| sort.name()).collect();
    let mut lines = vec![
        format!("instruction, step 1: name the common values ({})", sorts.join(", ")),
        "before anything: search the whole repository for what embeds, copies or generates each file below; never edit a file marked as generated, fix its generator".to_owned(),
        "goal: each repeated value has one name in one place, so that it changes in one place".to_owned(),
        "reference: ISO/IEC 5055:2021, CWE-1041 (redundant code); ISO/IEC 25010:2023, maintainability. Following this step does not make a project conform or certified".to_owned(),
        "files".to_owned(),
    ];
    lines.extend(step.targets.iter().map(target_line));
    lines.push("values, the most repeated first (move only `let` and `spring` whose value is a literal)".to_owned());
    lines.extend(step.entries.iter().map(value_line));
    if step.more > 0 {
        lines.push(format!("and {} more: run `pleamar-lint --structure` again after this step", step.more));
    }
    gesture_lines(step, &mut lines);
    rule_lines(step, &mut lines);
    question_lines(step, &mut lines);
    lines.push("checks".to_owned());
    lines.extend(step.scenes.iter().map(|scene| format!("- pleamar --check {scene}")));
    lines.push("- the images taken after are those taken before".to_owned());
    lines.push("- pleamar-lint --structure".to_owned());
    lines.push("- the checks that the project documents (this linter does not know them)".to_owned());
    lines
        .push("done when the checks pass, the images are unchanged and the values above are no longer told".to_owned());
    lines
}

/// The answers, the first step or that there is none, and what is left for later.
#[must_use]
pub fn advice_lines(judgement: &Judgement, step: Option<&Instruction>) -> Vec<String> {
    let mut lines = Vec::new();
    answer_lines(judgement, &mut lines);
    if let Some(step) = step {
        lines.extend(step_lines(step));
    } else {
        lines.push("nothing to propose".to_owned());
        if judgement.sorts.iter().any(|report| report.answer.name() == "to check") {
            lines.push("  to check first: give the files that are not found, or read what generates the generated ones, then run again".to_owned());
        }
    }
    lines.push(LATER.to_owned());
    lines
}
