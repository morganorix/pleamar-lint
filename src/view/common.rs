//! The sentences and forms that both steps and the drawings share.

use crate::model::drawings::Spot;
use std::collections::BTreeMap;

/// The places, one line for each file: `path:line,line`.
pub(super) fn spot_lines<'spot>(spots: impl Iterator<Item = &'spot Spot>) -> impl Iterator<Item = String> {
    let mut found: BTreeMap<&str, BTreeMap<usize, usize>> = BTreeMap::new();
    for spot in spots {
        *found.entry(&spot.path).or_default().entry(spot.line).or_default() += 1;
    }
    found.into_iter().map(|(path, lines)| {
        let each: Vec<String> = lines.into_iter().map(|(line, count)| counted_line(line, count)).collect();
        format!("        {path}:{}", each.join(","))
    })
}

/// The words for a test, an example or a prototype.
pub const ASIDE: &str = "test, example or prototype";

/// What to do before touching anything.
pub(super) const BEFORE: &str = "before anything: search the whole repository for what embeds, copies or generates each file below; never edit a file marked as generated, fix its generator";

/// The reference of the steps.
pub(super) const REFERENCE: &str = "reference: ISO/IEC 5055:2021, CWE-1041 (redundant code); ISO/IEC 25010:2023, maintainability. Following this step does not make a project conform or certified";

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
