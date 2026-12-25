//! `--structure --format json`: the report of the text as one object on one line
//! (`docs/structure.md`). `text` holds every line of the text; the other fields hold its data.

use crate::core::quote::quoted;
use crate::model::assemblies::{Near, Sequence};
use crate::model::drawings::{Drawings, Spot};
use crate::model::instruction::{
    Advice, Called, ComponentStep, Entry, Home, Instruction, LaterStep, Moved, Piece, Refused, Repeat, SameName,
    Skipped, Target, Task, TaskKind, Why,
};
use crate::model::layers::{Folder, layers};
use crate::model::pages::LongFile;
use crate::model::review::Review;
use crate::model::stages::Stages;
use crate::model::structure::{Construction, DoubtKind, UnitKind};
use crate::model::triage::LeftOnPurpose;
use crate::model::values::{Judgement, Local, Place, SortReport, Value};
use crate::view::structure::{lines_with_layers, said};

/// Version of the object: changed when a field is removed, renamed or changes meaning.
const FORMAT_VERSION: u32 = 1;

fn list(items: impl IntoIterator<Item = String>) -> String {
    format!("[{}]", items.into_iter().collect::<Vec<_>>().join(","))
}

fn strings<'text>(items: impl IntoIterator<Item = &'text String>) -> String {
    list(items.into_iter().map(|item| quoted(item)))
}

fn optional(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_owned(), quoted)
}

fn place(place: &Place) -> String {
    format!(
        "{{\"path\":{},\"line\":{},\"written\":{},\"role\":{},\"component\":{}}}",
        quoted(&place.path),
        place.line,
        quoted(&place.written),
        quoted(&place.role),
        optional(place.component.as_deref()),
    )
}

fn local(local: &Local) -> String {
    format!(
        "{{\"name\":{},\"path\":{},\"line\":{},\"spring\":{},\"value\":{},\"common_path\":{},\"common_line\":{},\"common_value\":{}}}",
        quoted(&local.name),
        quoted(&local.path),
        local.line,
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
        |named| {
            format!("{{\"name\":{},\"path\":{},\"line\":{}}}", quoted(&named.name), quoted(&named.path), named.line)
        },
    );
    format!(
        "{{\"sort\":{},\"value\":{},\"named\":{named},\"places\":{}}}",
        quoted(value.sort.name()),
        quoted(&value.text),
        list(value.places.iter().map(place)),
    )
}

fn sort(report: &SortReport) -> String {
    format!(
        "{{\"sort\":{},\"answer\":{},\"names\":{},\"common\":{}}}",
        quoted(report.sort.name()),
        quoted(report.answer.name()),
        strings(&report.names),
        list(report.common.iter().map(value)),
    )
}

