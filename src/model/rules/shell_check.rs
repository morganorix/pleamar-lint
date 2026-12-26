//! `shell-check`: `ShellCheck` on each shell script, following the files it sources (`-x`). A finding
//! says `SCxxxx` and the text of `ShellCheck`.
//!
//! Options: `severity` (`error`, `warning`, `info` or `style`; default `warning`), `shell` (the
//! dialect of the files with no `#!` line) and `exclude_codes` (codes such as `SC2034` left out).
//! A sourced file is followed when the end of its path is written as text (`. ./lib.sh`,
//! `. "$(dirname "$0")/lib.sh"`, or a `# shellcheck source=lib.sh` line), as `ShellCheck` itself does.
//! `.shellcheckrc` files are not read (`--norc`): the result is the same on every machine.

use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::common::compiled;
use crate::model::tool::{ReadProject, ToolOutput, ToolRule, plain, resolve};
use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// Name of the kind of rule, and of the rule when `kind` is not given.
pub const NAME: &str = "shell-check";

/// Severities `ShellCheck` knows.
const SEVERITIES: [&str; 4] = ["error", "warning", "info", "style"];

static SOURCE_LINE: LazyLock<Regex> = LazyLock::new(|| compiled(r"(?:^|[\s;&|({!])(?:\.|source)\s"));
static SOURCE_DIRECTIVE: LazyLock<Regex> = LazyLock::new(|| compiled(r"#\s*shellcheck\s.*\bsource="));
static SOURCE_PATH: LazyLock<Regex> = LazyLock::new(|| compiled(r"(?m)#\s*shellcheck\s.*\bsource-path=(\S+)"));
static CODE: LazyLock<Regex> = LazyLock::new(|| compiled(r"^SC\d{4}$"));
static LINE: LazyLock<Regex> =
    LazyLock::new(|| compiled(r"^(.+):(\d+):\d+: (?:error|warning|note|info|style): (.*) \[(SC\d{4})\]$"));

/// Options of `shell-check`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShellCheckOptions {
    /// Lowest severity reported.
    pub severity: Option<String>,
    /// Dialect of the files without `#!`.
    pub shell: Option<String>,
    /// Codes left out.
    #[serde(default)]
    pub exclude_codes: Vec<String>,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct ShellCheck {
    severity: String,
    shell: Option<String>,
    exclude_codes: Vec<String>,
}

impl Configurable for ShellCheck {
    type Options = ShellCheckOptions;

    fn configured(options: ShellCheckOptions) -> Result<Self, String> {
        let severity = options.severity.unwrap_or_else(|| "warning".to_owned());
        if !SEVERITIES.contains(&severity.as_str()) {
            return Err(format!("option `severity` is `{severity}`, expected one of {}", SEVERITIES.join(", ")));
        }
        if let Some(code) = options.exclude_codes.iter().find(|code| !CODE.is_match(code)) {
            return Err(format!("option `exclude_codes`: `{code}` is not a code such as `SC2034`"));
        }
        if options.shell.as_deref().is_some_and(|shell| shell.is_empty() || shell.starts_with('-')) {
            return Err("option `shell` is not the name of a shell".to_owned());
        }
        Ok(Self { severity, shell: options.shell, exclude_codes: options.exclude_codes })
    }
}

impl Rule for ShellCheck {
    fn level(&self) -> Level {
        Level::High
    }

    fn several_files(&self) -> bool {
        true
    }

    fn check(&self, _: &str) -> Vec<LineFinding> {
        Vec::new()
    }

    fn tool(&self) -> Option<&dyn ToolRule> {
        Some(self)
    }
}

