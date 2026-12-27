//! `--structure --format json`: the report of the text as one object on one line
//! (`docs/structure.md`). `text` holds every line of the text; the other fields hold its data.

use crate::core::quote::quoted;
use crate::model::drawings::{Drawings, Spot};
use crate::model::instruction::{
    Advice, Called, ComponentStep, Entry, Home, Instruction, LaterStep, Moved, Piece, Refused, Repeat, SameName,
    Skipped, Target, Task, TaskKind, Why,
};
use crate::model::layers::{Breach, Folder};
use crate::model::pages::LongFile;
use crate::model::review::Review;
use crate::model::sequence::{Near, Sequence};
use crate::model::stages::Stages;
use crate::model::structure::{Construction, DoubtKind, UnitKind};
use crate::model::triage::LeftOnPurpose;
use crate::model::values::{Judgement, Local, Place, SortReport, Value};
use crate::view::common::{json_list, json_optional, json_place, json_strings};
use crate::view::folders::folder_json;
use crate::view::foundation::foundation_json;
use crate::view::order::proposed_json;
use crate::view::structure::{said, structure_lines};

/// Version of the object: changed when a field is removed, renamed or changes meaning.
const FORMAT_VERSION: u32 = 1;

fn place(place: &Place) -> String {
    format!(
        "{{{},\"written\":{},\"role\":{},\"component\":{}}}",
        json_place(&place.path, place.line),
        quoted(&place.written),
        quoted(&place.role),
        json_optional(place.component.as_deref()),
    )
}

fn local(local: &Local) -> String {
    format!(
        "{{\"name\":{},{},\"spring\":{},\"value\":{},\"common_path\":{},\"common_line\":{},\"common_value\":{}}}",
        quoted(&local.name),
        json_place(&local.path, local.line),
        local.is_spring,
        quoted(&local.value),
        quoted(&local.common_path),
        local.common_line,
        quoted(&local.common_value),
    )
}

fn value(value: &Value) -> String {
    let named = value.named.as_ref().map_or_else(
        || "null".to_owned(),
        |named| format!("{{\"name\":{},{}}}", quoted(&named.name), json_place(&named.path, named.line)),
    );
    format!(
        "{{\"sort\":{},\"value\":{},\"named\":{named},\"places\":{}}}",
        quoted(value.sort.name()),
        quoted(&value.text),
        json_list(value.places.iter().map(place)),
    )
}

fn sort(report: &SortReport) -> String {
    format!(
        "{{\"sort\":{},\"answer\":{},\"names\":{},\"common\":{}}}",
        quoted(report.sort.name()),
        quoted(report.answer.name()),
        json_strings(&report.names),
        json_list(report.common.iter().map(value)),
    )
}

fn scenes(judgement: &Judgement) -> String {
    json_list(judgement.scenes.iter().map(|scene| {
        format!(
            "{{\"name\":{},\"path\":{},\"aside\":{},\"sorts\":{},\"not_found\":{},\"ignored\":{},\"generated\":{}}}",
            quoted(&scene.name),
            quoted(&scene.path),
            scene.aside,
            json_list(scene.sorts.iter().map(sort)),
            json_strings(&scene.missing),
            json_strings(&scene.ignored),
            json_strings(&scene.generated),
        )
    }))
}

fn entry(entry: &Entry) -> String {
    format!(
        "{{\"name\":{},\"provisional\":{},\"destination\":{},\"declared\":{},\"moved_from\":{},\"value\":{}}}",
        quoted(&entry.name),
        entry.is_provisional,
        quoted(&entry.destination),
        entry.is_declared,
        json_optional(entry.moved_from.as_deref()),
        value(&entry.value),
    )
}

fn target(target: &Target) -> String {
    let importers = target
        .importers
        .iter()
        .map(|(file, path)| format!("{{\"file\":{},\"import\":{}}}", quoted(file), quoted(path)));
    format!(
        "{{\"path\":{},\"new\":{},\"library\":{},\"importers\":{}}}",
        quoted(&target.path),
        target.is_new,
        target.is_library,
        json_list(importers),
    )
}