fn scenes(judgement: &Judgement) -> String {
    list(judgement.scenes.iter().map(|scene| {
        format!(
            "{{\"name\":{},\"path\":{},\"aside\":{},\"sorts\":{},\"not_found\":{},\"ignored\":{},\"generated\":{}}}",
            quoted(&scene.name),
            quoted(&scene.path),
            scene.aside,
            list(scene.sorts.iter().map(sort)),
            strings(&scene.missing),
            strings(&scene.ignored),
            strings(&scene.generated),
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
        optional(entry.moved_from.as_deref()),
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
        list(importers),
    )
}

/// The member about the names got twice, only when there are some.
fn same_names(found: &[SameName]) -> String {
    if found.is_empty() {
        return String::new();
    }
    let each = found.iter().map(|one| {
        let files = one.files.iter().map(|(destination, moved_from)| {
            let origin = moved_from.as_deref().map_or_else(|| "null".to_owned(), quoted);
            format!("{{\"destination\":{},\"moved_from\":{origin}}}", quoted(destination))
        });
        format!(
            "{{\"name\":{},\"other_name\":{},\"files\":{},\"scenes\":{}}}",
            quoted(&one.name),
            quoted(&one.other_name),
            list(files),
            strings(&one.scenes),
        )
    });
    format!(",\"same_names\":{}", list(each))
}

fn instruction(step: Option<&Instruction>) -> String {
    step.map_or_else(
        || "null".to_owned(),
        |step| {
            format!(
                "{{\"sorts\":{},\"files\":{},\"values\":{},\"more\":{},\"check\":{},\"duplicates\":{},\
                 \"known_names\":{},\"unchecked\":{},\"left_aside\":{},\"apart\":{}{}}}",
                list(step.sorts.iter().map(|sort| quoted(sort.name()))),
                list(step.targets.iter().map(target)),
                list(step.entries.iter().map(entry)),
                step.more,
                strings(&step.scenes),
                list(step.duplicates.iter().map(local)),
                strings(&step.known_names),
                unchecked(&step.unchecked),
                left_aside(&step.left_aside),
                strings(&step.apart),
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
        Home::Call(candidates) => list(candidates.iter().map(called)),
        _ => list([]),
    };
    let passed_over = strings(&skipped.passed_over);
    let folders: Vec<String> = skipped.without_library.iter().map(|one| one.folder.clone()).collect();
    let without_library = strings(&folders);
    // Told only when a folder holds a library that the scene does not import.
    let unreached: Vec<String> = skipped
        .without_library
        .iter()
        .filter(|one| !one.unreached.is_empty())
        .map(|one| format!("{{\"folder\":{},\"libraries\":{}}}", quoted(&one.folder), strings(&one.unreached)))
        .collect();
    let unreached = if unreached.is_empty() { String::new() } else { format!(",\"unreached\":{}", list(unreached)) };
    // Told only when a library was preferred for the values it sees.
    let without_values = match home {
        Home::Folder { without_values, .. } if !without_values.is_empty() => {
            format!(",\"without_values\":{}", strings(without_values))
        }
        _ => String::new(),
    };
    format!(
        "{{\"kind\":{},\"path\":{},\"name\":{},\"new\":{is_new},\"candidates\":{candidates},\"passed_over\":{passed_over},\"without_library\":{without_library}{unreached}{without_values}}}",
        quoted(kind),
        quoted(path),
        optional(name),
    )
}

fn called(one: &Called) -> String {
    format!(
        "{{\"name\":{},\"path\":{},\"line\":{},\"generic\":{},\"reads\":{},\"callers\":{}}}",
        quoted(&one.component.name),
        quoted(&one.component.path),
        one.component.line,
        one.is_generic,
        strings(&one.uses),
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
                list(one.others.iter().map(called)),
            )
        },
    )
}

fn refused(one: &Refused) -> String {
    let (why, layers, unseen_by) = match &one.why {
        Why::Layers(shapes) => ("layers", strings(shapes), None),
        Why::Circle => ("circle", list([]), None),
        Why::Unseen(file) => ("unseen", list([]), Some(file.as_str())),
        Why::Movable(file) => ("movable", list([]), Some(file.as_str())),
    };
    format!(
        "{{\"component\":{},\"why\":{},\"layers\":{layers},\"unseen_by\":{}}}",
        called(&one.called),
        quoted(why),
        optional(unseen_by),
    )
}

fn repeat(one: &Repeat) -> String {
    format!(
        "{{\"shape\":{},\"scene\":{},\"places\":{}}}",
        quoted(&one.shape),
        quoted(&one.scene),
        list(one.places.iter().map(|layers| spots(layers))),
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
        format!("{{\"property\":{},\"values\":{}}}", quoted(name), strings(&writings))
    });
    let parameters = piece.parameters.iter().map(|one| {
        let values = list(one.values.iter().map(strings));
        format!("{{\"property\":{},\"values\":{values}}}", quoted(&one.property))
    });
    let importers =
        piece.importers.iter().map(|(file, path)| format!("{{\"file\":{},\"import\":{}}}", quoted(file), quoted(path)));
    let unseen = piece.unseen.iter().map(|one| {
        let taken = one.taken.as_ref().map_or_else(String::new, |other| {
            format!(",\"taken\":{{\"path\":{},\"line\":{}}}", quoted(&other.spot.path), other.spot.line)
        });
        format!("{{\"name\":{},\"path\":{},\"line\":{}{taken}}}", quoted(&one.name), quoted(&one.path), one.line)
    });
    let piled =
        piece.piled.iter().map(|(shape, scene)| format!("{{\"shape\":{},\"scene\":{}}}", quoted(shape), quoted(scene)));
    let piled = if piece.piled.is_empty() { String::new() } else { format!(",\"piled\":{}", list(piled)) };
    format!(
        "{{\"shape\":{},\"places\":{},\"fixed\":{},\"parameters\":{},\"state\":{},\"destination\":{},\"moved\":{},\"refused\":{},\"unseen\":{},\"importers\":{}{piled}}}",
        quoted(&piece.shape),
        list(piece.places.iter().map(|layers| spots(layers))),
        list(fixed),
        list(parameters),
        strings(&piece.reads),
        piece.home.as_ref().map_or_else(|| "null".to_owned(), |one| home(one, &piece.skipped)),
        moved(piece.moved.as_ref()),
        list(piece.refused.iter().map(refused)),
        list(unseen),
        list(importers),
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
                    list(scene.pieces.iter().map(piece)),
                    list(scene.repeats.iter().map(repeat)),
                    scene.more,
                )
            });
            format!(
                "{{\"scenes\":{},\"check\":{},\"filmed\":{},\"known_names\":{},\"unchecked\":{},\"left_aside\":{}}}",
                list(scenes),
                strings(&step.check),
                strings(&step.filmed),
                strings(&step.known_names),
                unchecked(&step.unchecked),
                left_aside(&step.left_aside),
            )
        },
    )
}