impl ToolRule for ShellCheck {
    fn program(&self) -> &'static str {
        "shellcheck"
    }

    fn settings(&self) -> String {
        format!("{} {} {}", self.severity, self.shell.as_deref().unwrap_or_default(), self.exclude_codes.join(","))
    }

    fn arguments(&self, path: &str, text: &str, _: Option<&str>) -> Vec<String> {
        let mut arguments = ["-x", "--norc", "--source-path=SCRIPTDIR:.", "--format=gcc"].map(str::to_owned).to_vec();
        arguments.push(format!("--severity={}", self.severity));
        if let Some(shell) = self.shell.as_ref().filter(|_| !text.starts_with("#!")) {
            arguments.push(format!("--shell={shell}"));
        }
        if !self.exclude_codes.is_empty() {
            let codes: Vec<&str> = self.exclude_codes.iter().filter_map(|code| code.strip_prefix("SC")).collect();
            arguments.push(format!("--exclude={}", codes.join(",")));
        }
        arguments.push(format!("./{path}"));
        arguments
    }

    fn dependencies(&self, path: &str, text: &str, read: ReadProject<'_>) -> Vec<String> {
        let mut found = BTreeSet::new();
        let folders = source_folders(path, text);
        let mut pending = vec![(path.to_owned(), text.to_owned())];
        while let Some((from, content)) = pending.pop() {
            for reference in sourced(&content) {
                let candidates = folders.iter().chain([&from]).filter_map(|folder| resolve(folder, &reference));
                for candidate in candidates {
                    if candidate != path
                        && !found.contains(&candidate)
                        && let Some(sourced_text) = read(&candidate)
                    {
                        found.insert(candidate.clone());
                        pending.push((candidate, sourced_text));
                    }
                }
            }
        }
        found.into_iter().collect()
    }

    fn interpret(&self, path: &str, output: &ToolOutput) -> Result<Vec<LineFinding>, String> {
        // 0: clean, 1: findings, 2: a file could not be parsed (reported as findings too).
        if !matches!(output.code, Some(0..=2)) {
            let reason = output.stderr.lines().next().unwrap_or("no message");
            return Err(format!("shellcheck failed (exit {:?}): {reason}", output.code));
        }
        if output.code != Some(0) && output.stdout.trim().is_empty() {
            return Err(format!("shellcheck said there are faults (exit {:?}) without naming one", output.code));
        }
        let mut findings = Vec::new();
        for line in output.stdout.lines().filter(|line| !line.trim().is_empty()) {
            let captures = LINE.captures(line).ok_or_else(|| format!("unreadable shellcheck output: `{line}`"))?;
            let found = |index: usize| captures.get(index).map_or("", |matched| matched.as_str());
            if plain(found(1)) != path {
                continue;
            }
            let number = found(2).parse().map_err(|_| format!("unreadable shellcheck output: `{line}`"))?;
            findings.push(LineFinding::new(number, format!("{} {}", found(4), found(3))));
        }
        Ok(findings)
    }
}

