//! What pleamar (language 0.17) and Luau allow to write is read by the rules. Every `.plm` scene
//! whose reading is under test, put in `scene S { … }` with the files and the declarations it names, was accepted by
//! `pleamar --check` (0.9.0-exp.12). Lines that only declare a name (`thing = 1`, `let nb = 1`) stand for their
//! own pattern.

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::Finding;
use pleamar_lint::model::rules::{ActiveRule, Context, active_rules, check_file, check_together, vocabulary};
use pleamar_lint::model::scope::{Sought, declared_names};
use pleamar_lint::model::source::Source;
use std::collections::BTreeSet;

const STARTER: &str = include_str!("../src/model/starter.toml");

fn rules(settings: &str) -> (Configuration, Vec<ActiveRule>) {
    let configuration = Configuration::parse(settings).unwrap();
    let active = active_rules(&configuration);
    (configuration, active)
}

fn found(settings: &str, path: &str, text: &str) -> Vec<(usize, String)> {
    let (configuration, active) = rules(settings);
    let context = Context { known_rules: &configuration.names(), references: &[] };
    let mut findings = check_file(path, text, &active, context);
    findings.sort();
    findings.into_iter().map(|finding| (finding.line, finding.message)).collect()
}

fn together(settings: &str, name: &str, files: &[(&str, &str)]) -> Vec<Finding> {
    let (configuration, active) = rules(settings);
    let rule = active.iter().find(|rule| rule.name() == name).unwrap();
    let sources: Vec<Source<'_>> = files.iter().map(|&(path, text)| Source { path, text }).collect();
    check_together(rule, &sources, &configuration.names())
}

fn lines(findings: &[(usize, String)]) -> Vec<usize> {
    findings.iter().map(|(line, _)| *line).collect()
}

const LITERAL: &str = "[rules.literal-outside-let]\nfiles = ['*.plm']\noptions = { allowed = ['0', '0.5'] }\n";

#[test]
fn units_and_leading_dots_are_numbers() {
    let text = "box { at: 10px, .7; size: .5, 0px; rotate: 180deg; color: #ff0000 }\ngesture nod asked { 2s { } }\nrepeat i in 0..0 { box { at: i, 0; size: .5, .5 } }\n";
    assert_eq!(
        found(LITERAL, "a.plm", text),
        [(1, "number outside let: 10px .7 180deg: give it a name with `let`, and write the name here".to_owned())]
    );
}

#[test]
fn names_of_any_alphabet_are_read_whole() {
    let naming = "[rules.naming]\nkind = 'name-style'\nfiles = ['*.plm']\noptions = { declaration = '^\\s*let\\s+([\\p{L}_][\\p{L}\\p{N}_]*)', style = 'camelCase', comment = '//', message = 'name' }\n";
    assert_eq!(found(naming, "a.plm", "let été = 1\nlet größeMax = 2\nlet 大 = 3\n"), []);
    assert_eq!(found(naming, "a.plm", "let été_max = 1\n"), [(1, "name: `été_max` (proposed `étéMax`)".to_owned())]);
    let renamed = declared_names("a.plm", "let été = 1\n", &BTreeSet::from([1]));
    assert_eq!(renamed, BTreeSet::from(["été".to_owned()]));
    let mut sought = Sought::default();
    sought.add("a.plm", "let été = 1\n", &BTreeSet::from([1]));
    assert!(sought.concerns("b.plm", "x: été\n"));
    assert!(!sought.concerns("b.plm", "x: t\n"));
    let block = |name: &str| {
        format!("let {name} = 4\nbox {{\n    at: 0, {name}\n    size: 1, {name}\n    color: #ff0000\n}}\n")
    };
    let similar = "[rules.similar-code]\nfiles = ['*.plm']\noptions = { minimum_lines = 4, minimum_tokens = 10, comment = '//' }\n";
    let files = [("a.plm", block("été")), ("b.plm", block("größe"))];
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (*path, text.as_str())).collect();
    assert_eq!(together(similar, "similar-code", &files).len(), 2);
}

