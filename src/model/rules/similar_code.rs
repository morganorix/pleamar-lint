//! `similar-code`: two blocks of lines that are the same once names and values are erased (a block
//! copied, then its names changed). The words of the language and the names of fields stay, else
//! all code would look alike. It is to be shared, not copied.
//!
//! Options: `minimum_lines` (default 8), `minimum_tokens` (default 50), `comment` (text from it
//! to the end of the line is ignored) and `message`.
//!
//! Each line of code is reduced to a shape (`local I = N`). Every window of `minimum_lines`
//! lines is looked up in a table of the windows already seen: two equal windows are extended
//! while the following lines still match. A block in which more than half of the lines repeat a
//! shape already seen in it is a list (constants, handlers): data, not a copy. Each block is a
//! finding on its first line; of blocks that overlap, only the longest is kept, never its pieces.

use crate::core::path::extension;
use crate::model::facts::language::SCENE_WORDS;
use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::common::{code_of, compiled, optional_comment, readable};
use crate::model::source::{Source, numbered_lines};
use regex::Regex;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

/// Name of the kind of rule.
pub const NAME: &str = "similar-code";

/// Length of a copied block, by default.
pub(in crate::model) const DEFAULT_MINIMUM_LINES: usize = 8;
/// Words and signs of a copied block, by default.
pub(in crate::model) const DEFAULT_MINIMUM_TOKENS: usize = 50;
/// What the finding says when the configuration gives no `message`.
const DEFAULT_MESSAGE: &str = "block copied: share it";

/// The words of the languages read (Luau, pleamar, shell), kept as they are in a shape.
const KEYWORDS: &[&str] = &[
    "and",
    "break",
    "case",
    "component",
    "const",
    "continue",
    "do",
    "done",
    "elif",
    "else",
    "elseif",
    "end",
    "esac",
    "event",
    "export",
    "false",
    "fi",
    "for",
    "function",
    "if",
    "in",
    "let",
    "library",
    "local",
    "model",
    "nil",
    "not",
    "or",
    "page",
    "part",
    "prop",
    "repeat",
    "return",
    "spring",
    "then",
    "true",
    "type",
    "typeof",
    "until",
    "while",
];

/// One piece of a line: a text, a color or a number, a word, a two-character operator or any other mark.
static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    compiled(
        r#""(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|#[0-9A-Fa-f]{3,8}\b|[0-9][0-9A-Za-z_.]*|[\p{L}_][\p{L}\p{M}\p{N}_]*|==|~=|!=|<=|>=|\.\.|->|&&|\|\||\S"#,
    )
});

/// Options of `similar-code`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimilarCodeOptions {
    /// Number of lines from which two equal blocks are a finding (default 8).
    pub minimum_lines: Option<usize>,
    /// Number of tokens a block holds at least (default 50).
    pub minimum_tokens: Option<usize>,
    /// Token that starts a comment: the rest of the line is ignored.
    pub comment: Option<String>,
    /// What the finding says.
    #[serde(default)]
    pub message: String,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct SimilarCode {
    minimum_lines: usize,
    minimum_tokens: usize,
    comment: Option<String>,
    message: String,
}

/// A line of code: its file, its number in the file and how many tokens it holds.
struct Code {
    file: usize,
    number: usize,
    tokens: usize,
}

/// A block found twice, seen from one of its two places.
struct Block {
    file: usize,
    first: usize,
    length: usize,
    other_file: usize,
    other_first: usize,
}

/// The shape of a line (names and values erased), its number of tokens and whether it ends a table
/// entry or opens a table (`{` or `,`), so that a field name that starts the next line is kept.
/// `in_table` tells that the line before ended so.
fn shape_of(code: &str, in_table: bool, is_scene: bool) -> (String, usize, bool) {
    let tokens: Vec<&str> = TOKEN.find_iter(code).map(|found| found.as_str()).collect();
    let mut shape = String::new();
    for (index, token) in tokens.iter().enumerate() {
        let before = index.checked_sub(1).and_then(|previous| tokens.get(previous)).copied();
        let after = tokens.get(index + 1).copied();
        let first = token.chars().next().unwrap_or(' ');
        if !shape.is_empty() {
            shape.push(' ');
        }
        if first == '"' || first == '\'' {
            shape.push('S');
        } else if first.is_ascii_digit() || (first == '#' && token.len() > 1) {
            shape.push('N');
        } else if first.is_alphabetic() || first == '_' {
            let field = matches!(before, Some("." | ":"))
                || (index == 0 && in_table && after == Some("="))
                || (index == 0 && after == Some(":"))
                || (matches!(before, Some("{" | ",")) && after == Some("="));
            shape.push_str(if field || KEYWORDS.contains(token) || (is_scene && SCENE_WORDS.contains(token)) {
                token
            } else {
                "I"
            });
        } else {
            shape.push_str(token);
        }
    }
    (shape, tokens.len(), matches!(tokens.last(), Some(&("{" | ","))))
}