fn unchecked(files: &[(String, Vec<String>)]) -> String {
    list(files.iter().map(|(file, scenes)| format!("{{\"file\":{},\"scenes\":{}}}", quoted(file), strings(scenes))))
}

fn left_aside(files: &[(String, usize)]) -> String {
    list(files.iter().map(|(file, places)| format!("{{\"file\":{},\"places\":{places}}}", quoted(file))))
}

fn units(map: &Construction) -> String {
    let repeated = map.repeated_names();
    list(map.units.iter().map(|unit| {
        let kind = match unit.kind {
            UnitKind::Component(_) => "component",
            UnitKind::Part { .. } => "part",
            UnitKind::Scene => "scene",
        };
        format!(
            "{{\"name\":{},\"path\":{},\"line\":{},\"kind\":{},\"said\":{}}}",
            quoted(&unit.name),
            quoted(&unit.path),
            unit.line,
            quoted(kind),
            quoted(&said(map, &repeated, unit)),
        )
    }))
}

/// The layers of one common folder: its order, its shared pairs and its circles.
fn folder(one: &Folder) -> String {
    let shared = one.pairs.iter().filter(|pair| !pair.is_clear()).map(|pair| {
        format!(
            "{{\"from\":{},\"to\":{},\"links\":{},\"back\":{}}}",
            quoted(&pair.upper),
            quoted(&pair.lower),
            pair.forward,
            pair.backward
        )
    });
    format!(
        "{{\"folder\":{},\"order\":{},\"shared\":{},\"loops\":{}}}",
        quoted(&one.folder),
        list(one.ranks.iter().map(strings)),
        list(shared),
        list(one.loops.iter().map(|found| strings(&found.stages))),
    )
}

fn doubts(map: &Construction) -> String {
    list(map.doubts.iter().map(|doubt| {
        let kind = match doubt.kind {
            DoubtKind::Unresolved => "unresolved",
            DoubtKind::OfTheEngine => "of the engine",
        };
        format!(
            "{{\"path\":{},\"line\":{},\"kind\":{},\"message\":{}}}",
            quoted(&doubt.path),
            doubt.line,
            quoted(kind),
            quoted(&doubt.message),
        )
    }))
}

