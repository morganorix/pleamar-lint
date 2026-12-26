//! The lines of `--structure` about assembled pieces, pages and finishing: one line each, then the
//! step of the first that has something to do. The rules of the language it tells were tried with
//! `pleamar --check`.

use crate::model::answer::Answer;
use crate::model::instruction::{Advice, LaterStep, Task, TaskKind};
use crate::model::phrases::folded_note;
use crate::model::practices::{GENERIC_TO_SPECIFIC, Practice, SEPARATE_PARTS, WRITTEN_ONCE};
use crate::model::sequence::Sequence;
use crate::model::stages::Stages;
use crate::view::common::{BEFORE, PROJECT_CHECKS, counted, image_lines, reference_line, spot_lines};
use std::collections::BTreeSet;

/// How many folded cuts are named in their line.
const CITED_CUTS: usize = 5;

/// The line of each stage: its answer and its number.
fn summaries(stages: &Stages, lines: &mut Vec<String>) {
    lines.push("assembled pieces, pages and finishing".to_owned());
    lines.push(format!(
        "  assembled pieces: {} ({} in {})",
        stages.assembled.name(),
        counted(stages.sequences, "sequence"),
        counted(stages.places, "place")
    ));
    lines.push(format!("  pages and scenes: {} ({})", stages.paged.name(), counted(stages.long_files, "file")));
    let left = if stages.drawings_left > 0 {
        format!(", {} left", counted(stages.drawings_left, "drawing"))
    } else {
        String::new()
    };
    lines.push(format!(
        "  finishing: {} ({}{left})",
        stages.finishing(),
        counted(stages.animations, "repeated animation")
    ));
    set_aside_lines(stages, lines);
}

/// The cuts folded into the told sequences, each with its sequence.
fn folded_line(told: &[Sequence]) -> Option<String> {
    let cuts: Vec<String> = told
        .iter()
        .flat_map(|one| one.folded.iter().map(|cut| format!("{} in {}", cut.join(" + "), one.calls.join(" + "))))
        .collect();
    let more = cuts.len().saturating_sub(CITED_CUTS);
    let shown: Vec<&str> = cuts.iter().take(CITED_CUTS).map(String::as_str).collect();
    let more =
        if more > 0 { format!("; … and {more} more (every one: --structure --format json)") } else { String::new() };
    let count = counted(cuts.len(), "cut");
    (!cuts.is_empty()).then(|| format!("  {count} folded into another sequence: {}{more}", shown.join("; ")))
}

/// What the assembled pieces leave out: strokes, what a comment leaves, and useless comments.
fn set_aside_lines(stages: &Stages, lines: &mut Vec<String>) {
    if stages.strokes_only > 0 {
        lines.push(format!("  {} of strokes only, not told", counted(stages.strokes_only, "sequence")));
    }
    lines.extend(folded_line(&stages.told));
    lines.extend(stages.left_on_purpose.iter().map(|one| {
        let folded = folded_note(&one.folded).map_or_else(String::new, |note| format!("; {note}"));
        format!(
            "  1 sequence left on purpose: {}: {} ({}:{}){folded}",
            one.calls.join(" + "),
            one.reason,
            one.marker.path,
            one.marker.line
        )
    }));
    let useless = stages.unused_markers.iter();
    lines.extend(
        useless
            .map(|spot| format!("  `repeated-sequence` at {}:{} leaves no sequence told here", spot.path, spot.line)),
    );
}

