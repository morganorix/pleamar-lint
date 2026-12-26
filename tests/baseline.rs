//! The baseline, the exceptions that silence nothing, and the cache of the rules comparing several
//! files, on small projects built here.

use pleamar_lint::controller::arguments::parse;
use pleamar_lint::controller::runner::{Outcome, run_with};
use pleamar_lint::project::{Configurable, Kind, LineFinding, NoOptions, Rule, Source, kind};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

const WHITESPACE: &str = "[rules.whitespace]\nfiles = [\"**/*.sh\"]\n";

/// A throwaway project, a git repository whose `main` branch holds what `commit` saved.
struct Project(PathBuf);

impl Project {
    fn new(name: &str, configuration: &str) -> Self {
        let root = std::env::temp_dir().join(format!("pleamar-lint-baseline-{name}-{}", std::process::id()));
        let project = Self(root);
        project.write(".pleamar-lint/config.toml", configuration);
        project.git(&["init", "--quiet", "--initial-branch=main"]);
        project
    }

    fn write(&self, path: &str, text: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_default()
    }

    fn git(&self, arguments: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(&self.0)
            .args(["-c", "user.name=test", "-c", "user.email=test@example.invalid"])
            .args(arguments)
            .status()
            .unwrap();
        assert!(status.success(), "git {arguments:?}");
    }

    /// Commits everything on `main`, then works on the branch `topic`.
    fn commit_then_branch(&self) {
        self.git(&["add", "--all"]);
        self.git(&["commit", "--quiet", "--message=state"]);
        self.git(&["checkout", "--quiet", "-b", "topic"]);
    }

    /// `(exit code, standard output and error output)`.
    fn run(&self, arguments: &[&str]) -> (i32, String) {
        self.run_with_variables(&[], arguments)
    }

    fn run_with_variables(&self, variables: &[(&str, &str)], arguments: &[&str]) -> (i32, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_pleamar-lint"));
        for name in ["LINT", "LINT_BASE", "LINT_ADD", "LINT_CACHE", "LINT_FAILURES"] {
            command.env_remove(name);
        }
        let output = command.envs(variables.iter().copied()).args(arguments).arg(&self.0).output().unwrap();
        let shown = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        (output.status.code().unwrap(), shown)
    }