/// The member about the names got twice, only when there are some.
fn same_names(found: &[SameName]) -> String {
    if found.is_empty() {
        return String::new();
    }
    let each = found.iter().map(|one| {
        let files = one.files.iter().map(|(destination, moved_from)| {
            let origin = json_optional(moved_from.as_deref());
            format!("{{\"destination\":{},\"moved_from\":{origin}}}", quoted(destination))
        });
        format!(
            "{{\"name\":{},\"other_name\":{},\"files\":{},\"scenes\":{}}}",
            quoted(&one.name),
            quoted(&one.other_name),
            json_list(files),
            json_strings(&one.scenes),
        )
    });
    format!(",\"same_names\":{}", json_list(each))
}

fn instruction(step: Option<&Instruction>) -> String {
    step.map_or_else(
        || "null".to_owned(),
        |step| {
            format!(
                "{{\"sorts\":{},\"files\":{},\"values\":{},\"more\":{},\"check\":{},\"duplicates\":{},\
                 \"known_names\":{},\"unchecked\":{},\"left_aside\":{},\"apart\":{}{}}}",
                json_list(step.sorts.iter().map(|sort| quoted(sort.name()))),
                json_list(step.targets.iter().map(target)),
                json_list(step.entries.iter().map(entry)),
                step.more,
                json_strings(&step.scenes),
                json_list(step.duplicates.iter().map(local)),
                json_strings(&step.known_names),
                unchecked(&step.unchecked),
                left_aside(&step.left_aside),
                json_strings(&step.apart),
                same_names(&step.same_names),
            )
        },
    )
}

fn home(home: &Home, skipped: &Skipped) -> String {
    let (kind, path, name, is_new) = match home {
        Home::Call(called) => {
            let first = called.first().map(|one| &one.component);
            ("call", first.map_or("", |one| one.path.as_str()), first.map(|one| one.name.as_str()), false)
        }
        Home::Folder { path, .. } => ("generic folder", path.as_str(), None, false),
        Home::SameFile(path) => ("same file", path.as_str(), None, false),
        Home::Library { path, is_new } => ("library", path.as_str(), None, *is_new),
    };
    let candidates = match home {
        Home::Call(candidates) => json_list(candidates.iter().map(called)),
        _ => json_list([]),
    };
    let passed_over = json_strings(&skipped.passed_over);
    let folders: Vec<String> = skipped.without_library.iter().map(|one| one.folder.clone()).collect();
    let without_library = json_strings(&folders);
    // Told only when a folder holds a library that the scene does not import.
    let unreached: Vec<String> = skipped
        .without_library
        .iter()
        .filter(|one| !one.unreached.is_empty())
        .map(|one| format!("{{\"folder\":{},\"libraries\":{}}}", quoted(&one.folder), json_strings(&one.unreached)))
        .collect();
    let unreached =
        if unreached.is_empty() { String::new() } else { format!(",\"unreached\":{}", json_list(unreached)) };
    // Told only when a library was preferred for the values it sees.
    let without_values = match home {
        Home::Folder { without_values, .. } if !without_values.is_empty() => {
            format!(",\"without_values\":{}", json_strings(without_values))
        }
        _ => String::new(),
    };
    format!(
        "{{\"kind\":{},\"path\":{},\"name\":{},\"new\":{is_new},\"candidates\":{candidates},\"passed_over\":{passed_over},\"without_library\":{without_library}{unreached}{without_values}}}",
        quoted(kind),
        quoted(path),
        json_optional(name),
    )
}

fn called(one: &Called) -> String {
    format!(
        "{{\"name\":{},{},\"generic\":{},\"reads\":{},\"callers\":{}}}",
        quoted(&one.component.name),
        json_place(&one.component.path, one.component.line),
        one.is_generic,
        json_strings(&one.uses),
        one.callers,
    )
}

fn moved(one: Option<&Moved>) -> String {
    one.map_or_else(
        || "null".to_owned(),
        |one| {
            format!(
                "{{\"component\":{},\"unseen_by\":{},\"others\":{}}}",
                called(&one.called),
                quoted(&one.unseen_by),
                json_list(one.others.iter().map(called)),
            )
        },
    )
}