#[test]
fn every_statement_that_gives_a_name_makes_its_readers_checked() {
    for keyword in ["pose", "image", "figure", "font", "shader", "gesture", "posture", "pages"] {
        let text = format!("{keyword} thing = 1\n");
        let names = declared_names("a.plm", &text, &BTreeSet::from([1]));
        assert_eq!(names, BTreeSet::from(["thing".to_owned()]), "{keyword}");
    }
    // The name a service is read by: the one after `as`, or its own.
    for (header, name) in [("clock", "clock"), ("network as net", "net"), ("clock.seconds as tick", "tick")] {
        let text = format!("service {header} {{ online: bool }}\n");
        let names = declared_names("a.plm", &text, &BTreeSet::from([1]));
        assert_eq!(names, BTreeSet::from([name.to_owned()]), "{header}");
    }
}

#[test]
fn a_luau_block_comment_is_read_line_by_line() {
    let text = "--[[\nDer Knopf ist nicht hier und das\n]]\nlocal text = [[\nund das ist nicht]]\n--[==[ Die Liste ist nicht leer ]==]\n";
    assert_eq!(lines(&found(STARTER, "a.luau", text)), [2, 6]);
}

#[test]
fn code_after_a_luau_block_comment_is_not_a_comment() {
    let text = "f(--[[ note ]] der, ist)\nf(--[[ note ]] [[der\nist nicht]], 1) -- der Knopf ist hier\nlocal a = 1 --[[ one ]] + 2 -- der Knopf ist hier\n";
    assert_eq!(lines(&found(STARTER, "a.luau", text)), [3, 4]);
}

#[test]
fn the_starting_configuration_sees_functions_held_by_a_name() {
    let text = "local M = {}\n\nM.one = function() end\n\nlocal two = function() end\n\nconst three = function() end\n";
    assert_eq!(lines(&found(STARTER, "a.luau", text)), [3, 5, 7]);
    let files = [("a.luau", "local two = function() end\n"), ("b.luau", "local function two() end\n")];
    assert_eq!(together(STARTER, "duplicate-function", &files).len(), 2);
}

#[test]
fn luau_const_is_read_like_local() {
    let events = "[rules.unsent-event]\nfiles = ['*.plm', '*.luau']\n";
    let scene = ("menu.plm", "event go\n");
    let faulty = |word: &str| format!("{word} X = \"go\"\non(X, function() end)\n");
    for word in ["local", "const"] {
        let logic = faulty(word);
        let findings = together(events, "unsent-event", &[scene, ("menu.luau", &logic)]);
        assert_eq!(findings.len(), 1, "{word}: {findings:?}");
    }
    let global = "[rules.luau-global]\nfiles = ['*.luau']\n";
    assert_eq!(found(global, "a.luau", "const a, b = 1, 2\nconst function run() end\na = 3\n"), []);
    let length = "[rules.function-length]\nfiles = ['*.luau']\noptions = { max_lines = 2 }\n";
    let body = |word: &str| format!("{word} function run()\n    a()\n    b()\n    c()\nend\n");
    assert_eq!(found(length, "a.luau", &body("const")).len(), found(length, "a.luau", &body("local")).len());
    let copies = [("a.luau", "const function run() end\n"), ("b.luau", "local function run() end\n")];
    assert_eq!(together(STARTER, "duplicate-function", &copies).len(), 2);
}

#[test]
fn a_comment_token_between_quotes_is_not_a_comment() {
    let settings = |comment: &str| {
        format!(
            "[rules.forbidden-pattern]\nfiles = ['*']\noptions = {{ pattern = 'bad\\(', comment = '{comment}', message = 'bad' }}\n"
        )
    };
    for text in ["local s = '--' .. bad()\n", "local s = `--` .. bad()\n", "local s = 'a\\'--' .. bad()\n"] {
        assert_eq!(found(&settings("--"), "a.luau", text).len(), 1, "{text}");
    }
    for text in ["echo '#' \"$(bad()\"\n", "echo 'a\\' '#' bad()\n", "echo `echo \\#` '#' bad()\n"] {
        assert_eq!(found(&settings("#"), "a.sh", text).len(), 1, "{text}");
    }
    assert_eq!(found(&settings("#"), "a.sh", "echo \"it's\" # bad()\n"), []);
    assert_eq!(found(&settings("//"), "a.plm", "let x = 1 // it's bad()\n"), []);
}