fn spots(places: &[Spot]) -> String {
    list(places.iter().map(|spot| format!("{{\"path\":{},\"line\":{}}}", quoted(&spot.path), spot.line)))
}

fn components(drawings: &Drawings) -> String {
    let scenes = drawings.scenes.iter().map(|scene| {
        let repeated = scene.drawings.iter().map(|drawing| {
            let candidates = drawing.candidates.iter().map(|one| {
                format!("{{\"name\":{},\"path\":{},\"line\":{}}}", quoted(&one.name), quoted(&one.path), one.line)
            });
            format!(
                "{{\"shape\":{},\"places\":{},\"varies\":{},\"state\":{},\"candidates\":{}}}",
                quoted(&drawing.shape),
                spots(&drawing.places),
                list(drawing.varies.iter().map(|one| quoted(one))),
                strings(&drawing.reads),
                list(candidates),
            )
        });
        let animations = scene.animations.iter().map(|animation| {
            format!(
                "{{\"spring\":{},\"places\":{},\"state\":{}}}",
                quoted(&animation.spring),
                spots(&animation.places),
                strings(&animation.reads),
            )
        });
        format!(
            "{{\"name\":{},\"path\":{},\"aside\":{},\"answer\":{},\"drawings\":{},\"animations\":{}}}",
            quoted(&scene.name),
            quoted(&scene.path),
            scene.aside,
            quoted(scene.answer.name()),
            list(repeated),
            list(animations),
        )
    });
    format!(
        "{{\"answer\":{},\"repeated\":{},\"places\":{},\"generic\":{},\"apart\":{},\"scenes\":{}}}",
        quoted(drawings.answer.name()),
        drawings.repeated,
        drawings.places,
        drawings.generics,
        drawings.apart,
        list(scenes),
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
        "{{\"path\":{},\"found\":{},\"ignored_files\":{},\"reached\":{},\"remarks\":{},\"more\":{},\"kept\":{},\"notes\":{}}}",
        quoted(&review.path),
        review.is_found,
        review.ignored,
        strings(&review.reached),
        list(remarks),
        review.more,
        review.kept,
        strings(&review.notes),
    )
}

fn sequence(one: &Sequence) -> String {
    format!(
        "{{\"calls\":{},\"places\":{},\"varies\":{},\"fixed\":{},\"original\":{},\"near\":{},\"folded\":{}}}",
        strings(&one.calls),
        spots(&one.places),
        strings(&one.varies),
        strings(&one.fixed),
        optional(one.original.as_deref()),
        one.near.as_ref().map_or_else(|| "null".to_owned(), near_component),
        list(one.folded.iter().map(Vec::as_slice).map(strings)),
    )
}

/// A sequence that a comment leaves, with its folded cuts.
fn left_sequence(one: &LeftOnPurpose) -> String {
    format!(
        "{{\"calls\":{},\"places\":{},\"folded\":{},\"reason\":{},\"path\":{},\"line\":{}}}",
        strings(&one.calls),
        spots(&one.places),
        list(one.folded.iter().map(Vec::as_slice).map(strings)),
        quoted(&one.reason),
        quoted(&one.marker.path),
        one.marker.line,
    )
}

fn near_component(near: &Near) -> String {
    format!("{{\"name\":{},\"own_values\":{}}}", quoted(&near.name), strings(&near.own_values))
}

fn long_file(one: &LongFile) -> String {
    let blocks = one
        .pages
        .iter()
        .map(|block| format!("{{\"what\":{},\"line\":{},\"end\":{}}}", quoted(&block.what), block.line, block.end));
    format!("{{\"path\":{},\"code_lines\":{},\"pages\":{}}}", quoted(&one.path), one.code_lines, list(blocks))
}

