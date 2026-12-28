//! The rules that run a tool (`shell-check`, `luau-types`, `scene-check`), with small scripts for tools: the output,
//! the exceptions and the baseline, what is kept between runs, and what a missing or broken tool does.
//! The tests that need the real tools are ignored: `cargo test --test tools -- --ignored`.

mod common;
#[path = "common/executable.rs"]
mod executable;
#[path = "common/program_copy.rs"]
mod program_copy;

use common::text;
use executable::write_executable;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Reports a line `BAD` of the file, and a line 2 when `lib.sh` has one.
const FAKE_SHELLCHECK: &str = r#"#!/bin/sh
for argument; do last=$argument; done
echo "$@" >> "$FAKE_LOG"
found=$(grep -n BAD "$last" | cut -d: -f1)
for number in $found; do echo "$last:$number:1: warning: bad word [SC2086]"; done
if grep -q BAD lib.sh 2>/dev/null; then echo "$last:2:1: warning: bad sourced file [SC1090]"; found=1; fi
[ -n "$found" ] && exit 1
exit 0
"#;

/// Reports each `emit("name")` whose name is not a line of the definitions, and a bad module.
const FAKE_LUAU: &str = r#"#!/bin/sh
for argument; do case $argument in --definitions=*) definitions=${argument#--definitions=} ;; analyze) ;; *) last=$argument ;; esac; done
echo "$@" >> "$FAKE_LOG"
echo "[INFO] Loading definitions" >&2
errors=$(grep -n 'emit("' "$last" | while IFS=: read -r number rest; do
    name=$(echo "$rest" | sed 's/.*emit("\([^"]*\)").*/\1/')
    grep -qx "$name" "$definitions" || echo "$last($number,1): TypeError: unknown event $name"
done)
if grep -q 'require("mod")' "$last" && grep -q BAD mod.luau; then errors="$errors
$last(1,1): TypeError: module is bad"; fi
# Like luau-lsp: type errors on the error output, and exit code 1.
if [ -n "$errors" ]; then echo "$errors" >&2; exit 1; fi
exit 0
"#;

/// The definitions are the scene itself.
const FAKE_PLEAMAR: &str = "#!/bin/sh\necho run >> \"$FAKE_PLEAMAR_LOG\"\ncat \"$2\"\n";

/// Like `pleamar --check`: an error for each line `BAD` of the scene and of `lib/part.plm` when the scene brings it, and
/// a note for `NOTE`.
const FAKE_CHECK: &str = r#"#!/bin/sh
echo "$@" >> "$FAKE_PLEAMAR_LOG"
[ "$1" = --check ] || exit 2
grep -q CRASH "$2" && kill -9 $$
name=$(basename "$2")
grep -n NOTE "$2" | while IFS=: read -r number rest; do echo "note   · $name:$number: loose clip" >&2; done
brought=
grep -q 'include "lib/part.plm"' "$2" && brought=lib/part.plm
found=$(grep -Hn BAD "$2" $brought | cut -d: -f1,2)
[ -z "$found" ] && exit 0
for one in $found; do printf '%s:5: unknown word\n   1 | BAD\n       ^\n\n' "$one" >&2; done
echo "one error" >&2
exit 1
"#;

const CHECK: &str = "[rules.scene-check]\nfiles = [\"**/*.plm\"]\n";
const SHELL: &str = "[rules.shell-check]\nfiles = [\"bin/*.sh\"]\n";
const LUAU: &str = "[rules.luau-types]\nfiles = [\"src/*.luau\"]\n[rules.luau-types.options]\nscene = \"menu.plm\"\n";

/// A throwaway project, a git repository, with its folder of fake tools. The second path is
/// what is removed with it: the project, or the folder that holds it.
struct Project(PathBuf, PathBuf);

impl Project {
    fn new(name: &str, configuration: &str) -> Self {
        let root = std::env::temp_dir().join(format!("pleamar-lint-tools-{name}-{}", std::process::id()));
        Self::at(root.clone(), root, configuration)
    }

    /// A project in a folder of its own: a file written in `outer` is in a folder above the project.
    fn nested(name: &str, configuration: &str) -> (Self, PathBuf) {
        let outer = std::env::temp_dir().join(format!("pleamar-lint-tools-{name}-{}", std::process::id()));
        (Self::at(outer.join("inner"), outer.clone(), configuration), outer)
    }

    fn at(root: PathBuf, removed: PathBuf, configuration: &str) -> Self {
        let project = Self(root, removed);
        project.write(".pleamar-lint/config.toml", configuration);
        project.script("tools/shellcheck", FAKE_SHELLCHECK);
        project.script("tools/luau-lsp", FAKE_LUAU);
        project.script("tools/pleamar", FAKE_PLEAMAR);
        project.write("menu.plm", "known\n");
        let status = Command::new("git").arg("-C").arg(&project.0).args(["init", "--quiet"]).status().unwrap();
        assert!(status.success());
        project
    }

    /// Commits the project on `main`, then goes on a branch: what is written next is a change.
    fn commit_then_branch(&self) {
        let commit = ["-c", "user.name=test", "-c", "user.email=test@example.com", "commit", "--quiet", "-m", "x"];
        let steps: [&[&str]; 4] = [
            &["symbolic-ref", "HEAD", "refs/heads/main"],
            &["add", "src", "menu.plm", ".pleamar-lint", "other.txt"],
            &commit,
            &["checkout", "--quiet", "-b", "topic"],
        ];
        for step in steps {
            let status = Command::new("git").arg("-C").arg(&self.0).args(step).status().unwrap();
            assert!(status.success(), "git {step:?}");
        }
    }

    fn write(&self, path: &str, text: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn script(&self, path: &str, text: &str) {
        write_executable(&self.0.join(path), text);
    }

    /// `(exit code, standard output and error output)`.
    fn run(&self, arguments: &[&str]) -> (i32, String) {
        self.run_with(&[], arguments)
    }

    fn run_with(&self, variables: &[(&str, &Path)], arguments: &[&str]) -> (i32, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_pleamar-lint"));
        for name in ["LINT", "LINT_BASE", "LINT_ADD", "LINT_CACHE", "LINT_FAILURES"] {
            command.env_remove(name);
        }
        command
            .env("PLEAMAR_LINT_VENDOR", self.0.join("tools"))
            .env("PLEAMAR", self.0.join("tools/pleamar"))
            .env("FAKE_LOG", self.0.join("tool.log"))
            .env("FAKE_PLEAMAR_LOG", self.0.join("pleamar.log"))
            .envs(variables.iter().copied());
        let output = command.args(arguments).arg(&self.0).output().unwrap();
        (output.status.code().unwrap(), format!("{}{}", text(&output.stdout), text(&output.stderr)))
    }

    /// How many times the tool ran so far.
    fn tool_runs(&self) -> usize {
        fs::read_to_string(self.0.join("tool.log")).map_or(0, |log| log.lines().count())
    }

    fn pleamar_runs(&self) -> usize {
        fs::read_to_string(self.0.join("pleamar.log")).map_or(0, |log| log.lines().count())
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.1);
    }
}

#[test]
fn shell_check_reports_the_line_with_the_code_and_the_text() {
    let project = Project::new("shell-line", SHELL);
    project.write("bin/a.sh", "echo a\necho BAD\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.starts_with("high:\nbin/a.sh:2: shell-check: SC2086 bad word\n"), "{shown}");
}

#[test]
fn an_exception_and_the_baseline_silence_a_tool_finding() {
    let project = Project::new("shell-quiet", SHELL);
    project.write("bin/a.sh", "echo a\necho BAD\n");
    project.write("bin/b.sh", "echo b\n# pleamar-lint: allow shell-check -- needed\necho BAD\n");
    assert_eq!(project.run(&["--all"]).0, 1);
    let (code, shown) = project.run(&["--write-baseline"]);
    assert_eq!(code, 0, "{shown}");
    let runs = project.tool_runs();
    let (code, shown) = project.run(&["--all"]);
    assert_eq!((code, project.tool_runs()), (0, runs), "a file the baseline covers runs the tool again: {shown}");
    assert!(shown.contains("baseline"), "{shown}");
}

#[test]
fn an_unused_exception_of_a_tool_rule_is_reported() {
    let project = Project::new("shell-unused", SHELL);
    project.write("bin/a.sh", "# pleamar-lint: allow shell-check -- not needed\necho a\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("bin/a.sh:1: exception:"), "{shown}");
}

#[test]
fn the_output_is_kept_even_with_faults_and_a_changed_file_runs_again() {
    let project = Project::new("shell-kept", SHELL);
    project.write("bin/a.sh", "echo BAD\n");
    project.write("bin/b.sh", "echo b\n");
    let first = project.run(&["--all"]);
    assert_eq!((first.0, project.tool_runs()), (1, 2), "{}", first.1);
    let second = project.run(&["--all"]);
    assert_eq!((second.0, project.tool_runs()), (1, 2), "{}", second.1);
    assert_eq!(first.1, second.1);
    project.write("bin/b.sh", "echo changed\n");
    project.run(&["--all"]);
    assert_eq!(project.tool_runs(), 3);
    assert_eq!(project.run_with(&[], &["--all"]).0, 1);
    assert_eq!(project.run(&["--all"]).0, 1);
    assert_eq!(project.tool_runs(), 3);
}

/// A program that waits for `other` to have started, then does `then`: if they run one after the other, it fails.
fn waiting(own: &str, other: &str, then: &str) -> String {
    format!(
        "#!/bin/sh\n: > \"$FAKE_LOG.{own}\"\ntries=0\nuntil [ -e \"$FAKE_LOG.{other}\" ]; do\n\
         tries=$((tries + 1)); [ $tries -lt 100 ] || {{ echo alone >&2; exit 9; }}; sleep 0.1\ndone\n{then}\n"
    )
}

#[test]
fn the_definitions_are_made_while_the_other_rules_run() {
    let project = Project::new("side-by-side", &format!("{LUAU}{SHELL}"));
    project.script("tools/pleamar", &waiting("definitions", "shell", "cat \"$2\""));
    project.script("tools/shellcheck", &waiting("shell", "definitions", "exit 0"));
    project.write("bin/a.sh", "echo a\n");
    project.write("src/a.luau", "emit(\"known\")\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
}

#[test]
fn the_rules_of_a_scene_do_not_wait_for_the_other_rules() {
    let project = Project::new("no-barrier", &format!("{LUAU}{SHELL}"));
    project.script("tools/luau-lsp", &waiting("luau", "shell", "exit 0"));
    project.script("tools/shellcheck", &waiting("shell", "luau", "exit 0"));
    project.write("bin/a.sh", "echo a\n");
    project.write("src/a.luau", "emit(\"known\")\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
}

#[test]
fn lint_cache_off_runs_the_tool_again() {
    let project = Project::new("shell-off", SHELL);
    project.write("bin/a.sh", "echo a\n");
    project.run(&["--all"]);
    let off = Path::new("0");
    project.run_with(&[("LINT_CACHE", off)], &["--all"]);
    assert_eq!(project.tool_runs(), 2);
}

#[test]
fn a_sourced_file_that_changed_runs_the_tool_again() {
    let project = Project::new("shell-sourced", SHELL);
    project.write("bin/a.sh", ". ./lib.sh\necho a\n");
    project.write("lib.sh", "echo lib\n");
    assert_eq!(project.run(&["--all"]).0, 0);
    assert_eq!(project.run(&["--all"]).0, 0);
    assert_eq!(project.tool_runs(), 1);
    project.write("lib.sh", "echo BAD\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!((code, project.tool_runs()), (1, 2), "{shown}");
    assert!(shown.contains("bin/a.sh:2: shell-check: SC1090"), "{shown}");
}

#[test]
fn a_tool_that_was_replaced_runs_again() {
    let project = Project::new("shell-replaced", SHELL);
    project.write("bin/a.sh", "echo a\n");
    project.run(&["--all"]);
    project.script("tools/shellcheck", &format!("{FAKE_SHELLCHECK}# another version\n"));
    project.run(&["--all"]);
    assert_eq!(project.tool_runs(), 2);
}

#[test]
fn options_reach_the_tool_and_a_shebang_keeps_the_dialect() {
    let configuration = "[rules.shell-check]\nfiles = [\"bin/*.sh\"]\n[rules.shell-check.options]\n\
                         severity = \"info\"\nshell = \"dash\"\nexclude_codes = [\"SC2034\"]\n";
    let project = Project::new("shell-options", configuration);
    project.write("bin/plain.sh", "echo a\n");
    project.write("bin/shebang.sh", "#!/bin/bash\necho a\n");
    project.run(&["--all"]);
    let log = fs::read_to_string(project.0.join("tool.log")).unwrap();
    let plain = log.lines().find(|line| line.ends_with("./bin/plain.sh")).unwrap();
    let shebang = log.lines().find(|line| line.ends_with("./bin/shebang.sh")).unwrap();
    assert!(plain.contains("--severity=info") && plain.contains("--shell=dash") && plain.contains("--exclude=2034"));
    assert!(!shebang.contains("--shell"), "{shebang}");
}

#[test]
fn luau_types_reports_an_unknown_event_and_keeps_its_output() {
    let project = Project::new("luau-event", LUAU);
    project.write("src/a.luau", "emit(\"known\")\nemit(\"unknown\")\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.starts_with("high:\nsrc/a.luau:2: luau-types: TypeError: unknown event unknown\n"), "{shown}");
    project.run(&["--all"]);
    assert_eq!((project.tool_runs(), project.pleamar_runs()), (1, 1));
}

#[test]
fn a_required_module_that_changed_runs_the_tool_again() {
    let project = Project::new("luau-module", LUAU);
    project.write("src/a.luau", "local m = require(\"mod\")\nreturn m\n");
    project.write("mod.luau", "return 1\n");
    assert_eq!(project.run(&["--all"]).0, 0);
    assert_eq!(project.run(&["--all"]).0, 0);
    assert_eq!(project.tool_runs(), 1);
    project.write("mod.luau", "return BAD\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!((code, project.tool_runs()), (1, 2), "{shown}");
    assert!(shown.contains("module is bad"), "{shown}");
}

#[test]
fn changed_definitions_make_them_again_and_run_the_tool_again() {
    let project = Project::new("luau-definitions", LUAU);
    project.write("src/a.luau", "emit(\"later\")\n");
    assert_eq!(project.run(&["--all"]).0, 1);
    assert_eq!(project.run(&["--all"]).0, 1);
    assert_eq!((project.tool_runs(), project.pleamar_runs()), (1, 1));
    project.write("menu.plm", "known\nlater\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!((code, project.tool_runs(), project.pleamar_runs()), (0, 2, 2), "{shown}");
}

#[test]
fn a_changed_pleamar_program_makes_the_definitions_again() {
    let project = Project::new("luau-program", LUAU);
    project.write("src/a.luau", "emit(\"known\")\n");
    project.run(&["--all"]);
    project.script("tools/pleamar", &format!("{FAKE_PLEAMAR}# another version\n"));
    project.run(&["--all"]);
    assert_eq!(project.pleamar_runs(), 2);
}

#[test]
fn ignored_diagnostics_are_left_out() {
    let configuration = format!("{LUAU}ignore = [\"TypeError\"]\n");
    let project = Project::new("luau-ignore", &configuration);
    project.write("src/a.luau", "emit(\"unknown\")\n");
    assert_eq!(project.run(&["--all"]).0, 0);
}

#[test]
fn a_missing_tool_is_an_error_that_says_how_to_install_it() {
    let project = Project::new("missing", SHELL);
    project.write("bin/a.sh", "echo a\n");
    fs::remove_file(project.0.join("tools/shellcheck")).unwrap();
    // The `PATH` may hold one: the test gives an empty one.
    let (code, shown) = project.run_with(&[("PATH", Path::new(""))], &["--all"]);
    assert_eq!(code, 2, "{shown}");
    assert_eq!(shown.lines().count(), 1, "{shown}");
    assert!(shown.contains("`shellcheck` not found") && shown.contains("vendor/install.sh"), "{shown}");
}

#[test]
fn a_failing_tool_and_an_unreadable_output_are_errors_not_green() {
    let project = Project::new("broken", SHELL);
    project.write("bin/a.sh", "echo a\n");
    project.script("tools/shellcheck", "#!/bin/sh\necho 'something else'\nexit 1\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!((code, shown.lines().count()), (2, 1), "{shown}");
    assert!(shown.contains("unreadable") && shown.contains("vendor/install.sh"), "{shown}");
    project.script("tools/shellcheck", "#!/bin/sh\necho 'cannot' >&2\nexit 4\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 2, "{shown}");
    assert!(shown.contains("failed"), "{shown}");
}

#[test]
fn an_unreadable_kept_output_is_not_believed() {
    let project = Project::new("corrupt", SHELL);
    project.write("bin/a.sh", "echo BAD\n");
    assert_eq!(project.run(&["--all"]).0, 1);
    let folder = project.0.join(".git/pleamar-lint/output");
    for entry in fs::read_dir(&folder).unwrap().flatten() {
        fs::write(entry.path(), "garbage\n0\n").unwrap();
    }
    let (code, shown) = project.run(&["--all"]);
    assert_eq!((code, project.tool_runs()), (1, 2), "{shown}");
}

#[test]
fn a_configuration_file_in_a_folder_above_the_project_runs_the_tool_again() {
    for (index, name) in [".config.luau", ".luaurc", ".robloxrc"].into_iter().enumerate() {
        let (project, outer) = Project::nested(&format!("above{index}"), LUAU);
        project.write("src/a.luau", "emit(\"known\")\n");
        assert_eq!(project.run(&["--all"]).0, 0);
        assert_eq!(project.run(&["--all"]).0, 0);
        assert_eq!(project.tool_runs(), 1, "{name}: the output was not kept");
        fs::write(outer.join(name), "{}\n").unwrap();
        let (code, shown) = project.run(&["--all"]);
        assert_eq!((code, project.tool_runs()), (0, 2), "{name} added above the project: {shown}");
        fs::write(outer.join(name), "{\"changed\": true}\n").unwrap();
        project.run(&["--all"]);
        assert_eq!(project.tool_runs(), 3, "{name} changed");
        fs::remove_file(outer.join(name)).unwrap();
        project.run(&["--all"]);
        assert_eq!(project.tool_runs(), 3, "{name} removed: the output of the state before is kept");
    }
}

#[test]
fn errors_come_in_the_same_order_at_every_run() {
    let project = Project::new("order", &format!("{LUAU}{SHELL}"));
    project.write("src/a.luau", "emit(\"known\")\n");
    project.write("bin/a.sh", "echo a\n");
    project.script("tools/pleamar", "#!/bin/sh\nexit 3\n");
    // The slowest to fail is still the first told: the rules without a scene come before the others.
    project.script("tools/shellcheck", "#!/bin/sh\nsleep 0.2\nexit 3\n");
    for _ in 0..3 {
        let (code, shown) = project.run(&["--all"]);
        let errors: Vec<&str> =
            shown.lines().filter_map(|line| line.strip_prefix("pleamar-lint: error: rule `")).collect();
        assert_eq!(code, 2, "{shown}");
        assert!(
            matches!(errors[..], [first, second]
            if first.starts_with("shell-check`") && second.starts_with("luau-types`")),
            "{shown}"
        );
    }
}

#[test]
fn the_first_unreadable_file_is_the_one_told() {
    let project = Project::new("unreadable", "[rules.whitespace]\nfiles = [\"bin/*.sh\"]\n");
    for number in 10..50 {
        project.write(&format!("bin/{number}.sh"), "echo a\n");
    }
    for path in ["bin/20.sh", "bin/21.sh", "bin/40.sh"] {
        fs::set_permissions(project.0.join(path), fs::Permissions::from_mode(0o000)).unwrap();
    }
    if fs::read(project.0.join("bin/20.sh")).is_ok() {
        return; // The administrator reads everything.
    }
    for _ in 0..5 {
        let (code, shown) = project.run(&["--all"]);
        assert!(code == 2 && shown.contains("bin/20.sh") && !shown.contains("bin/21.sh"), "{code} {shown}");
    }
}

#[test]
fn a_tool_that_cannot_run_does_not_hide_the_other_faults() {
    let configuration = format!("{LUAU}[rules.whitespace]\nfiles = [\"bin/*.sh\"]\n");
    let project = Project::new("hidden", &configuration);
    project.write("src/a.luau", "emit(\"known\")\n");
    project.write("bin/a.sh", "echo a \n");
    project.script("tools/pleamar", "#!/bin/sh\necho 'no scene' >&2\nexit 3\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 2, "{shown}");
    let lines: Vec<&str> = shown.lines().collect();
    assert!(lines.get(1).is_some_and(|line| line.starts_with("bin/a.sh:1: whitespace:")), "{shown}");
    assert!(lines.last().is_some_and(|line| line.starts_with("pleamar-lint: error: rule `luau-types`:")), "{shown}");
    assert!(!shown.contains("ok ("), "a green line: {shown}");
    // Not kept as clean: the next run says it again.
    let (code, again) = project.run(&["--all"]);
    assert_eq!((code, again.as_str()), (2, shown.as_str()));
    // No baseline for a run that could not judge every rule.
    let (code, refused) = project.run(&["--write-baseline"]);
    assert_eq!(code, 2, "{refused}");
    assert!(refused.contains("luau-types"), "{refused}");
    assert!(!project.0.join(".pleamar-lint/baseline.toml").exists());
    // `LINT_FAILURES=1` runs the failed rule again, once the scene works.
    project.script("tools/pleamar", FAKE_PLEAMAR);
    project.write("bin/a.sh", "echo a\n");
    let (code, fixed) = project.run_with(&[("LINT_FAILURES", Path::new("1"))], &["--all"]);
    assert_eq!((code, project.tool_runs()), (0, 1), "{fixed}");
}

#[test]
fn a_failing_pleamar_is_an_error() {
    let project = Project::new("no-pleamar", LUAU);
    project.write("src/a.luau", "emit(\"known\")\n");
    project.script("tools/pleamar", "#!/bin/sh\necho 'no scene' >&2\nexit 3\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 2, "{shown}");
    assert!(shown.contains("luau-types") && shown.contains("failed"), "{shown}");
}

/// What the project says when its `pleamar` is `script`.
fn said_with_pleamar(name: &str, script: &str) -> String {
    let project = Project::new(name, LUAU);
    project.write("src/a.luau", "emit(\"known\")\n");
    project.script("tools/pleamar", script);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 2, "{shown}");
    shown
}

#[test]
fn the_first_line_that_says_something_is_the_cause_of_a_failing_pleamar() {
    let shown = said_with_pleamar("blank-line", "#!/bin/sh\nprintf '\\n  \\nthe cause\\nmore\\n' >&2\nexit 3\n");
    assert!(shown.contains("failed: the cause") && !shown.contains("more"), "{shown}");
}

#[test]
fn a_pleamar_stopped_by_a_signal_is_told_with_its_number() {
    let shown = said_with_pleamar("signal", "#!/bin/sh\nprintf '\\nstack overflow\\n' >&2\nkill -ABRT $$\n");
    assert!(shown.contains("was stopped by signal 6: stack overflow"), "{shown}");
}

/// How many times `html` is declared in the definitions given to `luau-lsp`, when the engine writes `text`.
fn html_declarations(name: &str, text: &str) -> usize {
    let project = Project::new(name, LUAU);
    project.write("src/a.luau", "emit(\"known\")\n");
    project.write("menu.plm", text);
    let keep = "#!/bin/sh\nfor argument; do case $argument in --definitions=*) cp \"${argument#--definitions=}\" seen ;; esac; done\n";
    project.script("tools/luau-lsp", keep);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
    let seen = fs::read_to_string(project.0.join("seen")).unwrap();
    seen.lines().filter(|line| line.starts_with("declare html:")).count()
}

#[test]
fn the_functions_of_the_documents_are_declared_once() {
    assert_eq!(html_declarations("html-absent", "known\n"), 1);
    assert_eq!(html_declarations("html-present", "known\ndeclare html: {\n}\n"), 1);
}

/// A program downloaded into `<skill>/target/release/` runs the tools of `<skill>/vendor/`.
#[test]
fn a_program_placed_in_a_skill_folder_runs_the_tools_of_that_folder() {
    let project = Project::new("downloaded", SHELL);
    project.write("bin/a.sh", "echo BAD\n");
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    project.script(&format!("skill/vendor/{platform}/shellcheck"), FAKE_SHELLCHECK);
    let program = project.0.join("skill/target/release/pleamar-lint");
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    program_copy::copy_program(&program, "");
    let output = Command::new(program)
        .env_remove("PLEAMAR_LINT_VENDOR")
        .env("FAKE_LOG", project.0.join("tool.log"))
        .arg("--all")
        .arg(&project.0)
        .output()
        .unwrap();
    let shown = text(&output.stdout);
    assert!(shown.contains("bin/a.sh:1: shell-check: SC2086 bad word"), "{shown}");
    assert_eq!(project.tool_runs(), 1, "the tool of the skill folder");
}

/// With the real tools of `vendor/install.sh`: a variable left unquoted, then an unknown event.
#[test]
#[ignore = "needs the real tools: vendor/install.sh, and pleamar (PLEAMAR)"]
fn real_tools_find_an_unquoted_variable_and_an_unknown_event() {
    let vendor = Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/linux-x86_64");
    let configuration = "[rules.shell-check]\nfiles = [\"bin/*.sh\"]\n[rules.shell-check.options]\nseverity = \"info\"\n\
        [rules.luau-types]\nfiles = [\"src/*.luau\"]\n[rules.luau-types.options]\nscene = \"menu.plm\"\n";
    let project = Project::new("real", configuration);
    project.write("bin/a.sh", "#!/bin/sh\nx=$1\necho $x\n");
    project.write("menu.plm", "scene Menu {\n    surface { size: 300, 60; anchor: top; margin: 60; screens: \"HDMI-A-1\" }\n    event go\n}\n");
    project.write("src/a.luau", "--!strict\nemit(\"inexistant\")\n");
    let pleamar = std::env::var_os("PLEAMAR").map(PathBuf::from).unwrap();
    let (code, shown) = project.run_with(&[("PLEAMAR_LINT_VENDOR", &vendor), ("PLEAMAR", &pleamar)], &["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("bin/a.sh:3: shell-check: SC2086"), "{shown}");
    assert!(shown.contains("src/a.luau:2: luau-types: TypeError:"), "{shown}");
}

/// With the real tools: the row given to `emit` and the functions of `html` are known and checked, though
/// `pleamar --luau-types` leaves them out. It fails when the engine writes the declaration of `emit` otherwise.
#[test]
#[ignore = "needs the real tools: vendor/install.sh, and pleamar (PLEAMAR)"]
fn real_tools_know_the_row_of_an_event_and_the_functions_of_the_documents() {
    let vendor = Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/linux-x86_64");
    let project = Project::new("real-html", LUAU);
    project
        .write("menu.plm", "scene Menu {\n    surface { size: 300, 60; anchor: top; margin: 60 }\n    event go\n}\n");
    let calls = "html.post(\"app\", \"pong\", 1)\nhtml.post(\"app\", \"pong\")\nhtml.theme(\"app\", {})\nhtml.restart(\"app\")\n";
    let wrong = "html.restart(1)\nhtml.close(\"app\")\nemit(1)\nemit(\"gone\")\nemit(\"go\", 1, 2)\n";
    let emits = "emit(\"go\", { a = 1 }, \"r0\")\nemit(\"go\")\n";
    project.write("src/a.luau", &format!("--!strict\n{calls}{emits}{wrong}"));
    let pleamar = std::env::var_os("PLEAMAR").map(PathBuf::from).unwrap();
    let (code, shown) =
        project.run_with(&[("PLEAMAR_LINT_VENDOR", &vendor), ("PLEAMAR", &pleamar)], &["--all", "--each"]);
    assert_eq!(code, 1, "{shown}");
    let faults: Vec<&str> = shown.lines().filter(|line| line.contains(": luau-types: ")).collect();
    let lines: Vec<&str> = faults.iter().filter_map(|fault| fault.split(':').nth(1)).collect();
    assert_eq!(lines, ["8", "9", "10", "11", "12"], "{shown}");
}

const INSTALLED: &str = "[[project.installed]]\nfrom = \"widgets\"\nto = \"shell\"\n\n";

/// A program run on the installed copy: what it says is told on the file of the project and kept, and nothing is left.
#[test]
fn a_tool_reads_the_installed_copy_and_its_output_is_kept() {
    let rule = "[rules.shell-check]\nfiles = [\"widgets/*.sh\"]\n";
    let project = Project::new("installed", &format!("{INSTALLED}{rule}"));
    // Finds a fault only when the script is beside what is in `shell`.
    project.script(
        "tools/shellcheck",
        "#!/bin/sh\nfor argument; do last=$argument; done\necho \"$last\" >> \"$FAKE_LOG\"\n\
         grep -q STOP \"$last\" && { echo \"stopped\" >&2; exit 4; }\n\
         [ -f \"$(dirname \"$last\")/lib/common.sh\" ] || exit 0\n\
         echo \"$last:1:1: warning: found from $PWD/shell [SC1000]\"\nexit 1\n",
    );
    project.write("widgets/a.sh", "echo a\n");
    project.write("shell/lib/common.sh", "A=1\n");
    let temporary = project.0.join("temporary");
    fs::create_dir(&temporary).unwrap();
    let run = |arguments: &[&str]| project.run_with(&[("TMPDIR", &temporary)], arguments);
    let first = run(&["--all"]);
    assert!(first.0 == 1 && first.1.contains("widgets/a.sh:1: shell-check: SC1000 found from"), "{}", first.1);
    assert!(!first.1.contains("temporary"), "{}", first.1);
    assert_eq!((run(&["--all"]), project.tool_runs()), (first, 1), "the output is not kept");
    project.write("widgets/a.sh", "echo b\n");
    let (code, shown) = run(&["--all"]);
    assert!(code == 1 && shown.contains("widgets/a.sh:1: shell-check"), "{shown}");
    project.write("widgets/a.sh", "STOP\n");
    assert_eq!(run(&["--all"]).0, 2);
    assert_eq!(fs::read_dir(&temporary).unwrap().count(), 0, "a copy is left");
    assert!(!project.0.join("shell/a.sh").exists());
    assert_eq!(fs::read_to_string(project.0.join("tool.log")).unwrap().lines().last(), Some("./shell/a.sh"));
}

/// A file installed at several places is judged at each: a fault that the first does not have says where, once.
#[test]
fn a_file_is_judged_at_every_place_it_takes() {
    let table = |from: &str| {
        let folder = |to: &str| format!("[[project.installed]]\nfrom = \"{from}\"\nto = \"{to}\"\n\n");
        let folders = ["one", "two", "three"].map(folder).concat();
        format!("{folders}[rules.shell-check]\nfiles = [\"{from}/*.sh\"]\n")
    };
    let project = Project::new("two-places", &table("widgets"));
    project.script(
        "tools/shellcheck",
        "#!/bin/sh\nfor argument; do last=$argument; done\necho \"$last\" >> \"$FAKE_LOG\"\n\
         echo \"$last:1:1: warning: everywhere [SC1000]\"\n\
         [ -f \"$(dirname \"$last\")/bad\" ] && echo \"$last:1:1: warning: only here [SC2000]\"\nexit 1\n",
    );
    project.write("widgets/a.sh", "echo a\n");
    project.write("two/bad", "");
    project.write("three/bad", "");
    let (_, shown) = project.run(&["--all"]);
    assert_eq!((shown.matches("SC1000").count(), shown.matches("SC2000").count()), (1, 1), "{shown}");
    let line = shown.lines().find(|line| line.contains("SC2000")).unwrap();
    assert!(line.starts_with("widgets/a.sh:1:") && line.ends_with("(once installed as `two/a.sh`)"), "{shown}");
    assert_eq!((project.run(&["--all"]).1, project.tool_runs()), (shown.clone(), 3), "the output is not kept");
    // The same places taken from another folder: what was kept names the new one.
    fs::rename(project.0.join("widgets"), project.0.join("gadgets")).unwrap();
    project.write(".pleamar-lint/config.toml", &table("gadgets"));
    assert_eq!(project.run(&["--all"]).1, shown.replace("widgets", "gadgets"));
}

/// A scene installed at two places has the events of what is beside it at each: a file is checked with the scene nearest
/// to it, and one that is near none with both.
#[test]
fn a_file_is_checked_with_the_scene_at_each_of_its_places() {
    let folder = |to: &str| format!("[[project.installed]]\nfrom = \"widgets\"\nto = \"{to}\"\n\n");
    let rule = "[rules.luau-types]\nfiles = [\"widgets/*.luau\", \"src/*.luau\"]\n\
        [rules.luau-types.options]\nscene = \"widgets/w.plm\"\n";
    let project = Project::new("two-scenes", &format!("{}{}{rule}", folder("one"), folder("two")));
    project.script("tools/pleamar", &format!("{FAKE_PLEAMAR}cat \"$(dirname \"$2\")/kit.plm\"\n"));
    project.write("widgets/w.plm", "known\n");
    project.write("one/kit.plm", "first\n");
    project.write("two/kit.plm", "second\n");
    project.write("widgets/m.luau", "emit(\"known\")\nemit(\"first\")\nemit(\"second\")\nemit(\"none\")\n");
    project.write("src/x.luau", "emit(\"first\")\nemit(\"second\")\nemit(\"none\")\n");
    let (code, shown) = project.run(&["--all"]);
    let faults: Vec<&str> = shown.lines().filter(|line| line.contains("TypeError")).collect();
    let expected = [
        "src/x.luau:1: luau-types: TypeError: unknown event first (with its scene once installed as `two/w.plm`)",
        "src/x.luau:2: luau-types: TypeError: unknown event second",
        "src/x.luau:3: luau-types: TypeError: unknown event none",
        "widgets/m.luau:2: luau-types: TypeError: unknown event first (once installed as `two/m.luau`)",
        "widgets/m.luau:3: luau-types: TypeError: unknown event second",
        "widgets/m.luau:4: luau-types: TypeError: unknown event none",
    ];
    assert_eq!((code, faults), (1, expected.to_vec()), "{shown}");
    assert_eq!((project.run(&["--all"]).1, project.tool_runs(), project.pleamar_runs()), (shown, 4, 2));
    // The same events at both places: a file near none is checked once.
    project.write("two/kit.plm", "first\n");
    let (_, shown) = project.run(&["--all"]);
    assert!(!shown.contains("event first") && !shown.contains("installed as"), "{shown}");
    assert_eq!((shown.matches("event second").count(), project.tool_runs()), (2, 5), "{shown}");
    // Definitions that cannot be made at one place only: the place is told.
    project.script("tools/pleamar", "#!/bin/sh\ncase $2 in ./two/*) echo refused >&2; exit 1 ;; esac\ncat \"$2\"\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 2, "{shown}");
    assert!(shown.contains("refused (once installed as `two/w.plm`)"), "{shown}");
}

/// The scene that is in the root of the installed project is nearer to a file of the root than one of a folder.
#[test]
fn the_scene_of_the_root_is_the_nearest_to_a_file_of_the_root() {
    let folder = |to: &str| format!("[[project.installed]]\nfrom = \"widgets\"\nto = \"{to}\"\n\n");
    let rule = "[rules.luau-types]\nfiles = [\"**/*.luau\"]\noptions = { scene = \"widgets/w.plm\" }\n";
    let project = Project::new("root-scene", &format!("{}{}{rule}", folder("shell"), folder(".")));
    project.script("tools/pleamar", &format!("{FAKE_PLEAMAR}cat \"$(dirname \"$2\")/kit.plm\"\n"));
    project.write("widgets/w.plm", "known\n");
    project.write("shell/kit.plm", "known\n");
    project.write("kit.plm", "root\n");
    project.write("src/x.luau", "emit(\"root\")\n");
    project.write("shell/in/y.luau", "emit(\"root\")\n");
    let (_, shown) = project.run(&["--all"]);
    let faults: Vec<&str> = shown.lines().filter(|line| line.contains("TypeError")).collect();
    assert_eq!(faults, ["shell/in/y.luau:1: luau-types: TypeError: unknown event root"], "{shown}");
}

/// luau-lsp lists the events of the scene in its message, and they are not the same at each place.
#[test]
fn a_fault_at_every_place_is_told_once_whatever_events_it_lists() {
    let folder = |to: &str| format!("[[project.installed]]\nfrom = \"widgets\"\nto = \"{to}\"\n\n");
    let rule = "[rules.luau-types]\nfiles = [\"widgets/*.luau\"]\noptions = { scene = \"widgets/w.plm\" }\n";
    let project = Project::new("listed-events", &format!("{}{}{rule}", folder("one"), folder("two")));
    project.script("tools/pleamar", "#!/bin/sh\ncat \"$(dirname \"$2\")/kit.plm\"\n");
    let luau = r#"#!/bin/sh
for argument; do case $argument in --definitions=*) definitions=${argument#--definitions=} ;; *) last=$argument ;; esac; done
echo "$last(1,6): TypeError: Expected this to be '\"demo\" | \"$(head -n 1 "$definitions")\"', but got '\"none\"'" >&2
exit 1
"#;
    project.script("tools/luau-lsp", luau);
    project.write("widgets/w.plm", "");
    project.write("one/kit.plm", "first\n");
    project.write("two/kit.plm", "second\n");
    project.write("widgets/m.luau", "--!strict\n");
    let (code, shown) = project.run(&["--all"]);
    let faults: Vec<&str> = shown.lines().filter(|line| line.contains("TypeError")).collect();
    assert_eq!((code, faults.len()), (1, 1), "{shown}");
    assert!(faults[0].contains("\"first\"") && !faults[0].contains("installed"), "{shown}");
}

/// What only another place shows: a fault in a file that is not the one given names both, and files that are strict at
/// their first place only are asked about.
#[test]
fn what_only_another_place_shows_is_told_with_it() {
    let folder = |to: &str| format!("[[project.installed]]\nfrom = \"widgets\"\nto = \"{to}\"\n\n");
    let rules = "[rules.scene-check]\nfiles = [\"**/*.plm\"]\n\n[rules.luau-types]\nfiles = [\"widgets/*.luau\"]\n\
        [rules.luau-types.options]\nscene = \"./widgets/w.plm\"\n";
    let project = Project::new("other-place", &format!("{}{}{rules}", folder("one"), folder("two")));
    let check = "case $1$2 in --check./two/*) printf 'part.plm:1:5: unknown word\\n   1 | x\\n       ^\\n' >&2; exit 1 ;; \
        --check*) exit 0 ;; esac";
    project.script("tools/pleamar", &format!("#!/bin/sh\n{check}\ncat \"$2\"\n"));
    project.write("widgets/w.plm", "scene W {\n}\n");
    project.write("part.plm", "let x = 1\n");
    project.write("widgets/m.luau", "local a = 1\n");
    project.write("one/.luaurc", "{ \"languageMode\": \"strict\" }\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    let line = shown.lines().find(|line| line.starts_with("part.plm:1:")).unwrap_or_default();
    assert!(line.ends_with("(with `widgets/w.plm` once installed as `two/w.plm`)"), "{shown}");
    let asked = |shown: &str| shown.lines().find(|line| line.contains("strict mode")).map(str::to_owned);
    let doubt = asked(&shown).unwrap_or_default();
    assert!(doubt.contains("1 of 1 files") && doubt.ends_with("(once installed as `two/m.luau`)"), "{shown}");
    project.write("two/.luaurc", "{ \"languageMode\": \"strict\" }\n");
    assert_eq!(asked(&project.run(&["--all"]).1), None);
}

/// Stopped while a program runs, by a signal that nothing can catch: the copy goes all the same.
#[test]
fn a_run_that_is_killed_leaves_no_copy() {
    let project = Project::new("killed", &format!("{INSTALLED}[rules.shell-check]\nfiles = [\"widgets/*.sh\"]\n"));
    project.script("tools/shellcheck", "#!/bin/sh\n: > \"$FAKE_LOG\"\nexec sleep 3\n");
    project.write("widgets/a.sh", "echo a\n");
    let temporary = project.0.join("temporary");
    fs::create_dir(&temporary).unwrap();
    let copies = || fs::read_dir(&temporary).unwrap().count();
    let wait_for = |is_done: &dyn Fn() -> bool| {
        (0..500).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            is_done()
        })
    };
    let mut lint = std::process::Command::new(env!("CARGO_BIN_EXE_pleamar-lint"))
        .arg("--all")
        .arg(&project.0)
        .env("PLEAMAR_LINT_VENDOR", project.0.join("tools"))
        .env("FAKE_LOG", project.0.join("tool.log"))
        .env("TMPDIR", &temporary)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let is_started = wait_for(&|| project.0.join("tool.log").exists());
    let before = copies();
    lint.kill().unwrap();
    lint.wait().unwrap();
    assert!(is_started && before == 1, "{is_started} {before}");
    assert!(wait_for(&|| copies() == 0), "a copy is left");
}

/// With the real tools: a scene, the definitions of its events and a script find what they name from the place where they
/// are installed, and their faults are told where they are kept. A settings file above the project still counts.
#[test]
#[ignore = "needs the real tools: vendor/install.sh, and pleamar (PLEAMAR)"]
fn real_tools_judge_the_installed_place() {
    let vendor = Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/linux-x86_64");
    let pleamar = std::env::var_os("PLEAMAR").map(PathBuf::from).unwrap();
    let rules = "[rules.scene-check]\nfiles = [\"**/*.plm\", \"**/*.luau\"]\n[rules.shell-check]\nfiles = [\"widgets/*.sh\"]\n\
        [rules.luau-types]\nfiles = [\"widgets/*.luau\"]\n[rules.luau-types.options]\nscene = \"widgets/w.plm\"\n";
    let (project, outer) = Project::nested("real-installed", &format!("{INSTALLED}{rules}"));
    fs::create_dir(outer.join("common")).unwrap();
    fs::write(outer.join("common/out.plm"), "library Out {\n    component Far() {\n        group { }\n    }\n}\n")
        .unwrap();
    fs::write(outer.join(".luaurc"), "{ \"languageMode\": \"strict\" }\n").unwrap();
    project.write("menu.plm", "scene Menu {\n    surface { size: 300, 60; anchor: top }\n}\n");
    project.write("shell/lib/kit.plm", "library Kit {\n    component Dot() {\n        group { }\n    }\n}\n");
    project.write("shell/lib/common.sh", "#!/bin/sh\nCOMMON=1\n");
    let scene = "import \"lib/kit.plm\"\nimport \"../../common/out.plm\"\nscene W {\n    surface { size: 300, 60; anchor: top }\n    event go\n    Dot()\n    Far()\n}\n";
    project.write("widgets/w.plm", scene);
    // Only strict mode sees that `f` adds a number to a string.
    let logic = "emit(\"go\")\nemit(\"gone\")\nlocal function f(a)\n    return a + 1\nend\nf(\"x\")\n";
    project.write("widgets/m.luau", logic);
    project.write("widgets/s.sh", "#!/bin/sh\n. ./lib/common.sh\necho \"$COMMON\" \"$unknown\"\n");
    let run = || project.run_with(&[("PLEAMAR_LINT_VENDOR", &vendor), ("PLEAMAR", &pleamar)], &["--all", "--each"]);
    let (code, shown) = run();
    assert_eq!(code, 1, "{shown}");
    let faults: Vec<&str> =
        shown.lines().filter(|line| line.starts_with("widgets/") || line.starts_with("shell/")).collect();
    assert_eq!(faults.len(), 4, "{shown}");
    assert!(shown.contains("widgets/m.luau:2: luau-types: TypeError:"), "{shown}");
    assert!(shown.contains("widgets/m.luau:3: luau-types: TypeError: Consider placing"), "{shown}");
    assert!(shown.contains("widgets/m.luau:6: luau-types: TypeError:"), "{shown}");
    assert!(shown.contains("widgets/s.sh:3: shell-check: SC2154"), "{shown}");
    project.write("widgets/w.plm", &scene.replace("Dot()", "Dat()"));
    let (_, shown) = run();
    assert!(shown.contains("widgets/w.plm:6: scene-check: I don't know what 'Dat' is"), "{shown}");
    // A file named by its own place, though it is judged at the one it takes.
    project.write("widgets/w.plm", scene);
    project.write("widgets/own.plm", "library Own {\n    component Bad() {\n        nothing { }\n    }\n}\n");
    let menu = "import \"widgets/own.plm\"\nscene Menu {\n    surface { size: 300, 60; anchor: top }\n    Bad()\n}\n";
    project.write("menu.plm", menu);
    let (_, shown) = run();
    assert!(shown.contains("widgets/own.plm:3: scene-check:"), "{shown}");
    fs::remove_file(project.0.join("widgets/own.plm")).unwrap();
    project.write("menu.plm", "scene Menu {\n    surface { size: 300, 60; anchor: top }\n}\n");
    // A scene that git ignores, and a link to a scene: each finds what is installed beside its place in the copy.
    let part = "import \"lib/kit.plm\"\nlibrary Part {\n    component Two() {\n        Dot()\n    }\n}\n";
    project.write("widgets/part.plm", part);
    project.write(".gitignore", "made/\n");
    let made = "import \"../shell/part.plm\"\nlibrary Made {\n    component Three() {\n        Two()\n    }\n}\n";
    project.write("made/deep.plm", made);
    let menu = "import \"made/deep.plm\"\nscene Menu {\n    surface { size: 300, 60; anchor: top }\n    Three()\n}\n";
    project.write("menu.plm", menu);
    std::os::unix::fs::symlink("widgets/w.plm", project.0.join("linked.plm")).unwrap();
    let (_, shown) = run();
    assert!(!shown.contains("scene-check"), "{shown}");
    fs::remove_file(project.0.join("linked.plm")).unwrap();
    fs::remove_file(project.0.join("widgets/part.plm")).unwrap();
    project.write("menu.plm", "scene Menu {\n    surface { size: 300, 60; anchor: top }\n}\n");
    // Without the table, neither the library nor the definitions of the scene are found.
    project.write("widgets/w.plm", scene);
    project.write(".pleamar-lint/config.toml", rules);
    let (_, shown) = run();
    for missing in ["scene-check: cannot find 'lib/kit.plm'", "rule `luau-types`"] {
        assert!(shown.contains(missing), "{missing}: {shown}");
    }
}

/// With the real tools: a scene installed at two places, where the library beside it declares another event.
#[test]
#[ignore = "needs the real tools: vendor/install.sh, and pleamar (PLEAMAR)"]
fn real_tools_know_the_events_of_a_scene_at_each_place() {
    let vendor = Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/linux-x86_64");
    let pleamar = std::env::var_os("PLEAMAR").map(PathBuf::from).unwrap();
    let folder = |to: &str| format!("[[project.installed]]\nfrom = \"widgets\"\nto = \"{to}\"\n\n");
    let rule = "[rules.luau-types]\nfiles = [\"widgets/*.luau\"]\noptions = { scene = \"widgets/w.plm\" }\n";
    let project = Project::new("real-scenes", &format!("{}{}{rule}", folder("one"), folder("two")));
    for (place, event) in [("one", "first"), ("two", "second")] {
        let library =
            format!("library Kit {{\n    event {event}\n    component Dot() {{\n        group {{ }}\n    }}\n}}\n");
        project.write(&format!("{place}/lib/kit.plm"), &library);
    }
    let scene = "import \"lib/kit.plm\"\nscene W {\n    surface { size: 300, 60; anchor: top }\n    Dot()\n}\n";
    project.write("widgets/w.plm", scene);
    project.write("widgets/m.luau", "--!strict\nemit(\"first\")\nemit(\"second\")\nemit(\"none\")\n");
    let variables: [(&str, &Path); 2] = [("PLEAMAR_LINT_VENDOR", &vendor), ("PLEAMAR", &pleamar)];
    let (code, shown) = project.run_with(&variables, &["--all", "--each"]);
    let faults: Vec<&str> = shown.lines().filter(|line| line.starts_with("widgets/")).collect();
    assert!(code == 1 && faults.len() == 3, "{shown}");
    assert!(faults[0].starts_with("widgets/m.luau:2:") && faults[0].ends_with("(once installed as `two/m.luau`)"));
    assert!(faults[1].starts_with("widgets/m.luau:3:") && !faults[1].contains("installed"), "{shown}");
    // Wrong at both places, with another list of events in the message: one fault.
    assert!(faults[2].starts_with("widgets/m.luau:4:") && !faults[2].contains("installed"), "{shown}");
}

/// A copy of `vendor/install.sh` in its own folder, run against a local mirror.
fn install(folder: &Path, mirror: &Path) -> (Option<i32>, String) {
    let script = folder.join("install.sh");
    fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/install.sh"), &script).unwrap();
    let output = std::process::Command::new("sh")
        .arg(&script)
        .env("VENDOR_MIRROR", format!("file://{}", mirror.display()))
        .output()
        .unwrap();
    let shown = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    (output.status.code(), shown)
}

#[test]
fn an_archive_with_another_fingerprint_is_refused_and_tools_in_place_are_not_downloaded_again() {
    let folder = std::env::temp_dir().join(format!("pleamar-lint-install-{}", std::process::id()));
    let mirror = folder.join("mirror");
    let script = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/install.sh")).unwrap();
    let pinned = |variable: &str| {
        let found = script.lines().find_map(|line| line.strip_prefix(variable)?.strip_prefix('='));
        found.unwrap().to_owned()
    };
    let releases = mirror.join("luau-lang/luau/releases/download").join(pinned("LUAU_VERSION"));
    fs::create_dir_all(&releases).unwrap();
    fs::write(releases.join("luau-ubuntu.zip"), "not the archive").unwrap();
    let target = folder.join("linux-x86_64");
    fs::create_dir_all(&target).unwrap();
    let place = |name: &str, fingerprint: String| {
        let tool = target.join(name);
        fs::write(&tool, "").unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(target.join(format!("{name}.sha256")), format!("{fingerprint}\n")).unwrap();
    };
    place("luau-lsp", pinned("LUAU_LSP_SHA256"));
    let (code, shown) = install(&folder, &mirror);
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("luau-compile: fingerprint") && shown.contains("nothing installed"), "{shown}");
    assert!(!target.join("luau-compile").exists());
    place("luau-compile", pinned("LUAU_SHA256"));
    place("shellcheck", pinned("SHELLCHECK_SHA256"));
    let (code, shown) = install(&folder, &folder.join("nowhere"));
    assert_eq!((code, shown.matches("already installed").count()), (Some(0), 3), "{shown}");
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn level_and_severity_of_shell_check_each_keep_their_role() {
    let configuration = format!("{SHELL}level = \"low\"\noptions = {{ severity = \"error\" }}\n");
    let project = Project::new("shell-level", &configuration);
    project.write("bin/a.sh", "echo a\necho BAD\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.starts_with("low:\nbin/a.sh:2: shell-check: SC2086 bad word\n"), "{shown}");
    let log = fs::read_to_string(project.0.join("tool.log")).unwrap();
    assert!(log.contains("--severity=error"), "{log}");
}

/// The lines of `shown` that ask about strict mode.
fn strict_doubts(shown: &str) -> Vec<&str> {
    shown.lines().filter(|line| line.starts_with("to verify") && line.contains("strict")).collect()
}

/// A project of `files`, checked whole: it passes, and the lines that ask about strict mode.
fn asked_about_strict(name: &str, files: &[(&str, &str)]) -> Vec<String> {
    let project = Project::new(name, LUAU);
    for (path, text) in files {
        project.write(path, text);
    }
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
    strict_doubts(&shown).into_iter().map(str::to_owned).collect()
}

#[test]
fn a_strict_file_gets_no_doubt_and_others_get_one_for_the_rule() {
    assert_eq!(asked_about_strict("strict-header", &[("src/a.luau", "-- a\n--!strict\nreturn 1\n")]).len(), 0);
    let files = [("src/a.luau", "--!strict\n"), ("src/b.luau", "return 1\n"), ("src/c.luau", "local x\n--!strict\n")];
    let asked = asked_about_strict("strict-mixed", &files);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].starts_with("to verify (high): src/b.luau:1: luau-types: 2 of 3 files not in strict mode"));
    for way in ["--!strict", ".luaurc", "ask_strict = false", "?"] {
        assert!(asked[0].contains(way), "{way}: {asked:?}");
    }
}

#[test]
fn settings_files_make_files_strict() {
    let code = ("src/a.luau", "return 1\n");
    for (index, settings) in [
        (".luaurc", "// c\n{ \"languageMode\": \"strict\", }\n"),
        ("src/.luaurc", "{\"languageMode\": \"strict\"}"),
        (".config.luau", "-- c\nreturn { luau = { languagemode = \"strict\" } }\n"),
        (".robloxrc", "{\"language\": {\"mode\": \"strict\"}}"),
    ]
    .into_iter()
    .enumerate()
    {
        let asked = asked_about_strict(&format!("strict-settings-{index}"), &[code, settings]);
        assert_eq!(asked.len(), 0, "{settings:?}: {asked:?}");
    }
    let (project, outer) = Project::nested("strict-above", LUAU);
    project.write(code.0, code.1);
    fs::write(outer.join(".luaurc"), "{\"languageMode\": \"strict\"}").unwrap();
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
    assert!(strict_doubts(&shown).is_empty(), "{shown}");
}

#[test]
fn the_nearest_strict_setting_and_the_header_win() {
    let strict = "{\"languageMode\": \"strict\"}";
    let relaxed = "{\"languageMode\": \"nonstrict\"}";
    let code = ("src/a.luau", "return 1\n");
    let near_relaxed = [code, (".luaurc", strict), ("src/.luaurc", relaxed)];
    assert_eq!(asked_about_strict("strict-near-relaxed", &near_relaxed).len(), 1);
    let near_strict = [code, (".luaurc", relaxed), ("src/.luaurc", strict)];
    assert_eq!(asked_about_strict("strict-near-strict", &near_strict).len(), 0);
    let silent_near = [code, (".luaurc", strict), ("src/.luaurc", "{}")];
    assert_eq!(asked_about_strict("strict-near-silent", &silent_near).len(), 0);
    // In one folder, `.luaurc` wins over `.config.luau`, and hides `.robloxrc`.
    let both = [code, (".luaurc", relaxed), (".config.luau", "return { luau = { languagemode = \"strict\" } }")];
    assert_eq!(asked_about_strict("strict-luaurc-config", &both).len(), 1);
    let hidden = [code, (".luaurc", "{}"), (".robloxrc", strict)];
    assert_eq!(asked_about_strict("strict-luaurc-robloxrc", &hidden).len(), 1);
    for (index, header) in ["--!nonstrict", "--!nocheck", "--!nocheck\n--!strict"].into_iter().enumerate() {
        let files = [("src/a.luau", header), (".luaurc", strict)];
        assert_eq!(asked_about_strict(&format!("strict-over-{index}"), &files).len(), 1, "{header}");
    }
}

#[test]
fn a_setting_that_cannot_be_read_is_an_unknown_strict_mode() {
    let code = ("src/a.luau", "return 1\n");
    for (index, settings) in [
        (".config.luau", "local m = 'strict'\nreturn { luau = { languagemode = m } }\n"),
        (".luaurc", "{ /* c */ \"languageMode\": \"strict\" }"),
    ]
    .into_iter()
    .enumerate()
    {
        let asked = asked_about_strict(&format!("strict-unknown-{index}"), &[code, settings]);
        assert_eq!(asked.len(), 1, "{settings:?}: {asked:?}");
        assert!(asked[0].contains("1 of 1 files of unknown mode"), "{asked:?}");
        assert!(!asked[0].contains("not in strict mode"), "{asked:?}");
    }
}

#[test]
fn ask_strict_false_and_a_changed_luaurc_change_the_doubt() {
    let project = Project::new("strict-option", &format!("{LUAU}ask_strict = false\n"));
    project.write("src/a.luau", "return 1\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
    assert!(strict_doubts(&shown).is_empty(), "{shown}");
    project.write(".pleamar-lint/config.toml", LUAU);
    assert_eq!(strict_doubts(&project.run(&["--all"]).1).len(), 1);
    project.write(".luaurc", "{\"languageMode\": \"strict\"}");
    assert_eq!(strict_doubts(&project.run(&["--all"]).1).len(), 0);
    project.write(".luaurc", "{\"languageMode\": \"nocheck\"}");
    assert_eq!(strict_doubts(&project.run(&["--all"]).1).len(), 1);
    fs::remove_file(project.0.join(".luaurc")).unwrap();
    assert_eq!(strict_doubts(&project.run(&["--all"]).1).len(), 1);
}

#[test]
fn a_partial_run_gives_the_same_strict_doubt_or_none() {
    let project = Project::new("strict-partial", LUAU);
    project.write("src/a.luau", "return 1\n");
    project.write("src/b.luau", "return 2\n");
    project.write("other.txt", "a\n");
    project.commit_then_branch();
    project.write("other.txt", "b\n");
    let (_, shown) = project.run(&[]);
    assert!(strict_doubts(&shown).is_empty(), "{shown}");
    project.write("src/b.luau", "return 3\n");
    let (_, partial) = project.run(&[]);
    let (_, whole) = project.run(&["--all"]);
    assert_eq!(strict_doubts(&partial), strict_doubts(&whole), "{partial}");
    assert!(strict_doubts(&partial)[0].contains("2 of 2"), "{partial}");
}

#[test]
fn a_partial_run_gives_no_strict_doubt_on_the_files_of_another_rule() {
    // `duplicate` reads one of the two files of `luau-types`, and the change touches `duplicate` only.
    let both = format!(
        "{LUAU}[rules.duplicate]\nfiles = [\"src/a.luau\", \"*.txt\"]\noptions = {{ pattern = 'never', message = 'copied' }}\n"
    );
    let project = Project::new("strict-partial-two", &both);
    project.write("src/a.luau", "return 1\n");
    project.write("src/b.luau", "return 2\n");
    project.write("other.txt", "a\n");
    project.commit_then_branch();
    project.write("other.txt", "b\n");
    let (code, shown) = project.run(&[]);
    assert_eq!(code, 0, "{shown}");
    assert!(strict_doubts(&shown).is_empty(), "{shown}");
    assert_eq!(strict_doubts(&project.run(&["--all"]).1).len(), 1);
}

#[test]
fn a_strict_doubt_follows_report_mode_json_and_stays_out_of_the_baseline() {
    let project = Project::new("strict-paths", LUAU);
    project.write("src/a.luau", "return 1\n");
    // A fault too: the baseline holds it alone, and is written.
    project.write("src/b.luau", "emit(\"unknown\")\n");
    let (code, shown) = project.run(&["--write-baseline"]);
    assert_eq!(code, 0, "{shown}");
    let baseline = fs::read_to_string(project.0.join(".pleamar-lint/baseline.toml")).unwrap();
    assert_eq!(baseline.matches("luau-types").count(), 1, "{baseline}");
    assert!(baseline.contains("src/b.luau") && !baseline.contains("src/a.luau"), "{baseline}");
    let (code, shown) = project.run(&["--all", "--format", "json"]);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("\"doubts\":[{\"path\":\"src/a.luau\",\"line\":1,\"rule\":\"luau-types\""), "{shown}");
    let (_, shown) = project.run(&["--all", "--format", "github"]);
    assert!(shown.contains("src/a.luau,line=1,title=luau-types::"), "{shown}");
    project.write(".pleamar-lint/config.toml", &LUAU.replace("files = ", "report = true\nfiles = "));
    let (code, shown) = project.run(&["--plan"]);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("strict"), "{shown}");
}

/// With the real luau-lsp: each file said strict is checked as strict, each other is not.
#[test]
#[ignore = "needs the real tools: vendor/install.sh, and pleamar (PLEAMAR)"]
fn real_tools_agree_on_which_files_are_strict() {
    let vendor = Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/linux-x86_64");
    let project = Project::new("real-strict", LUAU);
    project.write("menu.plm", "scene Menu {\n    surface { size: 300, 60; anchor: top; margin: 60; screens: \"HDMI-A-1\" }\n    event go\n}\n");
    // Only strict mode sees that `f` adds a number to a string.
    let body = "local function f(a)\n    return a + 1\nend\nf(\"x\")\n";
    project.write("src/header.luau", &format!("-- a\n--!strict\n{body}"));
    project.write("src/late.luau", &format!("local z = 1\n--!strict\n{body}return z\n"));
    project.write("src/computed/.config.luau", "local m = 'str' .. 'ict'\nreturn { luau = { languagemode = m } }\n");
    project.write("src/computed/a.luau", body);
    project.write("src/set/.luaurc", "// c\n{ \"languageMode\": \"strict\", }\n");
    project.write("src/set/a.luau", body);
    project.write(".pleamar-lint/config.toml", &LUAU.replace("src/*.luau", "src/**/*.luau"));
    let pleamar = std::env::var_os("PLEAMAR").map(PathBuf::from).unwrap();
    let (_, shown) = project.run_with(&[("PLEAMAR_LINT_VENDOR", &vendor), ("PLEAMAR", &pleamar)], &["--all"]);
    // The line that calls `f` in each file.
    for strict in ["header.luau:6", "computed/a.luau:4", "set/a.luau:4"] {
        assert!(shown.contains(&format!("src/{strict}: luau-types: TypeError:")), "{strict}: {shown}");
    }
    assert!(!shown.contains("src/late.luau:6: luau-types: TypeError:"), "{shown}");
    let asked = strict_doubts(&shown);
    assert_eq!(asked.len(), 1, "{shown}");
    assert!(asked[0].contains("src/computed/a.luau:1:"), "{shown}");
    assert!(asked[0].contains("1 of 4 files not in strict mode, 1 of 4 files of unknown mode"), "{shown}");
}

/// A project whose `pleamar` is [`FAKE_CHECK`].
fn checked(name: &str) -> Project {
    let project = Project::new(name, CHECK);
    project.script("tools/pleamar", FAKE_CHECK);
    project.write("menu.plm", "scene Menu {\n    include \"lib/part.plm\"\n}\n");
    project.write("lib/part.plm", "part {\n}\n");
    project.write("lib/kit.plm", "library Kit {\n    BAD\n}\n");
    project
}

#[test]
fn scene_check_gives_the_scenes_alone_to_the_engine_at_each_run() {
    let project = checked("check-scenes");
    for runs in 1..=2 {
        let (code, shown) = project.run(&["--all"]);
        assert_eq!(code, 0, "{shown}");
        assert_eq!(project.pleamar_runs(), runs, "nothing is kept, and a part or a library is no scene");
    }
    assert_eq!(fs::read_to_string(project.0.join("pleamar.log")).unwrap(), "--check ./menu.plm\n".repeat(2));
}

#[test]
fn error_of_a_part_brought_by_two_scenes_is_told_once_in_the_part() {
    let project = checked("check-part");
    project.write("other.plm", "scene Other {\n    include \"lib/part.plm\"\n    BAD\n}\n");
    project.write("lib/part.plm", "part {\n    BAD\n}\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert_eq!(shown.matches("lib/part.plm:2: scene-check: unknown word\n").count(), 1, "{shown}");
    assert!(shown.contains("other.plm:3: scene-check: unknown word\n"), "{shown}");
    project.write("lib/part.plm", "part {\n    // pleamar-lint: allow scene-check -- known\n    BAD\n}\n");
    let (_, shown) = project.run(&["--all"]);
    assert!(!shown.contains("lib/part.plm:"), "the exception is read in the part: {shown}");
}

#[test]
fn note_of_the_engine_is_a_question_that_fails_nothing() {
    let project = checked("check-note");
    project.write("menu.plm", "scene Menu {\n    NOTE\n}\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("menu.plm:2: scene-check: loose clip"), "{shown}");
}

#[test]
fn engine_that_is_missing_or_dies_is_an_error() {
    let project = checked("check-missing");
    let (code, shown) = project.run_with(&[("PLEAMAR", Path::new("/nowhere/pleamar"))], &["--all"]);
    assert_eq!(code, 2, "{shown}");
    assert!(shown.contains("`pleamar` not found; set PLEAMAR"), "{shown}");
    project.write("menu.plm", "scene Menu {\n    CRASH\n}\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 2, "{shown}");
    assert!(shown.contains("pleamar was stopped by a signal on `menu.plm`"), "{shown}");
    assert!(!shown.contains("set PLEAMAR"), "the program is there: {shown}");
}

#[test]
fn scene_that_stops_the_engine_hides_no_other_one() {
    let project = checked("check-both");
    project.write("a.plm", "scene A {\n    CRASH\n}\n");
    project.write("menu.plm", "scene Menu {\n    BAD\n}\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 2, "{shown}");
    assert!(shown.contains("stopped by a signal on `a.plm`"), "{shown}");
    assert!(shown.contains("menu.plm:2"), "{shown}");
}

/// An exception is useless only when everything that it may silence was looked for.
#[test]
fn exceptions_are_kept_when_a_scene_stops_the_engine() {
    let project = checked("check-exception");
    let marker = "    // pleamar-lint: allow scene-check -- a reason\n";
    let scene = format!("scene A {{\n{marker}    CRASH\n}}\n");
    let part = format!("part {{\n{marker}    fine\n}}\n");
    project.write("a.plm", &scene);
    project.write("lib/part.plm", &part);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 2, "{shown}");
    assert!(!shown.contains("silences no fault"), "{shown}");
    let (code, shown) = project.run(&["--fix", "--all"]);
    assert_eq!(code, 2, "{shown}");
    let read = |path: &str| fs::read_to_string(project.0.join(path)).unwrap();
    assert_eq!((read("a.plm"), read("lib/part.plm")), (scene, part));
}

#[test]
fn definitions_follow_a_part_that_git_ignores() {
    let project = Project::new("ignored-part", LUAU);
    project.script("tools/pleamar", "#!/bin/sh\necho run >> \"$FAKE_PLEAMAR_LOG\"\ncat \"$2\" made/names.plm\n");
    project.write(".gitignore", "made/\n");
    project.write("menu.plm", "scene Menu {\n    include \"made/part.plm\"\n}\n");
    project.write("made/part.plm", "part {\n    include \"names.plm\"\n}\n");
    project.write("made/names.plm", "known\n");
    project.write("src/a.luau", "emit(\"known\")\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
    assert_eq!((project.run(&["--all"]).0, project.pleamar_runs()), (0, 1), "nothing changed");
    project.write("made/names.plm", "renamed\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("unknown event known"), "{shown}");
}

#[test]
fn a_module_that_git_ignores_runs_the_tool_again() {
    let project = Project::new("ignored-module", LUAU);
    project.write(".gitignore", "mod.luau\n");
    project.write("mod.luau", "return {}\n");
    project.write("src/a.luau", "local mod = require(\"mod\")\n");
    assert_eq!(project.run(&["--all"]).0, 0);
    project.write("mod.luau", "return BAD\n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
}

#[test]
fn lint_cache_off_makes_the_definitions_again() {
    let project = Project::new("definitions-off", LUAU);
    project.write("src/a.luau", "emit(\"known\")\n");
    for runs in [1, 2] {
        let (code, shown) = project.run_with(&[("LINT_CACHE", Path::new("0"))], &["--all"]);
        assert_eq!((code, project.pleamar_runs()), (0, runs), "{shown}");
    }
}