const CAPTURED: &str = "[rules.captured-name]\nfiles = ['*.plm']\n";

/// Findings when `C` declares `name` too, and calls a component that writes `read`.
fn captured(read: &str, name: &str) -> usize {
    let text =
        format!("component Read() {{ {read} }}\ncomponent C() {{ let {name} = 1; Read() }}\nprop {name} = 2\nC()\n");
    together(CAPTURED, "captured-name", &[("a.plm", &text)]).len()
}

#[test]
fn a_mix_of_numbers_is_a_number() {
    let text =
        "component Row() { box { from: t, 0 } }\ncomponent C() { let t = mix(1, 9, 0.5); Row() }\nC()\nlet t = 2\n";
    assert_eq!(together(CAPTURED, "captured-name", &[("a.plm", text)]).len(), 1);
}

#[test]
fn words_of_the_language_and_declared_names_are_not_reads() {
    assert_eq!(captured("zone box z { from: 0, 0; size: 5, 5; role: button }", "button"), 0);
    assert_eq!(captured("image pic { at: 0, 0; size: 5, 5; fit: cover }", "cover"), 0);
    assert_eq!(captured("gesture nod asked { 0s { } }", "nod"), 0);
    assert_eq!(captured("gesture nod asked { 0s { } }", "asked"), 0);
    assert_eq!(captured("posture sit while true { 0s { } }", "sit"), 0);
    assert_eq!(captured("layer face { nod while true }", "face"), 0);
    assert_eq!(captured("terminal t { at: 0, 0; size: 90, 90 }", "t"), 0);
    assert_eq!(captured("window w.0 { at: 0, 0; size: 50, 50 }", "w"), 0);
    // `bold` is no word of the language: the engine reads the property of that name.
    assert_eq!(captured("text \"a\" { weight: bold }", "bold"), 1);
}

#[test]
fn values_that_are_words_are_not_reads() {
    let grammar = include_str!("fixtures/grammar-0.17.txt");
    for (category, before, after) in [
        ("text.align", "text \"a\" { align: ", " }"),
        ("layout.align", "row { align: ", " }"),
        ("group.mode", "group { mode: ", "; box { size: 5, 5 } }"),
        ("image.fit", "image pic { size: 5, 5; fit: ", " }"),
        ("particles.shape", "particles { count: 3; shape: ", " }"),
        ("role", "zone box z { size: 5, 5; role: ", " }"),
        ("agent", "box { size: 5, 5; agent: ", " }"),
        ("cursors", "zone box z { size: 5, 5; cursor: ", " }"),
    ] {
        let words = grammar.lines().find_map(|line| line.strip_prefix(category)?.strip_prefix(": "));
        for word in words.unwrap().split_whitespace() {
            assert_eq!(captured(&format!("{before}{word}{after}"), word), 0, "{category}: {word}");
        }
    }
}

#[test]
fn words_of_the_scene_language_stay_apart() {
    let similar = "[rules.similar-code]\nfiles = ['*.plm']\noptions = { minimum_lines = 5, minimum_tokens = 8, comment = '//' }\n";
    let shape = |word: &str, size: &str| {
        format!("{word} {{\n    at: 5, 5\n    color: #ff0000\n    opacity: 0.5\n    rotate: 0\n    {size}\n}}\n")
    };
    let layout =
        |word: &str| format!("{word} {{\n    gap: 1\n    box {{ size: 2, 2 }}\n    box {{ size: 3, 3 }}\n}}\n");
    let value = |word: &str| format!("{word} a = 1\nbox {{\n    at: 0, 0\n    size: a, a\n}}\n");
    for (one, other) in [
        (shape("box", "size: 4, 4"), shape("ellipse", "radius: 4")),
        (layout("row"), layout("column")),
        (value("fact"), value("prop")),
    ] {
        assert_eq!(together(similar, "similar-code", &[("a.plm", &one), ("b.plm", &other)]).len(), 0, "{one}{other}");
    }
}

