//! `layer-call` with the order of the folders written in its options: it then decides alone.

mod common;

#[path = "common/repository.rs"]
mod repository;

use repository::Project;

/// A file that declares one component: its path, its name and what it calls.
type Piece<'text> = (&'text str, &'text str, &'text [&'text str]);

const CONFIG: &str = ".pleamar-lint/config.toml";

const RULE: &str = "[rules.layer-call]\nfiles = [\"**/*.plm\"]\n";

/// The file of a component: call `i` is on line `3 + i`.
fn library(name: &str, calls: &[&str]) -> String {
    let calls: String = calls.iter().flat_map(|call| ["        ", call, "()\n"]).collect();
    format!("library L{name} {{\n    component {name}() {{\n{calls}    }}\n}}\n")
}

/// The rule, and one order: `folder`, and `stages` as written in TOML.
fn ordered(folder: &str, stages: &str) -> String {
    format!("{RULE}\n[[rules.layer-call.options.orders]]\nfolder = \"{folder}\"\nstages = {stages}\n")
}

fn project(name: &str, configuration: &str, pieces: &[Piece<'_>]) -> Project {
    let mut files: Vec<(String, String)> =
        pieces.iter().map(|(path, name, calls)| ((*path).to_owned(), library(name, calls))).collect();
    let imports: String = pieces.iter().flat_map(|(path, ..)| ["import \"", path, "\"\n"]).collect();
    files.push(("s.plm".to_owned(), format!("{imports}scene S {{\n}}\n")));
    files.push((CONFIG.to_owned(), configuration.to_owned()));
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    Project::new(name, &files)
}

fn check(project: &Project) -> (i32, String) {
    project.run(&["--all", "--each"])
}

/// The lines of the findings: without the summary.
fn told(output: &str) -> Vec<&str> {
    let found = output.lines().filter(|line| line.contains(": layer-call: "));
    found.map(|line| line.strip_prefix("to verify (medium): ").unwrap_or(line)).collect()
}

const HIGH_LOW: &str = "[\"low\", \"high\"]";

/// `v/low/f` calls `v/high/g` on line 3, and nine pieces of `v/low` call `v/high`: nine calls go up.
fn nine_up_one_down() -> Vec<Piece<'static>> {
    let mut pieces: Vec<Piece<'static>> = vec![("v/high/a.plm", "A", &["B"]), ("v/low/b.plm", "B", &[])];
    pieces.push(("v/high/g.plm", "G", &[]));
    for (path, name) in [
        ("v/low/u1.plm", "U1"),
        ("v/low/u2.plm", "U2"),
        ("v/low/u3.plm", "U3"),
        ("v/low/u4.plm", "U4"),
        ("v/low/u5.plm", "U5"),
        ("v/low/u6.plm", "U6"),
        ("v/low/u7.plm", "U7"),
        ("v/low/u8.plm", "U8"),
        ("v/low/u9.plm", "U9"),
    ] {
        pieces.push((path, name, &["G"]));
    }
    pieces
}

#[test]
fn every_call_up_is_a_fault_whatever_the_counts() {
    let found = project("order-nine", &ordered("v", HIGH_LOW), &nine_up_one_down());
    let (code, output) = check(&found);
    assert_eq!(code, 1, "{output}");
    assert_eq!(told(&output).len(), 9, "{output}");
    assert!(told(&output)[0].starts_with("v/low/u1.plm:3: "), "{output}");
    let message = told(&output)[0];
    assert!(
        message.contains("`v/low`") && message.contains("`v/high`") && message.contains("written order"),
        "{output}"
    );
    // A single call up, nine down.
    let found = project("order-one", &ordered("v", "[\"high\", \"low\"]"), &nine_up_one_down());
    let (code, output) = check(&found);
    assert_eq!(code, 1, "{output}");
    assert_eq!(told(&output).len(), 1, "{output}");
    assert!(told(&output)[0].starts_with("v/high/a.plm:3: "), "{output}");
}

#[test]
fn a_call_down_is_allowed_even_over_a_rank() {
    let found = project(
        "order-down",
        &ordered("v", "[\"c\", \"b\", \"a\"]"),
        &[("v/a/a.plm", "A", &["C"]), ("v/b/b.plm", "B", &["C"]), ("v/c/c.plm", "C", &[])],
    );
    let (code, output) = check(&found);
    assert_eq!(code, 0, "{output}");
    assert!(told(&output).is_empty(), "{output}");
}

#[test]
fn calls_between_two_stages_of_one_rank_are_faults_on_each_line() {
    let found = project(
        "order-same",
        &ordered("v", "[\"low\", [\"a\", \"b\"]]"),
        &[
            ("v/a/a.plm", "A", &["B"]),
            ("v/a/a2.plm", "A2", &["B"]),
            ("v/b/b.plm", "B", &["L"]),
            ("v/b/b2.plm", "B2", &["A"]),
            ("v/low/l.plm", "L", &[]),
        ],
    );
    let (code, output) = check(&found);
    assert_eq!(code, 1, "{output}");
    assert_eq!(told(&output).len(), 3, "{output}");
    assert!(told(&output)[0].starts_with("v/a/a.plm:3: "), "{output}");
    assert!(told(&output)[0].contains("same rank"), "{output}");
}

#[test]
fn a_stage_left_out_of_the_order_is_one_fault_of_the_configuration_and_nothing_else_is_said_of_its_calls() {
    let found = project(
        "order-unplaced",
        &ordered("v", "[\"low\", \"high\"]"),
        &[
            ("v/low/b.plm", "B", &["N"]),
            ("v/new/n.plm", "N", &["A"]),
            ("v/new/n2.plm", "N2", &["B"]),
            ("v/high/a.plm", "A", &["B"]),
        ],
    );
    let (code, output) = check(&found);
    assert_eq!(code, 1, "{output}");
    assert_eq!(told(&output).len(), 1, "{output}");
    // On the line of the folder: no line names the stage.
    assert!(told(&output)[0].starts_with(".pleamar-lint/config.toml:5: "), "{output}");
    assert!(told(&output)[0].contains("`v/new`") && told(&output)[0].contains("`stages`"), "{output}");
    assert!(told(&output)[0].contains("`v/low/b.plm:3`"), "{output}");
}

#[test]
fn neither_an_exception_nor_the_baseline_silences_a_stage_left_out_of_the_order() {
    let found = project("order-unplaced-allow", &ordered("v", HIGH_LOW), &[("v/low/b.plm", "B", &["N"])]);
    found.write("v/new/n.plm", &library("N", &[]));
    found.write(
        "v/low/b.plm",
        "library LB {\n    component B() {\n        // pleamar-lint: allow layer-call -- on purpose\n        N()\n    }\n}\n",
    );
    found.write("s.plm", "import \"v/new/n.plm\"\nimport \"v/low/b.plm\"\nscene S {\n}\n");
    found.commit();
    let is_told = |arguments: &[&str]| {
        let (code, output) = found.run(arguments);
        assert_eq!(code, 1, "{output}");
        assert!(output.contains("config.toml:5: ") && output.contains("`v/new` has no place"), "{output}");
    };
    is_told(&["--all"]);
    found.run(&["--write-baseline"]);
    is_told(&["--all"]);
    // Targeted: nothing has changed since, the run of what failed still tells it.
    let (code, output) = found.run_with(&[("LINT_FAILURES", std::path::Path::new("1"))], &[]);
    assert_eq!(code, 1, "{output}");
    assert!(output.contains("`v/new` has no place"), "{output}");
    // Targeted by one file changed.
    found.write("v/new/n.plm", &(library("N", &[]) + "\n// more\n"));
    is_told(&[]);
}

#[test]
fn a_loop_and_a_skip_are_answered_by_the_written_order() {
    let found = project(
        "order-loop",
        &ordered("v", "[\"c\", \"b\", \"a\"]"),
        &[("v/a/a.plm", "A", &["B"]), ("v/b/b.plm", "B", &["C"]), ("v/c/c.plm", "C", &["T"]), ("v/a/t.plm", "T", &[])],
    );
    let (code, output) = check(&found);
    assert_eq!(code, 1, "{output}");
    assert_eq!(told(&output).len(), 1, "{output}");
    assert!(told(&output)[0].starts_with("v/c/c.plm:3: "), "{output}");
    assert!(!output.contains("circle") && !output.contains("should this go through"), "{output}");
}

#[test]
fn an_allow_comment_allows_a_call_up() {
    let found = project("order-allow", &ordered("v", HIGH_LOW), &[("v/low/b.plm", "B", &[])]);
    found.write("v/high/g.plm", &library("G", &[]));
    found.write(
        "v/low/f.plm",
        "library LF {\n    component F() {\n        // pleamar-lint: allow layer-call -- on purpose\n        G()\n    }\n}\n",
    );
    found.write("s.plm", "import \"v/high/g.plm\"\nimport \"v/low/f.plm\"\nscene S {\n}\n");
    found.commit();
    let (code, output) = check(&found);
    assert_eq!(code, 0, "{output}");
}

#[test]
fn the_root_is_an_empty_folder() {
    let found = project("order-root", &ordered("", HIGH_LOW), &[("low/f.plm", "F", &["G"]), ("high/g.plm", "G", &[])]);
    let (code, output) = check(&found);
    assert_eq!(code, 1, "{output}");
    assert!(told(&output)[0].starts_with("low/f.plm:3: "), "{output}");
}

#[test]
fn a_wrong_order_is_refused_like_any_wrong_option() {
    let two = "\n[[rules.layer-call.options.orders]]\nfolder = \"v\"\nstages = [\"c\", \"d\"]\n";
    let cases = [
        (ordered("v", "[\"a\"]"), "two ranks"),
        (ordered("v", "[[\"a\", \"b\"]]"), "two ranks"),
        (ordered("v", "[\"a\", []]"), "empty rank"),
        (ordered("v", "[\"a\", \"\"]"), "empty"),
        (ordered("v", "[\"a\", [\"b\", \"a\"]]"), "twice"),
        (ordered("v", "[\"a\", \"b/c\"]"), "`/`"),
        (ordered("v", "[\"a\", 3]"), "stages"),
        (ordered("v", "[\"a\", \"..\"]"), "not the name of a folder"),
        (ordered("v/", "[\"a\", \"b\"]"), "from the root"),
        (ordered("/v", "[\"a\", \"b\"]"), "from the root"),
        (ordered("./v", "[\"a\", \"b\"]"), "from the root"),
        (ordered("v/../w", "[\"a\", \"b\"]"), "from the root"),
        (ordered("v//w", "[\"a\", \"b\"]"), "from the root"),
        (ordered("v\\\\w", "[\"a\", \"b\"]"), "from the root"),
        (ordered("v", "[\"a\", \"b\"]") + two, "two orders"),
        (ordered("v", "[\"a\", \"b\"]") + "planned = [\"c\"]\n", "not in `stages`"),
    ];
    for (number, (configuration, said)) in cases.iter().enumerate() {
        let found = project(&format!("order-refused-{number}"), configuration, &[("v/a/a.plm", "A", &[])]);
        let (code, output) = check(&found);
        assert_eq!(code, 2, "{configuration}{output}");
        assert!(output.contains(said), "{said}: {output}");
    }
}

#[test]
fn a_folder_or_a_stage_not_found_is_a_fault_at_its_line_of_the_configuration() {
    let pieces: [Piece<'_>; 2] = [("v/high/a.plm", "A", &["B"]), ("v/low/b.plm", "B", &[])];
    // Line 4 is the header of the order, 5 its folder, 6 its stages.
    let found = project("order-no-stage", &ordered("v", "[\"low\", \"hgih\", \"high\"]"), &pieces);
    let (code, output) = check(&found);
    assert_eq!(code, 1, "{output}");
    assert_eq!(told(&output).len(), 1, "{output}");
    assert!(told(&output)[0].starts_with(".pleamar-lint/config.toml:6: "), "{output}");
    assert!(told(&output)[0].contains("`v/hgih`"), "{output}");
    let lines =
        format!("{RULE}\n[[rules.layer-call.options.orders]]\nfolder = \"w\"\nstages = [\n  \"x\",\n  \"y\",\n]\n");
    let found = project("order-no-folder", &lines, &pieces);
    let (code, output) = check(&found);
    assert_eq!(code, 1, "{output}");
    assert_eq!(told(&output).len(), 1, "one per element: {output}");
    assert!(told(&output)[0].starts_with(".pleamar-lint/config.toml:5: "), "{output}");
    let lines = format!(
        "{RULE}\n[[rules.layer-call.options.orders]]\nfolder = \"v\"\nstages = [\n  \"low\",\n  \"x\",\n  \"y\",\n  \"high\",\n]\n"
    );
    let found = project("order-two-stages", &lines, &pieces);
    let (_, output) = check(&found);
    let places: Vec<&str> = told(&output).iter().filter_map(|line| line.split(' ').next()).collect();
    assert_eq!(places, [".pleamar-lint/config.toml:8:", ".pleamar-lint/config.toml:9:"], "{output}");
}

#[test]
fn a_stage_not_found_is_told_again_on_each_run_targeted_or_not_and_no_comment_silences_it() {
    let configuration = ordered("v", "[\"low\", \"high\", \"gone\"]")
        .replace("stages =", "# pleamar-lint: allow layer-call -- no\nstages =");
    let found = project("order-again", &configuration, &[("v/high/a.plm", "A", &["B"]), ("v/low/b.plm", "B", &[])]);
    let (code, output) = check(&found);
    assert_eq!(code, 1, "{output}");
    // Targeted: nothing has changed since the commit.
    for arguments in [&[][..], &[][..]] {
        let (code, output) = found.run(arguments);
        assert_eq!(code, 1, "{output}");
        assert!(output.contains("`v/gone`"), "{output}");
    }
    let (code, output) = found.run_with(&[("LINT_FAILURES", std::path::Path::new("1"))], &[]);
    assert_eq!(code, 1, "{output}");
    assert!(output.contains("`v/gone`"), "{output}");
    // The baseline does not take it.
    let (code, output) = found.run(&["--write-baseline"]);
    assert_eq!(code, 0, "{output}");
    let (code, output) = check(&found);
    assert_eq!(code, 1, "{output}");
    assert!(output.contains("`v/gone`"), "{output}");
}

fn structure(project: &Project, json: bool) -> String {
    let arguments: &[&str] = if json { &["--structure", "--format", "json"] } else { &["--structure"] };
    let (code, output) = project.run(arguments);
    assert_eq!(code, 0, "{output}");
    output
}

/// The proposed TOML: from its comment to the line of the totals.
fn proposed(output: &str) -> String {
    let lines = output.lines().skip_while(|line| !line.starts_with("# proposed order"));
    lines.take_while(|line| !line.starts_with("total: ")).flat_map(|line| [line, "\n"]).collect()
}

#[test]
fn structure_shows_the_written_order_and_what_contradicts_it() {
    let found = project("order-shown", &ordered("v", "[\"high\", \"low\"]"), &nine_up_one_down());
    let text = structure(&found, false);
    assert!(text.contains("  v/: high < low (written)"), "{text}");
    assert!(text.contains("against the written order: `high` calls `low` (links: 1, the other way: 9)"), "{text}");
    assert!(!text.contains("proposed order") && !text.contains("shared:"), "{text}");
    let json = structure(&found, true);
    assert!(
        json.contains(
            "\"layers\":[{\"folder\":\"v\",\"order\":[[\"v/high\"],[\"v/low\"]],\"shared\":[],\"loops\":[],\"written\":[{\"from\":\"v/high\",\"to\":\"v/low\",\"same_rank\":false,\"links\":1,\"back\":9}]}]"
        ),
        "{json}"
    );
}

#[test]
fn structure_proposes_the_deduced_order_which_is_accepted_as_written() {
    let pieces: [Piece<'_>; 5] = [
        ("v/a/a.plm", "A", &["B"]),
        ("v/b/b.plm", "B", &["C"]),
        ("v/c/c.plm", "C", &[]),
        ("v/d/d.plm", "D", &["B", "E"]),
        ("v/e/e.plm", "E", &["F"]),
    ];
    let mut pieces = pieces.to_vec();
    pieces.push(("v/d/f.plm", "F", &[]));
    let found = project("order-proposed", "", &pieces);
    let text = structure(&found, false);
    let block = proposed(&text);
    assert!(block.contains("[rules.layer-call]\nfiles = [\"**/*.plm\"]\n"), "{text}");
    assert!(block.contains("[[rules.layer-call.options.orders]]\nfolder = \"v\"\n"), "{text}");
    assert!(block.contains("`d` and `e` call each other") || block.contains("`e` and `d` call each other"), "{text}");
    assert!(block.contains("stages = [\"c\", \"b\", [\"a\", \"d\", \"e\"]]"), "{text}");
    found.write(CONFIG, &block);
    let (code, output) = check(&found);
    assert_eq!(code, 1, "{output}");
    assert!(told(&output).iter().all(|line| line.contains("same rank")), "{output}");
    // With the rule already there, only the order is proposed.
    let found = project("order-proposed-rule", RULE, &pieces);
    let block = proposed(&structure(&found, false));
    assert!(!block.contains("files =") && block.contains("[[rules.layer-call.options.orders]]"), "{block}");
    found.write(CONFIG, &format!("{RULE}{block}"));
    let (code, output) = check(&found);
    assert_eq!(code, 1, "{output}");
    let status = std::process::Command::new("git").arg("-C").arg(&found.0).args(["diff", "--stat"]).output().unwrap();
    let before = String::from_utf8_lossy(&status.stdout).into_owned();
    structure(&found, false);
    let status = std::process::Command::new("git").arg("-C").arg(&found.0).args(["diff", "--stat"]).output().unwrap();
    assert_eq!(before, String::from_utf8_lossy(&status.stdout));
}

#[test]
fn an_order_with_a_single_rank_is_not_proposed_as_a_setting() {
    let found = project(
        "order-single-rank",
        "",
        &[("v/a/a.plm", "A", &["B"]), ("v/b/b.plm", "B", &[]), ("v/b/c.plm", "C", &["D"]), ("v/a/d.plm", "D", &[])],
    );
    let block = proposed(&structure(&found, false));
    assert!(block.lines().all(|line| !line.starts_with("[[")), "{block}");
    found.write(CONFIG, &block);
    let (code, output) = check(&found);
    assert_eq!(code, 0, "{output}");
}

#[test]
fn a_planned_stage_may_be_missing_until_it_is_made() {
    let planned = ordered("v", "[\"low\", \"middle\", \"high\"]") + "planned = [\"middle\"]\n";
    let found = project("order-planned", &planned, &[("v/high/a.plm", "A", &["B"]), ("v/low/b.plm", "B", &[])]);
    let (code, output) = check(&found);
    assert_eq!(code, 0, "{output}");
    found.write("v/middle/m.plm", &library("M", &[]));
    let (code, output) = check(&found);
    assert_eq!(code, 1, "{output}");
    assert_eq!(told(&output).len(), 1, "{output}");
    assert!(told(&output)[0].starts_with(".pleamar-lint/config.toml:7: "), "{output}");
    assert!(told(&output)[0].contains("remove it from `planned`"), "{output}");
    // A whole order may be written before its folder.
    let ahead = ordered("w", "[\"a\", \"b\"]") + "planned = [\"a\", \"b\"]\n";
    let found = project("order-ahead", &ahead, &[("v/a.plm", "A", &[])]);
    let (code, output) = check(&found);
    assert_eq!(code, 0, "{output}");
}

const LUAU_RULE: &str = "[rules.layer-call]\nfiles = [\"**/*.plm\", \"**/*.luau\"]\n";

/// A scene whose logic requires `src/Controller/Wifi`, which `src/Core/Base` requires back.
fn luau_project(name: &str, configuration: &str) -> Project {
    Project::new(
        name,
        &[
            ("s.plm", "scene S {\n}\n"),
            ("s.luau", "local Wifi = require(\"src/Controller/Wifi\")\nreturn Wifi\n"),
            ("src/Controller/Wifi.luau", "local Base = require(\"src/Core/Base\")\nreturn Base\n"),
            ("src/Core/Base.luau", "return {}\n"),
            ("src/Core/Bad.luau", "local Wifi = require(\"src/Controller/Wifi\")\nreturn Wifi\n"),
            ("src/Controller/Menu.luau", "return require(\"src/Core/Bad\")\n"),
            ("t.plm", "scene T {\n}\n"),
            ("t.luau", "return require(\"src/Controller/Menu\")\n"),
            (CONFIG, configuration),
        ],
    )
}

#[test]
fn a_written_order_holds_for_the_folders_of_luau_files() {
    let order = "\n[[rules.layer-call.options.orders]]\nfolder = \"src\"\nstages = [\"Core\", \"Controller\"]\n";
    let (code, output) = check(&luau_project("order-luau", &format!("{LUAU_RULE}{order}")));
    assert_eq!(code, 1, "{output}");
    assert_eq!(told(&output).len(), 1, "{output}");
    assert!(told(&output)[0].starts_with("src/Core/Bad.luau:1: "), "{output}");
    // Without a written order, the `require` say nothing here.
    let (code, output) = check(&luau_project("order-luau-none", LUAU_RULE));
    assert_eq!(code, 0, "{output}");
    assert!(told(&output).is_empty(), "{output}");
}

#[test]
fn without_a_call_the_proposed_order_is_that_of_the_practice() {
    let found = Project::new(
        "order-practice",
        &[
            ("theme/theme.plm", "library Theme {\n    let GAP = 15\n    let INK = #101010\n}\n"),
            ("pages/s.plm", "import \"theme/theme.plm\"\nscene S {\n    rect { w: GAP, h: GAP, fill: INK }\n}\n"),
        ],
    );
    let text = structure(&found, false);
    let block = proposed(&text);
    assert!(block.contains("stages = [\"theme\", \"pages\"]"), "{text}");
    assert!(block.contains("no folder here calls another"), "{text}");
}

#[test]
fn a_project_without_two_folders_has_no_proposed_order() {
    let found = Project::new("order-flat", &[("s.plm", "scene S {\n}\n")]);
    let text = structure(&found, false);
    assert!(!text.contains("proposed order"), "{text}");
}

/// `count` pieces of `v/low` that each call `v/high` on line 4, allowed on line 3 with the reason `why <i>`.
fn allowed_calls(name: &str, count: usize, options: &str) -> Project {
    let low: Vec<(String, String)> =
        (1..=count).map(|number| (format!("v/low/u{number}.plm"), format!("U{number}"))).collect();
    let mut pieces: Vec<Piece<'_>> = low.iter().map(|(path, name)| (path.as_str(), name.as_str(), &[][..])).collect();
    pieces.push(("v/high/g.plm", "G", &[]));
    let found = project(name, &excepted(options), &pieces);
    for number in 1..=count {
        allow(&found, number, &format!(" -- why {number}"));
    }
    found
}

/// The order `low`, `high` of `v`, with other `options` of the rule.
fn excepted(options: &str) -> String {
    ordered("v", HIGH_LOW).replace(RULE, &format!("{RULE}\n[rules.layer-call.options]\n{options}\n"))
}

/// Writes the piece `number` of `v/low`, whose call up is allowed with `reason`.
fn allow(project: &Project, number: usize, reason: &str) {
    let calls = format!("// pleamar-lint: allow layer-call{reason}\n        G()\n");
    let text = library(&format!("U{number}"), &[]).replace("() {\n    }", &format!("() {{\n        {calls}    }}"));
    project.write(&format!("v/low/u{number}.plm"), &text);
}

/// The questions about the written order, in `--all` and in `--structure`.
fn asked(project: &Project) -> (Vec<String>, Vec<String>) {
    let of = |output: &str| {
        let lines = output.lines().filter(|line| line.contains("is the written order still the right one?"));
        lines.map(str::to_owned).collect()
    };
    let (code, output) = check(project);
    assert_eq!(code, 0, "{output}");
    (of(&output), of(&structure(project, false)))
}

#[test]
fn from_three_exceptions_between_two_stages_the_order_is_asked_about_once() {
    assert_eq!(asked(&allowed_calls("order-two", 2, "")), (vec![], vec![]));
    let found = allowed_calls("order-three", 3, "");
    let question = ".pleamar-lint/config.toml:9: layer-call: exceptions between `v/high` and `v/low` (3): \
                    v/low/u1.plm:3 (why 1), v/low/u2.plm:3 (why 2), v/low/u3.plm:3 (why 3); is the written order \
                    still the right one?";
    let (all, shown) = asked(&found);
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(all[0].ends_with(question), "{all:?}");
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(shown[0].ends_with(&question.replace("layer-call: ", "")), "{shown:?}");
    assert!(structure(&found, true).contains("is the written order still the right one?"));
}

#[test]
fn the_number_of_exceptions_that_asks_is_an_option() {
    assert_eq!(asked(&allowed_calls("order-nine-of-ten", 9, "max_exceptions = 10")), (vec![], vec![]));
    let (all, shown) = asked(&allowed_calls("order-ten", 10, "max_exceptions = 10"));
    assert_eq!((all.len(), shown.len()), (1, 1), "{all:?} {shown:?}");
    for wrong in ["0", "-1", "\"3\""] {
        let found = allowed_calls("order-limit", 1, &format!("max_exceptions = {wrong}"));
        let (code, output) = check(&found);
        assert_eq!(code, 2, "{output}");
        assert!(output.contains("max_exceptions"), "{output}");
    }
}

#[test]
fn the_question_is_the_same_from_the_cache_and_follows_the_exceptions() {
    let found = allowed_calls("order-remembered", 3, "");
    let cache = found.0.join(".cache");
    let run = || found.run_with(&[("XDG_CACHE_HOME", &cache)], &["--all", "--each"]);
    let shown = || found.run_with(&[("XDG_CACHE_HOME", &cache)], &["--structure"]).1;
    let (first, seen) = (run(), shown());
    assert!(first.1.contains("(why 3); is the written order"), "{}", first.1);
    assert!(seen.contains("(why 3); is the written order"), "{seen}");
    assert_eq!((run(), shown()), (first, seen));
    allow(&found, 3, " -- another");
    assert!(run().1.contains("(another); is the written order") && shown().contains("(another); is the written"));
    // The settings move down: the question follows its line.
    found.write(CONFIG, &format!("# About this project.\n{}", excepted("")));
    assert!(run().1.contains("config.toml:10: layer-call: exceptions between"), "{}", run().1);
}

/// The libraries that a scene imports from the place where it is installed are followed by both.
#[test]
fn the_question_follows_an_installed_scene() {
    let found = allowed_calls("order-installed", 3, "");
    let scene = std::fs::read_to_string(found.0.join("s.plm")).unwrap();
    std::fs::remove_file(found.0.join("s.plm")).unwrap();
    found.write("pages/s.plm", &scene);
    let table = "[[project.installed]]\nfrom = \"pages\"\nto = \".\"\n\n";
    found.write(CONFIG, &format!("{table}{}", excepted("")));
    let (all, shown) = asked(&found);
    assert_eq!((all.len(), shown.len()), (1, 1), "{all:?} {shown:?}");
}

#[test]
fn an_exception_without_a_written_order_or_of_a_require_asks_as_it_should() {
    let found = allowed_calls("order-deduced", 3, "");
    found.write(CONFIG, RULE);
    let (_, output) = check(&found);
    assert!(!output.contains("is the written order still"), "{output}");
    assert!(!structure(&found, false).contains("is the written order still"));

    // A `require` is asked about like a call, wherever the files are Luau.
    let order = "\n[[rules.layer-call.options.orders]]\nfolder = \"src\"\nstages = [\"Core\", \"Controller\"]\n";
    let found = luau_project("order-required", &format!("{LUAU_RULE}{order}"));
    for name in ["Bad", "Worse", "Worst"] {
        let call = "local Wifi = require(\"src/Controller/Wifi\")\nreturn Wifi\n";
        found.write(&format!("src/Core/{name}.luau"), &format!("-- pleamar-lint: allow layer-call -- old\n{call}"));
    }
    let (all, shown) = asked(&found);
    assert_eq!((all.len(), shown.len()), (1, 1), "{all:?} {shown:?}");
}

#[test]
fn structure_tells_that_the_rule_of_the_order_is_turned_off() {
    let pieces: [Piece<'_>; 2] = [("v/high/a.plm", "A", &["B"]), ("v/low/b.plm", "B", &[])];
    let found = project("order-disabled", &format!("{RULE}enabled = false\n"), &pieces);
    let block = proposed(&structure(&found, false));
    assert!(block.contains("# the rule `layer-call` is turned off"), "{block}");
}

#[test]
fn structure_tells_that_two_rules_order_the_same_folder() {
    let other = ordered("v", "[\"high\", \"low\"]").replace("rules.layer-call", "rules.other").replacen(
        "files =",
        "kind = \"layer-call\"\nfiles =",
        1,
    );
    let found = project("order-two-rules", &(ordered("v", HIGH_LOW) + &other), &nine_up_one_down());
    let text = structure(&found, false);
    assert!(text.contains("`layer-call` and `other` both write an order for the folder `v`"), "{text}");
}
