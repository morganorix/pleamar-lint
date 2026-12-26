//! The catalogue of practices: complete, tied to rules that exist, and told as it is in
//! `docs/practices.md`.

use pleamar_lint::model::practices::{Check, PRACTICES, Practice};
use pleamar_lint::model::rules::kind_names;
use std::collections::BTreeSet;
use std::fmt::Write as _;

const DOCUMENT: &str = include_str!("../docs/practices.md");

#[test]
fn identifiers_are_unique_and_written_in_one_way() {
    let mut seen = BTreeSet::new();
    for practice in PRACTICES {
        let id = practice.id;
        assert!(seen.insert(id), "{id} twice");
        assert!(
            id.split('-').all(|word| !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_lowercase())),
            "{id}"
        );
    }
    assert_eq!(seen.len(), 15);
}

#[test]
fn every_field_is_filled() {
    for practice in PRACTICES {
        for sentence in [practice.statement, practice.reason] {
            assert!(sentence.ends_with('.'), "{}: {sentence:?}", practice.id);
        }
        assert!(!practice.references.is_empty(), "{}", practice.id);
        for reference in practice.references {
            assert!(!reference.name.is_empty() && !reference.part.is_empty(), "{}", practice.id);
            assert!(reference.address.starts_with("https://"), "{}: {}", practice.id, reference.address);
            for sentence in [reference.status, reference.extension].into_iter().flatten() {
                assert!(sentence.ends_with('.'), "{}: {sentence:?}", practice.id);
            }
        }
    }
}

#[test]
fn every_rule_cited_exists() {
    let known = kind_names();
    for practice in PRACTICES {
        for check in practice.checks {
            match check {
                Check::Rule(name) => assert!(known.contains(name), "{}: unknown rule `{name}`", practice.id),
                Check::Structure(answer) => assert!(!answer.is_empty(), "{}", practice.id),
            }
        }
    }
}

/// The section of one practice, as the document has to write it.
fn section(practice: &Practice) -> String {
    let mut text = format!("### `{}`\n\n{}\n\nWhy: {}\n\n", practice.id, practice.statement, practice.reason);
    for reference in practice.references {
        let nature = reference.nature.words();
        write!(text, "- {nature}: [{}]({}), {}.", reference.name, reference.address, reference.part).unwrap();
        if let Some(status) = reference.status {
            write!(text, " {status}").unwrap();
        }
        if let Some(extension) = reference.extension {
            write!(text, " Meaning extended here: {extension}").unwrap();
        }
        text.push('\n');
    }
    let checks: Vec<String> = practice
        .checks
        .iter()
        .map(|check| match check {
            Check::Rule(name) => format!("rule `{name}`"),
            Check::Structure(answer) => format!("`--structure`: {answer}"),
        })
        .collect();
    let checked = if checks.is_empty() { "nothing yet".to_owned() } else { checks.join("; ") };
    write!(text, "\nChecked by: {checked}.\n").unwrap();
    text
}

#[test]
fn the_document_tells_the_catalogue_and_nothing_else() {
    let (_, told) = DOCUMENT.split_once("## Catalogue\n\n").expect("docs/practices.md has a `## Catalogue` heading");
    let expected: Vec<String> = PRACTICES.iter().map(section).collect();
    assert_eq!(told, expected.join("\n"));
}

#[test]
fn the_document_names_what_nothing_checks() {
    let (before, _) = DOCUMENT.split_once("## Catalogue\n").unwrap();
    let unchecked: Vec<String> = PRACTICES
        .iter()
        .filter(|practice| practice.checks.is_empty())
        .map(|practice| format!("`{}`", practice.id))
        .collect();
    assert!(before.contains(&format!("- Nothing checks these yet: {}.\n", unchecked.join(", "))), "{unchecked:?}");
}
