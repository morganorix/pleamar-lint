//! The lines of the second step, written so that a person or a program without any other context
//! can follow it. The rules of the language it tells were tried with `pleamar --check`.

use crate::model::instruction::{Called, ComponentStep, Home, Piece, Refused, SceneStep, Skipped, Unseen, Why};
use crate::model::practices::{SEPARATE_PARTS, WRITTEN_ONCE};
use crate::view::common::{
    ASIDE, BEFORE, PROJECT_CHECKS, counted, image_lines, reference_line, spot_lines, unchecked_files,
};
use std::collections::{BTreeMap, BTreeSet};

/// Between two writings of one measure: never `/`, which divides.
const OR: &str = " or ";

/// Between the writings of the layers of one place: all of them are written.
const AND: &str = " and ";

/// The longest value, and the most places, whose values are written one by one.
const SHORT: usize = 40;
const MOST: usize = 8;

/// A component that exists, and what is said of it.
fn said(one: &Called) -> String {
    let component = &one.component;
    let role = if one.is_generic { "generic".to_owned() } else { "shared".to_owned() };
    let uses = if one.uses.is_empty() { String::new() } else { format!(", reads {}", one.uses.join(", ")) };
    format!("`{}` ({}:{}, {role}{uses})", component.name, component.path, component.line)
}

fn refused_line(one: &Refused) -> String {
    let name = said(&one.called);
    match &one.why {
        Why::Layers(shapes) => format!("    {name} carries only {}: not the destination", shapes.join(" + ")),
        Why::Circle => format!(
            "    {name} draws it, but importing its library from the places would make a circle of imports: not the destination"
        ),
        Why::Unseen(file) => format!(
            "    {name} is declared outside a library and {file} cannot import it; it reads {}, so it cannot be moved: not the destination",
            one.called.uses.join(", ")
        ),
        Why::Movable(file) => format!(
            "    {name} draws it too; it is declared outside a library and {file} cannot import it, so it could only be moved: not the destination"
        ),
    }
}

/// What the destination does not see, and what to do then.
fn unseen_line(path: &str, unseen: &[Unseen]) -> String {
    let each: Vec<String> = unseen
        .iter()
        .map(|one| {
            let taken = one.taken.as_ref().map_or_else(String::new, |other| {
                let what = if other.is_let { "another `let`" } else { "declared otherwise" };
                format!("; `{}` there is already {what}, {}:{}", one.name, other.spot.path, other.spot.line)
            });
            format!("`{}` ({}:{}{taken})", one.name, one.path, one.line)
        })
        .collect();
    let renamed = if unseen.iter().any(|one| one.taken.is_some()) {
        ". A name that is already taken there cannot move as it is: rename it or make it a parameter"
    } else {
        ""
    };
    format!(
        "    {path} does not see {}. Default: for each, move that `let` into {path} when the file that declares it already imports {path} or can import it without a circle (add that import), else make it a parameter of the component{renamed}",
        each.join(", ")
    )
}

/// Why no library of the folders ranked before the destination is the one.
fn skipped_reasons(skipped: &Skipped) -> Vec<String> {
    let folder_name = |folder: &str| if folder.is_empty() { "./".to_owned() } else { folder.to_owned() };
    let mut reasons = Vec::new();
    let none: Vec<String> = skipped
        .without_library
        .iter()
        .filter(|one| one.unreached.is_empty())
        .map(|one| folder_name(&one.folder))
        .collect();
    if !none.is_empty() {
        let verb = if none.len() == 1 { "holds" } else { "hold" };
        reasons.push(format!("{} {verb} generic components but no library that can be edited", none.join(", ")));
    }
    for one in skipped.without_library.iter().filter(|one| !one.unreached.is_empty()) {
        let verb = if one.unreached.len() == 1 { "is" } else { "are" };
        reasons.push(format!(
            "{} holds generic components but the scene imports no library there that can be edited ({} {verb} not imported)",
            folder_name(&one.folder),
            one.unreached.join(", ")
        ));
    }
    if !skipped.passed_over.is_empty() {
        reasons.push(format!("{} would be imported in a circle", skipped.passed_over.join(", ")));
    }
    reasons
}

/// Why no library ranked before one of a generic folder is the destination.
fn folder_reasons(skipped: &Skipped, without_values: &[String]) -> Vec<String> {
    let mut reasons = skipped_reasons(skipped);
    if !without_values.is_empty() {
        let verb = if without_values.len() == 1 { "lacks" } else { "lack" };
        reasons.push(format!("{} {verb} names that its fixed values read", without_values.join(", ")));
    }
    reasons
}