/// The scenes that have something to do or to check, the count of the others, and the doubts
/// about pages.
fn scene_lines(stages: &Stages, lines: &mut Vec<String>) {
    let mut doubted = BTreeSet::new();
    let (mut quiet, mut aside) = (0, 0);
    let is_told = |answer: Answer| !matches!(answer, Answer::Present | Answer::NotNeeded);
    for (scene, paged) in stages.assemblies.iter().zip(&stages.pages) {
        if scene.aside {
            aside += 1;
        } else if !(is_told(scene.answer) || is_told(paged.answer)) {
            quiet += 1;
        } else {
            lines.push(format!(
                "  scene {} ({}): assembled pieces {}, pages {}",
                scene.name,
                scene.path,
                scene.answer.name(),
                paged.answer.name()
            ));
        }
        let doubts = paged.doubts.iter().filter(|_| !scene.aside);
        for file in doubts.filter(|file| doubted.insert(file.path.clone())) {
            let each: Vec<String> =
                file.pages.iter().take(5).map(|block| format!("`{}` at line {}", block.what, block.line)).collect();
            let more = file.pages.len().saturating_sub(5);
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            lines.push(format!(
                "  doubt: {} ({} lines of code): blocks shown by a value may be pages, not counted as such: {}{more}",
                file.path,
                file.code_lines,
                each.join(", ")
            ));
        }
    }
    if quiet > 0 {
        lines.push(format!("  {}: no piece to assemble, no page to move", counted(quiet, "other scene")));
    }
    if aside > 0 {
        let what = if aside == 1 { "test, example or prototype" } else { "tests, examples or prototypes" };
        lines.push(format!("  {aside} {what}: not told, see the JSON"));
    }
}

fn goal(kind: TaskKind) -> [&'static str; 2] {
    match kind {
        TaskKind::Assembly => [
            "step 3: assemble a piece",
            "goal: each sequence of calls written several times becomes one component that the places call",
        ],
        TaskKind::Page => [
            "step 4: move a page into a part",
            "goal: one page leaves the long file, one cut at a time, and everything looks and behaves as before",
        ],
        TaskKind::Finishing => {
            ["step 5: finishing", "goal: each movement or drawing written several times is written once in a component"]
        }
    }
}

fn task_lines(kind: TaskKind, number: usize, task: &Task, lines: &mut Vec<String>) {
    let count =
        if kind == TaskKind::Page { String::new() } else { format!(": {}", counted(task.places.len(), "place")) };
    lines.push(format!("  {number}. {}{count}", task.title));
    let cited = match kind {
        TaskKind::Assembly => "places (line of the first call)",
        TaskKind::Page => "place (line that opens it)",
        TaskKind::Finishing => "places",
    };
    lines.push(format!("      {cited}:"));
    lines.extend(spot_lines(task.places.iter()));
    if kind != TaskKind::Page {
        let fixed = if task.fixed.is_empty() { "only the calls".to_owned() } else { task.fixed.join("; ") };
        let kept = task
            .original
            .as_ref()
            .map_or_else(|| "goes into the component".to_owned(), |name| format!("written in `{name}`"));
        lines.push(format!("      fixed ({kept}): {fixed}"));
        let varies = if task.varies.is_empty() { "nothing".to_owned() } else { task.varies.join("; ") };
        lines.push(format!("      varies: {varies}"));
    }
    let is_new = if task.is_new { "new file" } else { "complete" };
    lines.push(format!("      destination: {} ({is_new})", task.destination));
    lines.extend(task.importers.iter().map(|(file, path)| format!("      import: {file} writes `import \"{path}\"`")));
    let writes = task.writes.iter();
    lines.extend(writes.map(|line| format!("      in {}, write: {line}", task.destination)));
    lines.extend(task.notes.iter().map(|note| format!("      note: {note}")));
}

/// The words that open a gesture which needs the `import` lines first.
const IMPORTS_THEN: &str = "add the `import` lines given above, then ";

const CALL_ORIGINAL: [&str; 4] = [
    "read every place cited and keep only those that play one role",
    "call `NAME`, which writes it already: give it the values that each place writes, if it takes some; do not write another component",
    "{imports}replace the calls of one place by one call of `NAME`, check, then the next places",
    "delete the calls that were replaced",
];

