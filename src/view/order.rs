//! The order of the folders that `--structure` proposes: TOML ready to be copied.

use crate::core::quote::quoted;
use crate::model::instruction::{Proposal, Question};
use crate::model::orders::Layering;
use crate::model::rules::layer_call;
use crate::view::common::{json_list, json_strings};

/// `text` as a TOML string.
fn toml_text(text: &str) -> String {
    toml::Value::from(text).to_string()
}

fn toml_list(names: &[String]) -> String {
    let names: Vec<String> = names.iter().map(|name| toml_text(name)).collect();
    format!("[{}]", names.join(", "))
}

/// The question in words.
fn asked(question: &Question) -> String {
    match question {
        Question::Shared { one, other, links, back } => {
            format!("`{one}` and `{other}` call each other (links: {links} and {back}): which one is below?")
        }
        Question::Circle(stages) => {
            let round: Vec<String> = stages.iter().chain(stages.first()).map(|stage| format!("`{stage}`")).collect();
            format!("these call each other in a circle: {}: which call is wrong?", round.join(" → "))
        }
        Question::Mixed { stage, roles } => {
            let roles: Vec<&str> = roles.iter().map(|role| role.words()).collect();
            format!("`{stage}` holds scenes beside {}: should these have their own folder?", roles.join(" and "))
        }
        Question::Reversed { caller, called, roles, links } => format!(
            "`{caller}` ({}) calls `{called}` ({}), which the target puts above it (links: {links}): is it the right way?",
            roles.0.words(),
            roles.1.words()
        ),
    }
}

/// The lines to copy in `configuration`; none when nothing is to be written.
pub(super) fn proposed_lines(proposed: &[Proposal], layering: &Layering, configuration: &str) -> Vec<String> {
    if proposed.is_empty() {
        return Vec::new();
    }
    let is_written = proposed.iter().any(|one| one.ranks.len() > 1);
    let title = "# proposed order of the folders, from the most generic";
    let mut lines = vec![if is_written {
        format!("{title}: read it, approve it, then copy it into {configuration}")
    } else {
        format!("{title}: nothing to write yet")
    }];
    let kind = layer_call::NAME;
    let rule = layering.rule.as_deref().unwrap_or(kind);
    if layering.rule.is_none() && is_written {
        lines.push(format!("[rules.{kind}]"));
        lines.push("files = [\"**/*.plm\"]".to_owned());
    } else if layering.is_disabled && is_written {
        lines.push(format!("# the rule `{rule}` is turned off (`enabled = false`): nothing is checked until it is on"));
    }
    for one in proposed {
        let questions = one.questions.iter().map(|question| format!("# {}", asked(question)));
        if one.ranks.len() < 2 {
            let folder = if one.folder.is_empty() { "." } else { &one.folder };
            lines.push(format!("# {folder}/: a single rank, no order to write yet"));
            lines.extend(questions);
            continue;
        }
        lines.push(format!("[[rules.{rule}.options.orders]]"));
        lines.push(format!("folder = {}", toml_text(&one.folder)));
        if !one.is_called {
            lines.push(
                "# no folder here calls another: this order is that of the practice `generic-to-specific`".to_owned(),
            );
        }
        lines.extend(questions);
        let ranks: Vec<String> = one
            .ranks
            .iter()
            .map(|rank| if let [only] = rank.as_slice() { toml_text(only) } else { toml_list(rank) })
            .collect();
        lines.push(format!("stages = [{}]", ranks.join(", ")));
        if !one.planned.is_empty() {
            lines.push(format!("planned = {}", toml_list(&one.planned)));
        }
    }
    lines
}

/// The same as data.
pub(super) fn proposed_json(proposed: &[Proposal]) -> String {
    json_list(proposed.iter().map(|one| {
        format!(
            "{{\"folder\":{},\"stages\":{},\"planned\":{},\"called\":{},\"questions\":{}}}",
            quoted(&one.folder),
            json_list(one.ranks.iter().map(json_strings)),
            json_strings(&one.planned),
            one.is_called,
            json_strings(one.questions.iter().map(asked)),
        )
    }))
}