/// What was ranked before a destination that is not in a generic folder.
fn skipped_line(skipped: &Skipped, lines: &mut Vec<String>) {
    let reasons = skipped_reasons(skipped);
    if !reasons.is_empty() {
        lines.push(format!("    not in a generic folder: {}", reasons.join("; ")));
    }
}

fn home_lines(piece: &Piece, lines: &mut Vec<String>) {
    lines.extend(piece.refused.iter().map(refused_line));
    let Some(home) = &piece.home else { return };
    if let Some(moved) = &piece.moved {
        let one = &moved.called;
        let path = match home {
            Home::Folder { path, .. } | Home::SameFile(path) | Home::Library { path, .. } => path,
            Home::Call(_) => return,
        };
        if !moved.others.is_empty() {
            let each: Vec<String> = std::iter::once(one).chain(&moved.others).map(said).collect();
            lines.push(format!(
                "    question: several components draw it: {}. Default: move `{}`, the most called",
                each.join(", "),
                one.component.name
            ));
        }
        lines.push(format!("    {} is declared outside a library and {} cannot import it", said(one), moved.unseen_by));
        lines.push(format!(
            "    destination: move `{}` into {path}, then call it in place of each drawing; if it cannot be moved, write a new component in {path} under another name",
            one.component.name
        ));
        if let Home::Folder { without_values, .. } = home {
            let reasons = folder_reasons(&piece.skipped, without_values);
            if !reasons.is_empty() {
                lines.push(format!("    ranked before it: {}", reasons.join("; ")));
            }
        } else {
            skipped_line(&piece.skipped, lines);
        }
        return;
    }
    match home {
        Home::Call(called) => {
            let Some(first) = called.first() else { return };
            if called.len() > 1 {
                let each: Vec<String> = called.iter().map(said).collect();
                lines.push(format!(
                    "    question: several components draw it: {}. Default: `{}`, the most called",
                    each.join(", "),
                    first.component.name
                ));
            }
            lines.push(format!("    destination: call {} in place of each drawing that is not in it", said(first)));
        }
        Home::Folder { path, generics, without_values, is_top } => {
            let reasons = folder_reasons(&piece.skipped, without_values);
            let folder = if *is_top { "the folder with the most generic components" } else { "the next folder" };
            let why = if reasons.is_empty() {
                format!(", a library of {folder} ({generics} in this file)")
            } else {
                format!(": {}; a library of {folder}", reasons.join("; "))
            };
            lines.push(format!("    destination: new component in {path}{why}"));
            if !piece.unseen.is_empty() {
                lines.push(unseen_line(path, &piece.unseen));
            }
        }
        Home::SameFile(path) => {
            lines.push(format!("    destination: new component in {path}, where all its places are"));
            skipped_line(&piece.skipped, lines);
        }
        Home::Library { path, .. } => {
            lines.push(format!("    destination: new component in {path}, a library: its places are in several files"));
            skipped_line(&piece.skipped, lines);
        }
    }
}

fn parameter_line(property: &str, values: &[Vec<String>], has_later_values: bool) -> String {
    let values: Vec<String> = values.iter().map(|writings| writings.join(AND)).collect();
    let is_short = values.len() <= MOST && values.iter().all(|value| value.chars().count() <= SHORT);
    if is_short {
        let later = if has_later_values { ", then of those told under later scenes" } else { "" };
        format!("    parameter for {property}: {} (in the order of the places{later})", values.join(" | "))
    } else {
        format!("    parameter for {property}: differs from place to place, read each one")
    }
}

fn piece_lines(piece: &Piece, lines: &mut Vec<String>) {
    lines.push(format!("  - {}: {}", piece.shape, counted(piece.places.len(), "place")));
    lines.extend(spot_lines(piece.places.iter().flatten()));
    if !piece.fixed.is_empty() {
        let each = piece.fixed.iter().map(|(name, choices)| {
            let choices: Vec<String> = choices.iter().map(|layers| layers.join(AND)).collect();
            format!("{name}: {}", choices.join(OR))
        });
        // `at: from: 0, 0` says `from:` once.
        let each: Vec<String> = each.map(|one| one.replace("at: at:", "at:").replace("from: from:", "from:")).collect();
        lines.push(format!("    fixed: {}", each.join("; ")));
    }
    let parameters = piece.parameters.iter();
    lines.extend(parameters.map(|one| parameter_line(&one.property, &one.values, piece.has_later_values)));
    if !piece.reads.is_empty() {
        lines.push(format!(
            "    state read by the places: {} (the caller passes it; a generic component reads no state of the scene)",
            piece.reads.join(", ")
        ));
    }
    for (shape, scene) in &piece.piled {
        lines.push(format!(
            "    one over the other with {shape}, told under scene {scene}: keep them together, in the order they are written"
        ));
    }
    home_lines(piece, lines);
}