fn refused(one: &Refused) -> String {
    let (why, layers, unseen_by) = match &one.why {
        Why::Layers(shapes) => ("layers", json_strings(shapes), None),
        Why::Circle => ("circle", json_list([]), None),
        Why::Unseen(file) => ("unseen", json_list([]), Some(file.as_str())),
        Why::Movable(file) => ("movable", json_list([]), Some(file.as_str())),
    };
    format!(
        "{{\"component\":{},\"why\":{},\"layers\":{layers},\"unseen_by\":{}}}",
        called(&one.called),
        quoted(why),
        json_optional(unseen_by),
    )
}

fn repeat(one: &Repeat) -> String {
    format!(
        "{{\"shape\":{},\"scene\":{},\"places\":{}}}",
        quoted(&one.shape),
        quoted(&one.scene),
        json_list(one.places.iter().map(|layers| spots(layers))),
    )
}

fn piece(piece: &Piece) -> String {
    let fixed = piece.fixed.iter().map(|(name, choices)| {
        let mut writings: Vec<String> = Vec::new();
        for writing in choices.iter().flatten() {
            if !writings.contains(writing) {
                writings.push(writing.clone());
            }
        }
        format!("{{\"property\":{},\"values\":{}}}", quoted(name), json_strings(&writings))
    });
    let parameters = piece.parameters.iter().map(|one| {
        let values = json_list(one.values.iter().map(json_strings));
        format!("{{\"property\":{},\"values\":{values}}}", quoted(&one.property))
    });
    let importers =
        piece.importers.iter().map(|(file, path)| format!("{{\"file\":{},\"import\":{}}}", quoted(file), quoted(path)));
    let unseen = piece.unseen.iter().map(|one| {
        let taken = one.taken.as_ref().map_or_else(String::new, |other| {
            format!(",\"taken\":{{{}}}", json_place(&other.spot.path, other.spot.line))
        });
        format!("{{\"name\":{},{}{taken}}}", quoted(&one.name), json_place(&one.path, one.line))
    });
    let piled =
        piece.piled.iter().map(|(shape, scene)| format!("{{\"shape\":{},\"scene\":{}}}", quoted(shape), quoted(scene)));
    let piled = if piece.piled.is_empty() { String::new() } else { format!(",\"piled\":{}", json_list(piled)) };
    format!(
        "{{\"shape\":{},\"places\":{},\"fixed\":{},\"parameters\":{},\"state\":{},\"destination\":{},\"moved\":{},\"refused\":{},\"unseen\":{},\"importers\":{}{piled}}}",
        quoted(&piece.shape),
        json_list(piece.places.iter().map(|layers| spots(layers))),
        json_list(fixed),
        json_list(parameters),
        json_strings(&piece.reads),
        piece.home.as_ref().map_or_else(|| "null".to_owned(), |one| home(one, &piece.skipped)),
        moved(piece.moved.as_ref()),
        json_list(piece.refused.iter().map(refused)),
        json_list(unseen),
        json_list(importers),
    )
}

fn component_instruction(step: Option<&ComponentStep>) -> String {
    step.map_or_else(
        || "null".to_owned(),
        |step| {
            let scenes = step.scenes.iter().map(|scene| {
                format!(
                    "{{\"name\":{},\"path\":{},\"pieces\":{},\"again\":{},\"more\":{}}}",
                    quoted(&scene.name),
                    quoted(&scene.path),
                    json_list(scene.pieces.iter().map(piece)),
                    json_list(scene.repeats.iter().map(repeat)),
                    scene.more,
                )
            });
            format!(
                "{{\"scenes\":{},\"check\":{},\"filmed\":{},\"known_names\":{},\"unchecked\":{},\"left_aside\":{}}}",
                json_list(scenes),
                json_strings(&step.check),
                json_strings(&step.filmed),
                json_strings(&step.known_names),
                unchecked(&step.unchecked),
                left_aside(&step.left_aside),
            )
        },
    )
}

