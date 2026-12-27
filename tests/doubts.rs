//! A rule that does not know asks: a doubt is printed, and never fails the run.

mod common;
#[path = "common/repository.rs"]
mod repository;

use pleamar_lint::controller::arguments::parse;
use pleamar_lint::controller::runner::{Outcome, run_with};
use pleamar_lint::model::configuration::{Configuration, NoOptions};
use pleamar_lint::model::finding::{Finding, LineFinding, Report};
use pleamar_lint::model::level::{Level, Levels};
use pleamar_lint::model::rule::{Configurable, Rule};
use pleamar_lint::model::rules::{active_rules, check_together, kind};
use pleamar_lint::model::scope::Summary;
use pleamar_lint::model::source::{Source, numbered_lines};
use pleamar_lint::view::report::{levelled_lines, scoped_lines};
use regex::Regex;
use repository::Project;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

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
    Finding {
        path: path.to_owned(),
        line,
        rule,
        message: "why?".to_owned(),
        source: String::new(),
        doubt,
        options: Vec::new(),
    }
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
    let last = fs::read_to_string(project.0.join(".git/pleamar-lint/last-run")).unwrap();
    assert!(last.starts_with("binary ") && !last.contains("failed "), "{last}");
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

/// How many times [`Comparing`] and [`Counting`] really ran.
static COMPARED: AtomicUsize = AtomicUsize::new(0);
static COUNTED: AtomicUsize = AtomicUsize::new(0);

/// The doubt of each `TODO` of `text`, and the fault of each `BAD`.
fn asked(text: &str) -> Vec<LineFinding> {
    numbered_lines(text)
        .filter_map(|(number, line)| match line {
            _ if line.contains("TODO") => Some(LineFinding::doubt(number, "still \"to do\"?\n\tor not?")),
            _ if line.contains("BAD") => Some(LineFinding::new(number, "bad")),
            _ => None,
        })
        .collect()
}

/// A rule of one file that counts its runs.
struct Counting;

impl Configurable for Counting {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for Counting {
    fn level(&self) -> Level {
        Level::Low
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        COUNTED.fetch_add(1, Ordering::Relaxed);
        asked(text)
    }
}

/// A rule of several files that counts its runs.
struct Comparing;

impl Configurable for Comparing {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for Comparing {
    fn level(&self) -> Level {
        Level::Low
    }

    fn several_files(&self) -> bool {
        true
    }

    fn cache_inputs(&self) -> Option<Vec<String>> {
        Some(Vec::new())
    }

    fn check(&self, _: &str) -> Vec<LineFinding> {
        Vec::new()
    }

