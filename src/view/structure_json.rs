//! `--structure --format json`: the report of the text as one object on one line
//! (`docs/structure.md`). `text` holds every line of the text; the other fields hold its data.

use crate::core::quote::quoted;
use crate::model::drawings::{Drawings, Spot};
use crate::model::instruction::{Entry, Instruction, Target};
use crate::model::structure::{Construction, DoubtKind, UnitKind};
use crate::model::values::{Judgement, Local, Place, SortReport, Value};
use crate::view::structure::{said, structure_lines};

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
            "{{\"name\":{},\"path\":{},\"aside\":{},\"sorts\":{},\"not_found\":{},\"generated\":{}}}",
            quoted(&scene.name),
            quoted(&scene.path),
            scene.aside,
            list(scene.sorts.iter().map(sort)),
            strings(&scene.missing),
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

fn instruction(step: Option<&Instruction>) -> String {
    step.map_or_else(
        || "null".to_owned(),
        |step| {
            format!(
                "{{\"sorts\":{},\"files\":{},\"values\":{},\"more\":{},\"check\":{},\"duplicates\":{},\
                 \"known_names\":{},\"unchecked\":{},\"left_aside\":{}}}",
                list(step.sorts.iter().map(|sort| quoted(sort.name()))),
                list(step.targets.iter().map(target)),
                list(step.entries.iter().map(entry)),
                step.more,
                strings(&step.scenes),
                list(step.duplicates.iter().map(local)),
                strings(&step.known_names),
                list(
                    step.unchecked.iter().map(|(file, scenes)| {
                        format!("{{\"file\":{},\"scenes\":{}}}", quoted(file), strings(scenes))
                    })
                ),
                list(
                    step.left_aside
                        .iter()
                        .map(|(file, places)| format!("{{\"file\":{},\"places\":{places}}}", quoted(file)))
                ),
            )
        },
    )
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

/// The object, on one line.
#[must_use]
pub fn structure_json(
    map: &Construction,
    judgement: &Judgement,
    step: Option<&Instruction>,
    drawings: &Drawings,
) -> String {
    let unnameable =
        judgement.unnameable.iter().map(|one| format!("{{\"value\":{},\"count\":{}}}", quoted(&one.text), one.count));
    let lines = structure_lines(map, judgement, step, drawings);
    let trimmed: Vec<String> = lines.iter().map(|line| line.trim().to_owned()).collect();
    format!(
        "{{\"format_version\":{FORMAT_VERSION},\"version\":{},\"answer\":{},\"sorts\":{},\"scenes\":{},\
         \"duplicates\":{},\"overrides\":{},\"unnameable\":{},\"instruction\":{},\"units\":{},\"doubts\":{},\"text\":{},\"components\":{}}}",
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
    )
}
