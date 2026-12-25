//! The lines of `--structure` about the drawings and animations written several times.

use crate::model::drawings::{Drawings, SceneDrawings, Spot};
use crate::view::common::{ASIDE, counted_line};
use std::collections::BTreeMap;

/// How many drawings, and how many animations, a scene tells.
const SHOWN: usize = 5;

/// The line of the summary about the generic components.
#[must_use]
pub fn drawing_summary(drawings: &Drawings) -> String {
    format!(
        "summary: generic components: {} ({} repeated drawings in {} places, {} generic components)",
        drawings.answer.name(),
        drawings.repeated,
        drawings.places,
        drawings.generics
    )
}

/// The places, one line for each file: `path:line,line`.
fn spot_lines(spots: &[Spot]) -> impl Iterator<Item = String> {
    let mut found: BTreeMap<&str, BTreeMap<usize, usize>> = BTreeMap::new();
    for spot in spots {
        *found.entry(&spot.path).or_default().entry(spot.line).or_default() += 1;
    }
    found.into_iter().map(|(path, lines)| {
        let each: Vec<String> = lines.into_iter().map(|(line, count)| counted_line(line, count)).collect();
        format!("        {path}:{}", each.join(","))
    })
}

/// The state read, when there is some.
fn state_line(reads: &[String]) -> Option<String> {
    (!reads.is_empty()).then(|| format!("        state read: {}", reads.join(", ")))
}

fn scene_lines(scene: &SceneDrawings, lines: &mut Vec<String>) {
    let aside = if scene.aside { format!(", {ASIDE}") } else { String::new() };
    lines.push(format!("  scene {} ({}){aside}: {}", scene.name, scene.path, scene.answer.name()));
    if scene.drawings.is_empty() && scene.animations.is_empty() {
        lines.push("    nothing drawn or animated three times or more".to_owned());
        return;
    }
    for drawing in scene.drawings.iter().take(SHOWN) {
        lines.push(format!("    {}: {} places", drawing.shape, drawing.places.len()));
        if !drawing.varies.is_empty() {
            lines.push(format!("        varies: {}", drawing.varies.join(", ")));
        }
        lines.extend(state_line(&drawing.reads));
        lines.extend(
            drawing.candidates.iter().map(|one| format!("        candidate: {} ({}:{})", one.name, one.path, one.line)),
        );
        lines.extend(spot_lines(&drawing.places));
    }
    if let Some(more) = scene.drawings.len().checked_sub(SHOWN).filter(|more| *more > 0) {
        lines.push(format!("    and {more} more"));
    }
    for animation in scene.animations.iter().take(SHOWN) {
        lines.push(format!("    animation ~{}: {} places", animation.spring, animation.places.len()));
        lines.extend(state_line(&animation.reads));
        lines.extend(spot_lines(&animation.places));
    }
    if let Some(more) = scene.animations.len().checked_sub(SHOWN).filter(|more| *more > 0) {
        lines.push(format!("    and {more} more"));
    }
}

/// The answer, then what each scene writes several times.
#[must_use]
pub fn drawing_lines(drawings: &Drawings, has_step: bool) -> Vec<String> {
    let mut lines = vec![format!("generic components of the project: {}", drawings.answer.name())];
    if has_step {
        lines.push("  their step comes after step 1: the lines will have moved".to_owned());
    }
    if drawings.apart > 0 {
        lines.push(format!(
            "  drawings also written in scenes that share no file: {} (counted apart, no merge proposed)",
            drawings.apart
        ));
    }
    for scene in &drawings.scenes {
        scene_lines(scene, &mut lines);
    }
    lines
}
