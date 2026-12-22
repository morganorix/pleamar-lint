//! A rule that does not know asks: a doubt is printed, and never fails the run.

mod common;
#[path = "common/repository.rs"]
mod repository;

use pleamar_lint::controller::arguments::parse;
use pleamar_lint::controller::runner::{Outcome, run_with};
use pleamar_lint::model::configuration::{Configuration, NoOptions};
use pleamar_lint::model::finding::{Finding, LineFinding, Report};
use pleamar_lint::model::level::{Level, Levels};
use pleamar_lint::model::rule::{Configurable, Rule, Source, numbered_lines};
use pleamar_lint::model::rules::{active_rules, check_together, kind};
use pleamar_lint::model::scope::Summary;
use pleamar_lint::view::report::{levelled_lines, scoped_lines};
use regex::Regex;
use repository::Project;
use std::collections::BTreeSet;

/// The line of a fault, as other programs read it.
const FAULT_LINE: &str = "^[^:]+:[0-9]+: ([a-z0-9-]+): ";

/// What `name` finds in `files`: `(path, line, message)` of the doubts, then of the sure faults.
type Found = Vec<(String, usize, String)>;

fn judged(name: &str, settings: &str, files: &[(&str, &str)]) -> (Found, Found) {
    let text = format!("[rules.{name}]\nfiles = [\"**\"]\n{settings}");
    let rules = active_rules(&Configuration::parse(&text).unwrap());
    let sources: Vec<Source<'_>> = files.iter().map(|&(path, text)| Source { path, text }).collect();
    let mut findings = check_together(rules.first().unwrap(), &sources, &[name]);
    findings.sort();
    let (doubts, faults): (Vec<Finding>, Vec<Finding>) = findings.into_iter().partition(|finding| finding.doubt);
    let plain = |found: Vec<Finding>| found.into_iter().map(|one| (one.path, one.line, one.message)).collect();
    (plain(doubts), plain(faults))
}

fn places(found: &Found) -> Vec<(&str, usize)> {
    found.iter().map(|(path, line, _)| (path.as_str(), *line)).collect()
}

fn finding(path: &str, line: usize, rule: &'static str, doubt: bool) -> Finding {
    Finding { path: path.to_owned(), line, rule, message: "why?".to_owned(), source: String::new(), doubt }
}

fn levels() -> Levels {
    Configuration::parse(
        "[rules.undeclared-write]\nfiles = [\"**\"]\n[rules.whitespace]\nfiles = [\"**\"]\nlevel = \"low\"\n",
    )
    .unwrap()
    .levels()
    .clone()
}

fn report(findings: Vec<Finding>, doubts: Vec<Finding>) -> Report {
    Report { findings, doubts, file_count: 258, rule_count: 87, ..Report::default() }
}

#[test]
fn line_finding_new_is_sure_and_doubt_is_not() {
    assert!(!LineFinding::new(3, "broken").is_doubt());
    let doubt = LineFinding::doubt(3, "is it?");
    assert!(doubt.is_doubt());
    assert_eq!((doubt.line, doubt.message.as_str()), (3, "is it?"));
}

#[test]
fn a_doubt_line_names_its_level_and_is_not_read_as_a_fault() {
    let lines = levelled_lines(&report(Vec::new(), vec![finding("a.luau", 4, "undeclared-write", true)]), &levels());
    assert_eq!(lines[0], "to verify (critical): a.luau:4: undeclared-write: why?");
    let fault = Regex::new(FAULT_LINE).unwrap();
    assert!(fault.is_match("a.luau:4: undeclared-write: why?"));
    assert!(!fault.is_match(&lines[0]));
}

#[test]
fn doubts_come_after_the_faults_by_level_and_the_last_line_counts_them() {
    let doubts = vec![finding("a.sh", 1, "whitespace", true), finding("b.luau", 2, "undeclared-write", true)];
    let lines = levelled_lines(&report(vec![finding("z.sh", 9, "whitespace", false)], doubts), &levels());
    assert_eq!(
        lines,
        [
            "low:",
            "z.sh:9: whitespace: why?",
            "to verify (critical): b.luau:2: undeclared-write: why?",
            "to verify (low): a.sh:1: whitespace: why?",
            "pleamar-lint: 1 finding (1 low; 87 rules, 2 to verify)",
        ]
    );
}

#[test]
fn a_green_run_counts_its_doubts_in_the_ok_line() {
    let lines = levelled_lines(&report(Vec::new(), vec![finding("a.sh", 1, "whitespace", true)]), &levels());
    assert_eq!(
        lines,
        ["to verify (low): a.sh:1: whitespace: why?", "pleamar-lint: ok (258 files, 87 rules, 1 to verify)"]
    );
}