fn unchecked(files: &[(String, Vec<String>)]) -> String {
    json_list(
        files.iter().map(|(file, scenes)| format!("{{\"file\":{},\"scenes\":{}}}", quoted(file), json_strings(scenes))),
    )
}

fn left_aside(files: &[(String, usize)]) -> String {
    json_list(files.iter().map(|(file, places)| format!("{{\"file\":{},\"places\":{places}}}", quoted(file))))
}

fn units(map: &Construction) -> String {
    let repeated = map.repeated_names();
    json_list(map.units.iter().map(|unit| {
        let kind = match unit.kind {
            UnitKind::Component(_) => "component",
            UnitKind::Part { .. } => "part",
            UnitKind::Scene => "scene",
        };
        format!(
            "{{\"name\":{},{},\"kind\":{},\"said\":{}}}",
            quoted(&unit.name),
            json_place(&unit.path, unit.line),
            quoted(kind),
            quoted(&said(map, &repeated, unit)),
        )
    }))
}

fn breach(one: &Breach) -> String {
    match one {
        Breach::Forbidden { caller, called, is_same_rank, links, back, .. } => format!(
            "{{\"from\":{},\"to\":{},\"same_rank\":{is_same_rank},\"links\":{links},\"back\":{back}}}",
            quoted(caller),
            quoted(called)
        ),
        Breach::Unplaced { stage, .. } => format!("{{\"unplaced\":{}}}", quoted(stage)),
    }
}

/// The layers of one common folder: its order, its shared pairs, its circles and, when its order is
/// written, what the calls do against it. A written order answers the pairs and the circles.
fn folder(one: &Folder) -> String {
    let is_deduced = one.written.is_none();
    let shared = one.pairs.iter().filter(|pair| is_deduced && !pair.is_clear()).map(|pair| {
        format!(
            "{{\"from\":{},\"to\":{},\"links\":{},\"back\":{}}}",
            quoted(&pair.upper),
            quoted(&pair.lower),
            pair.forward,
            pair.backward
        )
    });
    format!(
        "{{\"folder\":{},\"order\":{},\"shared\":{},\"loops\":{},\"written\":{}}}",
        quoted(&one.folder),
        json_list(one.ranks.iter().map(json_strings)),
        json_list(shared),
        json_list(one.loops.iter().filter(|_| is_deduced).map(|found| json_strings(&found.stages))),
        one.written.as_ref().map_or_else(|| "null".to_owned(), |found| json_list(found.iter().map(breach))),
    )
}

fn doubts(map: &Construction) -> String {
    json_list(map.doubts.iter().map(|doubt| {
        let kind = match doubt.kind {
            DoubtKind::Unresolved => "unresolved",
            DoubtKind::OfTheEngine => "of the engine",
        };
        format!(
            "{{{},\"kind\":{},\"message\":{}}}",
            json_place(&doubt.path, doubt.line),
            quoted(kind),
            quoted(&doubt.message),
        )
    }))
}

fn spots(places: &[Spot]) -> String {
    json_list(places.iter().map(|spot| format!("{{{}}}", json_place(&spot.path, spot.line))))
}

fn components(drawings: &Drawings) -> String {
    let scenes = drawings.scenes.iter().map(|scene| {
        let repeated = scene.drawings.iter().map(|drawing| {
            let candidates = drawing
                .candidates
                .iter()
                .map(|one| format!("{{\"name\":{},{}}}", quoted(&one.name), json_place(&one.path, one.line)));
            format!(
                "{{\"shape\":{},\"places\":{},\"varies\":{},\"state\":{},\"candidates\":{}}}",
                quoted(&drawing.shape),
                spots(&drawing.places),
                json_strings(&drawing.varies),
                json_strings(&drawing.reads),
                json_list(candidates),
            )
        });
        let animations = scene.animations.iter().map(|animation| {
            format!(
                "{{\"spring\":{},\"places\":{},\"state\":{}}}",
                quoted(&animation.spring),
                spots(&animation.places),
                json_strings(&animation.reads),
            )
        });
        format!(
            "{{\"name\":{},\"path\":{},\"aside\":{},\"answer\":{},\"drawings\":{},\"animations\":{}}}",
            quoted(&scene.name),
            quoted(&scene.path),
            scene.aside,
            quoted(scene.answer.name()),
            json_list(repeated),
            json_list(animations),
        )
    });
    format!(
        "{{\"answer\":{},\"repeated\":{},\"places\":{},\"generic\":{},\"apart\":{},\"scenes\":{}}}",
        quoted(drawings.answer.name()),
        drawings.repeated,
        drawings.places,
        drawings.generics,
        drawings.apart,
        json_list(scenes),
    )
}

