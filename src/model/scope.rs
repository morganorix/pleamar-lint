//! The targeted scope: which names a change touches, which files depend on them, and which files
//! each rule then reads. Pure logic: the texts and the diff come from outside.

use crate::core::path::extension;
use crate::core::pattern::Pattern;
use crate::core::words::words;
use crate::model::configuration::Link;
use crate::model::rules::ActiveRule;
use crate::model::rules::common::{QUOTED, code_of, compiled};
use regex::Regex;
use std::collections::BTreeSet;
use std::sync::LazyLock;

static SCENE_NAME: LazyLock<Regex> = LazyLock::new(|| {
    compiled(
        r"\b(?:service\s+[\w.]+\s+as|(?:let|spring|part|component|fact|prop|event|model|text|pose|image|figure|font|shader|gesture|posture|service|pages)|zone\s+[\p{L}_][\p{L}\p{M}\p{N}_]*)\s+([\p{L}_][\p{L}\p{M}\p{N}_]*)",
    )
});
static LUAU_FUNCTION: LazyLock<Regex> = LazyLock::new(|| {
    compiled(r"\bfunction\s+(?:[A-Za-z0-9_]+[.:])*([A-Za-z_][A-Za-z0-9_]*)|\b([A-Za-z_][A-Za-z0-9_]*)\s*=\s*function\b")
});
static REQUIRE: LazyLock<Regex> = LazyLock::new(|| compiled(r#"\brequire\s*\(?\s*["']([^"']*)["']\s*(\.\.)?"#));

/// What ran: told to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Summary {
    /// Everything, because the user asked for it: nothing to say.
    Asked,
    /// Everything, for this reason.
    All(String),
    /// Only these counts of files.
    Targeted {
        /// Files that differ from the base.
        changed: usize,
        /// Files that depend on them.
        dependents: usize,
        /// Files added by hand or by the last failures.
        added: usize,
    },
}

/// A targeted scope.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scope {
    /// Existing files to check, relative to the root.
    pub files: BTreeSet<String>,
    /// Those files and the deleted ones: what can trigger a rule to read all its files.
    pub touched: BTreeSet<String>,
}

/// Names that the changed `lines` (from 1) of the file `path` declare: `.plm` declarations
/// (their header may span several lines) and `.luau` functions.
#[must_use]
pub fn declared_names(path: &str, text: &str, lines: &BTreeSet<usize>) -> BTreeSet<String> {
    let (pattern, comment) = match extension(path) {
        Some("plm") => (&SCENE_NAME, "//"),
        Some("luau") => (&LUAU_FUNCTION, "--"),
        _ => return BTreeSet::new(),
    };
    let code: Vec<String> = text
        .lines()
        .map(|line| {
            let unquoted = QUOTED.replace_all(line, "\"\"");
            code_of(&unquoted, Some(comment)).to_owned()
        })
        .collect();
    let mut names = BTreeSet::new();
    for (index, line) in code.iter().enumerate() {
        for found in pattern.captures_iter(line) {
            let Some(name) = found.get(1).or_else(|| found.get(2)) else { continue };
            let is_model = found.get(0).is_some_and(|whole| whole.as_str().starts_with("model"));
            let last = header_end(&code, index, is_model);
            if lines.range(index + 1..=last + 1).next().is_some() {
                names.insert(name.as_str().to_owned());
            }
        }
    }
    names
}

/// Index of the last line of the declaration starting at `start`: brackets still open (braces
/// too for a `model`, whose fields are part of it), a trailing comma or operator continue it.
fn header_end(code: &[String], start: usize, with_braces: bool) -> usize {
    let mut depth = 0_i64;
    for (index, line) in code.iter().enumerate().skip(start) {
        for character in line.chars() {
            match character {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                '{' if with_braces => depth += 1,
                '}' if with_braces => depth -= 1,
                _ => {}
            }
        }
        let unfinished = line.trim_end().ends_with([',', '+', '-', '*', '/', '=', '&', '|', '?', ':', '<', '>']);
        if depth <= 0 && !unfinished {
            return index;
        }
    }
    start
}