#[test]
fn the_scope_goes_in_the_ok_line_even_after_doubts() {
    let report = report(Vec::new(), vec![finding("a.sh", 1, "whitespace", true)]);
    let lines = scoped_lines(&report, &levels(), &Summary::All("asked".to_owned()));
    assert_eq!(
        lines,
        [
            "to verify (low): a.sh:1: whitespace: why?",
            "pleamar-lint: ok (258 files, 87 rules, 1 to verify; scope: all (asked))"
        ]
    );
}

const ONE_DOUBT: &str = "[rules.undeclared-write]\nfiles = [\"**/*.plm\", \"**/*.luau\"]\n";

fn one_doubt(name: &str, logic: &str) -> Project {
    Project::new(name, &[(".pleamar-lint/config.toml", ONE_DOUBT), ("a.plm", "fact b = 1\n"), ("a.luau", logic)])
}

#[test]
fn a_doubt_keeps_the_exit_code_and_comes_back_with_the_cache() {
    let project = one_doubt("doubt-again", "fact[\"w\" .. n] = 1\n");
    for _ in 0..2 {
        let (code, output) = project.run(&["--all"]);
        assert_eq!(code, 0, "{output}");
        let lines: Vec<&str> = output.lines().collect();
        assert!(lines[0].starts_with("to verify (critical): a.luau:1: undeclared-write: "), "{output}");
        assert_eq!(lines[1..], ["pleamar-lint: ok (2 files, 1 rule, 1 to verify)"], "{output}");
    }
}

#[test]
fn a_doubt_is_noted_neither_in_the_baseline_nor_in_the_failures() {
    let project = one_doubt("doubt-baseline", "fact[\"w\" .. n] = 1\n");
    let (code, output) = project.run(&["--write-baseline"]);
    assert_eq!((code, output.as_str()), (0, "pleamar-lint: baseline written (0 added, 0 removed, 0 entries)\n"));
    assert_eq!(project.run(&["--all"]).0, 0);
    let (code, output) = project.run_with(&[("LINT_FAILURES", std::path::Path::new("1"))], &["--all"]);
    // Nothing is recorded as failed: every rule runs again.
    assert!(code == 0 && output.contains("1 to verify"), "{output}");
}

#[test]
fn allow_silences_a_doubt_and_counts_as_used() {
    let project =
        one_doubt("doubt-allow", "-- pleamar-lint: allow undeclared-write -- made by a plugin\nfact[n] = 1\n");
    let (code, output) = project.run(&["--all"]);
    assert_eq!((code, output.lines().count()), (0, 1), "{output}");
    assert!(!output.contains("to verify") && !output.contains("exception"), "{output}");
}

#[test]
fn the_doubts_of_a_rule_in_report_are_counted_with_its_faults() {
    let configuration = format!("{ONE_DOUBT}report = true\n");
    let project = Project::new(
        "doubt-report",
        &[
            (".pleamar-lint/config.toml", &configuration),
            ("a.plm", "fact b = 1\n"),
            ("a.luau", "fact.a = 1\nfact[n] = 1\n"),
        ],
    );
    let (code, output) = project.run(&["--all"]);
    assert_eq!(code, 0, "{output}");
    assert!(!output.contains("to verify"), "{output}");
    assert!(output.ends_with("pleamar-lint: 2 in report (undeclared-write 2): --plan\n"), "{output}");
}

#[test]
fn doubts_are_shown_without_ok_line_when_a_tool_fails() {
    let configuration = format!("{ONE_DOUBT}[rules.shell-check]\nfiles = [\"*.sh\"]\n");
    let project = Project::new(
        "doubt-tool",
        &[
            (".pleamar-lint/config.toml", &configuration),
            ("a.plm", "fact b = 1\n"),
            ("a.luau", "fact[n] = 1\n"),
            ("a.sh", "#!/bin/sh\n"),
        ],
    );
    let nowhere = project.0.join("no-tools");
    let (code, output) = project.run_with(&[("PLEAMAR_LINT_VENDOR", &nowhere), ("PATH", &nowhere)], &["--all"]);
    assert_eq!(code, 2, "{output}");
    assert!(output.starts_with("to verify (critical): a.luau:1: undeclared-write: "), "{output}");
    assert!(!output.contains("pleamar-lint: ok"), "{output}");
}

/// A rule of one file that asks about each `TODO`.
struct Asking;

