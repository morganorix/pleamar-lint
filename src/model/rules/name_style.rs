//! `name-style`: a declared name is written in one of the styles asked (`camelCase`, `PascalCase`,
//! `UPPER_CASE`), and, with `prefixes`, starts with one of them (`isOpen`, `hasFocus`).
//!
//! Options: `declaration` (required; its first group is the name), `style` (required; one style or a
//! list), `prefixes` (the name starts with one of them, followed by a capital: `isOpen`),
//! `allowed` (names, or one segment of a dotted name, always correct), `comment` (text from it to
//! the end of the line is ignored), `message` (required). A dotted name (`panel.x`) is judged
//! segment by segment; leading underscores do not count. The finding gives the proposed name when the
//! conversion is sure (`page_height` → `pageHeight`), never otherwise.

use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule, numbered_lines};
use crate::model::rules::identifier::{Fault, Style, is_identifier, message_of, segments, split_underscores, tokens};
use crate::model::rules::{ConfiguredPattern, code_of, optional_comment, required_message};
use regex::Regex;
use serde::Deserialize;

/// Name of the kind of rule.
pub const NAME: &str = "name-style";

/// One style, or several of which any is right.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum StyleSetting {
    /// A single style.
    One(String),
    /// Several styles: the first is the one proposed.
    Several(Vec<String>),
}

/// Options of `name-style`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NameStyleOptions {
    /// Pattern of a declaration; its first group is the name.
    pub declaration: Option<ConfiguredPattern>,
    /// The style, or the styles, a name may have.
    pub style: Option<StyleSetting>,
    /// Prefixes of which the name starts with one, followed by a capital.
    #[serde(default)]
    pub prefixes: Vec<String>,
    /// Names, or segments, that are always correct.
    #[serde(default)]
    pub allowed: Vec<String>,
    /// Token that starts a comment: the rest of the line is ignored.
    pub comment: Option<String>,
    /// What the finding says.
    #[serde(default)]
    pub message: String,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct NameStyle {
    declaration: Regex,
    styles: Vec<Style>,
    prefixes: Vec<String>,
    allowed: Vec<String>,
    comment: Option<String>,
    message: String,
}

impl NameStyle {
    /// Whether `name` is written like one of the styles, with its prefix when one is asked.
    fn fault(&self, name: &str) -> Option<Fault> {
        let mut proposed = String::new();
        let mut wrong = false;
        let mut sure = true;
        for (offset, segment) in segments(name) {
            if offset > 0 {
                proposed.push('.');
            }
            let (underscores, core) = split_underscores(segment);
            let judged = is_identifier(segment) && !core.is_empty() && !self.is_allowed(name, segment);
            if !judged || self.styles.iter().any(|style| style.accepts(core)) {
                proposed.push_str(segment);
                continue;
            }
            wrong = true;
            if let Some(better) = self.styles.iter().find_map(|style| style.convert(core)) {
                proposed.extend([underscores, &better]);
            } else {
                sure = false;
                proposed.push_str(segment);
            }
        }
        let last = if wrong && sure { proposed.as_str() } else { name };
        let missing = !self.has_prefix(last);
        if !wrong && !missing {
            return None;
        }
        Some(Fault { proposed: (wrong && sure && !missing).then_some(proposed) })
    }

    fn is_allowed(&self, name: &str, segment: &str) -> bool {
        self.allowed.iter().any(|allowed| allowed == name || allowed == segment)
    }

    /// Whether the last segment of `name` starts with a prefix: the prefix as its first word, and a word after it.
    fn has_prefix(&self, name: &str) -> bool {
        if self.prefixes.is_empty() {
            return true;
        }
        let Some((_, last)) = segments(name).pop() else { return true };
        if self.is_allowed(name, last) {
            return true;
        }
        let (_, core) = split_underscores(last);
        let words: Vec<&str> = tokens(core).into_iter().filter_map(|(start, end)| core.get(start..end)).collect();
        words.len() > 1
            && words.first().is_some_and(|first| self.prefixes.iter().any(|prefix| prefix.eq_ignore_ascii_case(first)))
    }
}

impl Configurable for NameStyle {
    type Options = NameStyleOptions;

