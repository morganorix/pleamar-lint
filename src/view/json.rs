//! `--format json`: one object on one line (`docs/output.md`). Written by hand: no dependency.

use crate::core::quote::quoted;
use crate::model::arrangement::group_numbers;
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
        // Numbered over the three arrays: a number names one group.
        let mut last = 0;
        let [findings, doubts, reported] = [&report.findings, &report.doubts, &report.reported]
            .map(|found| array(found, check.levels, &group_numbers(found, check.levels, &mut last)));
        let object = format!(
            "{{\"format_version\":{FORMAT_VERSION},\"version\":{},\"complete\":{},\"errors\":[{}],\
             \"findings\":{},\"doubts\":{},\"reported\":{},\
             \"summary\":{{\"files\":{},\"rules\":{},\"baselined\":{}{scope}{fixed}}}}}",
            quoted(env!("CARGO_PKG_VERSION")),
            check.errors.is_empty(),
            errors.join(","),
            findings,
            doubts,
            reported,
            report.file_count,
            report.rule_count,
            report.baselined,
        );
        Printed { output: vec![object], errors: Vec::new() }
    }
}

/// One object per finding, `group` added to those of a group.
fn array(findings: &[Finding], levels: &Levels, groups: &[Option<usize>]) -> String {
    let objects: Vec<String> = findings
        .iter()
        .zip(groups)
        .map(|(finding, group)| {
            let group = group.map_or_else(String::new, |number| format!(",\"group\":{number}"));
            format!(
                "{{\"path\":{},\"line\":{},\"rule\":{},\"level\":{},\"message\":{}{group}}}",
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