impl Configurable for Asking {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for Asking {
    fn level(&self) -> Level {
        Level::Low
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        numbered_lines(text)
            .filter(|(_, line)| line.contains("TODO"))
            .map(|(number, _)| LineFinding::doubt(number, "still to do?"))
            .collect()
    }
}

#[test]
fn a_rule_of_one_file_asks_again_at_each_pass_with_the_cache() {
    let project = Project::new(
        "doubt-one-file",
        &[(".pleamar-lint/config.toml", "[rules.asking]\nfiles = [\"*.sh\"]\n"), ("a.sh", "# TODO\n")],
    );
    let request = parse(["--all".to_owned(), project.0.display().to_string()]).unwrap();
    for _ in 0..2 {
        let outcome = run_with(&request, &[kind::<Asking>("asking")]).unwrap();
        let Outcome::Checked { report, .. } = outcome else { panic!("not checked") };
        assert!(report.is_clean());
        assert_eq!(report.doubts.len(), 1);
    }
}

const GONE: &str = "fact b = 1\ninclude \"sub/gone.plm\"\n";

#[test]
fn an_absent_included_file_gives_one_doubt_that_names_the_names_it_could_declare() {
    let logic = "fact.zed = 1\nfact.a = 1\ntext.a = \"\"\nfact.b = 1\n";
    for rule in ["undeclared-write", "unsent-event"] {
        let logic = if rule == "unsent-event" { "on(\"zed\", f)\non(\"a\", f)\n" } else { logic };
        let files = [("a.plm", GONE), ("z.plm", "include \"sub/gone.plm\"\n"), ("a.luau", logic)];
        let (doubts, faults) = judged(rule, "", &files);
        assert_eq!((places(&doubts), faults.len()), (vec![("a.plm", 2)], 0), "{rule}: {doubts:?}");
        assert!(doubts[0].2.contains("`sub/gone.plm`") && doubts[0].2.contains("`a`, `zed`"), "{doubts:?}");
        assert!(doubts[0].2.ends_with('?'), "{doubts:?}");
    }
}

#[test]
fn an_absent_file_with_no_name_to_explain_is_not_asked_about() {
    for rule in ["undeclared-write", "unsent-event"] {
        let files = [("a.plm", GONE), ("a.luau", "fact.b = 1\non(\"key\", f)\n")];
        assert_eq!(judged(rule, "", &files), (Vec::new(), Vec::new()), "{rule}");
    }
}

#[test]
fn an_absent_library_is_asked_about_on_its_import_line() {
    let scene = "fact b = 1\nimport \"gone.plm\" as Gone\nimport \"bare.plm\"\n";
    let files = [("a.plm", scene), ("a.luau", "fact[\"Gone.a\"] = 1\nfact[\"Other.c\"] = 1\nfact.plain = 1\n")];
    let (doubts, faults) = judged("undeclared-write", "", &files);
    assert_eq!(places(&doubts), [("a.plm", 2), ("a.plm", 3)], "{doubts:?}");
    assert!(doubts[0].2.contains("`gone.plm`") && doubts[0].2.contains("`Gone.a`"), "{doubts:?}");
    assert!(doubts[1].2.contains("`bare.plm`") && doubts[1].2.contains("`Other.c`"), "{doubts:?}");
    assert_eq!(places(&faults), [("a.luau", 3)], "{faults:?}");
}

const WIFI: &str = "fact wifi0 = 1\nfact wifi1 = 1\nfact other = 1\n";

#[test]
fn a_built_name_is_one_doubt_by_write_with_the_known_part_and_the_matching_names() {
    let logic = "fact[\"wifi\" .. i] = 1\nfact[\"wifi\" .. i] = 2\nfact[`eth{i}`] = 1\nfact[name] = 1\n";
    let (doubts, faults) = judged("undeclared-write", "", &[("a.plm", WIFI), ("a.luau", logic)]);
    assert_eq!(places(&doubts), [("a.luau", 1), ("a.luau", 2), ("a.luau", 3), ("a.luau", 4)], "{doubts:?}");
    assert_eq!(faults, []);
    assert!(doubts[0].2.contains("`wifi…`") && doubts[0].2.contains("`wifi0`, `wifi1`"), "{doubts:?}");
    assert!(!doubts[0].2.contains("`other`"), "{doubts:?}");
    assert!(doubts[2].2.contains("`eth…`") && doubts[2].2.contains("no declared name"), "{doubts:?}");
    assert!(doubts[3].2.contains("nothing of the name is known"), "{doubts:?}");
    assert!(doubts.iter().all(|doubt| doubt.2.ends_with('?')), "{doubts:?}");
}

#[test]
fn a_built_name_given_to_a_setter_is_a_doubt_but_not_the_definition_of_the_setter() {
    let settings = "options = { setters = [\"setFact\"] }";
    let logic = "local function setFact(name, value) end\nfunction bar:setFact(name) end\n\
                 self:setFact(\"wifi\" .. i, 1)\nself:setFact(name, 1)\n";
    let (doubts, faults) = judged("undeclared-write", settings, &[("a.plm", WIFI), ("a.luau", logic)]);
    assert_eq!(places(&doubts), [("a.luau", 3), ("a.luau", 4)], "{doubts:?}");
    assert_eq!(faults, [], "{faults:?}");
}

#[test]
fn a_listened_event_that_nothing_declares_is_a_doubt_with_the_closest_name() {
    let scene = "event toggle ->\nevent tap$i ->\n";
    let logic = "on(\"togle\", f)\non(\"unrelated_thing\", f)\non(\"toggle\", f)\non(\"tap3\", f)\n";
    let (doubts, faults) = judged("unsent-event", "", &[("a.plm", scene), ("a.luau", logic)]);
    assert_eq!(places(&doubts), [("a.luau", 1), ("a.luau", 2)], "{doubts:?}");
    assert_eq!(faults, []);
    assert!(doubts[0].2.contains("`togle`") && doubts[0].2.contains("`toggle`"), "{doubts:?}");
    assert!(!doubts[1].2.contains("closest"), "{doubts:?}");
    assert!(doubts.iter().all(|doubt| doubt.2.ends_with('?')), "{doubts:?}");
}

#[test]
fn the_events_the_engine_sends_are_never_asked_about() {
    let names = [
        "shown",
        "key",
        "key_down",
        "key_up",
        "link",
        "copy",
        "focus",
        "blur",
        "frame",
        "demo",
        "microphone",
        "enter:a",
        "leave:a",
        "press:a",
        "release:a",
        "scroll:a",
        "text:a",
        "submit:a",
        "paste:a",
        "drop:a",
        "fact:a",
        "model:a",
        "layer:a",
        "stream:a",
    ];
    let logic = names.map(|name| format!("on(\"{name}\", f)\n")).concat();
    let files = [("a.plm", "fact b = 1\n"), ("a.luau", logic.as_str())];
    assert_eq!(judged("unsent-event", "", &files), (Vec::new(), Vec::new()));
}

#[test]
fn the_names_of_the_engine_are_never_asked_about_unlike_unread_surnames() {
    let scene = "service time as now\nwindows as win\nimport \"ui\"\nimport \"ui\" as Kit\nfact b = 1\n";
    let logic = "fact[\"now.hour\"] = 1\nfact[\"win.0.title\"] = \"\"\nfact[\"Ui.a\"] = 1\nfact[\"Kit.a\"] = 1\n\
                 fact.locale = \"fr\"\nfact[\"screen.\" .. i .. \".name\"] = 1\nfact[\"now.\" .. i] = 1\n\
                 on(\"Ui.done\", f)\non(\"now.tick\", f)\n";
    for rule in ["undeclared-write", "unsent-event"] {
        let files = [("a.plm", scene), ("a.luau", logic)];
        assert_eq!(judged(rule, "", &files), (Vec::new(), Vec::new()), "{rule}");
    }
}

#[test]
fn an_unread_surname_is_not_a_name_of_the_engine() {
    let files = [("a.plm", "import \"gone.plm\" as now\n"), ("a.luau", "on(\"now.tick\", f)\n")];
    let (doubts, faults) = judged("unsent-event", "", &files);
    assert_eq!((places(&doubts), faults.len()), (vec![("a.plm", 1)], 0), "{doubts:?}");
    let absent: BTreeSet<&str> = doubts.iter().map(|doubt| doubt.0.as_str()).collect();
    assert_eq!(absent.len(), 1);
}

#[test]
fn a_name_joined_from_constants_is_asked_about_only_when_nothing_declares_it() {
    let scene = "model apps: 4 {\n text label\n}\nfact wifi0 = 1\n";
    let logic = "local LIST = \"apps\"\nfact[LIST .. \".total\"] = 1\nfact[\"wifi\" .. \"0\"] = 1\n\
                 fact[LIST .. \".frist\"] = 1\n";
    let (doubts, faults) = judged("undeclared-write", "", &[("a.plm", scene), ("a.luau", logic)]);
    assert_eq!(places(&doubts), [("a.luau", 4)], "{doubts:?}");
    assert_eq!(faults, [], "{faults:?}");
    assert!(doubts[0].2.contains("`apps.frist`") && doubts[0].2.ends_with('?'), "{doubts:?}");
}

#[test]
fn the_matching_names_of_a_repeat_fit_the_known_end_too() {
    let scene = "repeat i in 0..4 {\n fact ws.$i.there = false\n fact ws.$i.busy = false\n}\n";
    let logic = "fact[\"ws.\" .. n .. \".there\"] = true\n";
    let (doubts, faults) = judged("undeclared-write", "", &[("a.plm", scene), ("a.luau", logic)]);
    assert_eq!(places(&doubts), [("a.luau", 1)], "{doubts:?}");
    assert_eq!(faults, [], "{faults:?}");
    assert!(doubts[0].2.contains("`ws.$i.there`") && !doubts[0].2.contains("busy"), "{doubts:?}");
}