fn scene_lines(scene: &SceneStep, lines: &mut Vec<String>) {
    if scene.pieces.is_empty() && scene.repeats.is_empty() {
        return;
    }
    lines.push(format!("drawings of scene {} ({}), the most copied first", scene.name, scene.path));
    scene.pieces.iter().for_each(|piece| piece_lines(piece, lines));
    for one in &scene.repeats {
        lines.push(format!(
            "  - {}: told under scene {}; {}, of the same component",
            one.shape,
            one.scene,
            counted(one.places.len(), "new place")
        ));
        lines.extend(spot_lines(one.places.iter().flatten()));
    }
    if scene.more > 0 {
        lines.push(format!("    and {} more: run `pleamar-lint --structure` again after this step", scene.more));
    }
}

/// A file of the components: whether it is new, and who has to import it.
type Needed<'step> = (bool, BTreeSet<(&'step str, &'step str)>);

/// The files that a new component needs: the new libraries and the imports.
fn file_lines(step: &ComponentStep, lines: &mut Vec<String>) {
    let mut files: BTreeMap<&str, Needed> = BTreeMap::new();
    for piece in step.scenes.iter().flat_map(|scene| &scene.pieces) {
        let (path, is_new) = match &piece.home {
            Some(Home::Call(called)) => match called.first() {
                Some(one) => (one.component.path.as_str(), false),
                None => continue,
            },
            Some(Home::Folder { path, .. } | Home::SameFile(path)) => (path.as_str(), false),
            Some(Home::Library { path, is_new }) => (path.as_str(), *is_new),
            None => continue,
        };
        let one = files.entry(path).or_insert((is_new, BTreeSet::new()));
        one.1.extend(piece.importers.iter().map(|(file, import)| (file.as_str(), import.as_str())));
    }
    lines.push("files".to_owned());
    for (path, (is_new, importers)) in files {
        let verb = if is_new { "create" } else { "complete" };
        let what = if is_new { ": a library of components (`library Name { component … }`)" } else { "" };
        let imports: Vec<String> =
            importers.iter().map(|(file, import)| format!("{file} adds `import \"{import}\"`")).collect();
        let imports = if imports.is_empty() { String::new() } else { format!("; {}", imports.join(", ")) };
        lines.push(format!("- {verb} {path}{what}{imports}"));
    }
}

const NEW_COMPONENT: [&str; 7] = [
    "take the images told under checks, before any change",
    "take one drawing of the list and answer the questions below for it; if you leave it, note why and take the next one",
    "write the component from its first place, with a parameter for each thing that differs; shapes and zones that are one above the other go together, in the order they are written; values joined with ` and ` are one per shape; a fixed measure told with ` or ` is one value written under several names: check they are equal and write one that the file of the component sees",
    "replace that first place by the call, where the drawing was (things are painted in the order they are written)",
    "run `pleamar --check` on the scenes",
    "replace the other places one at a time, checking after each",
    "delete what is left of the original drawing, then run all the checks",
];

const CALL_COMPONENT: [&str; 6] = [
    "take the images told under checks, before any change",
    "take one drawing of the list and answer the questions below for it; if you leave it, note why and take the next one",
    "read the component and compare it with each place; if the destination says `move`, first move it into that library, add the imports told under files and run `pleamar --check`",
    "where a place differs, add the component a parameter, with a default value that keeps its current callers as they are",
    "replace each drawing by the call, where the drawing was, one at a time, running `pleamar --check` after each",
    "run all the checks",
];

/// Whether the piece asks for a component that exists.
fn is_call(piece: &Piece) -> bool {
    piece.moved.is_some() || matches!(piece.home, Some(Home::Call(_)))
}

/// The gestures for what the pieces ask: to call a component, to make one, or both.
fn gesture_lines(step: &ComponentStep, lines: &mut Vec<String>) {
    let pieces = || step.scenes.iter().flat_map(|scene| &scene.pieces);
    let calls = pieces().any(is_call);
    let makes = pieces().any(|piece| !is_call(piece));
    let sets = [
        (calls, "call an existing component", "call", CALL_COMPONENT.as_slice()),
        (makes, "make a new component", "new component", NEW_COMPONENT.as_slice()),
    ];
    for (_, goal, word, gestures) in sets.into_iter().filter(|set| set.0) {
        let which = if calls && makes { format!(" (drawings whose destination says `{word}`)") } else { String::new() };
        lines.push(format!("steps to {goal}{which}, in this order"));
        lines.extend(gestures.iter().enumerate().map(|(number, gesture)| format!("{}. {gesture}", number + 1)));
    }
}

