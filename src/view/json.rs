//! `--format json`: one object on one line (`docs/output.md`). Written by hand: no dependency.

use crate::core::quote::quoted;
use crate::model::arrangement::group_numbers;
use crate::model::finding::Finding;
use crate::model::instruction::Advice;
use crate::model::level::Levels;
use crate::model::review::Review;
use crate::model::scope::Summary;
use crate::model::structure::Construction;
use crate::view::common::{json_list, json_place, json_strings};
use crate::view::output::{Check, Output, Printed};
use crate::view::structure_json::structure_json;

/// Version of the object: changed when a field is removed, renamed or changes meaning.
const FORMAT_VERSION: u32 = 1;

/// One JSON object.
#[derive(Debug)]
pub struct JsonOutput;

impl Output for JsonOutput {
    fn printed(&self, check: &Check<'_>) -> Printed {
        let report = check.report;
        let errors = json_list(check.errors.iter().map(|error| quoted(&error.to_string())));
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
            "{{\"format_version\":{FORMAT_VERSION},\"version\":{},\"complete\":{},\"errors\":{},\
             \"findings\":{},\"doubts\":{},\"reported\":{},\
             \"summary\":{{\"files\":{},\"rules\":{},\"baselined\":{}{scope}{fixed}}}}}",
            quoted(env!("CARGO_PKG_VERSION")),
            check.errors.is_empty(),
            errors,
            findings,
            doubts,
            reported,
            report.file_count,
            report.rule_count,
            report.baselined,
        );
        Printed::lines(vec![object])
    }

    fn structure(&self, map: &Construction, advice: &Advice, review: &Review) -> Printed {
        Printed::lines(vec![structure_json(map, advice, review)])
    }
}

/// One object per finding, `options` added to those that have some and `group` to those of a group.
fn array(findings: &[Finding], levels: &Levels, groups: &[Option<usize>]) -> String {
    let objects = findings.iter().zip(groups).map(|(finding, group)| {
        let group = group.map_or_else(String::new, |number| format!(",\"group\":{number}"));
        let options = if finding.options.is_empty() {
            String::new()
        } else {
            format!(",\"options\":{}", json_strings(&finding.options))
        };
        format!(
            "{{{},\"rule\":{},\"level\":{},\"message\":{}{options}{group}}}",
            json_place(&finding.path, finding.line),
            quoted(finding.rule),
            quoted(levels.of(finding.rule).name()),
            quoted(&finding.message),
        )
    });
    json_list(objects)
}