fn configuration(review: &Review) -> String {
    let remarks = review.remarks.iter().map(|one| {
        format!(
            "{{\"line\":{},\"seen\":{},\"why\":{},\"fix\":{}}}",
            one.line.map_or_else(|| "null".to_owned(), |line| line.to_string()),
            quoted(&one.seen),
            quoted(&one.why),
            quoted(&one.fix),
        )
    });
    format!(
        "{{\"path\":{},\"found\":{},\"ignored_files\":{},\"reached\":{},\"remarks\":{},\"more\":{},\"kept\":{},\"notes\":{},\"unnamed_kinds\":{}}}",
        quoted(&review.path),
        review.is_found,
        review.ignored,
        json_strings(&review.reached),
        json_list(remarks),
        review.more,
        review.kept,
        json_strings(&review.notes),
        json_strings(&review.unnamed_kinds),
    )
}

fn sequence(one: &Sequence) -> String {
    format!(
        "{{\"calls\":{},\"places\":{},\"varies\":{},\"fixed\":{},\"original\":{},\"near\":{},\"folded\":{}}}",
        json_strings(&one.calls),
        spots(&one.places),
        json_strings(&one.varies),
        json_strings(&one.fixed),
        json_optional(one.original.as_deref()),
        one.near.as_ref().map_or_else(|| "null".to_owned(), near_component),
        json_list(one.folded.iter().map(Vec::as_slice).map(json_strings)),
    )
}

/// A sequence that a comment leaves, with its folded cuts.
fn left_sequence(one: &LeftOnPurpose) -> String {
    format!(
        "{{\"calls\":{},\"places\":{},\"folded\":{},\"reason\":{},{}}}",
        json_strings(&one.calls),
        spots(&one.places),
        json_list(one.folded.iter().map(Vec::as_slice).map(json_strings)),
        quoted(&one.reason),
        json_place(&one.marker.path, one.marker.line),
    )
}

fn near_component(near: &Near) -> String {
    format!("{{\"name\":{},\"own_values\":{}}}", quoted(&near.name), json_strings(&near.own_values))
}

fn long_file(one: &LongFile) -> String {
    let blocks = one
        .pages
        .iter()
        .map(|block| format!("{{\"what\":{},\"line\":{},\"end\":{}}}", quoted(&block.what), block.line, block.end));
    format!("{{\"path\":{},\"code_lines\":{},\"pages\":{}}}", quoted(&one.path), one.code_lines, json_list(blocks))
}

fn task(one: &Task) -> String {
    format!(
        "{{\"title\":{},\"places\":{},\"fixed\":{},\"varies\":{},\"destination\":{},\"new\":{},\"imports\":{},\"writes\":{},\"original\":{},\"notes\":{}}}",
        quoted(&one.title),
        spots(&one.places),
        json_strings(&one.fixed),
        json_strings(&one.varies),
        quoted(&one.destination),
        one.is_new,
        json_list(one.importers.iter().map(|(file, path)| format!(
            "{{\"file\":{},\"path\":{}}}",
            quoted(file),
            quoted(path)
        ))),
        json_strings(&one.writes),
        json_optional(one.original.as_deref()),
        json_strings(&one.notes),
    )
}

