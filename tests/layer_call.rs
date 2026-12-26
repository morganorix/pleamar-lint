//! `layer-call`: a call that goes up the folders, against the order that most calls follow; the
//! order is deduced from the calls, never declared.

mod common;

#[path = "common/repository.rs"]
mod repository;

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::Finding;
use pleamar_lint::model::rules::{active_rules, check_together};
use pleamar_lint::model::source::Source;
use repository::Project;

/// A file that declares one component: its path, its name and what it calls.
type Piece<'text> = (&'text str, &'text str, &'text [&'text str]);

/// The file of a component: call `i` is on line `3 + i`.
fn library(name: &str, calls: &[&str]) -> String {
    let calls: String = calls.iter().flat_map(|call| ["        ", call, "()\n"]).collect();
    format!("library L{name} {{\n    component {name}() {{\n{calls}    }}\n}}\n")
}

/// The files of `pieces`, and a scene that imports all of them.
fn files(pieces: &[Piece<'_>]) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> =
        pieces.iter().map(|(path, name, calls)| ((*path).to_owned(), library(name, calls))).collect();
    let imports: String = pieces.iter().flat_map(|(path, ..)| ["import \"", path, "\"\n"]).collect();
    files.push(("s.plm".to_owned(), format!("{imports}scene S {{\n}}\n")));
    files
}

fn check(files: &[(String, String)]) -> Vec<Finding> {
    let text = "[rules.layer-call]\nfiles = [\"**/*.plm\"]\n";
    let rules = active_rules(&Configuration::parse(text).unwrap());
    let rule = rules.first().unwrap();
    let sources: Vec<Source<'_>> = files.iter().map(|(path, text)| Source { path, text }).collect();
    let mut findings = check_together(rule, &sources, &[rule.name()]);
    findings.sort();
    findings
}

fn found(pieces: &[Piece<'_>]) -> Vec<Finding> {
    check(&files(pieces))
}

fn places(findings: &[Finding]) -> Vec<(&str, usize, bool)> {
    findings.iter().map(|one| (one.path.as_str(), one.line, one.doubt)).collect()
}

/// `v/high/a` calls four pieces of `v/low` (four links down), then what `more` adds.
fn downward<'text>(more: &[Piece<'text>]) -> Vec<Piece<'text>> {
    let mut pieces: Vec<Piece<'text>> = vec![
        ("v/high/a.plm", "A", &["B", "C", "D", "E"]),
        ("v/low/b.plm", "B", &[]),
        ("v/low/c.plm", "C", &[]),
        ("v/low/d.plm", "D", &[]),
        ("v/low/e.plm", "E", &[]),
    ];
    pieces.extend_from_slice(more);
    pieces
}

#[test]
fn call_against_a_clear_order_is_a_fault_at_its_line_with_both_counts() {
    let findings = found(&downward(&[("v/low/f.plm", "F", &["G"]), ("v/high/g.plm", "G", &[])]));
    assert_eq!(places(&findings), [("v/low/f.plm", 3, false)], "{findings:?}");
    let message = &findings[0].message;
    assert!(message.contains("`v/low`") && message.contains("`v/high`"), "{message}");
    assert!(message.contains("1 link ") && message.contains("4 "), "{message}");
}

#[test]
fn every_call_backwards_is_a_fault_and_a_repeated_call_is_one_link() {
    let findings = found(&downward(&[("v/low/f.plm", "F", &["G", "G"]), ("v/high/g.plm", "G", &[])]));
    assert_eq!(places(&findings), [("v/low/f.plm", 3, false), ("v/low/f.plm", 4, false)], "{findings:?}");
    assert!(findings[0].message.contains("1 link "), "{findings:?}");
}

#[test]
fn more_than_one_link_in_five_backwards_is_one_doubt_on_the_rarest_direction() {
    // Three links down, one up.
    let findings = found(&[
        ("v/high/a.plm", "A", &["B", "C", "D"]),
        ("v/low/b.plm", "B", &[]),
        ("v/low/c.plm", "C", &[]),
        ("v/low/d.plm", "D", &[]),
        ("v/low/f.plm", "F", &["G"]),
        ("v/high/g.plm", "G", &[]),
    ]);
    assert_eq!(places(&findings), [("v/low/f.plm", 3, true)], "{findings:?}");
    let message = &findings[0].message;
    assert!(message.contains("1 link ") && message.contains("3 links"), "{message}");
}

#[test]
fn equal_directions_are_one_doubt_on_the_first_call_by_path() {
    let findings = found(&[
        ("v/one/a.plm", "A", &["B"]),
        ("v/two/b.plm", "B", &[]),
        ("v/two/c.plm", "C", &["D"]),
        ("v/one/d.plm", "D", &[]),
    ]);
    assert_eq!(places(&findings), [("v/one/a.plm", 3, true)], "{findings:?}");
}