#[test]
fn a_figure_in_a_body_has_no_opacity_either() {
    let settings = "[rules.body-shape-property]\nfiles = ['*.plm']\n";
    let text = "body {\n    color: #ff0000\n    figure hat { at: 50, 50; opacity: 0.1 }\n    figure hat.brim { show: 0 }\n}\nfigure hat { at: 5, 5; opacity: 0.5 }\nfigure hat = file \"pieces/hat.svg\"\n";
    assert_eq!(lines(&found(settings, "a.plm", text)), [3]);
}

#[test]
fn abbreviations_of_the_program_are_english_only() {
    let settings =
        "[rules.abbreviation]\nfiles = ['*.plm']\noptions = { declaration = '^let\\s+(\\w+)', message = 'short' }\n";
    // Short names still, but no longer read as words to write whole.
    let short = [(1, "short: `nb`".to_owned()), (2, "short: `pg`".to_owned())];
    assert_eq!(found(settings, "a.plm", "let nb = 1\nlet pg = 2\n"), short);
}

/// The categories of `pleamar --grammar` whose words the rules must know.
const CATEGORIES: &[&str] = &[
    "statements",
    "functions",
    "text_functions",
    "triggers",
    "effects",
    "curves",
    "frame",
    "classes",
    "field_types",
    "fact_types",
    "model",
    "path",
    "parameter_types",
    "cursors",
    "units",
];

/// The categories whose words no rule can mistake for a name of the project, each with why.
const OTHER: &[(&str, &str)] = &[
    ("language", "the version, not a word"),
    ("library", "the statements a library may hold, all in `statements` or in the lists by hand"),
    ("documented", "the statements again, as the documentation lists them"),
    ("mounts", "a word of `mount` only"),
    ("check_options", "options of the command line"),
    ("properties", "always written before a colon: the name of a field, never a read"),
    ("services", "written after `service` only; read as the name the scene gives it"),
    ("springs", "names of springs that a scene may declare again: they are names, not words"),
    ("surface", "values of a property of `surface`, which reads no name of a component"),
    ("agent", "words of `agent:`, checked by `values_that_are_words_are_not_reads`"),
    ("role", "words of `role:`, checked by `values_that_are_words_are_not_reads`"),
    ("text", "words of `align:`, checked by `values_that_are_words_are_not_reads`"),
    ("layout", "words of `align:`, checked by `values_that_are_words_are_not_reads`"),
    ("group", "words of `mode:`, checked by `values_that_are_words_are_not_reads`"),
    ("image", "words of `fit:`, checked by `values_that_are_words_are_not_reads`"),
    ("particles", "words of `shape:`, checked by `values_that_are_words_are_not_reads`"),
];

/// Words of the grammar that no list holds, each with why.
const ABSENT: &[(&str, &str)] = &[("%", "a mark, not a word")];

#[test]
fn every_word_of_the_grammar_is_known_or_has_a_reason() {
    let grammar = include_str!("fixtures/grammar-0.17.txt");
    assert!(grammar.starts_with("language: 0.17\n"), "a new grammar: review the lists, then this test");
    let known = vocabulary();
    let missing: BTreeSet<&str> = grammar
        .lines()
        .filter_map(|line| line.split_once(": "))
        .filter(|(category, _)| CATEGORIES.contains(category))
        .flat_map(|(_, words)| words.split_whitespace())
        .filter(|word| !known.contains(word) && !ABSENT.iter().any(|(absent, _)| absent == word))
        .collect();
    assert!(missing.is_empty(), "words of the grammar no list holds: {missing:?}");
    let unexplained: Vec<&str> = grammar
        .lines()
        .filter_map(|line| line.split_once(": "))
        .map(|(category, _)| category)
        .filter(|category| !CATEGORIES.contains(category))
        .filter(|category| {
            let family = category.split('.').next().unwrap_or(category);
            !OTHER.iter().any(|(other, _)| *other == family)
        })
        .collect();
    assert!(unexplained.is_empty(), "categories of the grammar with no reason to be left out: {unexplained:?}");
}

#[test]
fn an_english_preposition_makes_a_comment_english() {
    assert_eq!(found(STARTER, "a.plm", "//  fog: faint bands sliding across\n"), []);
}