/// Whether more than half of the lines repeat a shape already seen among `shapes`: a table of
/// constants or a row of `on press` handlers, which is data and not a copy.
fn is_list(shapes: &[usize]) -> bool {
    let distinct: HashSet<&usize> = shapes.iter().collect();
    distinct.len() * 2 < shapes.len()
}

impl SimilarCode {
    /// The lines of code of `files`: their numbers, the identifier of their shape (equal shapes
    /// share one) and, for each file, the range of its lines.
    fn read(&self, files: &[Source<'_>]) -> (Vec<Code>, Vec<usize>, Vec<Range<usize>>) {
        let mut known: HashMap<String, usize> = HashMap::new();
        let (mut codes, mut identifiers, mut ranges) = (Vec::new(), Vec::new(), Vec::new());
        for (file, source) in files.iter().enumerate() {
            let begin = codes.len();
            let mut in_table = false;
            let is_scene = extension(source.path) == Some("plm");
            for (number, line) in numbered_lines(&readable(source.text, self.comment.as_deref())) {
                let (shape, tokens, opens_table) = shape_of(code_of(line, self.comment.as_deref()), in_table, is_scene);
                if tokens == 0 {
                    continue;
                }
                in_table = opens_table;
                let next = known.len();
                identifiers.push(*known.entry(shape).or_insert(next));
                codes.push(Code { file, number, tokens });
            }
            ranges.push(begin..codes.len());
        }
        (codes, identifiers, ranges)
    }

    /// How many lines match from `first` and from `second` (two lines of code, `first` the earlier),
    /// without leaving their files and without the two blocks overlapping.
    fn run_length(codes: &[Code], identifiers: &[usize], first: usize, second: usize) -> usize {
        let (Some(left), Some(right)) = (codes.get(first), codes.get(second)) else { return 0 };
        let mut length = 0;
        while let (Some(one), Some(other)) = (codes.get(first + length), codes.get(second + length)) {
            let overlapping = left.file == right.file && first + length >= second;
            if one.file != left.file
                || other.file != right.file
                || overlapping
                || identifiers.get(first + length) != identifiers.get(second + length)
            {
                break;
            }
            length += 1;
        }
        length
    }

    /// Every block found twice, seen from each of its two places.
    fn blocks(&self, codes: &[Code], identifiers: &[usize], ranges: &[Range<usize>]) -> Vec<Block> {
        let window = self.minimum_lines;
        let mut seen: HashMap<&[usize], usize> = HashMap::new();
        let mut extended: HashSet<(usize, usize)> = HashSet::new();
        let mut blocks = Vec::new();
        for range in ranges {
            for start in range.start..(range.end + 1).saturating_sub(window) {
                let Some(key) = identifiers.get(start..start + window) else { continue };
                let earlier = *seen.entry(key).or_insert(start);
                if earlier == start || extended.contains(&(earlier, start)) {
                    continue;
                }
                let length = Self::run_length(codes, identifiers, earlier, start);
                extended.extend((0..length).map(|offset| (earlier + offset, start + offset)));
                let tokens: usize =
                    codes.get(earlier..earlier + length).map_or(0, |lines| lines.iter().map(|code| code.tokens).sum());
                let shapes = identifiers.get(earlier..earlier + length).unwrap_or_default();
                if length < window || tokens < self.minimum_tokens || is_list(shapes) {
                    continue;
                }
                let (Some(left), Some(right)) = (codes.get(earlier), codes.get(start)) else { continue };
                blocks.push(Block {
                    file: left.file,
                    first: earlier,
                    length,
                    other_file: right.file,
                    other_first: start,
                });
                blocks.push(Block {
                    file: right.file,
                    first: start,
                    length,
                    other_file: left.file,
                    other_first: earlier,
                });
            }
        }
        blocks
    }
}

impl Configurable for SimilarCode {
    type Options = SimilarCodeOptions;