/// What a script may source: each path written on a line that sources a file, or on a `shellcheck source=` line.
/// `ShellCheck` drops the variable start of a path (`$here/lib.sh`, `$(dirname "$0")/lib.sh`), so each
/// path is also given without its first part. Too many names only cost a read: those that are no file are ignored.
fn sourced(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| SOURCE_LINE.is_match(line) || SOURCE_DIRECTIVE.is_match(line))
        .flat_map(|line| {
            line.split(|character: char| character.is_whitespace() || "\"'`$(){};&|<>=".contains(character))
        })
        .flat_map(|word| [Some(word.trim_start_matches('/')), word.split_once('/').map(|(_, rest)| rest)])
        .flatten()
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The folders where the files sourced by the script `path` are looked for, each as a file inside it
/// (what `resolve` starts from): its own, the root, and those of its `source-path=` lines.
fn source_folders(path: &str, text: &str) -> Vec<String> {
    let mut folders = vec![path.to_owned(), String::new()];
    for written in SOURCE_PATH.captures_iter(text).filter_map(|captures| captures.get(1)) {
        let (from, folder) = match written.as_str().strip_prefix("SCRIPTDIR/") {
            Some(folder) => (path, folder),
            None => ("", written.as_str()),
        };
        folders.extend(resolve(from, folder).map(|folder| format!("{folder}/_")));
    }
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(options: &str) -> ShellCheck {
        ShellCheck::configured(toml::from_str(options).unwrap()).unwrap()
    }

    fn output(code: i32, stdout: &str) -> ToolOutput {
        ToolOutput { code: Some(code), stdout: stdout.to_owned(), stderr: String::new() }
    }

    #[test]
    fn a_finding_says_its_code_and_text() {
        let found = rule("").interpret("bin/a", &output(1, "./bin/a:3:6: note: Double quote. [SC2086]\n")).unwrap();
        assert_eq!(found, [LineFinding::new(3, "SC2086 Double quote.")]);
    }

    #[test]
    fn a_clean_script_has_no_finding() {
        assert_eq!(rule("").interpret("bin/a", &output(0, "")).unwrap(), vec![]);
    }

    #[test]
    fn findings_of_a_sourced_file_are_left_to_its_own_check() {
        let text = "bin/lib.sh:1:1: warning: Unused. [SC2034]\n";
        assert_eq!(rule("").interpret("bin/a", &output(1, text)).unwrap(), vec![]);
    }

    #[test]
    fn an_unreadable_output_or_a_failure_is_an_error() {
        assert!(rule("").interpret("a", &output(1, "something else\n")).is_err());
        assert!(rule("").interpret("a", &output(4, "")).is_err());
        let signalled = ToolOutput { code: None, stdout: String::new(), stderr: String::new() };
        assert!(rule("").interpret("a", &signalled).is_err());
    }

    #[test]
    fn options_are_refused_when_wrong() {
        for options in ["severity = \"loud\"", "exclude_codes = [\"2034\"]", "shell = \"\"", "shell = \"--x\""] {
            assert!(ShellCheck::configured(toml::from_str(options).unwrap()).is_err(), "{options}");
        }
    }

    #[test]
    fn arguments_follow_the_options_and_the_shebang() {
        let configured = rule("severity = \"info\"\nshell = \"sh\"\nexclude_codes = [\"SC2034\", \"SC2154\"]");
        let without = configured.arguments("bin/a", "echo\n", None);
        assert_eq!(
            without,
            [
                "-x",
                "--norc",
                "--source-path=SCRIPTDIR:.",
                "--format=gcc",
                "--severity=info",
                "--shell=sh",
                "--exclude=2034,2154",
                "./bin/a"
            ]
        );
        assert!(
            !configured
                .arguments("bin/a", "#!/bin/bash\n", None)
                .iter()
                .any(|argument| argument.starts_with("--shell"))
        );
    }

    #[test]
    fn sourced_files_are_found_in_both_places() {
        let mut read = |path: &str| match path {
            "bin/lib.sh" => Some(". ./deep.sh\n".to_owned()),
            "bin/deep.sh" | "x/dyn.sh" => Some(String::new()),
            _ => None,
        };
        let text = ". ./lib.sh\n# shellcheck source=../x/dyn.sh\n. \"$other\"\n";
        let found = rule("").dependencies("bin/a", text, &mut read);
        assert_eq!(found, ["bin/deep.sh", "bin/lib.sh", "x/dyn.sh"]);
    }

    #[test]
    fn every_way_to_source_a_file_that_shellcheck_follows_is_seen() {
        for text in [
            ". \"$(dirname \"$0\")/lib/c.sh\"\n",
            ". \"${0%/*}/lib/c.sh\"\n",
            "source $here/lib/c.sh\n",
            "[ -n \"$1\" ] && . ./lib/c.sh\n",
            "if x; then . 'lib/c.sh'; fi\n",
            "# shellcheck source-path=SCRIPTDIR/lib\n. c.sh\n",
            "# shellcheck source-path=bin/lib\n. c.sh\n",
        ] {
            let mut read = |path: &str| (path == "bin/lib/c.sh").then(String::new);
            assert_eq!(rule("").dependencies("bin/a", text, &mut read), ["bin/lib/c.sh"], "{text}");
        }
    }

    #[test]
    fn code_1_without_a_finding_is_an_error() {
        assert!(rule("").interpret("a", &output(1, "")).is_err());
        assert!(rule("").interpret("a", &output(2, "")).is_err());
    }
}
