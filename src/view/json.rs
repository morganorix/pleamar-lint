//! `--format json`: one object on one line (`docs/output.md`). Written by hand: no dependency.

use crate::model::finding::Finding;
use crate::model::level::Levels;
use crate::model::scope::Summary;
use crate::view::output::{Check, CheckOutput, Printed};
use std::fmt::Write;

/// Version of the object: changed when a field is removed or changes meaning.
const FORMAT_VERSION: u32 = 1;

/// One JSON object.
#[derive(Debug)]
pub struct JsonOutput;

impl CheckOutput for JsonOutput {
    fn printed(&self, check: &Check<'_>) -> Printed {
        let report = check.report;
        let errors: Vec<String> = check.errors.iter().map(|error| string(&error.to_string())).collect();
        let scope = match check.summary {
            Summary::Targeted { changed, dependents, added } => {
                format!(",\"scope\":{{\"changed\":{changed},\"dependents\":{dependents},\"added\":{added}}}")
            }
            Summary::Asked | Summary::All(_) => String::new(),
        };
        let object = format!(
            "{{\"format_version\":{FORMAT_VERSION},\"version\":{},\"complete\":{},\"errors\":[{}],\
             \"findings\":{},\"doubts\":{},\"reported\":{},\
             \"summary\":{{\"files\":{},\"rules\":{},\"baselined\":{}{scope}}}}}",
            string(env!("CARGO_PKG_VERSION")),
            check.errors.is_empty(),
            errors.join(","),
            array(&report.findings, check.levels),
            array(&report.doubts, check.levels),
            array(&report.reported, check.levels),
            report.file_count,
            report.rule_count,
            report.baselined,
        );
        Printed { output: vec![object], errors: Vec::new() }
    }
}

fn array(findings: &[Finding], levels: &Levels) -> String {
    let objects: Vec<String> = findings
        .iter()
        .map(|finding| {
            format!(
                "{{\"path\":{},\"line\":{},\"rule\":{},\"level\":{},\"message\":{}}}",
                string(&finding.path),
                finding.line,
                string(finding.rule),
                string(levels.of(finding.rule).name()),
                string(&finding.message),
            )
        })
        .collect();
    format!("[{}]", objects.join(","))
}

/// `text` as a JSON string: quote, backslash and control characters escaped, the rest kept.
fn string(text: &str) -> String {
    let mut quoted = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            control if control < ' ' => {
                // Writing into a `String` cannot fail.
                let _ = write!(quoted, "\\u{:04x}", u32::from(control));
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_control_character_is_escaped_and_accents_are_kept() {
        assert_eq!(string("é\u{0}\u{8}\u{c}\u{1f} \u{7f}"), "\"é\\u0000\\u0008\\u000c\\u001f \u{7f}\"");
    }
}