    fn check_files(&self, files: &[Source<'_>]) -> Vec<(usize, LineFinding)> {
        COMPARED.fetch_add(1, Ordering::Relaxed);
        let found = files.iter().enumerate();
        found.flat_map(|(index, source)| asked(source.text).into_iter().map(move |one| (index, one))).collect()
    }
}

/// Both rules that count, on `project`: `(faults, doubts)`, then how many times each ran.
fn counted(project: &Project) -> (Vec<Finding>, Vec<Finding>, [usize; 2]) {
    let request = parse(["--all".to_owned(), project.0.display().to_string()]).unwrap();
    let ran = || [COUNTED.load(Ordering::Relaxed), COMPARED.load(Ordering::Relaxed)];
    let before = ran();
    let kinds = [kind::<Counting>("counting"), kind::<Comparing>("comparing")];
    let Outcome::Checked { report, .. } = run_with(&request, &kinds).unwrap() else { panic!("not checked") };
    let after = ran();
    (report.findings, report.doubts, [after[0] - before[0], after[1] - before[1]])
}

/// The files of the cache that hold a doubt.
fn kept_doubts(project: &Project) -> Vec<PathBuf> {
    let entries = fs::read_dir(project.0.join(".git/pleamar-lint/clean")).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
    paths.filter(|path| fs::read_to_string(path).unwrap().contains("still")).collect()
}

/// One test, since the counters are shared.
#[test]
fn kept_doubts_come_back_whole_without_running_the_rule_until_something_changes() {
    let settings = "[rules.counting]\nfiles = [\"*.sh\"]\n[rules.comparing]\nfiles = [\"*.sh\"]\n";
    let files = [(".pleamar-lint/config.toml", settings), ("a.sh", "# TODO\n"), ("b.sh", "true\n")];
    let project = Project::new("doubt-kept", &files);
    let (faults, first, ran) = counted(&project);
    assert_eq!((faults.len(), first.len(), ran), (0, 2, [2, 1]));

    // Nothing changed: the same doubts, and no rule runs.
    assert_eq!(counted(&project), (Vec::new(), first.clone(), [0, 0]));

    // Damaged entries are not believed: the rules look again.
    let kept = kept_doubts(&project);
    assert_eq!(kept.len(), 2);
    for path in &kept {
        let text = fs::read_to_string(path).unwrap();
        fs::write(path, text.replace("still", "never")).unwrap();
    }
    assert_eq!(counted(&project), (Vec::new(), first.clone(), [1, 1]));
    for path in &kept {
        fs::write(path, "").unwrap();
    }
    assert_eq!(counted(&project), (Vec::new(), first, [1, 1]));

    // The doubt is settled in the file: it is gone, and only what read the file runs.
    project.write("a.sh", "true\n");
    assert_eq!(counted(&project), (Vec::new(), Vec::new(), [1, 1]));
    assert_eq!(counted(&project), (Vec::new(), Vec::new(), [0, 0]));

    // Faults and exceptions come back whole too, doubts beside them, and no rule runs.
    project.write("a.sh", "# TODO\n# BAD\n# pleamar-lint: allow counting -- nothing here\ntrue\n");
    let (faults, doubts, ran) = counted(&project);
    assert_eq!((faults.len(), doubts.len(), ran), (3, 2, [1, 1]), "{faults:?}");
    assert!(faults.iter().any(|fault| fault.rule == "exception"), "{faults:?}");
    assert_eq!(counted(&project), (faults, doubts, [0, 0]));
}

#[test]
fn the_plan_lists_the_doubts_apart_from_the_renames() {
    let configuration = format!("{ONE_DOUBT}report = true\n");
    let files =
        [(".pleamar-lint/config.toml", configuration.as_str()), ("a.plm", "fact b = 1\n"), ("a.luau", "fact[n] = 1\n")];
    let (code, output) = Project::new("doubt-plan", &files).run(&["--plan"]);
    assert_eq!(code, 0, "{output}");
    let (renames, doubts) = output.split_once("## To verify").unwrap();
    assert!(renames.contains("No fault.") && !renames.contains("a.luau"), "{output}");
    assert!(doubts.contains("- a.luau:1: undeclared-write: ") && doubts.ends_with("?\n"), "{output}");
}

#[test]
fn a_joined_name_is_grouped_with_the_others_on_the_line_of_the_absent_file() {
    let logic = "local LIST = \"apps\"\nfact[LIST .. \".first\"] = 1\nfact[LIST .. \".x\"] = 1\nfact.y = 1\n";
    let (doubts, faults) = judged("undeclared-write", "", &[("a.plm", GONE), ("a.luau", logic)]);
    assert_eq!((places(&doubts), faults.len()), (vec![("a.plm", 2)], 0), "{doubts:?}");
    assert!(doubts[0].2.contains("`apps.x`, `y`"), "{doubts:?}");
}

#[test]
fn a_built_name_whose_start_is_unknown_is_asked_about_even_if_it_ends_like_one_of_the_engine() {
    let logic = "fact[x .. \".first\"] = 1\nfact[x .. \".total\"] = 1\n";
    let (doubts, _) = judged("undeclared-write", "", &[("a.plm", "fact b = 1\n"), ("a.luau", logic)]);
    assert_eq!(places(&doubts), [("a.luau", 1), ("a.luau", 2)], "{doubts:?}");
}

#[test]
fn a_built_name_that_matches_nothing_cites_the_absent_file() {
    let (doubts, _) = judged("undeclared-write", "", &[("a.plm", GONE), ("a.luau", "fact[\"w\" .. n] = 1\n")]);
    assert_eq!(places(&doubts), [("a.luau", 1)], "{doubts:?}");
    assert!(doubts[0].2.contains("`sub/gone.plm` is not among the files of the rule"), "{doubts:?}");
}

#[test]
fn a_backquoted_text_without_hole_is_a_plain_name() {
    let (doubts, faults) = judged("undeclared-write", "", &[("a.plm", "fact b = 1\n"), ("a.luau", "fact[`a`] = 1\n")]);
    assert_eq!((doubts.len(), places(&faults)), (0, vec![("a.luau", 1)]), "{doubts:?}");
}

#[test]
fn a_built_name_is_asked_about_with_what_the_logic_wrote() {
    let long = "x".repeat(90);
    let logic = format!(
        "fact[row.bad] = 1\nfact[key .. \"Red\"] = 1\nself:setFact(row.key, true)\nfact[if a\n  then b else c] = 1\nfact[{long}] = 1\n"
    );
    let settings = "options = { setters = [\"setFact\"] }";
    let (doubts, faults) = judged("undeclared-write", settings, &[("a.plm", "fact b = 1\n"), ("a.luau", &logic)]);
    assert_eq!((places(&doubts).len(), faults.len()), (5, 0), "{doubts:?}");
    let written = ["`fact[row.bad]` ", "`fact[key .. \"Red\"]` ", "`setFact(row.key)` ", "`fact[if a then b else c]` "];
    for (doubt, start) in doubts.iter().zip(written) {
        assert!(doubt.2.starts_with(start) && doubt.2.ends_with('?'), "{doubt:?}");
    }
    assert!(doubts[4].2.contains("x…]`") && !doubts[4].2.contains(&long), "{doubts:?}");
}

#[test]
fn a_constant_of_a_class_of_the_file_is_a_known_name() {
    let logic = "local Page = {}\nPage.GOOD = \"b\"\nPage.BAD = \"missing\"\nPage.HEAD = \"w\"\n\
                 fact[Page.GOOD] = 1\nfact[Page.BAD] = 1\nfact[Page.HEAD .. n] = 1\n";
    let (doubts, faults) = judged("undeclared-write", "", &[("a.plm", "fact b = 1\n"), ("a.luau", logic)]);
    assert_eq!((places(&doubts), places(&faults)), (vec![("a.luau", 7)], vec![("a.luau", 6)]), "{doubts:?}");
    assert!(faults[0].2.contains("`missing`") && doubts[0].2.contains("only `w…` is known"), "{doubts:?} {faults:?}");
    let logic = "local Page = {}\nPage.GO = \"go\"\non(Page.GO, f)\n";
    let (_, faults) = judged("unsent-event", "", &[("a.plm", "event go\n"), ("a.luau", logic)]);
    assert_eq!(places(&faults), [("a.luau", 3)]);
}

#[test]
fn a_field_that_may_hold_something_else_is_not_a_constant() {
    let logics = [
        "local P = {}\nP.K = \"x\"\nP.K = \"y\"\nfact[P.K] = 1\n",
        "local P = {}\nP.K = \"x\"\nP.K ..= \"y\"\nfact[P.K] = 1\n",
        "local P = {}\nP.K = \"x\" .. n\nfact[P.K] = 1\n",
        "local P = {}\nP.K = \"x\"\nP[k] = \"y\"\nfact[P.K] = 1\n",
        "local P = {}\nP.K = \"x\"\nP.J, P.K = 1, 2\nfact[P.K] = 1\n",
        "local P = {}\nP.K = \"x\"\nfunction P.K() end\nfact[P.K] = 1\n",
        "local P = {}\nP.K = \"x\"\nP = other\nfact[P.K] = 1\n",
        "function A:f()\n self.K = \"x\"\n fact[self.K] = 1\nend\n",
        "function f(row)\n row.K = \"x\"\n fact[row.K] = 1\nend\n",
        "local P = {}\nP.K = \"x\"\nfact[a.P.K] = 1\n",
        "local P = {}\nP.K = \"x\"\nfact[P.K.z] = 1\n",
    ];
    for logic in logics {
        let (doubts, faults) = judged("undeclared-write", "", &[("a.plm", "fact b = 1\n"), ("a.luau", logic)]);
        assert_eq!((doubts.len(), faults.len()), (1, 0), "{logic}: {doubts:?} {faults:?}");
    }
}

/// The doubts then the faults of `undeclared-write` for `files`, where `good` and `fine` are declared.
fn written(files: &[(&str, &str)]) -> (Found, Found) {
    let scene = "fact good = 1\nfact fine = 1\nfact goodRed = 1\nfact fineRed = 1\nfact isGoodOn = 1\n\
                 fact step0 = 1\nfact step1 = 1\nfact step2 = 1\n";
    let mut all = vec![("a.plm", scene)];
    all.extend(files);
    judged("undeclared-write", "options = { setters = [\"setFact\", \"choose\"] }", &all)
}

#[test]
fn a_field_is_read_in_the_tables_of_the_project() {
    let reader = "function P:show(channel)\n self:setFact(channel.fact, channel.kind)\nend\n";
    let known = "return { a = table.freeze({ kind = 1, fact = \"good\" }), b = { fact = \"fine\", kind = 2 } }\n";
    let (doubts, faults) = written(&[("p.luau", reader), ("t.luau", known)]);
    assert!(doubts.is_empty() && faults.is_empty(), "{doubts:?} {faults:?}");
    // The table is not followed up to the reader: a doubt, where the name is written.
    let wrong =
        "return {\n { kind = 1, fact = \"good\" },\n { kind = 2, fact = \"typo\" },\n { fact = \"other shape\" },\n}\n";
    let (doubts, faults) = written(&[("p.luau", reader), ("t.luau", wrong)]);
    assert_eq!((places(&doubts), faults.len()), (vec![("t.luau", 3)], 0), "{doubts:?}");
    assert!(doubts[0].2.contains("`typo`") && doubts[0].2.contains("`setFact(channel.fact)`"), "{doubts:?}");
    assert!(doubts[0].2.contains("p.luau:2") && doubts[0].2.ends_with('?'), "{doubts:?}");
    // A file whose blocks do not close may hold another table.
    let (doubts, faults) = written(&[("p.luau", reader), ("t.luau", known), ("u.luau", "end end\n")]);
    assert_eq!((places(&doubts), faults.len()), (vec![("p.luau", 2)], 0), "{doubts:?}");
    for unread in
        ["return { kind = 1, fact = n }\n", "x.fact = n\nreturn { kind = 1, fact = \"good\" }\n", "return 1\n"]
    {
        let (doubts, faults) = written(&[("p.luau", reader), ("t.luau", unread)]);
        assert_eq!((places(&doubts), faults.len()), (vec![("p.luau", 2)], 0), "{unread}: {doubts:?}");
    }
}

#[test]
fn an_element_of_a_table_of_the_file_is_followed() {
    let logic = "local P = {}\nP.ROWS = {\n [0] = { fact = \"good\" },\n [1] = { fact = \"typo\" },\n}\n\
                 function P:f(n)\n self:setFact(P.ROWS[n].fact, 1)\nend\n";
    let (doubts, faults) = written(&[("p.luau", logic), ("t.luau", "return { fact = n }\n")]);
    assert_eq!((doubts.len(), places(&faults)), (0, vec![("p.luau", 4)]), "{doubts:?} {faults:?}");
}

#[test]
fn a_loop_on_a_written_list_gives_its_names() {
    let sure = [
        "for _, name in { \"good\", \"typo\" } do self:setFact(name, 1) end\n",
        "local LIST = { [0] = \"good\", [1] = \"typo\" } for _, name in LIST do self:setFact(name, 1) end\n",
        "local LIST = table.freeze({ \"good\", \"typo\" }) for _, name in ipairs(LIST) do fact[name] = 1 end\n",
        "local P = {} P.LIST = { \"good\"; \"typo\" } for _, name in P.LIST do fact[name] = 1 end\n",
    ];
    for logic in sure {
        let (doubts, faults) = written(&[("p.luau", logic)]);
        assert_eq!((doubts.len(), places(&faults)), (0, vec![("p.luau", 1)]), "{logic}: {doubts:?} {faults:?}");
        let (doubts, faults) = written(&[("p.luau", &logic.replace("typo", "fine"))]);
        assert!(doubts.is_empty() && faults.is_empty(), "{logic}: {doubts:?} {faults:?}");
    }
    let unsure = [
        "for name in { \"good\" } do self:setFact(name, 1) end\n",
        "for _, name in { \"good\", n } do self:setFact(name, 1) end\n",
        "for _, name in { \"good\" } do name = n self:setFact(name, 1) end\n",
        "for _, name in { \"good\" } do for _, name in rows do self:setFact(name, 1) end end\n",
        "for _, name in { \"good\" } do end self:setFact(name, 1)\n",
        "local LIST = { \"good\" } table.insert(LIST, n) for _, name in LIST do self:setFact(name, 1) end\n",
        "local LIST = { \"good\" } LIST[2] = n for _, name in LIST do self:setFact(name, 1) end\n",
    ];
    for logic in unsure {
        let (doubts, faults) = written(&[("p.luau", logic)]);
        assert_eq!((places(&doubts), faults.len()), (vec![("p.luau", 1)], 0), "{logic}: {doubts:?} {faults:?}");
    }
}

#[test]
fn parts_that_are_followed_are_joined() {
    let list = "for _, name in { \"good\", \"fine\" } do\n self:setFact(name .. \"Red\", 1)\nend\n";
    assert_eq!(written(&[("p.luau", list)]), (Vec::new(), Vec::new()));
    let (doubts, faults) = written(&[("p.luau", &list.replace("fine", "typo"))]);
    assert_eq!((places(&doubts), faults.len()), (vec![("p.luau", 1)], 0), "{doubts:?}");
    assert!(doubts[0].2.contains("`typoRed`"), "{doubts:?}");
}

#[test]
fn a_function_that_writes_its_parameter_is_judged_on_its_calls() {
    let relay = "local P = {}\nP.KEY = \"good\"\nfunction P:_flip(key: string, isOn)\n local x = if isOn then 1 else 2\n\
                 \n self:setFact(key, x)\nend\nfunction P:a() self:_flip(P.KEY) end\n";
    // Another class has a function of the same name: its own calls are not those of this one.
    let other = "function Q:_flip(field, key) return key end\nfunction Q:a() self:_flip(\"_field\", \"k\") end\n";
    assert_eq!(written(&[("p.luau", relay), ("q.luau", other)]), (Vec::new(), Vec::new()));
    let wrong = format!("{relay}function P:b() self:_flip(\"typo\", true) end\n");
    let (doubts, faults) = written(&[("p.luau", &wrong)]);
    assert_eq!((doubts.len(), places(&faults)), (0, vec![("p.luau", 9)]), "{doubts:?} {faults:?}");
    // The second parameter, a call written `P.f(self, …)`, a local function, then a function held by a field.
    let known = [
        "function P:put(value, key)\n self:setFact(key, value)\nend\nfunction P:a() P.put(self, f(1, 2), \"good\") end\n",
        "local function put(key) fact[key] = 1 end\nput(\"good\") put \"fine\"\n",
        "local a = { mark = function(name) self:put(name) end }\nfunction P:put(key) self:setFact(key, 1) end\nb.mark(\"good\")\n",
    ];
    for logic in known {
        assert_eq!(written(&[("p.luau", logic)]), (Vec::new(), Vec::new()), "{logic}");
    }
    let unsure = [
        "function P:put(key) self:setFact(key, 1) end\n",
        "function P:put(key) self:setFact(key, 1) end self:put(\"good\") self:put(n)\n",
        "function P:put(key) self:setFact(key, 1) end self:put(\"good\") each(self.put)\n",
        "function P:put(key) self:setFact(key, 1) end self:put(\"good\") self:put()\n",
        "each(rows, function(key) self:setFact(key, 1) end)\n",
        "function P:put(key) self:put(key) self:setFact(key, 1) end\n",
    ];
    for logic in unsure {
        let (doubts, faults) = written(&[("p.luau", logic)]);
        assert_eq!((places(&doubts), faults.len()), (vec![("p.luau", 1)], 0), "{logic}: {doubts:?} {faults:?}");
    }
}

#[test]
fn a_setter_that_calls_another_is_judged_on_its_calls_only() {
    let logic = "function F:choose(list, names)\n self:setFact(list, names)\nend\nself:choose(\"typo\", 1)\n";
    let (doubts, faults) = written(&[("p.luau", logic)]);
    assert_eq!((doubts.len(), places(&faults)), (0, vec![("p.luau", 4)]), "{doubts:?} {faults:?}");
}

/// Each of `logics` leaves one doubt, on the line of its write, and no fault.
fn stays_a_doubt(logics: &[&str]) {
    for logic in logics {
        let (doubts, faults) = written(&[("p.luau", logic)]);
        assert_eq!((places(&doubts), faults.len()), (vec![("p.luau", 1)], 0), "{logic}: {doubts:?} {faults:?}");
        assert!(doubts[0].2.contains("built at run time"), "{logic}: {doubts:?}");
    }
}

#[test]
fn the_ranks_and_the_keys_of_a_loop_are_counted() {
    let known = [
        "local LIST = { \"a\", \"b\", \"c\" } for index, one in LIST do self:setFact(\"step\" .. (index - 1), one) end\n",
        "for index, one in ipairs({ \"a\", \"b\" }) do self:setFact(`step{index}`, one) end\n",
        "for index = 0, 2 do self:setFact(\"step\" .. index, 1) end\n",
        "local P = {} P.MOST = 2 for index = 1, P.MOST do self:setFact(`step{index}`, 1) end\n",
        "for name, one in { good = 1, fine = n } do self:setFact(name, one) end\n",
        "for name in { good = 1, [\"fine\"] = n } do self:setFact(`{name}Red`, 1) end\n",
    ];
    for logic in known {
        assert_eq!(written(&[("p.luau", logic)]), (Vec::new(), Vec::new()), "{logic}");
    }
    let (doubts, faults) = written(&[("p.luau", "for index = 1, 3 do self:setFact(`step{index}`, 1) end\n")]);
    assert_eq!((places(&doubts), faults.len()), (vec![("p.luau", 1)], 0), "{doubts:?}");
    assert!(doubts[0].2.contains("`step3`"), "{doubts:?}");
    stays_a_doubt(&[
        "for index, one in { 1, f() } do self:setFact(`step{index}`, one) end\n",
        "for index, one in { 1, ... } do self:setFact(`step{index}`, one) end\n",
        "for index, one in { 1, [n] = 2 } do self:setFact(`step{index}`, one) end\n",
        "for index = 1, n do self:setFact(`step{index}`, 1) end\n",
        "for index = 1, 2, 1 do self:setFact(`step{index}`, 1) end\n",
        "for index = 1, 100000 do self:setFact(`step{index}`, 1) end\n",
        "for index = 1, 2 do self:setFact(`step{index + 1}`, 1) end\n",
        "for index = 1, 2 do self:setFact(index, 1) end\n",
    ]);
}

#[test]
fn a_table_is_followed_through_a_local_and_a_parameter() {
    // The field is a common one: other files hold it and write it, which does not count here.
    let other = "local x = { fact = n }\nx.fact = n\n";
    // A field read just before a key is not written.
    let read = "\nlocal y = { a = if n then 1 else x.fact, b = 1 }\n";
    let page = "local P = {}\nP.PAGES = {\n a = { fact = \"good\" },\n b = { fact = \"fine\" },\n}\n\
                local PAGES = P.PAGES\nfunction P.fill(page)\n local one, tr = PAGES[page], f()\n self:setFact(one.fact, 1)\nend\n";
    let pair = "local ALL = table.freeze({\n a = table.freeze({ fact = \"good\" }),\n b = table.freeze({ fact = \"fine\" }),\n})\n\
                function P:show() for key, pair in ALL do self:_show(key, pair) end end\n\
                function P:_show(key, pair) self:setFact(pair.fact, key) end\n";
    for (logic, line) in [(format!("{page}{read}"), 4), (format!("{pair}{read}"), 3)] {
        let logic = logic.as_str();
        assert_eq!(written(&[("p.luau", logic), ("t.luau", other)]), (Vec::new(), Vec::new()), "{logic}");
        let wrong = logic.replace("fine", "typo");
        let (doubts, faults) = written(&[("p.luau", &wrong), ("t.luau", other)]);
        assert_eq!((doubts.len(), places(&faults)), (0, vec![("p.luau", line)]), "{doubts:?} {faults:?}");
        // The file itself writes the field: what the table holds is no longer known.
        let changed = format!("{logic}function P:c(one) one.fact = n end\n");
        let (doubts, faults) = written(&[("p.luau", &changed), ("t.luau", other)]);
        assert_eq!((doubts.len(), faults.len()), (1, 0), "{doubts:?} {faults:?}");
    }
}

/// A class whose `init` keeps in `self` what its subclasses give.
const KEEPER: &str = "local Base = Root:extend(\"Base\")\nfunction Base:init(host, prefix: string, saved: string?)\n \
                      Root.init(self, host)\n self._saved = saved or prefix .. \"Red\"\n \
                      self._title = string.upper(string.sub(prefix, 1, 1)) .. string.sub(prefix, 2)\n \
                      self._shown = nil\nend\nfunction Base:show(name) table.clear(self._open) self._shown = { list = 1, fact = name } end\n\
                      function Base:write()\n local isOn = \"is\" .. self._title .. \"On\"\n self:setFact(isOn, 1)\n \
                      self:setFact(self._saved, 1)\n local shown = self._shown\n self:setFact(shown.fact, 1)\nend\n";

#[test]
fn a_field_of_self_is_what_the_subclasses_give() {
    let root = "local Root = {}\nfunction Root:new(...) object:init(...) end\n";
    let first = "function A:init(host) Base.init(self, host, \"good\") self:show(\"fine\") end\n";
    assert_eq!(written(&[("r.luau", root), ("b.luau", KEEPER), ("a.luau", first)]), (Vec::new(), Vec::new()));
    // Each call is followed by itself: `fine` gives its own model, and nothing writes `fineRed`.
    let scene = [("b.luau", KEEPER), ("a.luau", first)];
    let second = "function C:init(host)\n Base.init(self, host, \"other\", \"fine\")\nend\n";
    let (doubts, faults) = written(&[scene[0], scene[1], ("c.luau", second)]);
    assert_eq!((places(&doubts), faults.len()), (vec![("c.luau", 2)], 0), "{doubts:?} {faults:?}");
    assert!(doubts[0].2.contains("`isOtherOn`"), "{doubts:?}");
    // The class itself is built somewhere, with values that nothing says.
    let built = "local one = Base:new(n, n)\n";
    let (doubts, _) = written(&[("r.luau", root), scene[0], scene[1], ("d.luau", built)]);
    assert_eq!(places(&doubts), vec![("b.luau", 11), ("b.luau", 12)], "{doubts:?}");
    // One value that cannot be read, in any file, leaves the three writes unknown.
    let unread = "function C:init(host) Base.init(self, host, n, n) self:show(n) end\n";
    let (doubts, faults) = written(&[scene[0], scene[1], ("c.luau", unread)]);
    assert_eq!(
        (places(&doubts), faults.len()),
        (vec![("b.luau", 11), ("b.luau", 12), ("b.luau", 14)], 0),
        "{doubts:?}"
    );
    stays_a_doubt(&[
        "function P:a() self:setFact(self._a, 1) end self._a = \"good\" x._a = n\n",
        "function P:a() self:setFact(self._a, 1) end self._a, self._b = \"good\", 1\n",
        "function P:a() self:setFact(self._a, 1) end self._a = nil\n",
        "function P:a() self:setFact(self._a, 1) end self._a = \"good\" self[n] = n\n",
        "function P:_a() self:setFact(self._a, 1) end self._a = \"good\"\n",
        "function P:a() self:setFact(self._a, 1) end self._a = if n then \"good\" else n\n",
        "function P:a() self:setFact(self._a, 1) end local x = { _a = n } self._a = \"good\"\n",
        "function P:a() self:setFact(self._a.fact, 1) end self._a = { fact = \"good\" } self._a[n] = n\n",
    ]);
}

#[test]
fn a_function_given_as_an_option_is_judged_on_its_calls() {
    let logic = "local a = New(self, { mark = function(name, isOk) self:_mark(name, isOk) end })\n\
                 function P:_mark(name, isOk) self:setFact(name, isOk) end\nself:_mark(\"good\", 1)\n";
    // A method of the same name, and a field that holds a value, are not that function.
    let method = ("q.luau", "function Q:mark(rows) return rows end\n");
    let use_of_it = ("l.luau", "rows = self.list:mark(rows)\n");
    let value = ("s.luau", "local stroke = { mark = tool == 1 }\nlocal is = stroke.mark\n");
    let call = "function R:done(mark) self.options.mark(mark, false) end\nself:done(\"fine\")\n";
    let others = [("p.luau", logic), method, use_of_it, value];
    assert_eq!(written(&[&others[..], &[("r.luau", call)]].concat()), (Vec::new(), Vec::new()));
    let wrong = call.replace("fine", "typo");
    let (doubts, faults) = written(&[&others[..], &[("r.luau", &wrong)]].concat());
    assert_eq!((places(&doubts), faults.len()), (vec![("r.luau", 2)], 0), "{doubts:?} {faults:?}");
    let (doubts, faults) = written(&[("p.luau", logic), ("r.luau", "local send = self.options.mark\nsend(n)\n")]);
    assert_eq!((places(&doubts), faults.len()), (vec![("p.luau", 2)], 0), "{doubts:?} {faults:?}");
}

#[test]
fn names_that_go_together_are_not_mixed() {
    let known = [
        "function P:put(a, b) self:setFact(a .. b, 1) end self:put(\"good\", \"Red\") self:put(\"ste\", \"p0\")\n",
        "for _, row in { { a = \"good\", b = \"Red\" }, { a = \"ste\", b = \"p0\" } } do self:setFact(row.a .. row.b, 1) end\n",
    ];
    for logic in known {
        assert_eq!(written(&[("p.luau", logic)]), (Vec::new(), Vec::new()), "{logic}");
    }
    stays_a_doubt(&[
        "function P:put(row) self:setFact(row.a .. row.b, 1) end local x = { { a = \"good\", b = \"Red\" }, { a = \"ste\", b = \"p0\" } }\n",
        "function P:put(a) local b = a self:setFact(b .. a, 1) end self:put(\"good\") self:put(\"fine\")\n",
    ]);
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

/// All those of `Logic::on_event` in pleamar 0.9.0-exp.17: to read again when the CI takes another version.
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
        "html:a",
        "html:a@first",
    ];
    let logic = names.map(|name| format!("on(\"{name}\", f)\n")).concat();
    let files = [("a.plm", "text b = \"\"\nimage a = html from b live\n"), ("a.luau", logic.as_str())];
    assert_eq!(judged("unsent-event", "", &files), (Vec::new(), Vec::new()));
}

#[test]
fn a_document_event_is_known_by_the_live_image_of_its_name() {
    let library = "library Page {\n text file = \"\"\n image doc = html from file transparent live\n}\n";
    let scene = "import \"page.plm\" as Kit\nimport scene \"other.plm\" as Other\ntext body = \"\"\n\
                 image app = html from body live\nimage still = html from body\n\
                 image live = file \"a.png\", 1, 1\nimage app { at: 0, 0; size: 1, 1 }\n";
    let other = "scene Two {\n text body = \"\"\n image own = html from body live system\n group { image end = html from body live }\n}\n";
    let known = ["app", "Page.doc", "Page.doc@a", "Kit.doc", "Other.own", "Other.end", "doc"];
    let unknown = ["ap", "still", "live", "Page.dox", "Other.typo"];
    let lines: Vec<String> = known.iter().chain(&unknown).map(|name| format!("on(\"html:{name}\", f)\n")).collect();
    let logic = lines.concat();
    let files = [("s.plm", scene), ("page.plm", library), ("other.plm", other), ("l.luau", logic.as_str())];
    let (doubts, faults) = judged("unsent-event", "", &files);
    assert_eq!((places(&doubts), faults.len()), ((8..=12).map(|line| ("l.luau", line)).collect(), 0), "{doubts:?}");
    assert!(doubts[0].2.contains("`html:ap`") && doubts[0].2.contains("`html:app`"), "{doubts:?}");
}

#[test]
fn a_document_event_that_an_absent_library_may_send_is_asked_once_on_its_import() {
    let files = [("s.plm", "import \"page.plm\" as Kit\nfact b = 1\n"), ("l.luau", "on(\"html:Kit.doc\", f)\n")];
    let (doubts, faults) = judged("unsent-event", "", &files);
    assert_eq!((places(&doubts), faults.len()), (vec![("s.plm", 1)], 0), "{doubts:?}");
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
fn only_the_name_given_to_a_mount_or_a_service_belongs_to_the_engine() {
    let scene = "service clock.seconds { second: number }\nservice audio as snd { volume: number }\nfact on1 = 1\n\
                 mount \"a.plm\" P(volume: speaker) while on1 as x\nmount on1 of {\n 1: \"a.plm\" P() as y\n}\n";
    let library = "library a {\n component P(volume: 1) { size: 1, 1 }\n}\n";
    let logic = "fact[\"clock.second\"] = 1\nfact[\"snd.volume\"] = 1\nfact[\"x.a\"] = 1\nfact[\"y.a\"] = 1\n\
                 fact[\"volume.typo\"] = 1\nfact[\"speaker.typo\"] = 1\n";
    let files = [("s.plm", scene), ("a.plm", library), ("l.luau", logic)];
    let (doubts, faults) = judged("undeclared-write", "", &files);
    assert_eq!((doubts.len(), places(&faults)), (0, vec![("l.luau", 5), ("l.luau", 6)]), "{doubts:?} {faults:?}");
}

#[test]
fn a_name_of_very_many_parts_is_looked_for_to_its_end() {
    let scene = "import scene \"x.plm\" as a\nfact b = 1\n";
    let parts = "a.".repeat(20_000);
    for (last, expected) in [("own", Vec::new()), ("typo", vec![("l.luau", 1)])] {
        let logic = format!("fact[\"{parts}{last}\"] = 1\n");
        let files = [("s.plm", scene), ("x.plm", "scene X { fact own = 1 }\n"), ("l.luau", logic.as_str())];
        let (doubts, faults) = judged("undeclared-write", "", &files);
        assert_eq!((doubts.len(), places(&faults)), (0, expected), "{last}");
    }
}

#[test]
fn an_unread_surname_is_not_a_name_of_the_engine() {
    let files = [("a.plm", "import \"gone.plm\" as now\n"), ("a.luau", "on(\"now.tick\", f)\n")];
    let (doubts, faults) = judged("unsent-event", "", &files);
    assert_eq!((places(&doubts), faults.len()), (vec![("a.plm", 1)], 0), "{doubts:?}");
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

#[test]
fn a_value_read_before_a_key_of_a_table_is_not_written() {
    let read = [
        "if x then y else text.gone",
        "n and text.gone",
        "n .. text.gone",
        "not text.gone",
        "n + text.gone, b.c",
        "function() end, c = n or text.gone",
    ];
    for value in read {
        let logic = format!("local a = {{ a = {value}, b = 1 }}\n");
        assert_eq!(written(&[("p.luau", &logic)]), (Vec::new(), Vec::new()), "{logic}");
    }
    let kept = [
        "if x then text.gone, y = 1, 2 end\n",
        "if x then y = 1 else text.gone, y = 1, 2 end\n",
        "y, text.gone = 1, 2\n",
        "local a = { a = function() if x then y = 1 else text.gone, y = 1, 2 end end, b = 1 }\n",
        "local a = { b = function() text.gone, y = 1, 2 end }\n",
    ];
    for logic in kept {
        let (doubts, faults) = written(&[("p.luau", logic)]);
        assert_eq!((doubts.len(), places(&faults)), (0, vec![("p.luau", 1)]), "{logic}: {doubts:?} {faults:?}");
    }
}

/// The names cited by the faults of `logic`, and the number of doubts.
fn cited(logic: &str) -> (Vec<String>, usize) {
    let (doubts, faults) = written(&[("p.luau", logic)]);
    let names = faults.iter().filter_map(|fault| fault.2.split('`').nth(1).map(str::to_owned));
    (names.collect(), doubts.len())
}

#[test]
fn a_written_index_reads_only_its_entry() {
    let row = "for _, p in ipairs({ { \"http\", \"good\", \"fine\" } }) do\n fact[p[2]] = 1\nend\n";
    assert_eq!(written(&[("p.luau", row)]), (Vec::new(), Vec::new()));
    assert_eq!(cited(&row.replace("good", "typo")), (vec!["typo".to_owned()], 0));
    let callback =
        "for _, p in ipairs({ { \"http\", \"px\", \"typo\" } }) do\n on(function() fact[p[3]] = 1 end)\nend\n";
    assert_eq!(cited(callback), (vec!["typo".to_owned()], 0));
    let key = "local L = { other = \"http\", [\"cle\"] = \"typo\" }\nfact[L[\"cle\"]] = 1\n";
    assert_eq!(cited(key), (vec!["typo".to_owned()], 0));
    // Named keys have no rank.
    let ranks = "local L = { name = \"http\", \"good\", \"typo\" }\nfact[L[2]] = 1\n";
    assert_eq!(cited(ranks), (vec!["typo".to_owned()], 0));
    let nested = "local L = { { \"http\" }, { \"good\", \"http\" } }\nfact[L[2][1]] = 1\n";
    assert_eq!(written(&[("p.luau", nested)]), (Vec::new(), Vec::new()));
    assert_eq!(cited(&nested.replace("\"good\"", "\"typo\"")), (vec!["typo".to_owned()], 0));
}

#[test]
fn an_index_without_a_sure_entry_announces_no_fault() {
    for logic in [
        "local L = { \"typo\" }\nfact[L[2]] = 1\n",
        "local L = { a = \"typo\" }\nfact[L[\"b\"]] = 1\n",
        "for _, p in ipairs({ { \"typo\", \"good\" }, { \"typo\" } }) do\n fact[p[2]] = 1\nend\n",
        "local L = { \"typo\", [1] = \"good\" }\nfact[L[1]] = 1\n",
        "for _, p in ipairs({ { \"http\", \"typo\" } }) do\n p[2] = n\n fact[p[2]] = 1\nend\n",
    ] {
        let (names, doubts) = cited(logic);
        assert!(names.is_empty() && doubts > 0, "{logic}: {names:?} {doubts}");
    }
}

#[test]
fn an_index_that_is_not_written_reads_every_entry() {
    let logic = "local L = { \"good\", \"typo\" }\nfact[L[i]] = 1\n";
    assert_eq!(cited(logic), (vec!["typo".to_owned()], 0));
}

#[test]
fn a_changed_or_sorted_table_is_not_read_by_rank() {
    for change in
        ["table.sort(L)", "table.sort(L, order)", "rawset(L, 1, n)", "table.insert(L, 1, n)", "table.remove(L, 1)"]
    {
        let logic = format!("local L = {{ \"typo\", \"good\" }}\n{change}\nfact[L[1]] = 1\n");
        let (names, doubts) = cited(&logic);
        assert!(names.is_empty() && doubts > 0, "{logic}: {names:?} {doubts}");
    }
    let logic = "local M = {}\nM.L = { \"typo\", \"good\" }\ntable.sort(M.L)\nfact[M.L[1]] = 1\n";
    let (names, doubts) = cited(logic);
    assert!(names.is_empty() && doubts > 0, "{logic}: {names:?} {doubts}");
}

#[test]
fn a_sorted_table_keeps_its_entries_and_its_keys() {
    let every = "local L = { \"typo\", \"good\" }\ntable.sort(L)\nfor _, name in ipairs(L) do\n fact[name] = 1\nend\n";
    assert_eq!(cited(every), (vec!["typo".to_owned()], 0));
    let unknown = "local L = { \"typo\", \"good\" }\ntable.sort(L)\nfact[L[i]] = 1\n";
    assert_eq!(cited(unknown), (vec!["typo".to_owned()], 0));
    let key = "local L = { [\"cle\"] = \"typo\" }\ntable.sort(L)\nfact[L[\"cle\"]] = 1\n";
    assert_eq!(cited(key), (vec!["typo".to_owned()], 0));
}

#[test]
fn a_field_of_the_same_name_is_not_the_table() {
    for change in ["other.L[1] = n", "table.insert(other.L, n)", "table.sort(other.L)", "rawset(other.L, 1, n)"] {
        let logic = format!("local L = {{ \"typo\" }}\n{change}\nfact[L[1]] = 1\n");
        assert_eq!(cited(&logic), (vec!["typo".to_owned()], 0), "{logic}");
    }
}