/// The gestures that write a component. `{imports}` stands where the `import` lines are added.
fn written_gestures(kind: TaskKind, has_imports: bool) -> Vec<String> {
    let gestures: &[&str] = match kind {
        TaskKind::Assembly => &[
            "read every place cited and keep only those that play one role",
            "write the component in the destination: what is fixed in its body, what varies as parameters; a new file is its `import` lines, then `library Name { … }` around the component",
            "{imports}",
            "replace the calls of one place by one call, check, then the next places",
            "delete the calls that were replaced",
        ],
        TaskKind::Page => &[
            "search who reads the long file alone (`include_str!`, an install or packaging script, a copy): it has to carry the new file too",
            "create the file with `part Name { … }` and move the lines given above there, unchanged",
            "write the `include` line given above at the line where the block was",
            "check, then compare the images",
        ],
        TaskKind::Finishing => &[
            "read every place cited and keep only those that play one role",
            "write the component in the destination, with what belongs to the place as parameters; a new file is `library Name { … }` around the component",
            "{imports}replace one place by a call, check, then the next places",
            "delete what was replaced",
        ],
    };
    let imports = match (kind, has_imports) {
        (_, false) => "",
        (TaskKind::Assembly, true) => {
            "add the `import` lines given above: those of the places, and in the destination those of the components it calls"
        }
        (_, true) => IMPORTS_THEN,
    };
    let filled = gestures.iter().map(|gesture| gesture.replace("{imports}", imports));
    filled.filter(|gesture| !gesture.is_empty()).collect()
}

/// Whether some of these entries gives an `import` line to write.
fn has_imports(tasks: &[&(String, usize, &Task)]) -> bool {
    tasks.iter().any(|(_, _, task)| !task.importers.is_empty() || !task.writes.is_empty())
}

/// The scenes and entry numbers that a list of gestures is for.
fn aimed(tasks: &[&(String, usize, &Task)]) -> String {
    let mut scenes: Vec<(&str, Vec<String>)> = Vec::new();
    for (scene, number, _) in tasks {
        match scenes.last_mut() {
            Some((last, numbers)) if *last == scene.as_str() => numbers.push(number.to_string()),
            _ => scenes.push((scene, vec![number.to_string()])),
        }
    }
    let each: Vec<String> =
        scenes.into_iter().map(|(scene, numbers)| format!("scene {scene}: {}", numbers.join(", "))).collect();
    each.join("; ")
}

fn gesture_lines(step: &LaterStep, lines: &mut Vec<String>) {
    lines.push("gestures, in order, one entry at a time".to_owned());
    let tasks: Vec<(String, usize, &Task)> = step
        .scenes
        .iter()
        .flat_map(|(name, _, tasks, _)| tasks.iter().zip(1..).map(move |(task, number)| (name.clone(), number, task)))
        .collect();
    let originals: BTreeSet<Option<&str>> = tasks.iter().map(|(_, _, task)| task.original.as_deref()).collect();
    let is_mixed = originals.len() > 1;
    let mut number = 0;
    for original in originals {
        let aim: Vec<_> = tasks.iter().filter(|(_, _, task)| task.original.as_deref() == original).collect();
        let gestures: Vec<String> = match original {
            None => written_gestures(step.kind, has_imports(&aim)),
            Some(name) => {
                let imports = if has_imports(&aim) { IMPORTS_THEN } else { "" };
                CALL_ORIGINAL
                    .iter()
                    .map(|gesture| gesture.replace("{imports}", imports).replace("NAME", name))
                    .collect()
            }
        };
        if is_mixed {
            let what = original.map_or_else(|| "to write a component".to_owned(), |name| format!("to call `{name}`"));
            lines.push(format!("{what} ({})", aimed(&aim)));
        }
        for gesture in gestures {
            number += 1;
            lines.push(format!("{number}. {gesture}"));
        }
    }
}