fn task(one: &Task) -> String {
    format!(
        "{{\"title\":{},\"places\":{},\"fixed\":{},\"varies\":{},\"destination\":{},\"new\":{},\"imports\":{},\"writes\":{},\"original\":{},\"notes\":{}}}",
        quoted(&one.title),
        spots(&one.places),
        strings(&one.fixed),
        strings(&one.varies),
        quoted(&one.destination),
        one.is_new,
        list(one.importers.iter().map(|(file, path)| format!(
            "{{\"file\":{},\"path\":{}}}",
            quoted(file),
            quoted(path)
        ))),
        strings(&one.writes),
        optional(one.original.as_deref()),
        strings(&one.notes),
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
            list(scene.sequences.iter().map(sequence)),
        )
    });
    let paged = stages.pages.iter().map(|scene| {
        format!(
            "{{\"name\":{},\"path\":{},\"aside\":{},\"answer\":{},\"files\":{},\"doubts\":{}}}",
            quoted(&scene.name),
            quoted(&scene.path),
            scene.aside,
            quoted(scene.answer.name()),
            list(scene.files.iter().map(long_file)),
            list(scene.doubts.iter().map(long_file)),
        )
    });
    let sequences = list(stages.told.iter().map(sequence));
    let step = step.map_or_else(
        || "null".to_owned(),
        |step| {
            let scenes = step.scenes.iter().map(|(name, path, tasks, more)| {
                format!(
                    "{{\"name\":{},\"path\":{},\"entries\":{},\"more\":{more}}}",
                    quoted(name),
                    quoted(path),
                    list(tasks.iter().map(task)),
                )
            });
            let kind = match step.kind {
                TaskKind::Assembly => 3,
                TaskKind::Page => 4,
                TaskKind::Finishing => 5,
            };
            format!(
                "{{\"step\":{kind},\"scenes\":{},\"check\":{},\"left\":{}}}",
                list(scenes),
                strings(&step.check),
                strings(&step.left)
            )
        },
    );
    format!(
        "{{\"assemblies\":{{\"answer\":{},\"sequences\":{sequences},\"scenes\":{},\"strokes_only\":{},\"left_on_purpose\":{},\"unused_markers\":{}}},\
         \"pages\":{{\"answer\":{},\"files\":{},\"scenes\":{}}},\
         \"finishing\":{{\"answer\":{},\"animations\":{},\"drawings_left\":{}}},\"step\":{step},\"to_check_first\":{}}}",
        quoted(stages.assembled.name()),
        list(assembled),
        stages.strokes_only,
        list(stages.left_on_purpose.iter().map(left_sequence)),
        spots(&stages.unused_markers),
        quoted(stages.paged.name()),
        stages.long_files,
        list(paged),
        quoted(stages.finishing()),
        stages.animations,
        stages.drawings_left,
        optional(to_check_first),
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
    } = advice;
    let step = step.as_ref();
    let unnameable =
        judgement.unnameable.iter().map(|one| format!("{{\"value\":{},\"count\":{}}}", quoted(&one.text), one.count));
    let folders = layers(map);
    let lines = lines_with_layers(map, advice, review, &folders);
    let trimmed: Vec<String> = lines.iter().map(|line| line.trim().to_owned()).collect();
    format!(
        "{{\"format_version\":{FORMAT_VERSION},\"version\":{},\"answer\":{},\"sorts\":{},\"scenes\":{},\
         \"duplicates\":{},\"overrides\":{},\"unnameable\":{},\"instruction\":{},\"units\":{},\"doubts\":{},\"text\":{},\"components\":{},\"component_instruction\":{},\"configuration\":{},\"later\":{},\"layers\":{}}}",
        quoted(env!("CARGO_PKG_VERSION")),
        quoted(judgement.answer.name()),
        list(judgement.sorts.iter().map(sort)),
        scenes(judgement),
        list(judgement.shadows.duplicates.iter().map(local)),
        list(judgement.shadows.overrides.iter().map(local)),
        list(unnameable),
        instruction(step),
        units(map),
        doubts(map),
        strings(&trimmed),
        components(drawings),
        component_instruction(second.as_ref()),
        configuration(review),
        later(stages, step_later.as_ref(), *to_check_first),
        list(folders.iter().map(folder)),
    )
}
