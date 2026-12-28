//! The lines of `--structure` about the values: the answers, then the first step to take, written
//! so that a person or a program without any other context can follow it.

use crate::core::list::first_of;
use crate::model::answer::Answer;
use crate::model::arrangement::by_place;
use crate::model::instruction::{Advice, Entry, Instruction, Target};
use crate::model::practices::NAMED_VALUES;
use crate::model::values::{Judgement, Local, Place, SceneReport, Sort, SortReport};
use crate::view::common::{
    ASIDE, BEFORE, PROJECT_CHECKS, counted, counted_line, image_lines, reference_line, unchecked_files,
};
use crate::view::components::component_lines;
use crate::view::drawings::drawing_lines;

/// What the words of the answers say, told where they are first used.
pub const ANSWER_WORDS: &str = "  (absent: repeated and nothing names it; bypassed: names exist and code repeats values all the same; present: named, nothing repeated; not needed: nothing repeated or named; to check: a missing or generated file may change it)";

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
        if !scene.ignored.is_empty() {
            lines.push(format!("    ignored by the configuration: {}", first_of(&scene.ignored, 3)));
        }
        lines.extend(scene.generated.iter().map(|path| format!("    generated, its values are not proposed: {path}")));
    }
    lines.extend(judgement.scenes.iter().filter(|scene| !scene.aside && scene.is_to_check()).map(unchecked_line));
    if !judgement.shadows.overrides.is_empty() {
        lines.push("local overrides, kept (the common value stays the default)".to_owned());
        lines.extend(judgement.shadows.overrides.iter().map(override_line));
    }
    if !judgement.unnameable.is_empty() {
        let each: Vec<String> = judgement.unnameable.iter().map(|one| format!("{} ×{}", one.text, one.count)).collect();
        lines.push(format!("repeated, but the language takes no name here: {}", each.join(", ")));
        lines.push(
            "  an animation copied whole can be shared by a component: see the repeated animations below".to_owned(),
        );
    }
}

/// A main scene that is left out of some answers, with what it lacks.
fn unchecked_line(scene: &SceneReport) -> String {
    let mut lacks: Vec<String> = scene.missing.iter().map(|missing| format!("not found {missing}")).collect();
    lacks.extend(scene.generated.iter().map(|path| format!("generated {path}")));
    if !scene.ignored.is_empty() {
        lacks.push(format!("ignored by the configuration {}", first_of(&scene.ignored, 3)));
    }
    let open: Vec<&str> =
        scene.sorts.iter().filter(|report| report.answer == Answer::ToCheck).map(|report| report.sort.name()).collect();
    let (name, path, lacks) = (&scene.name, &scene.path, lacks.join(", "));
    if open.len() == scene.sorts.len() {
        format!("to check, not judged: scene {name} ({path}): {lacks}")
    } else {
        format!("to check for {}: scene {name} ({path}), its other sorts are judged: {lacks}", open.join(" and "))
    }
}

fn kind(local: &Local) -> &'static str {
    if local.is_spring { "spring" } else { "let" }
}

fn override_line(local: &Local) -> String {
    format!(
        "- `{}` at {}:{}: {} here, {} in {}:{}",
        local.name, local.path, local.line, local.value, local.common_value, local.common_path, local.common_line
    )
}

/// The places, one line for each file: `path:line,line×2 (written x)`.
fn places(entry: &Entry) -> Vec<String> {
    by_place(entry.value.places.iter().map(|place| (place.path.as_str(), place.line, place)))
        .into_iter()
        .map(|(path, lines)| {
            let each: Vec<String> = lines.into_iter().map(|(line, on_line)| line_of(entry, line, &on_line)).collect();
            format!("    {path}:{}", each.join(","))
        })
        .collect()
}

/// One line of a file: how many times, and how the value is written there when it differs.
fn line_of(entry: &Entry, line: usize, on_line: &[&Place]) -> String {
    let mut told = counted_line(line, on_line.len());
    let mut written: Vec<&str> =
        on_line.iter().map(|place| place.written.as_str()).filter(|one| *one != entry.value.text).collect();
    written.dedup();
    if !written.is_empty() {
        told = format!("{told} (written {})", written.join(" and "));
    }
    told
}