/// Names to look for in the other files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sought {
    /// Scene names: any file citing one depends on the change.
    pub scene: BTreeSet<String>,
    /// Luau function names: any `.luau` file citing one depends on the change.
    pub functions: BTreeSet<String>,
    /// Changed `.luau` files: the files that require them depend on the change.
    pub modules: BTreeSet<String>,
}

impl Sought {
    /// Adds what the changed `lines` of one version of `path` declare.
    pub fn add(&mut self, path: &str, text: &str, lines: &BTreeSet<usize>) {
        let names = declared_names(path, text, lines);
        match extension(path) {
            Some("luau") => {
                self.functions.extend(names);
                self.modules.insert(path.to_owned());
            }
            _ => self.scene.extend(names),
        }
    }

    /// Whether nothing is sought.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.scene.is_empty() && self.functions.is_empty() && self.modules.is_empty()
    }

    /// Whether the file `path`, of content `text`, depends on the change.
    #[must_use]
    pub fn concerns(&self, path: &str, text: &str) -> bool {
        let is_luau = extension(path) == Some("luau");
        words(text).any(|word| self.scene.contains(word) || (is_luau && self.functions.contains(word)))
            || (is_luau && self.requires(path, text))
    }

    /// Whether `text` requires a changed module: by its path, relative to the root or to the
    /// file, or by a folder completed at run time (`require("src/Controller/" .. name)`).
    fn requires(&self, path: &str, text: &str) -> bool {
        REQUIRE.captures_iter(text).any(|found| {
            let Some(target) = found.get(1) else { return false };
            let target = resolved(path, target.as_str());
            let completed = found.get(2).is_some() && target.ends_with('/');
            self.modules.iter().any(|module| {
                let stem = module.strip_suffix(".luau").unwrap_or(module);
                stem == target || (completed && stem.starts_with(&target))
            })
        })
    }
}

