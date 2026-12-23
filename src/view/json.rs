//! `--format json`: one object on one line (`docs/output.md`). Written by hand: no dependency.

use crate::core::quote::quoted;
use crate::model::finding::Finding;
use crate::model::level::Levels;
use crate::model::scope::Summary;
use crate::view::output::{Check, CheckOutput, Printed};

/// Version of the object: changed when a field is removed, renamed or changes meaning.
const FORMAT_VERSION: u32 = 1;

/// One JSON object.
#[derive(Debug)]
pub struct JsonOutput;

impl CheckOutput for JsonOutput {
    fn printed(&self, check: &Check<'_>) -> Printed {
        let report = check.report;
        let errors: Vec<String> = check.errors.iter().map(|error| quoted(&error.to_string())).collect();
        let scope = match check.summary {
            Summary::Targeted { changed, dependents, added } => {
                format!(",\"scope\":{{\"changed\":{changed},\"dependents\":{dependents},\"added\":{added}}}")
            }
            Summary::Asked | Summary::All(_) => String::new(),
        };
        let fixed = check.fixed.map_or_else(String::new, |(faults, files)| {
            format!(",\"fixed\":{{\"faults\":{faults},\"files\":{files}}}")
        });
        let object = format!(
            "{{\"format_version\":{FORMAT_VERSION},\"version\":{},\"complete\":{},\"errors\":[{}],\
             \"findings\":{},\"doubts\":{},\"reported\":{},\
             \"summary\":{{\"files\":{},\"rules\":{},\"baselined\":{}{scope}{fixed}}}}}",
            quoted(env!("CARGO_PKG_VERSION")),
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
                quoted(&finding.path),
                finding.line,
                quoted(finding.rule),
                quoted(levels.of(finding.rule).name()),
                quoted(&finding.message),
            )
        })
        .collect();
    format!("[{}]", objects.join(","))
}
