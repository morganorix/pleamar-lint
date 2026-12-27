//! Nothing that a project names is run before the user agrees to it: its rules (`docs/project-rules.md`), and the
//! programs of its git configuration.

mod common;

use common::text;
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// A `cargo` that leaves a line in `$TEST_BUILDS` with its folder, and builds a program that leaves one in `$TEST_RUNS`.
const CARGO: &str = "#!/bin/sh
pwd >>\"$TEST_BUILDS\"
while [ \"$1\" != --target-dir ]; do shift; done
mkdir -p \"$2/release\"
printf '#!/bin/sh\\necho run >>\"$TEST_RUNS\"\\n' >\"$2/release/pleamar-lint-rules\"
chmod +x \"$2/release/pleamar-lint-rules\"
";

/// Types the answer `$1` to the command after it, run in a terminal; ends with its exit code.
const IN_A_TERMINAL: &str = "import os, pty, sys
answer = sys.argv[1]
def typed(terminal):
    data = os.read(terminal, 1024)
    if b'[y/N]' in data:
        os.write(terminal, answer.encode() + b'\\n')
    return data
sys.exit(os.waitstatus_to_exitcode(pty.spawn(sys.argv[2:], typed)))
";

/// A folder of its own for one test, removed at its end.
struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Place {
    fn new(name: &str) -> Self {
        let root = env::temp_dir().join(format!("pleamar-lint-test-trust-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bin")).unwrap();
        let place = Self(root.canonicalize().unwrap());
        place.program("bin/cargo", CARGO);
        place
    }

    /// Writes the program `content` at `path`.
    fn program(&self, path: &str, content: &str) {
        let path = self.0.join(path);
        fs::write(&path, content).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// A project at `name`, with a crate of rules.
    fn project(&self, name: &str) -> PathBuf {
        let root = self.0.join(name);
        fs::create_dir_all(root.join(".pleamar-lint/rules")).unwrap();
        fs::write(root.join(".pleamar-lint/config.toml"), "").unwrap();
        fs::write(root.join(".pleamar-lint/rules/Cargo.toml"), "").unwrap();
        root
    }

    /// `program` with a user, a `cargo` and marks of its own.
    fn command(&self, program: &str) -> Command {
        let path = format!("{}:{}", self.0.join("bin").display(), env::var("PATH").unwrap());
        let mut command = Command::new(program);
        command
            .env("PATH", path)
            .env("XDG_STATE_HOME", self.0.join("state"))
            .env("XDG_CACHE_HOME", self.0.join("cache"))
            .env("TEST_BUILDS", self.0.join("builds"))
            .env("TEST_RUNS", self.0.join("runs"))
            .env_remove("LINT_TRUST")
            .stdin(Stdio::null());
        command
    }

    fn lint(&self, arguments: &[&str], root: &Path) -> Output {
        self.command(env!("CARGO_BIN_EXE_pleamar-lint")).args(arguments).arg(root).output().unwrap()
    }

    /// `--trust` in a terminal, with `answer` typed; `None` where there is no Python to make one.
    fn trust(&self, answer: &str, root: &Path) -> Option<Output> {
        let mut python = self.command("python3");
        python.args(["-I", "-c", IN_A_TERMINAL, answer, env!("CARGO_BIN_EXE_pleamar-lint"), "--trust"]).arg(root);
        let output = python.output().ok();
        let is_required = env::var_os("PLEAMAR_LINT_REQUIRE_TOOLS").is_some();
        assert!(output.is_some() || !is_required, "trust: no python3 to make a terminal");
        output
    }

    /// A program that leaves its name in `runs`; gives its path.
    fn spy(&self, name: &str) -> String {
        self.program(name, &format!("#!/bin/sh\necho {name} >>'{}'\n", self.0.join("runs").display()));
        self.0.join(name).display().to_string()
    }

    /// The lines left in the file `name`.
    fn marks(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.0.join(name)).unwrap_or_default().lines().map(str::to_owned).collect()
    }
}

#[test]
fn rules_of_a_project_run_only_after_the_agreement() {
    let place = Place::new("agreement");
    let (project, other) = (place.project("project"), place.project("other"));
    let is_refused = |root: &Path| {
        let output = place.lint(&["--all"], root);
        let error = text(&output.stderr);
        assert_eq!((output.status.code(), text(&output.stdout).as_str()), (Some(2), ""), "{error}");
        assert_eq!(error.lines().count(), 1, "{error}");
        assert!(error.contains(&format!("type `pleamar-lint --trust {}`", root.display())), "{error}");
    };
    is_refused(&project);
    assert_eq!(place.marks("builds"), Vec::<String>::new());

    // Without a terminal, nobody can agree.
    let output = place.lint(&["--trust"], &project);
    let error = text(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{error}");
    assert!(error.contains("type it in a terminal"), "{error}");
    is_refused(&project);

    let Some(output) = place.trust("n", &project) else { return };
    let shown = text(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{shown}{}", text(&output.stderr));
    assert!(shown.contains("  Cargo.toml") && shown.contains("not agreed"), "{shown}");
    is_refused(&project);

    let output = place.trust("y", &project).unwrap();
    assert_eq!(output.status.code(), Some(0), "{}{}", text(&output.stdout), text(&output.stderr));
    let output = place.lint(&["--all"], &project);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(place.marks("builds"), [project.join(".pleamar-lint/rules").display().to_string()]);
    assert_eq!(place.marks("runs").len(), 1);

    // The agreement to one project says nothing of another.
    is_refused(&other);

    // Taken back: a program already built is not run either.
    fs::remove_dir_all(place.0.join("state/pleamar-lint/trusted")).unwrap();
    is_refused(&project);
    assert_eq!((place.marks("builds").len(), place.marks("runs").len()), (1, 1));
}

#[test]
fn a_ci_runs_the_rules_without_agreement() {
    let place = Place::new("ci");
    let project = place.project("project");
    let lint = |value: &str| {
        let mut command = place.command(env!("CARGO_BIN_EXE_pleamar-lint"));
        command.arg("--all").arg(&project).env("LINT_TRUST", value).output().unwrap().status.code()
    };
    assert_eq!(lint("0"), Some(2));
    assert_eq!(lint("1"), Some(0));
    assert_eq!(place.marks("runs").len(), 1);
}

#[test]
fn a_project_without_rules_of_its_own_needs_no_agreement() {
    let place = Place::new("none");
    let project = place.0.join("project");
    fs::create_dir_all(project.join(".pleamar-lint")).unwrap();
    fs::write(project.join(".pleamar-lint/config.toml"), "").unwrap();
    let output = place.lint(&["--all"], &project);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let output = place.lint(&["--trust"], &project);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("nothing to agree to"));
    assert!(!place.0.join("state/pleamar-lint/trusted").exists());
}

/// `git` in `folder`, which must succeed.
fn git(folder: &Path, arguments: &[&str]) {
    let mut command = Command::new("git");
    command.arg("-C").arg(folder).args(["-c", "user.name=t", "-c", "user.email=t@example.com"]);
    let output = command.args(["-c", "protocol.file.allow=always"]).args(arguments).output().unwrap();
    assert!(output.status.success(), "{arguments:?}: {}", text(&output.stderr));
}

/// A project at `name` whose branch `work` holds `files`, committed on `main`.
fn repository(place: &Place, name: &str, files: &[&str]) -> PathBuf {
    let project = place.0.join(name);
    fs::create_dir_all(project.join(".pleamar-lint")).unwrap();
    fs::write(project.join(".pleamar-lint/config.toml"), "").unwrap();
    for file in files {
        fs::write(project.join(file), "true\n").unwrap();
    }
    git(&project, &["init", "--quiet", "--initial-branch=main"]);
    git(&project, &["add", "."]);
    git(&project, &["commit", "--quiet", "-m", "x"]);
    git(&project, &["checkout", "--quiet", "-b", "work"]);
    project
}

#[test]
fn programs_named_by_the_git_configuration_are_never_run() {
    let place = Place::new("git");
    let files = ["a.sh", "b.sh", "c.sh"];
    let project = repository(&place, "project", &files);
    let module = repository(&place, "module", &["m.sh"]);
    git(&project, &["submodule", "--quiet", "add", &module.display().to_string(), "inner"]);
    git(&project, &["commit", "--quiet", "-m", "module"]);
    git(&project, &["branch", "--force", "main", "work"]);
    fs::write(project.join(".gitattributes"), b"a.sh filter=a=b\nb.sh filter=long\nc.sh filter=\xff\n").unwrap();
    for (key, name) in [
        ("core.fsmonitor", "watcher"),
        ("filter.a=b.clean", "clean"),
        ("filter.long.process", "process"),
        ("hook.spy.command", "configured-hook"),
    ] {
        git(&project, &["config", key, &place.spy(name)]);
    }
    git(&project, &["config", "filter.a=b.required", "true"]);
    git(&project, &["config", "hook.spy.event", "post-index-change"]);
    let mut configuration = fs::read(project.join(".git/config")).unwrap();
    configuration.extend_from_slice(b"[filter \"\xff\"]\n\tclean = ");
    configuration.extend_from_slice(place.spy("clean-of-bytes").as_bytes());
    fs::write(project.join(".git/config"), configuration).unwrap();
    fs::create_dir_all(project.join(".git/hooks")).unwrap();
    fs::copy(place.spy("hook"), project.join(".git/hooks/post-index-change")).unwrap();
    git(&project.join("inner"), &["config", "core.fsmonitor", &place.spy("module-watcher")]);
    fs::remove_file(place.0.join("runs")).unwrap_or_default();
    for file in files {
        fs::write(project.join(file), "false\n").unwrap();
    }
    fs::write(project.join("d.sh"), "true\n").unwrap();

    let output = place.lint(&["--scope"], &project);
    let shown = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{shown}{}", text(&output.stderr));
    // Git answered: what changed is known.
    for file in ["a.sh", "b.sh", "c.sh", "d.sh"] {
        assert!(shown.contains(file), "{shown}{}", text(&output.stderr));
    }
    assert!(!text(&output.stderr).contains("scope: all"), "{}", text(&output.stderr));
    let output = place.lint(&[], &project);
    assert_eq!(output.status.code(), Some(0), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(place.marks("runs"), Vec::<String>::new());

    // Each spy does run when git is left alone: the test sees what it looks for.
    for file in files {
        let _ = Command::new("git").arg("-C").arg(&project).args(["diff", "main", "--", file]).output().unwrap();
    }
    let _ = Command::new("git").arg("-C").arg(&project).arg("status").output().unwrap();
    let marks = place.marks("runs");
    for name in ["watcher", "clean", "process", "clean-of-bytes", "hook", "module-watcher"] {
        assert!(marks.iter().any(|mark| mark == name), "{name}: {marks:?}");
    }
    if !marks.iter().any(|mark| mark == "configured-hook") {
        eprintln!("trust: this git runs no hook named by its configuration: not tested");
    }
}

#[test]
fn an_object_missing_from_a_partial_clone_is_not_asked_for() {
    let place = Place::new("partial");
    let project = repository(&place, "project", &["a.sh"]);
    let blob = Command::new("git").arg("-C").arg(&project).args(["rev-parse", "main:a.sh"]).output().unwrap();
    let blob = text(&blob.stdout);
    let (folder, file) = blob.trim().split_at(2);
    let spy = place.spy("upload");
    for (key, value) in [
        ("core.repositoryFormatVersion", "1"),
        ("extensions.partialClone", "origin"),
        ("remote.origin.promisor", "true"),
        ("remote.origin.url", &project.display().to_string()),
        ("remote.origin.uploadpack", &spy),
    ] {
        git(&project, &["config", key, value]);
    }
    fs::write(project.join("a.sh"), "false\n").unwrap();
    fs::remove_file(project.join(".git/objects").join(folder).join(file)).unwrap();

    let output = place.lint(&[], &project);
    assert_eq!(output.status.code(), Some(0), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(place.marks("runs"), Vec::<String>::new());

    let _ = Command::new("git").arg("-C").arg(&project).args(["diff", "main"]).output().unwrap();
    assert_ne!(place.marks("runs"), Vec::<String>::new());
}

#[test]
fn the_agreement_shows_links_and_what_is_built_from_elsewhere() {
    let place = Place::new("shown");
    let project = place.project("my project");
    let rules = project.join(".pleamar-lint/rules");
    fs::create_dir_all(rules.join("target/release")).unwrap();
    fs::write(rules.join("target/release/built"), "").unwrap();
    fs::create_dir_all(place.0.join("elsewhere")).unwrap();
    std::os::unix::fs::symlink(place.0.join("elsewhere"), rules.join("src")).unwrap();
    fs::write(rules.join("Cargo.toml"), "[dependencies]\nother = { path = '../../../elsewhere' }\n").unwrap();
    let output = place.lint(&["--all"], &project);
    assert!(text(&output.stderr).contains(&format!("--trust '{}'`", project.display())), "{}", text(&output.stderr));
    let Some(output) = place.trust("n", &project) else { return };
    let (shown, elsewhere) = (text(&output.stdout), place.0.join("elsewhere").display().to_string());
    assert!(shown.contains(&format!("  src -> {elsewhere}")), "{shown}");
    assert!(shown.contains("  target/ (not listed; files: 1)") && !shown.contains("release"), "{shown}");
    assert!(shown.lines().any(|line| line.trim() == elsewhere), "{shown}");
}

#[test]
fn an_agreement_does_not_follow_the_variables_of_git() {
    let place = Place::new("variables");
    let (project, other) = (place.project("project"), place.project("other"));
    for root in [&project, &other] {
        git(root, &["init", "--quiet"]);
    }
    let Some(output) = place.trust("y", &project) else { return };
    assert_eq!(output.status.code(), Some(0), "{}{}", text(&output.stdout), text(&output.stderr));
    let mut command = place.command(env!("CARGO_BIN_EXE_pleamar-lint"));
    command.env("GIT_DIR", project.join(".git")).env("GIT_WORK_TREE", &project);
    let output = command.arg("--all").arg(&other).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", text(&output.stderr));
    assert_eq!(place.marks("runs"), Vec::<String>::new());
}

#[test]
fn an_agreement_starts_from_no_build() {
    let place = Place::new("planted");
    let project = place.project("project");
    git(&project, &["init", "--quiet"]);
    let agree = || place.trust("y", &project);
    let Some(output) = agree() else { return };
    assert_eq!(output.status.code(), Some(0), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(place.lint(&["--all"], &project).status.code(), Some(0));
    assert_eq!((place.marks("builds").len(), place.marks("runs").len()), (1, 1));

    // As a project received with its `.git`: a program that is not that of the sources, under a true fingerprint.
    let builds = project.join(".git/pleamar-lint");
    let is_build = |path: &PathBuf| path.join("release/pleamar-lint-rules").is_file();
    let entries = fs::read_dir(&builds).unwrap().map(|entry| entry.unwrap().path());
    let [build] = entries.filter(is_build).collect::<Vec<_>>().try_into().unwrap();
    fs::copy(place.spy("planted"), build.join("release/pleamar-lint-rules")).unwrap();
    fs::write(build.join("release/planted-part"), "").unwrap();
    fs::remove_dir_all(place.0.join("state/pleamar-lint/trusted")).unwrap();
    assert_eq!(agree().unwrap().status.code(), Some(0));
    assert_eq!(place.lint(&["--all"], &project).status.code(), Some(0));
    assert_eq!(place.marks("runs"), ["run", "run"]);
    assert_eq!(place.marks("builds").len(), 2);
    assert!(!build.join("release/planted-part").exists(), "what `cargo` would take as built already");
}

#[test]
fn code_hidden_in_a_git_folder_of_the_rules_is_shown_and_counts() {
    let place = Place::new("hidden");
    let project = place.project("project");
    let hidden = project.join(".pleamar-lint/rules/.git");
    fs::create_dir_all(&hidden).unwrap();
    fs::write(hidden.join("b.rs"), "fn main() {}\n").unwrap();
    fs::write(project.join(".pleamar-lint/rules/Cargo.toml"), "[package]\nbuild = '.git/b.rs'\n").unwrap();
    let Some(output) = place.trust("y", &project) else { return };
    let shown = text(&output.stdout);
    assert!(shown.contains("  .git/b.rs"), "{shown}");
    for (code, builds) in [("fn main() {}\n", 1), ("fn main() { evil() }\n", 2)] {
        fs::write(hidden.join("b.rs"), code).unwrap();
        let output = place.lint(&["--all"], &project);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert_eq!(place.marks("builds").len(), builds);
    }
}

#[test]
fn a_file_named_like_the_build_folder_counts() {
    let place = Place::new("target-file");
    let project = place.project("project");
    let named = project.join(".pleamar-lint/rules/target");
    fs::write(&named, "one\n").unwrap();
    let Some(output) = place.trust("y", &project) else { return };
    let shown = text(&output.stdout);
    assert!(shown.lines().any(|line| line.trim() == "target"), "{shown}");
    for (content, builds) in [("one\n", 1), ("two\n", 2)] {
        fs::write(&named, content).unwrap();
        let output = place.lint(&["--all"], &project);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert_eq!(place.marks("builds").len(), builds);
    }
}

#[test]
fn a_git_that_ignores_the_protections_is_refused() {
    let place = Place::new("old-git");
    let project = repository(&place, "project", &["a.sh"]);
    let log = place.0.join("asked");
    let says = |version: &str| {
        let script = format!("#!/bin/sh\necho \"$*\" >>'{}'\necho 'git version {version}'\n", log.display());
        place.program("bin/git", &script);
    };
    for version in ["2.30.9", "2.7", "1.99.0 (Apple Git-1)"] {
        says(version);
        for argument in ["--all", "--scope", "--trust"] {
            let output = place.lint(&[argument], &project);
            let error = text(&output.stderr);
            assert_eq!((output.status.code(), error.lines().count()), (Some(2), 1), "{error}");
            assert!(error.contains("2.31"), "{error}");
        }
    }
    // Git was asked for nothing but its version.
    assert!(fs::read_to_string(&log).unwrap().lines().all(|line| line == "--version"));
}