    fn configured(options: SimilarCodeOptions) -> Result<Self, String> {
        let minimum_lines = options.minimum_lines.unwrap_or(DEFAULT_MINIMUM_LINES);
        if minimum_lines < 2 {
            return Err("option `minimum_lines` must be 2 or more".to_owned());
        }
        let message = if options.message.is_empty() { DEFAULT_MESSAGE.to_owned() } else { options.message };
        Ok(Self {
            minimum_lines,
            minimum_tokens: options.minimum_tokens.unwrap_or(DEFAULT_MINIMUM_TOKENS),
            comment: optional_comment(options.comment, "comment")?,
            message,
        })
    }
}

impl Rule for SimilarCode {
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
        let (codes, identifiers, ranges) = self.read(files);
        let mut blocks = self.blocks(&codes, &identifiers, &ranges);
        blocks.sort_by(|left, right| right.length.cmp(&left.length).then(left.first.cmp(&right.first)));
        let mut kept: Vec<Range<usize>> = Vec::new();
        let mut findings = Vec::new();
        for block in blocks {
            let range = block.first..block.first + block.length;
            if kept.iter().any(|chosen| chosen.start < range.end && range.start < chosen.end) {
                continue;
            }
            let number_at = |index: usize| codes.get(index).map_or(0, |code| code.number);
            let other_last = number_at(block.other_first + block.length - 1);
            let other_path = files.get(block.other_file).map_or("", |source| source.path);
            let message =
                format!("{}: same shape as {other_path}:{}-{other_last}", self.message, number_at(block.other_first));
            findings.push((block.file, LineFinding::new(number_at(block.first), message)));
            kept.push(range);
        }
        findings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule() -> SimilarCode {
        let settings = "minimum_lines = 4\nminimum_tokens = 10\ncomment = '--'\nmessage = 'copied'\n";
        SimilarCode::configured(toml::from_str(settings).unwrap()).unwrap()
    }

    const FIRST: &str = "-- First.\nlocal function area(width, height)\n    local total = width * height\n    if total > 100 then\n        total = 100\n    end\n    return total\nend\n";
    /// The same block, every name and value changed.
    const RENAMED: &str = "local x = 1\n\nlocal function surface(wide, tall)\n    local sum = wide * tall\n    if sum > 7 then\n        sum = 9\n    end\n    return sum\nend\n";

    fn found(files: &[(&str, &str)]) -> Vec<(usize, usize, String)> {
        let sources: Vec<Source<'_>> = files.iter().map(|&(path, text)| Source { path, text }).collect();
        rule()
            .check_files(&sources)
            .into_iter()
            .map(|(index, finding)| (index, finding.line, finding.message))
            .collect()
    }

    #[test]
    fn copied_block_with_every_name_changed_is_found_in_both_files() {
        let mut found = found(&[("a.luau", FIRST), ("b.luau", RENAMED)]);
        found.sort();
        assert_eq!(
            found,
            [
                (0, 2, "copied: same shape as b.luau:3-9".to_owned()),
                (1, 3, "copied: same shape as a.luau:2-8".to_owned()),
            ]
        );
    }

    #[test]
    fn copy_inside_one_file_is_found_once_per_place() {
        let text = format!("{FIRST}\n{FIRST}");
        let found = found(&[("a.luau", &text)]);
        let mut lines: Vec<usize> = found.iter().map(|(_, line, _)| *line).collect();
        lines.sort_unstable();
        assert_eq!(lines, [2, 11]);
    }

    #[test]
    fn longest_block_only_is_reported_not_its_pieces() {
        let found = found(&[("a.luau", FIRST), ("b.luau", RENAMED)]);
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn different_code_or_a_short_block_is_silent() {
        let other = "local function run()\n    for index = 1, 3 do\n        print(index)\n    end\n    while ready() do\n        wait()\n    end\nend\n";
        assert_eq!(found(&[("a.luau", FIRST), ("b.luau", other)]), []);
        let short = "local function area(width, height)\n    return width * height\nend\n";
        assert_eq!(found(&[("a.luau", short), ("b.luau", short)]), []);
    }

    #[test]
    fn field_names_are_kept_so_other_fields_are_other_code() {
        let one =
            "local box = {\n    width = 1,\n    height = 2,\n    depth = 3,\n    color = 4,\n}\nreturn box.width\n";
        let other = "local box = {\n    left = 1,\n    right = 2,\n    top = 3,\n    bottom = 4,\n}\nreturn box.left\n";
        assert_eq!(found(&[("a.luau", one), ("b.luau", other)]), []);
    }

    #[test]
    fn list_of_lines_of_one_shape_is_data_not_a_copy() {
        let list = |name: &str, start: usize| {
            let lines: Vec<String> =
                (0..12).map(|index| format!("on press {name}{index} {{ focus = {} }}\n", index + start)).collect();
            lines.concat()
        };
        assert_eq!(found(&[("a.plm", &list("button", 0)), ("b.plm", &list("switch", 20))]), []);
    }

    #[test]
    fn options_are_checked() {
        assert!(SimilarCode::configured(toml::from_str("minimum_lines = 1").unwrap()).is_err());
        assert!(SimilarCode::configured(toml::from_str("comment = ''").unwrap()).is_err());
        assert!(SimilarCode::configured(SimilarCodeOptions::default()).is_ok());
    }
}