/// `target` of a `require` written in `path`: `./` and `../` start from the folder of the file.
fn resolved(path: &str, target: &str) -> String {
    if !target.starts_with('.') {
        return target.to_owned();
    }
    let mut parts: Vec<&str> = path.split('/').collect();
    parts.pop();
    for part in target.split('/') {
        match part {
            "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

/// Files of `project` that the links of the configuration attach to the changed files.
///
/// # Errors
///
/// The pattern of a used link that matches no file: a typo would narrow the scope unseen.
pub fn linked<'a>(
    links: &[Link],
    changed: &BTreeSet<String>,
    project: &'a [String],
) -> Result<BTreeSet<&'a str>, String> {
    let mut found = BTreeSet::new();
    for link in links {
        let from = Pattern::new(&link.from);
        if !changed.iter().any(|path| from.matches(path)) {
            continue;
        }
        for text in &link.also {
            let pattern = Pattern::new(text);
            let mut matched = project.iter().filter(|path| pattern.matches(path)).peekable();
            if matched.peek().is_none() {
                return Err(format!("scope: link to `{text}`: no such file"));
            }
            found.extend(matched.map(String::as_str));
        }
    }
    Ok(found)
}

/// Files of `project` that `rule` reads in this `scope` (`None`: everything). A rule comparing
/// several files, or whose reference file is touched, reads all its files.
#[must_use]
pub fn files_of_rule<'a>(rule: &ActiveRule, project: &'a [String], scope: Option<&Scope>) -> Vec<&'a str> {
    let whole = scope.is_none_or(|scope| {
        (rule.rule().several_files() && scope.touched.iter().any(|path| rule.reads(path)))
            || scope.touched.iter().any(|path| rule.refers_to(path))
    });
    project
        .iter()
        .filter(|path| rule.reads(path))
        .filter(|path| whole || scope.is_some_and(|scope| scope.files.contains(*path)))
        .map(String::as_str)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::configuration::ConfiguredRule;
    use crate::model::finding::LineFinding;
    use crate::model::rule::Rule;
    use std::sync::Arc;

    fn names(path: &str, text: &str, line: usize) -> Vec<String> {
        declared_names(path, text, &BTreeSet::from([line])).into_iter().collect()
    }

    #[test]
    fn scene_declarations_of_any_case() {
        for keyword in ["let", "spring", "part", "component", "fact", "prop", "event", "model", "text"] {
            assert_eq!(names("a.plm", &format!("    {keyword} myName_2 = 1\n"), 1), ["myName_2"], "{keyword}");
        }
        assert_eq!(names("a.plm", "zone box Hit { }\n", 1), ["Hit"]);
        assert_eq!(names("a.plm", "w: 2 // let gone\ntext \"let x\" {\n", 1), Vec::<String>::new());
    }

    #[test]
    fn a_changed_header_line_names_its_component_but_not_the_body() {
        let text = "component Row(a: text,\n              b: number = 0) {\n    w: 1\n}\n";
        assert_eq!(names("a.plm", text, 2), ["Row"]);
        assert_eq!(names("a.plm", text, 3), Vec::<String>::new());
    }

    #[test]
    fn a_line_after_an_operator_belongs_to_the_declaration() {
        let text = "let total = first +\n    second\nbox {}\n";
        assert_eq!(names("a.plm", text, 2), ["total"]);
        assert_eq!(names("a.plm", text, 3), Vec::<String>::new());
    }

    #[test]
    fn luau_functions() {
        assert_eq!(names("a.luau", "function Feature:openPage(n)\n", 1), ["openPage"]);
        assert_eq!(names("a.luau", "local close = function()\n", 1), ["close"]);
    }

    #[test]
    fn requires_of_a_changed_module() {
        let mut sought = Sought::default();
        sought.add("src/Controller/Wifi.luau", "", &BTreeSet::new());
        assert!(sought.concerns("menu.luau", "require(\"src/Controller/\" .. name)"));
        assert!(sought.concerns("src/Controller/Vpn.luau", "require(\"./Wifi\")"));
        assert!(!sought.concerns("menu.luau", "require(\"src/Controller/Vpn\")"));
        assert!(!sought.concerns("menu.plm", "require(\"src/Controller/Wifi\")"));
    }

    struct Comparing;

    impl Rule for Comparing {
        fn several_files(&self) -> bool {
            true
        }

        fn check(&self, _: &str) -> Vec<LineFinding> {
            Vec::new()
        }
    }

    fn rule(rule: Arc<dyn Rule>, references: &[&str]) -> ActiveRule {
        ActiveRule::new(&ConfiguredRule {
            name: "comparing",
            enabled: true,
            report: false,
            files: vec!["*.plm".to_owned()],
            exclude: Vec::new(),
            references: references.iter().map(|&text| text.to_owned()).collect(),
            rule,
            reading: None,
            settings: String::new(),
        })
    }

    #[test]
    fn several_files_and_reference_rules_read_their_whole_domain() {
        let project = ["a.plm".to_owned(), "b.plm".to_owned()];
        let changed = |path: &str| {
            let files = BTreeSet::from([path.to_owned()]);
            Scope { files: files.clone(), touched: files }
        };
        let comparing = rule(Arc::new(Comparing), &[]);
        assert_eq!(files_of_rule(&comparing, &project, Some(&changed("a.plm"))), ["a.plm", "b.plm"]);
        assert_eq!(files_of_rule(&comparing, &project, Some(&changed("x.sh"))), [] as [&str; 0]);
        let single = rule(Arc::new(crate::model::rules::whitespace::Whitespace::default()), &["list.txt"]);
        assert_eq!(files_of_rule(&single, &project, Some(&changed("a.plm"))), ["a.plm"]);
        assert_eq!(files_of_rule(&single, &project, Some(&changed("list.txt"))), ["a.plm", "b.plm"]);
    }
}