    fn configured(options: NameStyleOptions) -> Result<Self, String> {
        let declaration = options.declaration.ok_or("option `declaration` is missing")?.0;
        if declaration.capture_names().count() < 2 {
            return Err("option `declaration` needs a group: the name".to_owned());
        }
        let texts = match options.style.ok_or("option `style` is missing")? {
            StyleSetting::One(text) => vec![text],
            StyleSetting::Several(texts) => texts,
        };
        let styles: Vec<Style> = texts
            .iter()
            .map(|text| {
                Style::parse(text).ok_or_else(|| {
                    format!("option `style`: `{text}` is not one of `camelCase`, `PascalCase`, `UPPER_CASE`")
                })
            })
            .collect::<Result<_, _>>()?;
        if styles.is_empty() {
            return Err("option `style` is empty".to_owned());
        }
        if options.prefixes.iter().any(String::is_empty) {
            return Err("option `prefixes` has an empty prefix".to_owned());
        }
        Ok(Self {
            declaration,
            styles,
            prefixes: options.prefixes,
            allowed: options.allowed,
            comment: optional_comment(options.comment, "comment")?,
            message: required_message(options.message)?,
        })
    }
}

impl Rule for NameStyle {
    fn check(&self, text: &str) -> Vec<LineFinding> {
        let mut findings = Vec::new();
        for (number, line) in numbered_lines(text) {
            let code = code_of(line, self.comment.as_deref());
            for name in self.declaration.captures_iter(code).filter_map(|found| found.get(1)).map(|name| name.as_str())
            {
                if let Some(fault) = self.fault(name) {
                    findings.push(LineFinding::new(number, message_of(&self.message, name, fault.proposed.as_deref())));
                }
            }
        }
        findings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(settings: &str) -> NameStyle {
        NameStyle::configured(toml::from_str(settings).unwrap()).unwrap()
    }

    fn messages(rule: &NameStyle, text: &str) -> Vec<(usize, String)> {
        rule.check(text).into_iter().map(|finding| (finding.line, finding.message)).collect()
    }

    const FACTS: &str = "declaration = '^\\s*fact\\s+([A-Za-z_][A-Za-z0-9_.]*)'\nstyle = 'camelCase'\ncomment = '//'\nmessage = 'name'\n";

    #[test]
    fn faulty_name_is_found_with_its_proposal() {
        let found = messages(&rule(FACTS), "fact ok = 1\nfact page_height = 1\nfact Mixed_up = 1\n");
        assert_eq!(
            found,
            [(2, "name: `page_height` (proposed `pageHeight`)".to_owned()), (3, "name: `Mixed_up`".to_owned())]
        );
    }

    #[test]
    fn correct_commented_and_allowed_names_are_silent() {
        let allowed = rule(&format!("{FACTS}allowed = ['Odd_name', 'on_off']\n"));
        assert_eq!(
            messages(&allowed, "fact pageHeight = 1\n// fact bad_name = 1\nfact _private = 1\nfact Odd_name = 1\n"),
            []
        );
    }

    #[test]
    fn each_segment_of_a_dotted_name_is_judged() {
        let dotted = rule(&format!("{FACTS}allowed = ['on_off']\n"));
        let found =
            messages(&dotted, "fact panel.x = 1\nfact panel.left_edge = 1\nfact tw.3 = 1\nfact on_off.value = 1\n");
        assert_eq!(found, [(2, "name: `panel.left_edge` (proposed `panel.leftEdge`)".to_owned())]);
    }

    #[test]
    fn several_styles_all_pass_and_the_first_is_proposed() {
        let both = rule(
            "declaration = '^\\s*let\\s+([A-Za-z_]\\w*)'\nstyle = ['UPPER_CASE', 'camelCase']\nmessage = 'name'\n",
        );
        let found = messages(&both, "let PAGE_H = 1\nlet pageH = 1\nlet page_h = 1\n");
        assert_eq!(found, [(3, "name: `page_h` (proposed `PAGE_H`)".to_owned())]);
    }

    #[test]
    fn prefix_is_asked_after_the_style() {
        let booleans = rule(&format!("{FACTS}prefixes = ['is', 'has']\n"));
        let found = messages(
            &booleans,
            "fact isOpen = true\nfact hasFocus = true\nfact open = true\nfact isolated = true\nfact is = true\nfact is_open = true\n",
        );
        assert_eq!(
            found,
            [
                (3, "name: `open`".to_owned()),
                (4, "name: `isolated`".to_owned()),
                (5, "name: `is`".to_owned()),
                (6, "name: `is_open` (proposed `isOpen`)".to_owned()),
            ]
        );
    }

    #[test]
    fn wrong_options_are_refused() {
        let refuse = |settings: &str| NameStyle::configured(toml::from_str(settings).unwrap()).is_err();
        assert!(refuse("declaration = '(x)'\nstyle = 'snake_case'\nmessage = 'm'\n"));
        assert!(refuse("declaration = 'x'\nstyle = 'camelCase'\nmessage = 'm'\n"));
        assert!(refuse("declaration = '(x)'\nmessage = 'm'\n"));
        assert!(refuse("declaration = '(x)'\nstyle = []\nmessage = 'm'\n"));
        assert!(refuse("declaration = '(x)'\nstyle = 'camelCase'\n"));
    }
}
