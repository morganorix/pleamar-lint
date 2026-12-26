//! What `--structure` says of the folders and their names, as text and as JSON.

use crate::core::list::first_of;
use crate::core::quote::quoted;
use crate::model::folders::{FolderFault, FolderNote, FolderReview, Writing};
use crate::model::practices::{ONE_ROLE_PER_FOLDER, Practice, SAME_CASE_NAMES};
use crate::view::common::{cited, counted, json_list, json_strings};

/// How many names a line gives.
const SHOWN: usize = 5;

/// `folder` as a line writes it.
fn told(folder: &str) -> String {
    if folder.is_empty() { "`./`".to_owned() } else { format!("`{folder}/`") }
}

/// The names in question, a few of them.
fn names(names: &[String]) -> String {
    first_of(names, SHOWN)
}

fn fault_line(fault: &FolderFault) -> String {
    match fault {
        FolderFault::SameButCase { folder, names } => format!(
            "{}: {} differ only by their case: some file systems keep only one of them. Fix: rename or merge them",
            told(folder),
            names.join(", ")
        ),
        FolderFault::MixedWriting { folder, siblings, ways } => {
            let each: Vec<String> = ways
                .iter()
                .map(|(way, written)| format!("{} {} ({})", written.len(), way.words(), names(written)))
                .collect();
            format!(
                "{}: its {} are written in {} ways: {}. Fix: choose one way for all of them",
                told(folder),
                siblings.words(),
                ways.len(),
                each.join(", ")
            )
        }
    }
}

fn note_line(note: &FolderNote) -> String {
    match note {
        FolderNote::SeveralRoles { folder, scenes, lent } => format!(
            "{}: holds {} ({}) and {} that other folders use ({}): two roles for one name",
            told(folder),
            counted(scenes.len(), "scene"),
            names(scenes),
            counted(lent.len(), "component"),
            names(lent)
        ),
        FolderNote::Scattered(places) => {
            let each: Vec<String> =
                places.iter().map(|(folder, common)| format!("{} ({})", told(folder), names(common))).collect();
            format!(
                "components that several folders use are spread among pieces that serve one place: {}. One folder for \
                 them would say where to look",
                each.join(", ")
            )
        }
        FolderNote::LendingPages { folder, common, pieces } => format!(
            "{}: named for pages, but {} of its {pieces} pieces are components that several folders use ({})",
            told(folder),
            common.len(),
            names(common)
        ),
        FolderNote::KeptToItself { folder, own } => format!(
            "{}: named for shared pieces, but no other folder uses its components ({})",
            told(folder),
            names(own)
        ),
    }
}

/// The lines about the folders: the faults, the notes, then the practices they are about.
pub(super) fn folder_lines(review: &FolderReview) -> Vec<String> {
    let FolderReview { faults, notes } = review;
    if faults.is_empty() && notes.is_empty() {
        return vec!["folders: nothing to say of their names and of what they hold".to_owned()];
    }
    let mut lines = vec![format!("folders: {}, {}", counted(faults.len(), "fault"), counted(notes.len(), "note"))];
    lines.extend(faults.iter().map(|fault| format!("  fault: {}", fault_line(fault))));
    lines.extend(notes.iter().map(|note| format!("  note: {}", note_line(note))));
    let practices: [(bool, Practice); 2] =
        [(!faults.is_empty(), SAME_CASE_NAMES), (!notes.is_empty(), ONE_ROLE_PER_FOLDER)];
    let named: Vec<String> =
        practices.iter().filter(|(is_met, _)| *is_met).map(|(_, practice)| cited(practice)).collect();
    lines.push(format!("  reference: {}", named.join("; ")));
    lines
}

fn fault(fault: &FolderFault) -> String {
    match fault {
        FolderFault::SameButCase { folder, names } => {
            format!("{{\"kind\":\"same-but-case\",\"folder\":{},\"names\":{}}}", quoted(folder), json_strings(names))
        }
        FolderFault::MixedWriting { folder, siblings, ways } => {
            let way = |(way, names): &(Writing, Vec<String>)| {
                format!("{{\"way\":{},\"names\":{}}}", quoted(way.words()), json_strings(names))
            };
            format!(
                "{{\"kind\":\"mixed-writing\",\"folder\":{},\"siblings\":{},\"ways\":{}}}",
                quoted(folder),
                quoted(siblings.words()),
                json_list(ways.iter().map(way))
            )
        }
    }
}

fn note(note: &FolderNote) -> String {
    match note {
        FolderNote::SeveralRoles { folder, scenes, lent } => format!(
            "{{\"kind\":\"several-roles\",\"folder\":{},\"scenes\":{},\"used_elsewhere\":{}}}",
            quoted(folder),
            json_strings(scenes),
            json_strings(lent)
        ),
        FolderNote::Scattered(places) => {
            let place = |(folder, common): &(String, Vec<String>)| {
                format!("{{\"folder\":{},\"names\":{}}}", quoted(folder), json_strings(common))
            };
            format!("{{\"kind\":\"scattered\",\"places\":{}}}", json_list(places.iter().map(place)))
        }
        FolderNote::LendingPages { folder, common, pieces } => format!(
            "{{\"kind\":\"lending-pages\",\"folder\":{},\"used_elsewhere\":{},\"pieces\":{pieces}}}",
            quoted(folder),
            json_strings(common)
        ),
        FolderNote::KeptToItself { folder, own } => {
            format!("{{\"kind\":\"kept-to-itself\",\"folder\":{},\"names\":{}}}", quoted(folder), json_strings(own))
        }
    }
}

/// The same as one object: every name is in it.
pub(super) fn folder_json(review: &FolderReview) -> String {
    format!(
        "{{\"faults\":{},\"notes\":{}}}",
        json_list(review.faults.iter().map(fault)),
        json_list(review.notes.iter().map(note))
    )
}