/// The lines of one value: what it is and its name, then every file that writes it.
fn value_lines(entry: &Entry) -> Vec<String> {
    let name = &entry.name;
    let file = &entry.destination;
    let wanted = match (&entry.moved_from, &entry.value.named) {
        (Some(origin), _) => format!("move `{name}` from {origin} to {file}"),
        (None, Some(named)) => format!("use `{name}`, declared in {}:{}", named.path, named.line),
        (None, None) => format!("provisional name `{name}` in {file}"),
    };
    let head = format!(
        "- {} ({}, {}; {wanted}) at",
        entry.value.text,
        entry.value.sort.name(),
        counted(entry.value.places.len(), "place"),
    );
    std::iter::once(head).chain(places(entry)).collect()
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
    let mut gestures = vec!["take the images told under checks, before any change".to_owned()];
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
    if !step.entries.is_empty() {
        gestures.push("at each place of the values above, replace the written value with its name, where it is: a calculation that holds it stays where it is".to_owned());
    }
    for entry in &step.entries {
        if let Some(origin) = &entry.moved_from {
            gestures.push(format!(
                "delete the original `let {}` at {origin}: a `let` of the scene wins over an imported one",
                entry.name
            ));
        }
    }
    gestures.extend(step.duplicates.iter().map(|local| {
        format!(
            "delete the local `{} {}` at {}:{}: it repeats {}:{} ({}), which it sees without it",
            kind(local),
            local.name,
            local.path,
            local.line,
            local.common_path,
            local.common_line,
            local.common_value
        )
    }));
    gestures.push("run the checks below".to_owned());
    lines.push("steps, in this order".to_owned());
    lines.extend(gestures.iter().enumerate().map(|(number, gesture)| format!("{}. {gesture}", number + 1)));
}

/// The rules of the language that this step meets (`docs/11-language-reference.md` of pleamar).
fn rule_lines(step: &Instruction, lines: &mut Vec<String>) {
    lines.push("rules of the language to keep".to_owned());
    lines.push("- a `let` is declared before the line that reads it".to_owned());
    if !step.entries.is_empty() {
        lines.push("- a name may hold a dot (`font.body`)".to_owned());
    }
    if step.targets.iter().any(|target| target.is_library) {
        lines.push(
            "- `import \"file.plm\"` comes before `scene` or `library`; the path starts from the importing file"
                .to_owned(),
        );
        lines.push("- a library holds only `let`, `spring` and components".to_owned());
        lines.push("- a `let` of the scene wins over an imported `let` of the same name".to_owned());
    }
    lines.push("- a local value may replace the common one where the context asks for it: in a component, a parameter whose default is the common value (`component Tile(ink: color = INK)`, replaced by `Tile(ink: #ff0000)`) or a `let` of the component; in a scene, pleamar notices a `let` that takes an imported name: take another name".to_owned());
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
    if step.entries.is_empty() {
        return;
    }
    lines
        .push("questions of meaning: take the default unless you know better, and note the choice you made".to_owned());
    if step.entries.iter().any(|entry| entry.is_provisional) {
        let mut role = "- a provisional name repeats the value, so it lies as soon as the value changes (this linter does not know the role). Default: read the cited places, name it after the role they share (\"muted text\", \"caption size\"), in the form of the names of the project; if they play several roles, one name per role; keep the provisional name only if no role stands out, and note it".to_owned();
        if step.entries.iter().any(|entry| entry.is_provisional && entry.value.sort == Sort::TextSize) {
            role.push_str(". For a text size that serves many close roles, a shared scale is accepted instead (`font.body`, `font.caption`…)");
        }
        lines.push(role);
        if !step.known_names.is_empty() {
            let names: Vec<String> = step.known_names.iter().map(|name| format!("`{name}`")).collect();
            lines.push(format!(
                "  names the project already uses (these are only examples: search the whole project for the name you choose before taking it): {}",
                names.join(", ")
            ));
        }
    }
    if !step.apart.is_empty() {
        let verb = if step.apart.len() == 1 { "is" } else { "are" };
        lines.push(format!(
            "- {} {verb} repeated in scenes that share no file: each keeps its own destination. Sharing one name between them is a choice of the project, for scenes always shipped together. Default: keep them apart",
            step.apart.join(", ")
        ));
    }
    for one in &step.same_names {
        let [(first, from_first), (second, from_second)] = &one.files;
        let origin = |from: &Option<String>| from.as_ref().map_or_else(String::new, |from| format!(" (from {from})"));
        let start = if from_first.is_some() {
            format!("moves to {first}{} and to {second}{}", origin(from_first), origin(from_second))
        } else {
            format!("is in {first} already and moves to {second}{}", origin(from_second))
        };
        let told = if one.is_scene_own {
            format!(
                "moves to {second}{}, and {first}, set aside, declares that name already: it would receive the moved one too",
                origin(from_second)
            )
        } else {
            let verb = if one.scenes.len() == 1 { "reads" } else { "read" };
            let scenes = one.scenes.join(" and ");
            format!("{start}, and {scenes}, set aside, {verb} both: it would get the name twice")
        };
        lines.push(format!(
            "- `{}` {told}, and one value would win there. Default: name the one of {second} `{}`, at its `let` and wherever it is read: each scene then draws what it draws today",
            one.name, one.other_name
        ));
    }
    for entry in &step.entries {
        if entry.value.named.is_some() {
            let question = format!(
                "- `{}` exists: does it mean what each place of {} means? Default: yes where the role is the same, else another name for that role",
                entry.name, entry.value.text
            );
            // Two groups may have the same name for the same value.
            if !lines.contains(&question) {
                lines.push(question);
            }
        }
    }
}

