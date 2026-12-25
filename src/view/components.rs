//! The lines of the second step, written so that a person or a program without any other context
//! can follow it. The rules of the language it tells were tried with `pleamar --check`.

use crate::model::drawings::Spot;
use crate::model::instruction::{Called, ComponentStep, Home, Piece, SceneStep};
use crate::view::common::{
    ASIDE, BEFORE, PROJECT_CHECKS, REFERENCE, counted, counted_line, image_lines, unchecked_files,
};
use std::collections::{BTreeMap, BTreeSet};

/// The longest value, and the most places, whose values are written one by one.
const SHORT: usize = 40;
const MOST: usize = 8;

/// The places, one line for each file: `path:line,line`.
fn place_lines(places: &[Vec<Spot>]) -> impl Iterator<Item = String> {
    let mut found: BTreeMap<&str, BTreeMap<usize, usize>> = BTreeMap::new();
    for spot in places.iter().flatten() {
        *found.entry(&spot.path).or_default().entry(spot.line).or_default() += 1;
    }
    found.into_iter().map(|(path, lines)| {
        let each: Vec<String> = lines.into_iter().map(|(line, count)| counted_line(line, count)).collect();
        format!("        {path}:{}", each.join(","))
    })
}

/// A component that exists, and what is said of it.
fn said(one: &Called) -> String {
    let component = &one.component;
    let role = if one.is_generic { "generic".to_owned() } else { "shared".to_owned() };
    let uses = if one.uses.is_empty() { String::new() } else { format!(", reads {}", one.uses.join(", ")) };
    format!("`{}` ({}:{}, {role}{uses})", component.name, component.path, component.line)
}

fn home_lines(home: &Home, lines: &mut Vec<String>) {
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
            lines.push(format!(
                "    destination: call {} in place of each drawing that is not in it; when a place differs, add it a parameter, with a default value that keeps its current callers as they are",
                said(first)
            ));
        }
        Home::Folder(path) => lines.push(format!(
            "    destination: new component in {path}, the library of the folder with the most generic components"
        )),
        Home::SameFile(path) => {
            lines.push(format!("    destination: new component in {path}, where all its places are"));
        }
        Home::Library { path, .. } => {
            lines.push(format!("    destination: new component in {path}, a library: its places are in several files"));
        }
    }
}

fn parameter_line(property: &str, values: &[String]) -> String {
    let is_short = values.len() <= MOST && values.iter().all(|value| value.chars().count() <= SHORT);
    if is_short {
        format!("    parameter for {property}: {} (in the order of the places)", values.join(" | "))
    } else {
        format!("    parameter for {property}: differs from place to place, read each one")
    }
}

fn piece_lines(piece: &Piece, lines: &mut Vec<String>) {
    lines.push(format!("  - {}: {}", piece.shape, counted(piece.places.len(), "place")));
    lines.extend(place_lines(&piece.places));
    if !piece.fixed.is_empty() {
        let each: Vec<String> = piece.fixed.iter().map(|(name, value)| format!("{name}: {value}")).collect();
        // `at: from: 0, 0` says `from:` once.
        let each: Vec<String> =
            each.into_iter().map(|one| one.replace("at: at:", "at:").replace("from: from:", "from:")).collect();
        lines.push(format!("    fixed: {}", each.join("; ")));
    }
    lines.extend(piece.parameters.iter().map(|one| parameter_line(&one.property, &one.values)));
    if !piece.reads.is_empty() {
        lines.push(format!(
            "    state read by the places: {} (the caller passes it; a generic component reads no state of the scene)",
            piece.reads.join(", ")
        ));
    }
    home_lines(&piece.home, lines);
}

fn scene_lines(scene: &SceneStep, lines: &mut Vec<String>) {
    if scene.pieces.is_empty() {
        return;
    }
    lines.push(format!("drawings of scene {} ({}), the most copied first", scene.name, scene.path));
    scene.pieces.iter().for_each(|piece| piece_lines(piece, lines));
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
            Home::Call(called) => match called.first() {
                Some(one) => (one.component.path.as_str(), false),
                None => continue,
            },
            Home::Folder(path) | Home::SameFile(path) => (path.as_str(), false),
            Home::Library { path, is_new } => (path.as_str(), *is_new),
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

/// The gestures, the same for every piece.
fn gesture_lines(lines: &mut Vec<String>) {
    let gestures = [
        "take the images told under checks, before any change",
        "take one drawing of the list and answer the questions below for it; if you leave it, note why and take the next one",
        "write the component from its first place, with a parameter for each thing that differs; shapes and zones that are one above the other go together, in the order they are written; a fixed measure told with ` / ` is one per shape, or one value written under several names: check they are equal and write one that the file of the component sees",
        "replace that first place by the call, where the drawing was (things are painted in the order they are written)",
        "run `pleamar --check` on the scenes",
        "replace the other places one at a time, checking after each",
        "delete what is left of the original drawing, then run all the checks",
    ];
    lines.push("steps, in this order".to_owned());
    lines.extend(gestures.iter().enumerate().map(|(number, gesture)| format!("{}. {gesture}", number + 1)));
}

/// The rules of the language that this step meets (`docs/11-language-reference.md` of pleamar).
fn rule_lines(step: &ComponentStep, lines: &mut Vec<String>) {
    let has_library =
        step.scenes.iter().flat_map(|scene| &scene.pieces).any(|piece| !matches!(piece.home, Home::SameFile(_)));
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
    let mut name = "- name of the component: name it after its role (what it is for, not how it looks), in the form of the names of the project".to_owned();
    if !step.known_names.is_empty() {
        let names: Vec<String> = step.known_names.iter().map(|one| format!("`{one}`")).collect();
        name = format!(
            "{name}: {} (examples only: search the project that the name you choose is free)",
            names.join(", ")
        );
    }
    lines.push(name);
    lines.push("- name of a new library file: the one told is provisional. Default: keep it".to_owned());
}

/// The lines of the second step.
#[must_use]
pub fn component_lines(step: &ComponentStep) -> Vec<String> {
    let mut lines = vec![
        "instruction, step 2: make a component of each copied drawing".to_owned(),
        BEFORE.to_owned(),
        "goal: a drawing written three times or more is written once, in a component, so that it changes in one place; what looks the same on screen before and after".to_owned(),
        REFERENCE.to_owned(),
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
    lines.push("animations written several times are only told below: they stay as they are in this step".to_owned());
    gesture_lines(&mut lines);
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