/// The rules of the language that this step meets (`docs/11-language-reference.md` of pleamar).
fn rule_lines(step: &ComponentStep, lines: &mut Vec<String>) {
    let has_library =
        step.scenes.iter().flat_map(|scene| &scene.pieces).any(|piece| !matches!(piece.home, Some(Home::SameFile(_))));
    lines.push("rules of the language to keep".to_owned());
    lines.push("- `component Name(x: number, tone: color = #111) { … }` may be written anywhere in the scene or a part, even after its calls; two components cannot have the same name, imported ones included".to_owned());
    lines.push("- types of parameters: number, color, text, record, event, image, bool, gesture, spring. Arguments go by position, then by name; a parameter with a default may be left out, and after one with a default the others need one too".to_owned());
    lines.push("- inside a component, a name is looked up in its parameters and `let`s, then what it declares, then its library, then what calls it and the scene (not in a `strict` library)".to_owned());
    lines.push("- a call takes no `at:` or `from:`: it takes what a group takes (`move: x, y`, `show:`, `opacity:`, `z:`). To keep each place where it is, pass the position as parameters of type number and keep `at:` or `from:` inside the component".to_owned());
    lines.push("- a call may stand in a `group`, a `repeat`, a `for`, a `row` or a `column`; a `body` block cannot hold a call: leave a shape of a `body` where it is and note it".to_owned());
    if has_library {
        lines.push("- `import \"file.plm\"` comes before `scene` or `library`, its path starting from the importing file; a library only declares (`let`, `spring`, `component`…): it draws nothing outside a component".to_owned());
    }
    if step.has_strict {
        lines.push("- a component of a `strict` library reads no name of the scene: it takes it as a parameter, or its file imports it".to_owned());
    }
}

fn question_lines(step: &ComponentStep, lines: &mut Vec<String>) {
    lines
        .push("questions of meaning: take the default unless you know better, and note the choice you made".to_owned());
    lines.push("- for each drawing: do these places play one role? Default: read each place; same role: one component; small pieces of one picture (the bars or dots of an icon): leave them; measures alike by chance: leave them. Note what you leave and why".to_owned());
    let pieces = || step.scenes.iter().flat_map(|scene| &scene.pieces);
    if pieces().any(|piece| !is_call(piece)) {
        lines.push(component_name_line(&step.known_names));
    }
    let is_new_library = |piece: &Piece| matches!(piece.home, Some(Home::Library { is_new: true, .. }));
    if pieces().any(is_new_library) {
        lines.push("- name of a new library file: the one told is provisional. Default: keep it".to_owned());
    }
}

fn component_name_line(known_names: &[String]) -> String {
    let name = "- name of the component: name it after its role (what it is for, not how it looks), in the form of the names of the project";
    if known_names.is_empty() {
        return name.to_owned();
    }
    let names: Vec<String> = known_names.iter().map(|one| format!("`{one}`")).collect();
    format!("{name}: {} (examples only: search the project that the name you choose is free)", names.join(", "))
}

/// The lines of the second step.
#[must_use]
pub fn component_lines(step: &ComponentStep) -> Vec<String> {
    let mut lines = vec![
        "instruction, step 2: make a component of each copied drawing".to_owned(),
        BEFORE.to_owned(),
        "goal: a drawing written three times or more is written once, in a component, so that it changes in one place; what looks the same on screen before and after".to_owned(),
        reference_line(&[WRITTEN_ONCE, SEPARATE_PARTS]),
    ];
    file_lines(step, &mut lines);
    step.scenes.iter().for_each(|scene| scene_lines(scene, &mut lines));
    for (file, places) in &step.left_aside {
        lines.push(format!(
            "- left aside: {file} draws these at {} ({ASIDE}: it does not count towards them and no step changes it)",
            counted(*places, "place")
        ));
    }
    lines.extend(unchecked_files(&step.unchecked));
    if step.has_animations {
        lines.push(
            "animations written several times are only told below: they stay as they are in this step".to_owned(),
        );
    }
    gesture_lines(step, &mut lines);
    rule_lines(step, &mut lines);
    question_lines(step, &mut lines);
    lines.push("checks".to_owned());
    lines.extend(step.check.iter().map(|scene| format!("- pleamar --check {scene}")));
    image_lines(&step.filmed, &mut lines);
    lines.push("- pleamar-lint --structure".to_owned());
    lines.push(PROJECT_CHECKS.to_owned());
    lines.push("this step is done when the checks pass, the images are the same, and each drawing cited above is either in a component or left with its reason noted".to_owned());
    lines.push("a later run still tells what you left, and a component that replaced copies is no longer told: read your notes, and do not redo it for a drawing you left".to_owned());
    lines
}