fn rule_lines(kind: TaskKind, lines: &mut Vec<String>) {
    lines.push("rules of the language to keep".to_owned());
    let rules: &[&str] = match kind {
        TaskKind::Assembly | TaskKind::Finishing => &[
            "`component Name(x: number, tone: color = #111) { … }`; two components cannot have the same name, imported ones included",
            "a call takes no `at:` or `from:`: it takes what a group takes (`move: x, y`, `show:`, `opacity:`, `z:`)",
            "`import \"file.plm\"` comes before `scene` or `library`; a library only declares; a component it calls has to be imported, by the library or by the scene: write it in the library, so that every scene finds it",
        ],
        TaskKind::Page => &[
            "a `part` is the scene in one more file: same names, same facts, same paint order; a library reached by `import` only declares and draws nothing outside a component. So take `part` and `include` here",
            "inside `part Name { … }` there is no `import`: the file may write its `import`s before `part`",
            "a part is not opened alone: `pleamar --check` on it says so, check the scene",
            "a `page` block stays inside its `pages`: the `include` takes the place of the content inside the braces, or of the whole block",
        ],
    };
    lines.extend(rules.iter().map(|rule| format!("- {rule}")));
}

fn question_lines(kind: TaskKind, lines: &mut Vec<String>) {
    lines
        .push("questions of meaning: take the default unless you know better, and note the choice you made".to_owned());
    lines.push(
        match kind {
            TaskKind::Assembly => "- do these places play one role? Default: same role, one component; alike by chance, leave them and note why. Name the component after that role",
            TaskKind::Page => "- what name for the part? Default: the name of the page, in the form of the project's parts",
            TaskKind::Finishing => "- is it one movement or one drawing by intent? Default: same role, share it; alike by chance, leave it and note why",
        }
        .to_owned(),
    );
}

/// The practices that a step of this kind is about.
fn practices(kind: TaskKind) -> &'static [Practice] {
    match kind {
        TaskKind::Assembly => &[WRITTEN_ONCE, GENERIC_TO_SPECIFIC],
        TaskKind::Page => &[SEPARATE_PARTS, GENERIC_TO_SPECIFIC],
        TaskKind::Finishing => &[WRITTEN_ONCE],
    }
}

fn step_lines(step: &LaterStep) -> Vec<String> {
    let mut lines: Vec<String> = goal(step.kind).iter().map(|line| (*line).to_owned()).collect();
    lines.push(reference_line(practices(step.kind)));
    lines.push(BEFORE.to_owned());
    lines.extend(step.left.iter().map(|why| format!("left as it is: {why}")));
    if step.scenes.is_empty() {
        return lines;
    }
    for (name, path, tasks, more) in &step.scenes {
        lines.push(format!("scene {name} ({path})"));
        for (at, task) in tasks.iter().enumerate() {
            task_lines(step.kind, at + 1, task, &mut lines);
        }
        if *more > 0 {
            lines.push(format!("    and {more} more"));
        }
    }
    gesture_lines(step, &mut lines);
    rule_lines(step.kind, &mut lines);
    question_lines(step.kind, &mut lines);
    lines.push("checks".to_owned());
    lines.extend(step.check.iter().map(|scene| format!("- pleamar --check {scene}")));
    image_lines(&step.check, &mut lines);
    lines.push("- pleamar-lint --structure".to_owned());
    lines.push(PROJECT_CHECKS.to_owned());
    let kept = if step.kind == TaskKind::Page { "" } else { ", or is left with its reason noted" };
    lines.push(format!("this step is done when the checks pass and what is cited above is no longer told{kept}; then run `pleamar-lint --structure` again: the lines will have moved"));
    lines
}

/// The three last stages.
#[must_use]
pub fn later_lines(advice: &Advice) -> Vec<String> {
    let mut lines = Vec::new();
    summaries(&advice.stages, &mut lines);
    scene_lines(&advice.stages, &mut lines);
    lines.extend(advice.later.as_ref().map(step_lines).into_iter().flatten());
    lines
}