/// The lines of the first step.
#[must_use]
pub fn step_lines(step: &Instruction) -> Vec<String> {
    let sorts: Vec<&str> = step.sorts.iter().map(|sort| sort.name()).collect();
    let title = if sorts.is_empty() {
        "instruction, step 1: delete the duplicates of common values".to_owned()
    } else {
        format!("instruction, step 1: name the common values ({})", sorts.join(", "))
    };
    let mut lines = vec![
        title,
        BEFORE.to_owned(),
        if step.entries.is_empty() {
            "goal: no local `let` or `spring` repeats a common name that it already sees".to_owned()
        } else {
            "goal: each repeated value has one name in one place, so that it changes in one place".to_owned()
        },
        reference_line(&[NAMED_VALUES]),
    ];
    if !step.entries.is_empty() {
        lines.push("files".to_owned());
        lines.extend(step.targets.iter().map(target_line));
        lines.push("values, the most repeated first".to_owned());
        let mut replaced = "  at each place, only the written value is replaced by the name".to_owned();
        if step.entries.iter().any(|entry| entry.moved_from.is_some()) {
            replaced.push_str("; only a `let` whose whole value is one literal may be moved, and only when its value line says `move`");
        }
        lines.push(replaced);
        lines.extend(step.entries.iter().flat_map(value_lines));
    }
    for (file, places) in &step.left_aside {
        lines.push(format!(
            "- left aside: {file} writes these values at {} ({ASIDE}: it does not count towards them and no step changes it; it keeps its written values)",
            counted(*places, "place")
        ));
    }
    lines.extend(unchecked_files(&step.unchecked));
    if step.more > 0 {
        lines.push(format!("and {} more: run `pleamar-lint --structure` again after this step", step.more));
    }
    gesture_lines(step, &mut lines);
    rule_lines(step, &mut lines);
    question_lines(step, &mut lines);
    lines.push("checks".to_owned());
    if !step.entries.is_empty() {
        lines.push("- text first: put each value back where its name now stands in the changed files: you get the original text again, apart from the `let` lines the steps add or delete, the added `import` lines, the spelling (`#fff` or `#ffffff`) and the files the step creates, which had no original. This is the surest check; the images complete it".to_owned());
    }
    lines.extend(step.scenes.iter().map(|scene| format!("- pleamar --check {scene}")));
    image_lines(&step.filmed, &mut lines);
    lines.push("- pleamar-lint --structure".to_owned());
    lines.push(PROJECT_CHECKS.to_owned());
    let cited = if step.entries.is_empty() { "duplicates above" } else { "values cited above" };
    lines.push(format!("this step is done when the checks pass and the {cited} are no longer told"));
    if !step.entries.is_empty() {
        lines.push("then run `pleamar-lint --structure` again: it gives a new step 1 with the next values; the work is done when no value is told any more".to_owned());
    }
    lines
}

/// What to do when a file that is not read may change an answer.
const GIVE_FILES: &str = "give the files that are not found, or say where they are installed (`[[project.installed]]`), or read what generates the generated ones";

/// The line that says what to do before a stage which is `to check` can be judged.
fn to_check_line(is_skewed: bool) -> String {
    let what = if is_skewed {
        "take the files that a scene reaches out of `ignore` (see `configuration`)"
    } else {
        GIVE_FILES
    };
    format!("  to check first: {what}, then run again")
}

/// The answers, the first step or that there is none, and what is left for later.
#[must_use]
pub fn advice_lines(advice: &Advice) -> Vec<String> {
    let Advice {
        judgement,
        is_skewed,
        step,
        components,
        drawings,
        stages: _,
        later,
        to_check_first,
        folders: _,
        layers: _,
        proposed: _,
        foundation,
    } = advice;
    let mut lines = Vec::new();
    answer_lines(judgement, &mut lines);
    if *is_skewed {
        lines.push("before step 1: the configuration ignores files that a scene reaches (see `configuration`): the answers they may change are `to check`, and the steps below are judged without them".to_owned());
    }
    if let Some(step) = step {
        lines.extend(step_lines(step));
    } else if let Some(components) = components {
        lines.extend(component_lines(components));
    } else if let Some(stage) = to_check_first {
        lines.push(format!("nothing to propose until {stage}, `to check`, is checked"));
        lines.push(to_check_line(*is_skewed));
    } else if later.is_none() && !foundation.starts_with_calls() {
        lines.push("nothing to propose".to_owned());
        if judgement.sorts.iter().any(|report| report.answer == Answer::ToCheck) {
            lines.push(to_check_line(*is_skewed));
        }
    }
    lines.extend(drawing_lines(drawings, step.is_some()));
    lines
}
