//! File patterns: `*` matches any characters but `/` inside one path segment, and a whole
//! segment `**` matches zero or more segments (`src/**/*.luau`).

/// One segment of a [`Pattern`].
#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    /// `**`: zero or more whole segments.
    AnyDepth,
    /// A name, possibly with `*` wildcards.
    Name(String),
}

/// A file pattern matched against `/`-separated paths relative to the project root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    text: String,
    segments: Vec<Segment>,
}

impl Pattern {
    /// Parses `text` (`src/**/*.plm`). Empty segments (`a//b`, a leading `/`) are ignored.
    #[must_use]
    pub fn new(text: &str) -> Self {
        let segments = text
            .split('/')
            .filter(|part| !part.is_empty())
            .map(|part| if part == "**" { Segment::AnyDepth } else { Segment::Name(part.to_owned()) })
            .collect();
        Self { text: text.to_owned(), segments }
    }

    /// Why `text` must be refused: written that way, it would silently match no file.
    #[must_use]
    pub fn fault(text: &str) -> Option<&'static str> {
        text.split('/').find_map(|part| match part {
            "." | ".." => Some("`.` and `..` segments are not allowed"),
            "**" => None,
            _ if part.contains("**") => Some("`**` must be a whole segment"),
            _ => None,
        })
    }

    /// The pattern as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Whether the relative path `path` (`src/View/a.plm`) matches the pattern.
    #[must_use]
    pub fn matches(&self, path: &str) -> bool {
        let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
        match_segments(&self.segments, &parts)
    }
}

/// Whether one of `patterns` matches `path`.
#[must_use]
pub fn is_matched(path: &str, patterns: &[Pattern]) -> bool {
    patterns.iter().any(|pattern| pattern.matches(path))
}

fn match_segments(segments: &[Segment], parts: &[&str]) -> bool {
    match segments.split_first() {
        None => parts.is_empty(),
        Some((Segment::AnyDepth, rest)) => {
            (0..=parts.len()).any(|skipped| parts.get(skipped..).is_some_and(|tail| match_segments(rest, tail)))
        }
        Some((Segment::Name(name), rest)) => match parts.split_first() {
            Some((part, tail)) => match_name(name.as_bytes(), part.as_bytes()) && match_segments(rest, tail),
            None => false,
        },
    }
}

/// Wildcard match of one segment: `*` matches any run of bytes, everything else matches itself.
fn match_name(pattern: &[u8], name: &[u8]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some((b'*', rest)) => {
            (0..=name.len()).any(|skipped| name.get(skipped..).is_some_and(|tail| match_name(rest, tail)))
        }
        Some((expected, rest)) => match name.split_first() {
            Some((actual, tail)) => actual == expected && match_name(rest, tail),
            None => false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn star_stays_inside_one_segment() {
        let pattern = Pattern::new("src/View/Page/*.plm");
        assert!(pattern.matches("src/View/Page/Home.plm"));
        assert!(!pattern.matches("src/View/Page/Sub/Home.plm"));
        assert!(!pattern.matches("src/View/Page/Home.luau"));
    }

    #[test]
    fn double_star_matches_any_depth() {
        let pattern = Pattern::new("**/*.sh");
        assert!(pattern.matches("run.sh"));
        assert!(pattern.matches("tests/Bin/a/b.sh"));
        assert!(!pattern.matches("tests/b.shx"));
        let middle = Pattern::new("src/**/*.luau");
        assert!(middle.matches("src/a.luau"));
        assert!(middle.matches("src/Core/Deep/a.luau"));
        assert!(!middle.matches("menu.luau"));
    }

    #[test]
    fn plain_name_matches_itself_only() {
        let pattern = Pattern::new("menu.luau");
        assert!(pattern.matches("menu.luau"));
        assert!(!pattern.matches("src/menu.luau"));
        assert!(Pattern::new("a*b*c").matches("aXXbYc"));
        assert!(!Pattern::new("a*b*c").matches("aXXbY"));
    }
}