#[test]
fn what_is_not_between_two_stages_or_not_sure_is_not_counted() {
    // Each of these would be a second link up, and make the pair shared.
    let not_counted: [&[Piece<'_>]; 4] = [
        &[("v/x.plm", "X", &["B"]), ("v/low/f.plm", "F", &["X"])],
        &[("v/low/tests/f.plm", "F", &["G"]), ("v/high/g.plm", "G", &[])],
        &[("v/low/f.plm", "F", &["Missing"])],
        &[("v/low/f.plm", "F", &["G"]), ("v/high/g.plm", "G", &[]), ("v/high/h.plm", "G", &[])],
    ];
    for more in not_counted {
        let findings = found(&downward(more));
        assert!(findings.is_empty(), "{more:?}: {findings:?}");
    }
    let mut generated = files(&downward(&[("v/low/f.plm", "F", &["G"]), ("v/high/g.plm", "G", &[])]));
    for (path, text) in &mut generated {
        if path == "v/low/f.plm" {
            *text = format!("// Generated by a script, do not edit.\n{text}");
        }
    }
    let findings = check(&generated);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn loop_of_three_stages_is_told_once_on_its_weakest_link() {
    let findings = found(&[
        ("v/a/a.plm", "A", &["B"]),
        ("v/b/b.plm", "B", &["C"]),
        ("v/a/a2.plm", "A2", &["B"]),
        ("v/b/b2.plm", "B2", &["C"]),
        ("v/c/c.plm", "C", &["T"]),
        ("v/a/t.plm", "T", &[]),
    ]);
    assert_eq!(places(&findings), [("v/c/c.plm", 3, true)], "{findings:?}");
    assert!(findings[0].message.contains("`v/c` → `v/a` → `v/b` → `v/c`"), "{findings:?}");
}

#[test]
fn two_loops_that_share_their_weakest_link_are_both_told() {
    let pieces: [Piece<'_>; 10] = [
        ("v/a/a.plm", "A", &["B"]),
        ("v/b/b1.plm", "B", &["C"]),
        ("v/b/b2.plm", "B2", &["C"]),
        ("v/b/b3.plm", "B3", &["D"]),
        ("v/b/b4.plm", "B4", &["D"]),
        ("v/c/c.plm", "C", &["T"]),
        ("v/c/c2.plm", "C2", &["T"]),
        ("v/d/d.plm", "D", &["T", "U"]),
        ("v/a/t.plm", "T", &[]),
        ("v/a/u.plm", "U", &[]),
    ];
    let findings = found(&pieces);
    assert_eq!(places(&findings), [("v/a/a.plm", 3, true), ("v/a/a.plm", 3, true)], "{findings:?}");
    let messages: Vec<&str> = findings.iter().map(|one| one.message.as_str()).collect();
    assert!(messages[0].contains("`v/a` → `v/b` → `v/c` → `v/a`"), "{messages:?}");
    assert!(messages[1].contains("`v/a` → `v/b` → `v/d` → `v/a`"), "{messages:?}");
    let text = structure(&files(&pieces), "layers-two-loops", false);
    assert!(text.contains("loop: a → b → c → a") && text.contains("loop: a → b → d → a"), "{text}");
    assert!(text.contains("v/: a < c, d < b"), "{text}");
}

#[test]
fn a_loop_that_a_shorter_call_cuts_across_is_not_told_apart() {
    let findings = found(&[
        ("v/l/l1.plm", "L", &["B", "C"]),
        ("v/l/l2.plm", "L2", &["B", "C"]),
        ("v/b/b1.plm", "B", &["C"]),
        ("v/b/b2.plm", "B2", &["C"]),
        ("v/c/c1.plm", "C", &["T"]),
        ("v/c/c2.plm", "C2", &["T"]),
        ("v/u/t.plm", "T", &[]),
        ("v/u/u.plm", "U", &["L"]),
    ]);
    let messages: Vec<&str> =
        findings.iter().filter(|one| one.path == "v/u/u.plm").map(|one| one.message.as_str()).collect();
    assert_eq!(messages.len(), 1, "{findings:?}");
    assert!(messages[0].contains("`v/u` → `v/l` → `v/c` → `v/u`"), "{messages:?}");
}

#[test]
fn a_call_by_mount_does_not_count() {
    let mut mounted = files(&downward(&[("v/high/g.plm", "G", &[])]));
    mounted.push((
        "v/low/f.plm".to_owned(),
        "library LF {\n    component F() {\n        mount G from \"v/high/g.plm\"\n    }\n}\n".to_owned(),
    ));
    let findings = check(&mounted);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn skipped_stage_is_one_doubt_unless_what_is_called_is_a_tool() {
    let pieces: [Piece<'_>; 5] = [
        ("v/a/a.plm", "A", &["B", "C", "C2"]),
        ("v/b/b.plm", "B", &["C"]),
        ("v/c/c.plm", "C", &[]),
        ("v/c/c2.plm", "C2", &[]),
        ("v/a/z.plm", "Z", &[]),
    ];
    let findings = found(&pieces);
    assert_eq!(places(&findings), [("v/a/a.plm", 4, true)], "{findings:?}");
    let message = &findings[0].message;
    assert!(["`v/a`", "`v/b`", "`v/c`"].iter().all(|stage| message.contains(stage)), "{message}");
    // Two stages besides `v/a` call `v/c`: it is a tool.
    let mut with_tool = pieces.to_vec();
    with_tool.push(("v/d/d.plm", "D", &["C"]));
    let findings = found(&with_tool);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn project_without_two_stages_that_call_each_other_is_silent() {
    let findings = found(&[("v/a/a.plm", "A", &["B"]), ("v/a/b.plm", "B", &[]), ("v/c/c.plm", "C", &[])]);
    assert!(findings.is_empty(), "{findings:?}");
}

/// Ranks of two stages, each of which calls both of the next rank: the ways from the first rank to
/// the last double at each one. With `is_closed`, the last rank calls the first.
fn ladder(is_closed: bool) -> Vec<(String, String)> {
    const RANKS: usize = 24;
    let mut files = Vec::new();
    let mut imports = String::new();
    for rank in 0..RANKS {
        for side in ["a", "b"] {
            let mut calls: Vec<String> = Vec::new();
            if rank + 1 < RANKS {
                calls.extend([format!("C{}a", rank + 1), format!("C{}b", rank + 1)]);
            } else if is_closed && side == "a" {
                calls.push("C0a".to_owned());
            }
            let calls: Vec<&str> = calls.iter().map(String::as_str).collect();
            let path = format!("v/r{rank:02}{side}/x.plm");
            files.push((path.clone(), library(&format!("C{rank}{side}"), &calls)));
            imports.extend(["import \"", &path, "\"\n"]);
        }
    }
    files.push(("s.plm".to_owned(), format!("{imports}scene S {{\n}}\n")));
    files
}

#[test]
fn many_ways_between_two_stages_cost_little_with_or_without_a_loop() {
    let started = std::time::Instant::now();
    let looped = check(&ladder(true));
    assert!(looped.iter().any(|one| one.message.contains("`v/r23a` → `v/r00a`")), "{looped:?}");
    let straight = check(&ladder(false));
    assert!(straight.is_empty(), "{straight:?}");
    let spent = started.elapsed();
    assert!(spent < std::time::Duration::new(1, 0), "{spent:?}");
}

fn structure(files: &[(String, String)], name: &str, json: bool) -> String {
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let project = Project::new(name, &files);
    let mut arguments = vec!["--structure"];
    if json {
        arguments.extend(["--format", "json"]);
    }
    let (code, output) = project.run(&arguments);
    assert_eq!(code, 0, "{output}");
    output
}

#[test]
fn structure_tells_the_order_the_shared_pairs_and_the_loops() {
    let files = files(&[
        ("v/a/a.plm", "A", &["B"]),
        ("v/b/b.plm", "B", &["C"]),
        ("v/c/c.plm", "C", &[]),
        ("v/d/d.plm", "D", &["B", "E"]),
        ("v/e/e.plm", "E", &["F"]),
        ("v/d/f.plm", "F", &[]),
    ]);
    let text = structure(&files, "layers-order", false);
    assert!(text.contains("v/: c, e < b < a, d"), "{text}");
    assert!(text.contains("shared: `e` and `d` call each other (links: 1 and 1)"), "{text}");
    let json = structure(&files, "layers-order-json", true);
    assert!(json.contains("\"layers\":[{\"folder\":\"v\",\"order\":[[\"v/c\""), "{json}");
    assert!(json.contains("\"shared\":[{\"from\":\"v/e\",\"to\":\"v/d\",\"links\":1,\"back\":1}]"), "{json}");
    assert!(json.contains("\"loops\":[]"), "{json}");
    let none = structure(&[("s.plm".to_owned(), "scene S {}\n".to_owned())], "layers-none", false);
    assert!(none.contains("layers: none"), "{none}");
    let looped = structure(
        &self::files(&[
            ("v/a/a.plm", "A", &["B"]),
            ("v/b/b.plm", "B", &["C"]),
            ("v/c/c.plm", "C", &["T"]),
            ("v/a/t.plm", "T", &[]),
        ]),
        "layers-loop",
        false,
    );
    assert!(looped.contains("loop: "), "{looped}");
    let looped = structure(
        &self::files(&[
            ("v/a/a.plm", "A", &["B"]),
            ("v/b/b.plm", "B", &["C"]),
            ("v/c/c.plm", "C", &["T"]),
            ("v/a/t.plm", "T", &[]),
        ]),
        "layers-loop-json",
        true,
    );
    assert!(looped.contains("\"loops\":[[\"v/"), "{looped}");
}
