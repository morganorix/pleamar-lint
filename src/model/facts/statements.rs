//! The statements of a scene: its words grouped as written, a line that goes on joined to the next
//! and what is between brackets kept whole, which the entries of the tree do not do.

use crate::core::plm::{Kind, Token};

/// The words of one statement, with the mark that ends it: `{`, `}`, or nothing.
pub(in crate::model) type Statement = (Vec<Token>, Option<&'static str>);

/// The statements of `all`, each with the mark that ends it: `{`, `}`, or nothing (`;`, a line).
pub(in crate::model) fn statements(all: &[Token]) -> Vec<Statement> {
    let mut found = Vec::new();
    let mut current: Vec<Token> = Vec::new();
    let mut depth = 0_usize;
    for (position, token) in all.iter().enumerate() {
        match &token.kind {
            Kind::Mark(mark @ ("{" | "}")) if depth == 0 => {
                found.push((std::mem::take(&mut current), Some(*mark)));
            }
            Kind::Mark(";") if depth == 0 => found.push((std::mem::take(&mut current), None)),
            Kind::Line => {
                let next = all.iter().skip(position + 1).find(|later| later.kind != Kind::Line);
                let goes_on = |mark: &Kind| matches!(mark, Kind::Mark(mark) if !matches!(*mark, ")" | "]" | "{" | "}" | ";" | "~"));
                // `->` closes the declaration of an event: nothing follows it.
                let open = current.last().is_some_and(|last| goes_on(&last.kind) && last.kind != Kind::Mark("->"))
                    || next.is_some_and(|later| goes_on(&later.kind) || later.kind == Kind::Mark("{"));
                if depth == 0 && !open {
                    found.push((std::mem::take(&mut current), None));
                }
            }
            kind => {
                match kind {
                    Kind::Mark("(" | "[") => depth += 1,
                    Kind::Mark(")" | "]") => depth = depth.saturating_sub(1),
                    _ => {}
                }
                current.push(token.clone());
            }
        }
    }
    found.push((current, None));
    found
}
