//! The sentences and forms that several outputs share: of the steps, the drawings and JSON.

use crate::core::quote::quoted;
use crate::model::arrangement::by_place;
use crate::model::drawings::Spot;
use crate::model::practices::{Practice, Reference};
use std::collections::BTreeMap;

/// The places, one line for each file: `path:line,line`.
pub(super) fn spot_lines<'spot>(spots: impl Iterator<Item = &'spot Spot>) -> impl Iterator<Item = String> {
    let found = by_place(spots.map(|spot| (spot.path.as_str(), spot.line, ())));
    found.into_iter().map(|(path, lines)| {
        let each: Vec<String> = lines.into_iter().map(|(line, on_line)| counted_line(line, on_line.len())).collect();
        format!("        {path}:{}", each.join(","))
    })
}

/// The words for a test, an example or a prototype.
pub const ASIDE: &str = "test, example or prototype";

/// What to do before touching anything.
pub(super) const BEFORE: &str = "before anything: search the whole repository for what embeds, copies or generates each file below; never edit a file marked as generated, fix its generator";

/// The reference line of a step: the practices it is about, with their sources.
pub(super) fn reference_line(practices: &[Practice]) -> String {
    let each: Vec<String> = practices.iter().map(cited).collect();
    format!("reference: {}. Following this step does not make a project conform or certified", each.join("; "))
}

/// One practice and its sources.
pub(super) fn cited(practice: &Practice) -> String {
    let sources: Vec<String> = practice.references.iter().map(source).collect();
    format!("{} ({})", practice.id, sources.join("; "))
}

/// The name and part of a source, and whether we take it further than it goes.
fn source(reference: &Reference) -> String {
    let further = if reference.extension.is_some() { ", meaning extended here" } else { "" };
    format!("{}, {}{further}", reference.name, reference.part)
}

/// The checks that no linter knows.
pub(super) const PROJECT_CHECKS: &str = "- the checks that the project documents (this linter does not know them)";

/// A line, and how many places it holds when there are several.
pub(super) fn counted_line(line: usize, count: usize) -> String {
    if count > 1 { format!("{line}×{count}") } else { line.to_string() }
}

/// `1 name`, `2 names`.
pub(super) fn counted(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

/// How to take the images that prove nothing changed.
pub(super) fn image_lines(filmed: &[String], lines: &mut Vec<String>) {
    lines.push("- images, before any change and after, the same frames both times:".to_owned());
    lines.extend(filmed.iter().map(|scene| format!("    pleamar --scene {scene} --film <new folder> --seconds 2")));
    lines.push(
        "  a film is not a sandbox: the logic of the scene really runs (it may launch programs or write files)"
            .to_owned(),
    );
    lines.push("  a scene at rest shows neither its pages nor its menus: open those you change (`--mouse \"emit:name@300 click@900\"`), or note what was not seen".to_owned());
    lines.push("  an image that shows the time or live data may differ without a fault: then film both versions at the same time".to_owned());
}

/// The files of a step that a scene to check reads, one line for those scenes.
pub(super) fn unchecked_files(unchecked: &[(String, Vec<String>)]) -> Vec<String> {
    let mut found: BTreeMap<&[String], Vec<&str>> = BTreeMap::new();
    for (file, scenes) in unchecked {
        found.entry(scenes).or_default().push(file);
    }
    let lines = found.into_iter().map(|(scenes, files)| {
        format!(
            "- also read by {}, which is to check: {} (verify that scene once what it lacks is there)",
            scenes.join(" and "),
            files.join(", ")
        )
    });
    lines.collect()
}

/// A JSON array of values already written.
pub(super) fn json_list(items: impl IntoIterator<Item = String>) -> String {
    format!("[{}]", items.into_iter().collect::<Vec<_>>().join(","))
}

/// A JSON array of strings.
pub(super) fn json_strings(items: impl IntoIterator<Item: AsRef<str>>) -> String {
    json_list(items.into_iter().map(|item| quoted(item.as_ref())))
}

/// A JSON string, or `null`.
pub(super) fn json_optional(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_owned(), quoted)
}

/// The two members of a JSON object that say a place, without the braces.
pub(super) fn json_place(path: &str, line: usize) -> String {
    format!("\"path\":{},\"line\":{line}", quoted(path))
}
