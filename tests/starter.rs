//! The configuration written by `--init`: which of its rules fail a run.

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::rules::{ActiveRule, active_rules};

const STARTER: &str = include_str!("../src/model/starter.toml");

/// Every other rule is in report mode: a newcomer sees the faults that are likely mistakes, and
/// `--plan` lists the quality ones. Adding a blocking rule is a decision, to be written here.
#[test]
fn only_these_rules_of_the_starting_configuration_fail_a_run() {
    let rules = active_rules(&Configuration::parse(STARTER).unwrap());
    let mut blocking: Vec<&str> = rules.iter().filter(|rule| !rule.in_report()).map(ActiveRule::name).collect();
    blocking.sort_unstable();
    assert_eq!(
        blocking,
        [
            "accessible-control",
            "body-shape-property",
            "idle-property",
            "injected-command",
            "missing-keyboard",
            "missing-permission",
            "refused-argument",
            "shell-check",
            "suspicious-code",
            "undeclared-write",
            "unguarded-control",
            "unknown-name",
            "unsafe-script",
            "unsent-event",
            "unused-name",
            "unused-permission",
            "whitespace",
            "written-secret",
        ]
    );
}