    fn cached_results(&self) -> usize {
        fs::read_dir(self.0.join(".git/pleamar-lint/clean")).map_or(0, Iterator::count)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const BASELINE_PATH: &str = ".pleamar-lint/baseline.toml";

fn noted(name: &str, text: &str) -> Project {
    let project = Project::new(name, WHITESPACE);
    project.write("a.sh", text);
    let (code, shown) = project.run(&["--write-baseline"]);
    assert_eq!((code, shown.as_str()), (0, "pleamar-lint: baseline written (1 added, 0 removed, 1 entry)\n"));
    project
}

#[test]
fn a_noted_fault_is_quiet_wherever_its_line_goes() {
    let project = noted("quiet", "x \n");
    assert_eq!(project.run(&["--all"]), (0, "pleamar-lint: ok (1 file, 1 rule, 1 baselined)\n".to_owned()));
    project.write("a.sh", "# moved down\nok\nx \n");
    assert_eq!(project.run(&["--all"]), (0, "pleamar-lint: ok (1 file, 1 rule, 1 baselined)\n".to_owned()));
}

#[test]
fn one_more_identical_fault_or_another_fault_is_reported() {
    let project = noted("more", "x \n");
    project.write("a.sh", "x \nx \n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1);
    assert_eq!(
        shown,
        "low:\na.sh:2: whitespace: trailing space: remove it\npleamar-lint: 1 finding (1 low; 1 rule, 1 baselined)\n"
    );
    project.write("a.sh", "x \ny \n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!((code, shown.lines().nth(1)), (1, Some("a.sh:2: whitespace: trailing space: remove it")));
}

#[test]
fn a_fixed_fault_leaves_a_stale_entry_even_when_its_file_is_cached_clean() {
    let project = noted("stale", "x \n");
    project.write("a.sh", "x\n");
    for _ in 0..2 {
        let (code, shown) = project.run(&["--all"]);
        assert_eq!(code, 1, "{shown}");
        assert!(shown.starts_with("medium:\n.pleamar-lint/baseline.toml:3: baseline: stale entry"), "{shown}");
    }
    assert_eq!(project.cached_results(), 1, "the clean file is remembered, the entry stays stale");
}

#[test]
fn a_stale_entry_is_not_judged_by_a_run_that_did_not_read_its_file() {
    let project = Project::new("targeted", WHITESPACE);
    project.write("a.sh", "x \n");
    project.write("b.sh", "y \n");
    assert_eq!(project.run(&["--write-baseline"]).0, 0);
    project.commit_then_branch();
    project.write("b.sh", "y \nz\n");
    let (code, shown) = project.run(&[]);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("1 baselined; scope: 1 file"), "{shown}");
    project.write("a.sh", "x\n");
    let (code, shown) = project.run(&[]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("baseline: stale entry"), "{shown}");
}

#[test]
fn the_baseline_is_written_only_on_request_in_a_stable_order() {
    let project = Project::new("written", WHITESPACE);
    project.write("b.sh", "y \n");
    project.write("a.sh", "x \nx \n");
    assert_eq!(project.run(&["--all"]).0, 1);
    assert_eq!(project.read(BASELINE_PATH), "", "a normal run never writes");
    let (_, first) = project.run(&["--write-baseline"]);
    assert_eq!(first, "pleamar-lint: baseline written (2 added, 0 removed, 2 entries)\n");
    let text = project.read(BASELINE_PATH);
    assert!(text.find("a.sh").unwrap() < text.find("b.sh").unwrap());
    assert!(text.contains("count = 2"));
    let (_, second) = project.run(&["--write-baseline"]);
    assert_eq!(second, "pleamar-lint: baseline written (0 added, 0 removed, 2 entries)\n");
    assert_eq!(project.read(BASELINE_PATH), text);
    project.write("b.sh", "y\n");
    let (_, third) = project.run(&["--write-baseline"]);
    assert_eq!(third, "pleamar-lint: baseline written (0 added, 1 removed, 1 entry)\n");
}

#[test]
fn writing_the_baseline_ignores_lint_failures() {
    let configuration = format!("{WHITESPACE}[rules.other]\nkind = \"whitespace\"\nfiles = [\"**/*.luau\"]\n");
    let project = Project::new("write-failures", &configuration);
    project.write("bin/a.sh", "echo a \n");
    assert_eq!(project.run(&["--write-baseline"]).0, 0);
    project.write("src/A.luau", "return 1 \n");
    assert_eq!(project.run(&["--all"]).0, 1);

    let (code, shown) = project.run_with_variables(&[("LINT_FAILURES", "1")], &["--write-baseline"]);
    assert_eq!(code, 0, "{shown}");
    let written = project.read(".pleamar-lint/baseline.toml");
    assert!(written.contains("bin/a.sh") && written.contains("src/A.luau"), "{written}");
    assert_eq!(project.run(&["--all"]).0, 0);
}

#[test]
fn a_changed_baseline_takes_effect_on_the_next_run() {
    let project = noted("effect", "x \n");
    assert_eq!(project.run(&["--all"]).0, 0);
    project.write(BASELINE_PATH, "");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(
        (code, shown.as_str()),
        (1, "low:\na.sh:1: whitespace: trailing space: remove it\npleamar-lint: 1 finding (1 low; 1 rule)\n")
    );
}

#[test]
fn an_unreadable_baseline_or_an_unknown_key_is_one_line_with_exit_code_two() {
    let project = noted("refused", "x \n");
    for bad in ["[[entry\n", "[[entry]]\nrule = \"a\"\nfile = \"b\"\nline = \"c\"\ncount = 1\nextra = 1\n"] {
        project.write(BASELINE_PATH, bad);
        let (code, shown) = project.run(&["--all"]);
        assert_eq!(code, 2);
        assert_eq!(shown.lines().count(), 1, "{shown}");
        assert!(shown.starts_with("pleamar-lint: error: "), "{shown}");
        assert!(shown.contains("baseline.toml:"), "{shown}");
    }
}

fn exceptions(files: &[(&str, &str)], configuration: &str) -> (i32, String) {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let project = Project::new(&format!("exception{}", COUNT.fetch_add(1, Ordering::Relaxed)), configuration);
    for (path, text) in files {
        project.write(path, text);
    }
    project.run(&["--all"])
}

#[test]
fn an_exception_that_silences_nothing_is_reported() {
    let (code, shown) = exceptions(&[("a.sh", "# pleamar-lint: allow whitespace -- why\nok\n")], WHITESPACE);
    assert_eq!(code, 1);
    assert_eq!(
        shown,
        "medium:\na.sh:1: exception: exception for `whitespace` silences no fault: remove it\npleamar-lint: 1 finding (1 medium; 1 rule)\n"
    );
}

#[test]
fn an_exception_that_silences_a_fault_is_quiet_and_one_without_reason_is_refused() {
    let (code, shown) = exceptions(&[("a.sh", "# pleamar-lint: allow whitespace -- why\nx \n")], WHITESPACE);
    assert_eq!((code, shown.as_str()), (0, "pleamar-lint: ok (1 file, 1 rule)\n"));
    let (code, shown) = exceptions(&[("a.sh", "# pleamar-lint: allow whitespace\nx \n")], WHITESPACE);
    assert_eq!(code, 1);
    assert!(shown.contains("a.sh:1: exception: exception for `whitespace` without a reason"), "{shown}");
    assert!(shown.contains("a.sh:2: whitespace: trailing space: remove it"), "{shown}");
}

#[test]
fn an_exception_for_a_rule_that_did_not_judge_the_file_is_left_alone() {
    let configuration = "[rules.whitespace]\nfiles = [\"**/*.sh\"]\nexclude = [\"b.sh\"]\n\
                         [rules.luau-global]\nenabled = false\nfiles = [\"**/*.luau\"]\n";
    let marker = "# pleamar-lint: allow whitespace -- why\nok\n";
    let disabled = "# pleamar-lint: allow luau-global -- why\nok\n";
    let (code, shown) = exceptions(&[("a.sh", "ok\n"), ("b.sh", marker), ("c.sh", disabled)], configuration);
    assert_eq!((code, shown.as_str()), (0, "pleamar-lint: ok (2 files, 1 rule)\n"));
}

#[test]
fn an_exception_of_a_rule_comparing_several_files_is_judged_after_the_comparison() {
    let configuration = "[rules.duplicate]\nfiles = [\"**/*.sh\"]\noptions = { pattern = \"^function (\\\\w+)\", message = \"copied\" }\n";
    let marker = "# pleamar-lint: allow duplicate -- shared on purpose\n";
    let (code, shown) =
        exceptions(&[("a.sh", &format!("{marker}function f\n")), ("b.sh", "function f\n")], configuration);
    assert_eq!(code, 1);
    assert_eq!(
        shown,
        "medium:\nb.sh:1: duplicate: copied: `f` (in 2 files)\npleamar-lint: 1 finding (1 medium; 1 rule)\n"
    );
    let (code, shown) =
        exceptions(&[("a.sh", &format!("{marker}function g\n")), ("b.sh", "function f\n")], configuration);
    assert_eq!(code, 1);
    assert!(shown.starts_with("medium:\na.sh:1: exception: exception for `duplicate` silences no fault"), "{shown}");
}

#[test]
fn clean_results_of_a_rule_comparing_several_files_are_cached_by_their_files() {
    let configuration = "[rules.duplicate]\nfiles = [\"**/*.sh\"]\noptions = { pattern = \"^function (\\\\w+)\", message = \"copied\" }\n";
    let project = Project::new("several", configuration);
    project.write("a.sh", "function f\n");
    project.write("b.sh", "function g\n");
    let green = (0, "pleamar-lint: ok (2 files, 1 rule)\n".to_owned());
    assert_eq!(project.run(&["--all"]), green);
    assert_eq!(project.cached_results(), 3, "two files and the comparison");
    assert_eq!(project.run(&["--all"]), green);
    assert_eq!(project.cached_results(), 3);
    project.write("b.sh", "function f\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "a changed file is not served from the cache: {shown}");
    project.write("b.sh", "function g\n");
    assert_eq!(project.run(&["--all"]), green);
}

/// A rule comparing several files whose inputs are the value of `GENERATION`, or not declared.
static GENERATION: AtomicUsize = AtomicUsize::new(0);

struct Declared;
struct Undeclared;

macro_rules! comparing {
    ($name:ident, $inputs:expr) => {
        impl Rule for $name {
            fn several_files(&self) -> bool {
                true
            }

            fn cache_inputs(&self) -> Option<Vec<String>> {
                $inputs
            }

            fn check(&self, _: &str) -> Vec<LineFinding> {
                Vec::new()
            }

            fn check_files(&self, _: &[Source<'_>]) -> Vec<(usize, LineFinding)> {
                Vec::new()
            }
        }

        impl Configurable for $name {
            type Options = NoOptions;

            fn configured(_: NoOptions) -> Result<Self, String> {
                Ok(Self)
            }
        }
    };
}

comparing!(Declared, Some(vec![GENERATION.load(Ordering::Relaxed).to_string()]));
comparing!(Undeclared, None);

fn run_project_rule(project: &Project, kinds: &[Kind]) {
    let mut request = parse(["--all".to_owned(), project.0.display().to_string()]).unwrap();
    request.read_environment(|_| None);
    assert!(matches!(run_with(&request, kinds), Ok(Outcome::Checked { .. })));
}

#[test]
fn a_project_rule_comparing_files_is_cached_only_when_it_declares_its_inputs() {
    let kinds = [kind::<Declared>("declared"), kind::<Undeclared>("undeclared")];
    let undeclared = Project::new("undeclared", "[rules.undeclared]\nfiles = [\"**/*.sh\"]\n");
    undeclared.write("a.sh", "a\n");
    run_project_rule(&undeclared, &kinds);
    assert_eq!(undeclared.cached_results(), 1, "the file only");

    let declared = Project::new("declared", "[rules.declared]\nfiles = [\"**/*.sh\"]\n");
    declared.write("a.sh", "a\n");
    run_project_rule(&declared, &kinds);
    assert_eq!(declared.cached_results(), 2, "the file and the comparison");
    run_project_rule(&declared, &kinds);
    assert_eq!(declared.cached_results(), 2);
    GENERATION.store(1, Ordering::Relaxed);
    run_project_rule(&declared, &kinds);
    assert_eq!(declared.cached_results(), 3, "another declared input is another key");
}