fn later(stages: &Stages, step: Option<&LaterStep>, to_check_first: Option<&str>) -> String {
    let assembled = stages.assemblies.iter().map(|scene| {
        format!(
            "{{\"name\":{},\"path\":{},\"aside\":{},\"answer\":{},\"sequences\":{}}}",
            quoted(&scene.name),
            quoted(&scene.path),
            scene.aside,
            quoted(scene.answer.name()),
            json_list(scene.sequences.iter().map(sequence)),
        )
    });
    let paged = stages.pages.iter().map(|scene| {
        format!(
            "{{\"name\":{},\"path\":{},\"aside\":{},\"answer\":{},\"files\":{},\"doubts\":{}}}",
            quoted(&scene.name),
            quoted(&scene.path),
            scene.aside,
            quoted(scene.answer.name()),
            json_list(scene.files.iter().map(long_file)),
            json_list(scene.doubts.iter().map(long_file)),
        )
    });
    let sequences = json_list(stages.told.iter().map(sequence));
    let step = step.map_or_else(
        || "null".to_owned(),
        |step| {
            let scenes = step.scenes.iter().map(|(name, path, tasks, more)| {
                format!(
                    "{{\"name\":{},\"path\":{},\"entries\":{},\"more\":{more}}}",
                    quoted(name),
                    quoted(path),
                    json_list(tasks.iter().map(task)),
                )
            });
            let kind = match step.kind {
                TaskKind::Assembly => 3,
                TaskKind::Page => 4,
                TaskKind::Finishing => 5,
            };
            format!(
                "{{\"step\":{kind},\"scenes\":{},\"check\":{},\"left\":{}}}",
                json_list(scenes),
                json_strings(&step.check),
                json_strings(&step.left)
            )
        },
    );
    format!(
        "{{\"assemblies\":{{\"answer\":{},\"sequences\":{sequences},\"scenes\":{},\"strokes_only\":{},\"left_on_purpose\":{},\"unused_markers\":{}}},\
         \"pages\":{{\"answer\":{},\"files\":{},\"scenes\":{}}},\
         \"finishing\":{{\"answer\":{},\"animations\":{},\"drawings_left\":{}}},\"step\":{step},\"to_check_first\":{}}}",
        quoted(stages.assembled.name()),
        json_list(assembled),
        stages.strokes_only,
        json_list(stages.left_on_purpose.iter().map(left_sequence)),
        spots(&stages.unused_markers),
        quoted(stages.paged.name()),
        stages.long_files,
        json_list(paged),
        quoted(stages.finishing()),
        stages.animations,
        stages.drawings_left,
        json_optional(to_check_first),
    )
}

/// The object, on one line.
#[must_use]
pub fn structure_json(map: &Construction, advice: &Advice, review: &Review) -> String {
    let Advice {
        judgement,
        is_skewed: _,
        step,
        components: second,
        drawings,
        stages,
        later: step_later,
        to_check_first,
        folders: in_folders,
        layers,
        proposed,
        foundation,
    } = advice;
    let step = step.as_ref();
    let unnameable =
        judgement.unnameable.iter().map(|one| format!("{{\"value\":{},\"count\":{}}}", quoted(&one.text), one.count));
    let lines = structure_lines(map, advice, review);
    let trimmed: Vec<String> = lines.iter().map(|line| line.trim().to_owned()).collect();
    format!(
        "{{\"format_version\":{FORMAT_VERSION},\"version\":{},\"answer\":{},\"sorts\":{},\"scenes\":{},\
         \"duplicates\":{},\"overrides\":{},\"unnameable\":{},\"instruction\":{},\"units\":{},\"doubts\":{},\"text\":{},\"components\":{},\"component_instruction\":{},\"configuration\":{},\"later\":{},\"foundation\":{},\"layers\":{},\"proposed\":{},\"folders\":{}}}",
        quoted(env!("CARGO_PKG_VERSION")),
        quoted(judgement.answer.name()),
        json_list(judgement.sorts.iter().map(sort)),
        scenes(judgement),
        json_list(judgement.shadows.duplicates.iter().map(local)),
        json_list(judgement.shadows.overrides.iter().map(local)),
        json_list(unnameable),
        instruction(step),
        units(map),
        doubts(map),
        json_strings(&trimmed),
        components(drawings),
        component_instruction(second.as_ref()),
        configuration(review),
        later(stages, step_later.as_ref(), *to_check_first),
        foundation_json(foundation),
        json_list(layers.iter().map(folder)),
        proposed_json(proposed),
        folder_json(in_folders),
    )
}
