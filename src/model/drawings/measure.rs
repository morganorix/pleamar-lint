//! A measure as written (`BUTTON_WIDTH + 2`), and its value when only numbers and literal `let`s
//! make it.

use crate::core::plm::{Kind, Token};
use crate::model::values::thousandths;

/// One part of a measure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Atom {
    /// A number, in thousandths.
    Number(i64),
    /// A `let` of the file or of what it sees.
    Name(String),
    /// A parameter of the component around it.
    Param(String),
    /// `+ - * /` or a parenthesis.
    Mark(&'static str),
    /// What depends on a parameter, a state, a turn or anything not understood.
    Unfixed,
}

/// The values of the parameters of a component, those that are known.
pub(super) type Env = std::collections::BTreeMap<String, i64>;

/// The atoms of `tokens`; `local` answers for the names declared around them.
pub(super) fn atoms(tokens: &[Token], local: impl Fn(&str) -> Option<Vec<Atom>>) -> Vec<Atom> {
    let mut found = Vec::new();
    for token in tokens {
        match &token.kind {
            Kind::Number(written) => {
                let (number, is_percentage) =
                    written.strip_suffix('%').map_or((written.as_str(), false), |number| (number, true));
                found.push(
                    thousandths(number.strip_suffix("px").or_else(|| number.strip_suffix("deg")).unwrap_or(number))
                        .and_then(|number| i64::try_from(number).ok())
                        .map_or(Atom::Unfixed, Atom::Number),
                );
                // A share of something: its value is not fixed.
                if is_percentage {
                    found.push(Atom::Unfixed);
                }
            }
            Kind::Name(name) => match local(name) {
                Some(value) => {
                    found.push(Atom::Mark("("));
                    found.extend(value);
                    found.push(Atom::Mark(")"));
                }
                None => found.push(Atom::Name(name.clone())),
            },
            Kind::Mark(mark @ ("+" | "-" | "*" | "/" | "(" | ")")) => found.push(Atom::Mark(mark)),
            _ => found.push(Atom::Unfixed),
        }
    }
    found
}

/// A reading of atoms from the first one.
struct Reading<'atoms, Lookup> {
    atoms: &'atoms [Atom],
    /// The values of the parameters that are known.
    env: &'atoms Env,
    at: usize,
    lookup: Lookup,
}

impl<Lookup: FnMut(&str) -> Option<i64>> Reading<'_, Lookup> {
    fn take(&mut self, mark: &str) -> bool {
        let is_there = matches!(self.atoms.get(self.at), Some(Atom::Mark(found)) if *found == mark);
        self.at += usize::from(is_there);
        is_there
    }

    fn sum(&mut self) -> Option<i64> {
        let mut total = self.product()?;
        loop {
            total = if self.take("+") {
                total.checked_add(self.product()?)?
            } else if self.take("-") {
                total.checked_sub(self.product()?)?
            } else {
                return Some(total);
            };
        }
    }

    fn product(&mut self) -> Option<i64> {
        let mut total = i128::from(self.one()?);
        loop {
            total = if self.take("*") {
                total.checked_mul(i128::from(self.one()?))? / 1000
            } else if self.take("/") {
                total.checked_mul(1000)?.checked_div(i128::from(self.one()?))?
            } else {
                return i64::try_from(total).ok();
            };
        }
    }

    fn one(&mut self) -> Option<i64> {
        if self.take("-") {
            return self.one()?.checked_neg();
        }
        if self.take("(") {
            let inside = self.sum()?;
            return self.take(")").then_some(inside);
        }
        let found = self.atoms.get(self.at)?;
        self.at += 1;
        match found {
            Atom::Number(number) => Some(*number),
            Atom::Name(name) => (self.lookup)(name),
            Atom::Param(name) => self.env.get(name).copied(),
            Atom::Mark(_) | Atom::Unfixed => None,
        }
    }
}

/// The value of `atoms` in thousandths, when it is fixed.
pub(super) fn value_of(atoms: &[Atom], env: &Env, lookup: impl FnMut(&str) -> Option<i64>) -> Option<i64> {
    let mut reading = Reading { atoms, env, at: 0, lookup };
    let total = reading.sum()?;
    (reading.at == atoms.len()).then_some(total)
}

/// Thousandths as one writes them.
pub(super) fn shown(value: i64) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let value = value.unsigned_abs();
    match value % 1000 {
        0 => format!("{sign}{}", value / 1000),
        rest => format!("{sign}{}.{}", value / 1000, format!("{rest:03}").trim_end_matches('0')),
    }
}
